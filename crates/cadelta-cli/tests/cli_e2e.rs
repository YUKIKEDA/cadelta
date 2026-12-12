//! `cadelta` CLI バイナリのエンドツーエンド統合テスト。

use std::path::{Path, PathBuf};
use std::process::Command;

fn cli_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cadelta"))
}

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cadelta_cli_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn cli_help_succeeds() {
    let out = Command::new(cli_bin())
        .arg("--help")
        .output()
        .expect("run cadelta --help");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("inspect"));
    assert!(stdout.contains("diff"));
    assert!(stdout.contains("gen-samples"));
}

#[test]
fn cli_inspect_outputs_valid_json() {
    let out = Command::new(cli_bin())
        .args(["inspect", fixture_path("block_old.step").to_str().unwrap()])
        .output()
        .expect("run cadelta inspect");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("parse inspect stdout json");
    assert_eq!(val["part_count"], 1);
    assert_eq!(val["total_faces"], 6);
}

#[test]
fn cli_inspect_missing_file_returns_nonzero() {
    let out = Command::new(cli_bin())
        .args(["inspect", "/nonexistent/cadelta_does_not_exist.step"])
        .output()
        .expect("run cadelta inspect missing");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("error:"));
}

#[test]
fn cli_diff_writes_all_artifacts() {
    let out_dir = temp_dir("diff_all");
    let out = Command::new(cli_bin())
        .args([
            "diff",
            fixture_path("block_old.step").to_str().unwrap(),
            fixture_path("block_new.step").to_str().unwrap(),
            "-o",
            out_dir.to_str().unwrap(),
            "--align",
            "none",
        ])
        .output()
        .expect("run cadelta diff");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out_dir.join("diff_manifest.json").exists());
    assert!(out_dir.join("diff_result.glb").exists());
    assert!(out_dir.join("edges.bin").exists());
    assert!(out_dir.join("edges.json").exists());
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn cli_diff_respects_no_glb_and_no_edges_flags() {
    let out_dir = temp_dir("diff_min");
    let out = Command::new(cli_bin())
        .args([
            "diff",
            fixture_path("block_old.step").to_str().unwrap(),
            fixture_path("block_new.step").to_str().unwrap(),
            "-o",
            out_dir.to_str().unwrap(),
            "--align",
            "none",
            "--no-glb",
            "--no-edges",
        ])
        .output()
        .expect("run cadelta diff --no-glb --no-edges");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out_dir.join("diff_manifest.json").exists());
    assert!(!out_dir.join("diff_result.glb").exists());
    assert!(!out_dir.join("edges.bin").exists());
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn cli_gen_samples_creates_valid_step_files() {
    let out_dir = temp_dir("gen_samples");
    let out = Command::new(cli_bin())
        .args(["gen-samples", out_dir.to_str().unwrap()])
        .output()
        .expect("run cadelta gen-samples");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    for name in [
        "block_old.step",
        "block_new.step",
        "aligned_old.step",
        "aligned_new.step",
        "cylinder_old.step",
        "cylinder_new.step",
        "multishell_old.step",
        "multishell_new.step",
    ] {
        assert!(
            out_dir.join(name).exists(),
            "missing generated sample: {name}"
        );
    }

    // 生成された STEP を inspect で再読込できることを検証
    let inspect = Command::new(cli_bin())
        .args([
            "inspect",
            out_dir.join("multishell_new.step").to_str().unwrap(),
        ])
        .output()
        .expect("inspect generated multishell_new");
    assert!(inspect.status.success());
    let val: serde_json::Value = serde_json::from_slice(&inspect.stdout).expect("parse json");
    assert_eq!(val["part_count"], 6);

    let _ = std::fs::remove_dir_all(&out_dir);
}
