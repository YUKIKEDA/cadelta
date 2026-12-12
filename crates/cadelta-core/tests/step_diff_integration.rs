//! 実 STEP フィクスチャ（`fixtures/*.step`）を用いた統合テストスイート。
//!
//! リポジトリに同梱された ISO-10303-21 STEP ファイル群を実際に読み込み、
//! 単体検査・高さ変更（`Modified` / `TrimModified` 分離）・剛体位置ずれ復元（ICP）・
//! 円筒曲面（`rsweep`）・マルチシェル（複数パーツ比較＋形状キャッシュ＋追加パーツ検出）・
//! GLB 2.0 バイナリおよび `edges.bin` 整合性を end-to-end で検証します。

use std::path::{Path, PathBuf};

use cadelta_core::DiffEngine;
use cadelta_core::types::{AlignmentMode, DiffOptions, SurfaceType};

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}

fn temp_out_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cadelta_int_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn inspect_and_diff_block_height_change_with_artifacts() {
    let old_p = fixture_path("block_old.step");
    let new_p = fixture_path("block_new.step");
    assert!(old_p.exists(), "missing fixture: {}", old_p.display());
    assert!(new_p.exists(), "missing fixture: {}", new_p.display());

    let out_dir = temp_out_dir("block_height");
    let engine = DiffEngine::new();

    let rep = engine.inspect(&old_p, 0.05).expect("inspect block_old");
    assert_eq!(rep.part_count, 1);
    assert_eq!(rep.total_faces, 6);

    let opts = DiffOptions {
        alignment: AlignmentMode::None,
        ..DiffOptions::default()
    };
    let manifest = engine
        .compare(&old_p, &new_p, Some(&out_dir), &opts)
        .expect("compare block");

    // 100x60x20 -> 100x60x22: 底面 1 Unchanged, 側面 4 TrimModified, 上面 1 Modified (2.0 mm)
    assert_eq!(manifest.summary.unchanged_faces, 1);
    assert_eq!(manifest.summary.trim_modified_faces, 4);
    assert_eq!(manifest.summary.modified_faces, 1);
    assert_eq!(manifest.summary.added_faces, 0);
    assert_eq!(manifest.summary.removed_faces, 0);
    assert!((manifest.summary.max_deviation_mm - 2.0).abs() < 0.05);

    // GLB 2.0 ヘッダ検証 ("glTF" magic + version 2)
    let glb_bytes = std::fs::read(out_dir.join("diff_result.glb")).expect("read glb");
    assert!(glb_bytes.len() > 28);
    assert_eq!(&glb_bytes[0..4], b"glTF");
    assert_eq!(u32::from_le_bytes(glb_bytes[4..8].try_into().unwrap()), 2);

    // edges.json と edges.bin のバイト長整合性検証
    let edges_json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out_dir.join("edges.json")).unwrap())
            .expect("parse edges.json");
    let edges_bin = std::fs::read(out_dir.join("edges.bin")).expect("read edges.bin");
    let total_verts: usize = edges_json["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["vertex_count"].as_u64().unwrap() as usize)
        .sum();
    assert_eq!(edges_bin.len(), total_verts * 12);

    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn rigid_misaligned_step_pair_recovers_exact_alignment() {
    let old_p = fixture_path("aligned_old.step");
    let new_p = fixture_path("aligned_new.step");

    let engine = DiffEngine::new();
    let opts = DiffOptions::default();
    let manifest = engine
        .compare(&old_p, &new_p, None, &opts)
        .expect("compare aligned");

    assert!(manifest.alignment.applied);
    assert!(manifest.alignment.initial_rmse_mm > 50.0);
    assert!(manifest.alignment.final_rmse_mm < 0.05);
    assert_eq!(manifest.summary.unchanged_faces, 6);
    assert_eq!(manifest.summary.modified_faces, 0);
}

#[test]
fn curved_cylinder_step_pair_detects_radius_and_height_diff() {
    let old_p = fixture_path("cylinder_old.step");
    let new_p = fixture_path("cylinder_new.step");

    let engine = DiffEngine::new();
    let opts = DiffOptions {
        alignment: AlignmentMode::None,
        ..DiffOptions::default()
    };
    let manifest = engine
        .compare(&old_p, &new_p, None, &opts)
        .expect("compare cylinder");

    assert!(manifest.summary.total_faces >= 3);
    // 非平面曲面が含まれていることを確認
    let has_non_plane = manifest
        .parts
        .iter()
        .flat_map(|p| p.faces.iter())
        .any(|f| f.surface_type != SurfaceType::Plane);
    assert!(has_non_plane, "expected curved surface in cylinder STEP");
    assert!(
        manifest.summary.modified_faces + manifest.summary.trim_modified_faces > 0,
        "expected diff on modified cylinder"
    );
}

#[test]
fn multi_shell_assembly_hits_geometry_cache_and_detects_added_part() {
    let old_p = fixture_path("multishell_old.step");
    let new_p = fixture_path("multishell_new.step");

    let engine = DiffEngine::new();
    let opts = DiffOptions {
        alignment: AlignmentMode::None,
        ..DiffOptions::default()
    };
    let manifest = engine
        .compare(&old_p, &new_p, None, &opts)
        .expect("compare multishell");

    // 旧: Base + 4本の同一柱 (5シェル)、新: Base + 4本の同一柱 + 追加リブ (6シェル)
    assert_eq!(manifest.summary.total_parts, 6);
    assert!(
        manifest.summary.instance_cache_hits >= 3,
        "expected >= 3 cache hits for 4 identical pillar shells, got {}",
        manifest.summary.instance_cache_hits
    );
    assert_eq!(manifest.summary.added_faces, 6);
    assert_eq!(manifest.summary.unchanged_faces, 30);
}
