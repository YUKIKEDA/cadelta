//! `cadelta` 3D CAD STEP 差分比較 CLI。

use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cadelta_core::DiffEngine;
use cadelta_core::types::{AlignmentMode, DiffOptions};
use clap::{Parser, Subcommand, ValueEnum};
use truck_modeling::{Matrix4, Point3, Rad, Solid, Vector3, builder};
use truck_stepio::out;

#[derive(Parser, Debug)]
#[command(
    name = "cadelta",
    version,
    about = "Pure Rust 3D CAD STEP geometric diff CLI powered by Truck"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// 単体 STEP ファイルを検査し、パーツ・面数・形状ハッシュを JSON 出力する。
    Inspect {
        /// 検査対象の STEP ファイルパス。
        step: PathBuf,
        /// メッシュ化許容弦誤差（mm）。
        #[arg(long, default_value_t = 0.05)]
        deflection: f64,
        /// JSON 出力先ファイルパス（省略時は標準出力）。
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// 旧・新 STEP ファイルを比較し、成果物（JSON / GLB / edges.bin）を出力する。
    Diff {
        /// 基準（旧）STEP ファイルパス。
        old_step: PathBuf,
        /// 比較対象（新）STEP ファイルパス。
        new_step: PathBuf,
        /// 出力ディレクトリ。
        #[arg(short, long, default_value = "cadelta_out")]
        out: PathBuf,
        /// 距離許容誤差（mm）。
        #[arg(long, default_value_t = 0.01)]
        linear_tol: f64,
        /// 角度許容誤差（deg）。
        #[arg(long, default_value_t = 0.5)]
        angular_tol: f64,
        /// 相対面積許容比率。
        #[arg(long, default_value_t = 0.001)]
        area_tol: f64,
        /// `Modified` 最大探索距離（mm）。
        #[arg(long, default_value_t = 5.0)]
        max_match_dist: f64,
        /// メッシュ化許容弦誤差（mm）。
        #[arg(long, default_value_t = 0.05)]
        deflection: f64,
        /// 剛体位置合わせモード。
        #[arg(long, value_enum, default_value_t = CliAlignMode::Auto)]
        align: CliAlignMode,
        /// `diff_result.glb` の出力を省略する。
        #[arg(long)]
        no_glb: bool,
        /// `edges.bin` / `edges.json` の出力を省略する。
        #[arg(long)]
        no_edges: bool,
    },
    /// 動作確認用のサンプル STEP ペア（4 種）を生成する。
    GenSamples {
        /// 生成先ディレクトリ。
        output_dir: PathBuf,
    },
}

#[derive(ValueEnum, Debug, Clone, Copy)]
enum CliAlignMode {
    Auto,
    None,
    Inertia,
    Icp,
}

impl From<CliAlignMode> for AlignmentMode {
    fn from(m: CliAlignMode) -> Self {
        match m {
            CliAlignMode::Auto => Self::Auto,
            CliAlignMode::None => Self::None,
            CliAlignMode::Inertia => Self::InertiaOnly,
            CliAlignMode::Icp => Self::InertiaPlusIcp,
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match cli.command {
        Commands::Inspect {
            step,
            deflection,
            out,
        } => {
            let engine = DiffEngine::new();
            let report = engine.inspect(&step, deflection)?;
            let json = serde_json::to_string_pretty(&report)?;
            if let Some(path) = out {
                std::fs::write(path, json)?;
            } else {
                println!("{json}");
            }
        }
        Commands::Diff {
            old_step,
            new_step,
            out,
            linear_tol,
            angular_tol,
            area_tol,
            max_match_dist,
            deflection,
            align,
            no_glb,
            no_edges,
        } => {
            let engine = DiffEngine::new();
            let mut opts = DiffOptions::default();
            opts.tolerance.linear_mm = linear_tol;
            opts.tolerance.angular_deg = angular_tol;
            opts.tolerance.relative_area = area_tol;
            opts.tolerance.max_match_distance_mm = max_match_dist;
            opts.tolerance.linear_deflection = deflection;
            opts.alignment = align.into();
            opts.export_glb = !no_glb;
            opts.export_edges = !no_edges;

            let manifest = engine.compare(&old_step, &new_step, Some(&out), &opts)?;
            println!(
                "cadelta diff complete in {:.1} ms | Unchanged={} TrimModified={} Modified={} Added={} Removed={} | max_dev={:.3} mm",
                manifest.summary.elapsed_ms,
                manifest.summary.unchanged_faces,
                manifest.summary.trim_modified_faces,
                manifest.summary.modified_faces,
                manifest.summary.added_faces,
                manifest.summary.removed_faces,
                manifest.summary.max_deviation_mm,
            );
            println!("Output written to {}", out.display());
        }
        Commands::GenSamples { output_dir } => {
            generate_samples(&output_dir)?;
            println!("Generated sample STEP pairs in {}:", output_dir.display());
            println!("  - block_old.step      / block_new.step      (height 20mm -> 22mm)");
            println!("  - aligned_old.step    / aligned_new.step    (shifted + rotated 37 deg)");
            println!("  - cylinder_old.step   / cylinder_new.step   (curved revolved cylinder)");
            println!("  - multishell_old.step / multishell_new.step (5 vs 6 shells + cache hits)");
        }
    }
    Ok(())
}

fn make_box(dx: f64, dy: f64, dz: f64) -> Solid {
    let v = builder::vertex(Point3::new(0.0, 0.0, 0.0));
    let e = builder::tsweep(&v, Vector3::new(dx, 0.0, 0.0));
    let f = builder::tsweep(&e, Vector3::new(0.0, dy, 0.0));
    builder::tsweep(&f, Vector3::new(0.0, 0.0, dz))
}

fn make_cylinder(radius: f64, height: f64) -> Solid {
    let v0 = builder::vertex(Point3::new(radius, 0.0, 0.0));
    let circle = builder::rsweep(
        &v0,
        Point3::new(0.0, 0.0, 0.0),
        Vector3::unit_z(),
        Rad(2.0 * PI),
    );
    let disk = builder::try_attach_plane(&[circle]).expect("valid circular wire");
    builder::tsweep(&disk, Vector3::new(0.0, 0.0, height))
}

fn write_solids_step(path: &Path, solids: &[Solid]) -> Result<(), Box<dyn std::error::Error>> {
    let compressed: Vec<_> = solids.iter().map(Solid::compress).collect();
    let mut models = out::StepModels::default();
    for c in &compressed {
        models.push_solid(c);
    }
    let step_str = out::CompleteStepDisplay::new(
        models,
        out::StepHeaderDescriptor {
            organization_system: "cadelta-cli".to_owned(),
            ..Default::default()
        },
    )
    .to_string();
    std::fs::write(path, step_str)?;
    Ok(())
}

fn generate_samples(out_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(out_dir)?;

    // 1. 単体ブロック高さ変更 (20mm -> 22mm)
    let b_old = make_box(100.0, 60.0, 20.0);
    let b_new = make_box(100.0, 60.0, 22.0);
    write_solids_step(
        &out_dir.join("block_old.step"),
        std::slice::from_ref(&b_old),
    )?;
    write_solids_step(&out_dir.join("block_new.step"), &[b_new])?;

    // 2. 剛体位置ずれ (+145, -82, +40 mm + 37 deg 回転)
    let tf = Matrix4::from_translation(Vector3::new(145.0, -82.0, 40.0))
        * Matrix4::from_angle_z(Rad(37.0_f64.to_radians()));
    let b_shifted = builder::transformed(&b_old, tf);
    write_solids_step(
        &out_dir.join("aligned_old.step"),
        std::slice::from_ref(&b_old),
    )?;
    write_solids_step(&out_dir.join("aligned_new.step"), &[b_shifted])?;

    // 3. 曲面（円筒ソリッド: R=15 H=30 -> R=15 H=33）
    let cyl_old = make_cylinder(15.0, 30.0);
    let cyl_new = make_cylinder(15.0, 33.0);
    write_solids_step(&out_dir.join("cylinder_old.step"), &[cyl_old])?;
    write_solids_step(&out_dir.join("cylinder_new.step"), &[cyl_new])?;

    // 4. マルチシェルアセンブリ（ベースプレート + 4 本の同一柱 + 新規追加リブ）
    let base = make_box(100.0, 60.0, 12.0);
    let pillar = make_box(8.0, 8.0, 20.0);
    let pillar_positions = [(10.0, 10.0), (82.0, 10.0), (10.0, 42.0), (82.0, 42.0)];

    let mut asm_old = vec![base.clone()];
    for (x, y) in pillar_positions {
        asm_old.push(builder::transformed(
            &pillar,
            Matrix4::from_translation(Vector3::new(x, y, 12.0)),
        ));
    }

    let mut asm_new = asm_old.clone();
    let rib = builder::transformed(
        &make_box(10.0, 60.0, 18.0),
        Matrix4::from_translation(Vector3::new(45.0, 0.0, 12.0)),
    );
    asm_new.push(rib);

    write_solids_step(&out_dir.join("multishell_old.step"), &asm_old)?;
    write_solids_step(&out_dir.join("multishell_new.step"), &asm_new)?;

    Ok(())
}
