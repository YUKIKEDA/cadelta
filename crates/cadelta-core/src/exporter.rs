//! 純 Rust 製 GLB 2.0 ライタ、`edges.bin` / `edges.json`、および `diff_manifest.json` エクスポータ。
//!
//! Web 3D ビューアで 1 パーツ = 1 ドローコールと $O(\log F)$ 面ピッキングを両立するため、
//! パーツ単位で結合した三角形メッシュを glTF 2.0 バイナリ（`diff_result.glb`）へ直接書き出し、
//! 各面の三角形範囲 `[triangle_start, triangle_start + triangle_count)` を [`PartDiff`] へ記録します。

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::error::{CadeltaError, Result};
use crate::step_loader::{LoadedModel, LoadedPart};
use crate::types::{DiffManifest, DiffOptions, PartDiff};

/// 各面の三角形範囲 `(triangle_start, triangle_count)` を `manifest` へ埋め込み、
/// 指定ディレクトリへ成果物一式（GLB / B-Rep エッジ / マニフェスト JSON）を書き出す。
///
/// # 引数
///
/// * `output_dir` - 出力先ディレクトリ（未存在時は自動作成）。
/// * `old_model` - 基準（旧）モデル。
/// * `new_model` - 比較対象（新）モデル。
/// * `manifest` - 書き出し対象のマニフェスト（ファイル名と三角形範囲をインプレース更新）。
/// * `options` - `export_glb` / `export_edges` の有効・無効フラグ。
///
/// # エラー
///
/// * [`CadeltaError::Io`] - ディレクトリ作成またはファイル書き込みに失敗した場合。
/// * [`CadeltaError::Json`] - JSON シリアライズに失敗した場合。
pub fn export_all(
    output_dir: &Path,
    old_model: &LoadedModel,
    new_model: &LoadedModel,
    manifest: &mut DiffManifest,
    options: &DiffOptions,
) -> Result<()> {
    fs::create_dir_all(output_dir).map_err(|source| CadeltaError::Io {
        path: output_dir.to_path_buf(),
        source,
    })?;

    // (side, part_id, local_face_index) -> (triangle_start, triangle_count)
    let mut face_ranges: HashMap<(String, String, usize), (u32, u32)> = HashMap::new();

    if options.export_glb {
        let glb_path = output_dir.join("diff_result.glb");
        write_glb(&glb_path, old_model, new_model, &mut face_ranges)?;
        "diff_result.glb".clone_into(&mut manifest.glb_file);
    } else {
        populate_ranges_only(old_model, "old", &mut face_ranges);
        populate_ranges_only(new_model, "new", &mut face_ranges);
        manifest.glb_file.clear();
    }

    apply_face_ranges(&mut manifest.parts, &face_ranges);

    if options.export_edges {
        write_edges(output_dir, old_model, new_model)?;
        "edges.bin".clone_into(&mut manifest.edges_bin_file);
        "edges.json".clone_into(&mut manifest.edges_json_file);
    } else {
        manifest.edges_bin_file.clear();
        manifest.edges_json_file.clear();
    }

    let manifest_path = output_dir.join("diff_manifest.json");
    let json = serde_json::to_string_pretty(manifest)?;
    fs::write(&manifest_path, json).map_err(|source| CadeltaError::Io {
        path: manifest_path,
        source,
    })?;

    Ok(())
}

fn populate_ranges_only(
    model: &LoadedModel,
    side: &str,
    ranges: &mut HashMap<(String, String, usize), (u32, u32)>,
) {
    for part in &model.parts {
        let mut cursor = 0u32;
        for face in &part.faces {
            let count = face.triangles.len() as u32;
            ranges.insert(
                (side.to_owned(), part.part_id.clone(), face.local_index),
                (cursor, count),
            );
            cursor += count;
        }
    }
}

fn apply_face_ranges(
    parts: &mut [PartDiff],
    ranges: &HashMap<(String, String, usize), (u32, u32)>,
) {
    for part in parts {
        for face in &mut part.faces {
            // face_id は "{side}:{orig_part_id}:F{local_idx}" 形式
            let mut segs = face.face_id.split(':');
            if let (Some(side), Some(orig_pid)) = (segs.next(), segs.next())
                && let Some(&(start, count)) =
                    ranges.get(&(side.to_owned(), orig_pid.to_owned(), face.local_face_index))
            {
                face.triangle_start = start;
                face.triangle_count = count;
            }
        }
    }
}

#[derive(Serialize)]
struct EdgesIndex<'a> {
    schema_version: &'a str,
    binary_file: &'a str,
    format: &'a str,
    parts: Vec<EdgePartEntry>,
}

#[derive(Serialize)]
struct EdgePartEntry {
    node_name: String,
    part_name: String,
    side: String,
    byte_offset: usize,
    vertex_count: usize,
}

fn write_edges(output_dir: &Path, old_model: &LoadedModel, new_model: &LoadedModel) -> Result<()> {
    let mut bin: Vec<u8> = Vec::new();
    let mut entries: Vec<EdgePartEntry> = Vec::new();

    for (side, model) in [("old", old_model), ("new", new_model)] {
        for part in &model.parts {
            let byte_offset = bin.len();
            let vertex_count = part.edge_segments.len() * 2;
            for &(a, b) in &part.edge_segments {
                for coord in a {
                    bin.extend_from_slice(&coord.to_le_bytes());
                }
                for coord in b {
                    bin.extend_from_slice(&coord.to_le_bytes());
                }
            }
            entries.push(EdgePartEntry {
                node_name: format!("{side}_{}", part.part_id),
                part_name: part.part_name.clone(),
                side: side.to_owned(),
                byte_offset,
                vertex_count,
            });
        }
    }

    let bin_path = output_dir.join("edges.bin");
    fs::write(&bin_path, &bin).map_err(|source| CadeltaError::Io {
        path: bin_path,
        source,
    })?;

    let index = EdgesIndex {
        schema_version: "1.0.0",
        binary_file: "edges.bin",
        format: "float32_xyz_pairs",
        parts: entries,
    };
    let json_path = output_dir.join("edges.json");
    let json = serde_json::to_string_pretty(&index)?;
    fs::write(&json_path, json).map_err(|source| CadeltaError::Io {
        path: json_path,
        source,
    })?;

    Ok(())
}

/// パーツ単位マージ済みの glTF 2.0 バイナリ（`.glb`）を直接生成する。
fn write_glb(
    path: &Path,
    old_model: &LoadedModel,
    new_model: &LoadedModel,
    ranges: &mut HashMap<(String, String, usize), (u32, u32)>,
) -> Result<()> {
    let mut bin_chunk: Vec<u8> = Vec::new();
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();
    let mut meshes = Vec::new();
    let mut nodes = Vec::new();

    for (side, model) in [("old", old_model), ("new", new_model)] {
        for part in &model.parts {
            append_part_mesh(
                side,
                part,
                &mut bin_chunk,
                &mut buffer_views,
                &mut accessors,
                &mut meshes,
                &mut nodes,
                ranges,
            );
        }
    }

    // 4 バイト境界へゼロパディング
    while !bin_chunk.len().is_multiple_of(4) {
        bin_chunk.push(0);
    }

    let node_indices: Vec<usize> = (0..nodes.len()).collect();
    let gltf = serde_json::json!({
        "asset": {
            "version": "2.0",
            "generator": "cadelta 0.1.0 (Pure Rust)"
        },
        "scene": 0,
        "scenes": [{ "nodes": node_indices }],
        "nodes": nodes,
        "meshes": meshes,
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{ "byteLength": bin_chunk.len() }]
    });

    let mut json_bytes = serde_json::to_vec(&gltf)?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin_chunk.len();
    let mut glb = Vec::with_capacity(total_len);
    // GLB header: magic "glTF", version 2, total length
    glb.extend_from_slice(&0x4654_6C67_u32.to_le_bytes());
    glb.extend_from_slice(&2_u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    // JSON chunk
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534A_u32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    // BIN chunk
    glb.extend_from_slice(&(bin_chunk.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942_u32.to_le_bytes());
    glb.extend_from_slice(&bin_chunk);

    fs::write(path, &glb).map_err(|source| CadeltaError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn append_part_mesh(
    side: &str,
    part: &LoadedPart,
    bin: &mut Vec<u8>,
    buffer_views: &mut Vec<serde_json::Value>,
    accessors: &mut Vec<serde_json::Value>,
    meshes: &mut Vec<serde_json::Value>,
    nodes: &mut Vec<serde_json::Value>,
    ranges: &mut HashMap<(String, String, usize), (u32, u32)>,
) {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    let mut tri_cursor = 0u32;

    for face in &part.faces {
        let count = face.triangles.len() as u32;
        ranges.insert(
            (side.to_owned(), part.part_id.clone(), face.local_index),
            (tri_cursor, count),
        );
        tri_cursor += count;

        for tri in &face.triangles {
            let a = nalgebra::Vector3::new(tri[0][0], tri[0][1], tri[0][2]);
            let b = nalgebra::Vector3::new(tri[1][0], tri[1][1], tri[1][2]);
            let c = nalgebra::Vector3::new(tri[2][0], tri[2][1], tri[2][2]);
            let raw_n = (b - a).cross(&(c - a));
            let n = if raw_n.norm() > 1e-12 {
                let u = raw_n.normalize();
                [u.x as f32, u.y as f32, u.z as f32]
            } else {
                [
                    face.normal.x as f32,
                    face.normal.y as f32,
                    face.normal.z as f32,
                ]
            };

            let base = positions.len() as u32;
            for v in tri {
                let pf = [v[0] as f32, v[1] as f32, v[2] as f32];
                for ((min_v, max_v), coord) in min_p.iter_mut().zip(&mut max_p).zip(pf) {
                    *min_v = min_v.min(coord);
                    *max_v = max_v.max(coord);
                }
                positions.push(pf);
                normals.push(n);
            }
            indices.push(base);
            indices.push(base + 1);
            indices.push(base + 2);
        }
    }

    if positions.is_empty() {
        return;
    }

    // Positions bufferView & accessor
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let pos_offset = bin.len();
    for p in &positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let pos_len = bin.len() - pos_offset;
    let pos_bv = buffer_views.len();
    buffer_views.push(serde_json::json!({
        "buffer": 0,
        "byteOffset": pos_offset,
        "byteLength": pos_len,
        "target": 34962
    }));
    let pos_acc = accessors.len();
    accessors.push(serde_json::json!({
        "bufferView": pos_bv,
        "componentType": 5126,
        "count": positions.len(),
        "type": "VEC3",
        "min": min_p,
        "max": max_p
    }));

    // Normals bufferView & accessor
    let norm_offset = bin.len();
    for n in &normals {
        for c in n {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let norm_len = bin.len() - norm_offset;
    let norm_bv = buffer_views.len();
    buffer_views.push(serde_json::json!({
        "buffer": 0,
        "byteOffset": norm_offset,
        "byteLength": norm_len,
        "target": 34962
    }));
    let norm_acc = accessors.len();
    accessors.push(serde_json::json!({
        "bufferView": norm_bv,
        "componentType": 5126,
        "count": normals.len(),
        "type": "VEC3"
    }));

    // Indices bufferView & accessor
    let idx_offset = bin.len();
    for &i in &indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let idx_len = bin.len() - idx_offset;
    let idx_bv = buffer_views.len();
    buffer_views.push(serde_json::json!({
        "buffer": 0,
        "byteOffset": idx_offset,
        "byteLength": idx_len,
        "target": 34963
    }));
    let idx_acc = accessors.len();
    accessors.push(serde_json::json!({
        "bufferView": idx_bv,
        "componentType": 5125,
        "count": indices.len(),
        "type": "SCALAR"
    }));

    let mesh_idx = meshes.len();
    let node_name = format!("{side}_{}", part.part_id);
    meshes.push(serde_json::json!({
        "name": node_name,
        "primitives": [{
            "attributes": {
                "POSITION": pos_acc,
                "NORMAL": norm_acc
            },
            "indices": idx_acc,
            "mode": 4
        }]
    }));
    nodes.push(serde_json::json!({
        "name": node_name,
        "mesh": mesh_idx
    }));
}

#[cfg(test)]
mod tests {
    use nalgebra::Vector3;

    use super::*;
    use crate::step_loader::{AnalyticSurface, ExtractedFace};
    use crate::types::{
        AlignmentResult, BoundingBox, DiffManifest, DiffOptions, DiffStatus, DiffSummary, FaceDiff,
        ManifestTolerance, PartDiff, SurfaceType,
    };

    fn make_single_triangle_model(part_id: &str, name: &str, z: f64) -> LoadedModel {
        let mut bbox = BoundingBox::empty();
        bbox.expand_point([0.0, 0.0, z]);
        bbox.expand_point([10.0, 10.0, z]);
        let face = ExtractedFace {
            local_index: 0,
            surface_type: SurfaceType::Plane,
            analytic: AnalyticSurface::Plane {
                normal: Vector3::new(0.0, 0.0, 1.0),
                offset: z,
            },
            area_mm2: 50.0,
            centroid: Vector3::new(3.333, 3.333, z),
            normal: Vector3::new(0.0, 0.0, 1.0),
            bbox,
            triangles: vec![[[0.0, 0.0, z], [10.0, 0.0, z], [0.0, 10.0, z]]],
            samples: vec![],
        };
        let zf = z as f32;
        let part = LoadedPart {
            part_id: part_id.to_string(),
            part_name: name.to_string(),
            faces: vec![face],
            edge_segments: vec![([0.0, 0.0, zf], [10.0, 0.0, zf])],
            bbox,
            geometry_hash: 42,
        };
        LoadedModel {
            path: format!("{name}.step"),
            parts: vec![part],
            bbox,
        }
    }

    fn make_minimal_manifest() -> DiffManifest {
        let bbox = BoundingBox {
            min: [0.0, 0.0, 0.0],
            max: [10.0, 10.0, 1.0],
        };
        DiffManifest {
            schema_version: "1.0.0".to_string(),
            old_file: "old.step".to_string(),
            new_file: "new.step".to_string(),
            glb_file: String::new(),
            edges_bin_file: String::new(),
            edges_json_file: String::new(),
            tolerance: ManifestTolerance {
                linear_mm: 0.01,
                angular_deg: 0.5,
                relative_area: 0.001,
                max_match_distance_mm: 5.0,
            },
            scene_bbox: bbox,
            alignment: AlignmentResult::default(),
            summary: DiffSummary {
                total_parts: 1,
                unique_prototypes: 1,
                instance_cache_hits: 0,
                total_faces: 1,
                unchanged_faces: 0,
                trim_modified_faces: 0,
                modified_faces: 1,
                added_faces: 0,
                removed_faces: 0,
                max_deviation_mm: 1.0,
                elapsed_ms: 1.0,
            },
            parts: vec![PartDiff {
                part_id: "DP0".to_string(),
                part_name: "TriPart".to_string(),
                old_node_name: "old_P0".to_string(),
                new_node_name: "new_P0".to_string(),
                faces: vec![FaceDiff {
                    face_id: "new:P0:F0".to_string(),
                    part_id: "DP0".to_string(),
                    side: "new".to_string(),
                    local_face_index: 0,
                    matched_face_id: "old:P0:F0".to_string(),
                    status: DiffStatus::Modified,
                    surface_type: SurfaceType::Plane,
                    area_mm2: 50.0,
                    area_delta_mm2: 0.0,
                    max_deviation_mm: 1.0,
                    mean_deviation_mm: 1.0,
                    centroid: [3.333, 3.333, 1.0],
                    normal: [0.0, 0.0, 1.0],
                    bbox,
                    triangle_start: 0,
                    triangle_count: 0,
                }],
            }],
        }
    }

    #[test]
    fn write_glb_produces_valid_4byte_aligned_chunks_and_face_ranges() {
        let old_m = make_single_triangle_model("P0", "TriPart", 0.0);
        let new_m = make_single_triangle_model("P0", "TriPart", 1.0);
        let out_dir = std::env::temp_dir().join(format!("cadelta_exp_glb_{}", std::process::id()));
        let mut manifest = make_minimal_manifest();
        export_all(
            &out_dir,
            &old_m,
            &new_m,
            &mut manifest,
            &DiffOptions::default(),
        )
        .expect("export_all");

        assert_eq!(manifest.parts[0].faces[0].triangle_start, 0);
        assert_eq!(manifest.parts[0].faces[0].triangle_count, 1);

        let glb = fs::read(out_dir.join("diff_result.glb")).expect("read glb");
        assert_eq!(&glb[0..4], b"glTF");
        assert_eq!(u32::from_le_bytes(glb[4..8].try_into().unwrap()), 2);
        let total_len = u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize;
        assert_eq!(total_len, glb.len());
        assert_eq!(total_len % 4, 0);

        let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        assert_eq!(json_len % 4, 0);
        assert_eq!(&glb[16..20], b"JSON");
        let bin_hdr = 20 + json_len;
        let bin_len = u32::from_le_bytes(glb[bin_hdr..bin_hdr + 4].try_into().unwrap()) as usize;
        assert_eq!(bin_len % 4, 0);
        assert_eq!(&glb[bin_hdr + 4..bin_hdr + 8], b"BIN\0");

        let _ = fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn export_edges_encodes_exact_offsets_and_le_f32_coordinates() {
        let old_m = make_single_triangle_model("P0", "TriPart", 0.0);
        let new_m = make_single_triangle_model("P0", "TriPart", 2.5);
        let out_dir =
            std::env::temp_dir().join(format!("cadelta_exp_edges_{}", std::process::id()));
        let mut manifest = make_minimal_manifest();
        let opts = DiffOptions {
            export_glb: false,
            export_edges: true,
            ..DiffOptions::default()
        };
        export_all(&out_dir, &old_m, &new_m, &mut manifest, &opts).expect("export edges");

        let meta: serde_json::Value =
            serde_json::from_slice(&fs::read(out_dir.join("edges.json")).unwrap()).unwrap();
        let parts = meta["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["byte_offset"].as_u64(), Some(0));
        assert_eq!(parts[0]["vertex_count"].as_u64(), Some(2));
        assert_eq!(parts[1]["byte_offset"].as_u64(), Some(24));
        assert_eq!(parts[1]["vertex_count"].as_u64(), Some(2));

        let bin = fs::read(out_dir.join("edges.bin")).unwrap();
        assert_eq!(bin.len(), 48);
        // 新側 1 頂点目の z = 2.5 (byte_offset=24, z は +8..+12)
        let z = f32::from_le_bytes(bin[32..36].try_into().unwrap());
        assert!((z - 2.5).abs() < 1e-6);

        let _ = fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn export_handles_empty_part_without_panicking() {
        let empty = LoadedModel {
            path: "empty.step".to_string(),
            parts: vec![LoadedPart {
                part_id: "P0".to_string(),
                part_name: "EmptyPart".to_string(),
                faces: vec![],
                edge_segments: vec![],
                bbox: BoundingBox::empty(),
                geometry_hash: 0,
            }],
            bbox: BoundingBox::empty(),
        };
        let out_dir =
            std::env::temp_dir().join(format!("cadelta_exp_empty_{}", std::process::id()));
        let mut manifest = make_minimal_manifest();
        manifest.parts.clear();
        export_all(
            &out_dir,
            &empty,
            &empty,
            &mut manifest,
            &DiffOptions::default(),
        )
        .expect("export empty part");
        assert!(out_dir.join("diff_result.glb").exists());
        assert!(out_dir.join("edges.bin").exists());
        let _ = fs::remove_dir_all(&out_dir);
    }
}
