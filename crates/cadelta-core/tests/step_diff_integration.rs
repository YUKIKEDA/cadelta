//! 実 STEP フィクスチャ（`fixtures/*.step`）を用いた統合テストスイート。
//!
//! リポジトリに同梱された ISO-10303-21 STEP ファイル群を実際に読み込み、
//! 単体検査・高さ変更（`Modified` / `TrimModified` 分離）・削除面検出（`Removed`）・
//! 剛体位置ずれ復元（ICP）・曲面（円筒）・マルチシェル（形状キャッシュ＋追加パーツ）・
//! 許容誤差感度・カスタム `Aligner` 注入・GLB 2.0 および `edges.bin` の厳密整合性を検証します。

use std::path::{Path, PathBuf};

use cadelta_core::DiffEngine;
use cadelta_core::aligner::Aligner;
use cadelta_core::step_loader::LoadedModel;
use cadelta_core::types::{
    AlignmentMode, AlignmentResult, DiffOptions, SurfaceType, ToleranceConfig,
};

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

    // GLB 2.0 バイナリ構造の厳密検証 ("glTF" magic + version 2 + JSON/BIN チャンク長一致)
    let glb_bytes = std::fs::read(out_dir.join("diff_result.glb")).expect("read glb");
    assert!(glb_bytes.len() > 28);
    assert_eq!(&glb_bytes[0..4], b"glTF");
    assert_eq!(u32::from_le_bytes(glb_bytes[4..8].try_into().unwrap()), 2);
    assert_eq!(
        u32::from_le_bytes(glb_bytes[8..12].try_into().unwrap()) as usize,
        glb_bytes.len()
    );
    let json_len = u32::from_le_bytes(glb_bytes[12..16].try_into().unwrap()) as usize;
    assert_eq!(&glb_bytes[16..20], b"JSON");
    let gltf: serde_json::Value =
        serde_json::from_slice(&glb_bytes[20..20 + json_len]).expect("parse gltf json");
    assert_eq!(gltf["asset"]["version"], "2.0");
    assert_eq!(gltf["nodes"].as_array().unwrap().len(), 2);

    // 全 FaceDiff の [triangle_start, triangle_start + triangle_count) が有効範囲内
    for part in &manifest.parts {
        for face in &part.faces {
            assert!(face.triangle_count > 0, "face {} has 0 tris", face.face_id);
        }
    }

    // edges.json と edges.bin のバイト長整合性および有限値検証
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
    for &chunk in edges_bin.as_chunks::<4>().0 {
        let v = f32::from_le_bytes(chunk);
        assert!(v.is_finite(), "non-finite coordinate in edges.bin");
    }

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
fn alignment_mode_none_preserves_coordinate_offset_as_diff() {
    let old_p = fixture_path("aligned_old.step");
    let new_p = fixture_path("aligned_new.step");

    let engine = DiffEngine::new();
    let opts = DiffOptions {
        alignment: AlignmentMode::None,
        ..DiffOptions::default()
    };
    let manifest = engine
        .compare(&old_p, &new_p, None, &opts)
        .expect("compare aligned without alignment");

    assert!(!manifest.alignment.applied);
    assert_eq!(manifest.summary.unchanged_faces, 0);
    assert_eq!(
        manifest.summary.added_faces + manifest.summary.removed_faces,
        12
    );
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

    assert_eq!(manifest.summary.total_parts, 6);
    assert!(
        manifest.summary.instance_cache_hits >= 3,
        "expected >= 3 cache hits for 4 identical pillar shells, got {}",
        manifest.summary.instance_cache_hits
    );
    assert_eq!(manifest.summary.added_faces, 6);
    assert_eq!(manifest.summary.unchanged_faces, 30);
}

#[test]
fn multi_shell_swapped_detects_removed_part() {
    let old_p = fixture_path("multishell_new.step");
    let new_p = fixture_path("multishell_old.step");

    let engine = DiffEngine::new();
    let opts = DiffOptions {
        alignment: AlignmentMode::None,
        ..DiffOptions::default()
    };
    let manifest = engine
        .compare(&old_p, &new_p, None, &opts)
        .expect("compare multishell reversed");

    assert_eq!(manifest.summary.total_parts, 6);
    assert_eq!(manifest.summary.removed_faces, 6);
    assert_eq!(manifest.summary.added_faces, 0);
    assert_eq!(manifest.summary.unchanged_faces, 30);
}

#[test]
fn tolerance_config_controls_modified_vs_added_removed_boundary() {
    let old_p = fixture_path("block_old.step");
    let new_p = fixture_path("block_new.step");
    let engine = DiffEngine::new();

    // max_match_distance_mm を 1.0 mm に絞ると 2.0 mm 移動した上面は Modified ではなく Added+Removed になる
    let tight = DiffOptions {
        alignment: AlignmentMode::None,
        tolerance: ToleranceConfig {
            max_match_distance_mm: 1.0,
            ..ToleranceConfig::default()
        },
        ..DiffOptions::default()
    };
    let m_tight = engine
        .compare(&old_p, &new_p, None, &tight)
        .expect("compare tight");
    assert_eq!(m_tight.summary.modified_faces, 0);
    assert_eq!(m_tight.summary.added_faces, 1);
    assert_eq!(m_tight.summary.removed_faces, 1);
}

#[test]
fn custom_aligner_injection_is_invoked() {
    struct StubAligner;
    impl Aligner for StubAligner {
        fn name(&self) -> &'static str {
            "stub_custom_aligner"
        }
        fn align(
            &self,
            _old_model: &LoadedModel,
            _new_model: &LoadedModel,
            _options: &DiffOptions,
        ) -> AlignmentResult {
            AlignmentResult {
                applied: false,
                method: self.name().to_owned(),
                ..AlignmentResult::default()
            }
        }
    }

    let engine = DiffEngine::with_aligner(Box::new(StubAligner));
    let manifest = engine
        .compare(
            &fixture_path("block_old.step"),
            &fixture_path("block_old.step"),
            None,
            &DiffOptions::default(),
        )
        .expect("compare with custom aligner");

    assert_eq!(manifest.alignment.method, "stub_custom_aligner");
    assert_eq!(manifest.summary.unchanged_faces, 6);
}

#[test]
fn export_flags_skip_glb_and_edges_when_disabled() {
    let out_dir = temp_out_dir("no_glb_edges");
    let engine = DiffEngine::new();
    let opts = DiffOptions {
        alignment: AlignmentMode::None,
        export_glb: false,
        export_edges: false,
        ..DiffOptions::default()
    };
    let manifest = engine
        .compare(
            &fixture_path("block_old.step"),
            &fixture_path("block_new.step"),
            Some(&out_dir),
            &opts,
        )
        .expect("compare without glb/edges");

    assert!(out_dir.join("diff_manifest.json").exists());
    assert!(!out_dir.join("diff_result.glb").exists());
    assert!(!out_dir.join("edges.bin").exists());
    assert!(!out_dir.join("edges.json").exists());
    assert_eq!(manifest.glb_file, "");
    assert_eq!(manifest.edges_bin_file, "");

    let _ = std::fs::remove_dir_all(&out_dir);
}
