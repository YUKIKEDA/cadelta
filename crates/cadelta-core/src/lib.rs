//! Pure Rust + Truck 製の 3D CAD STEP 形状差分比較エンジン。
//!
//! `cadelta-core` は、Pure Rust（`#![forbid(unsafe_code)]`）で実装された
//! 3D CAD 差分比較ライブラリです。ISO-10303-21 STEP ファイルから B-Rep シェルと面・エッジを抽出し、
//! 次の 4 段階パイプラインを実行します。
//!
//! 1. **STEP 読込・テッセレーション** ([`step_loader::load_step`])：`truck-stepio` と `truck-meshalgo`
//!    により面単位の三角形メッシュ・解析曲面パラメータ・B-Rep 稜線折れ線を抽出します。
//! 2. **剛体位置合わせ** ([`aligner::Aligner`] / [`aligner::InertiaIcpAligner`])：
//!    60% トリム残差による恒等変換ガード、主軸 24 姿勢（正六面体群 $O \subset \mathrm{SO}(3)$）粗探索、
//!    および `nalgebra` による 6 自由度線形化 Point-to-Plane ICP を実行します。
//! 3. **2 段階面マッチング** ([`matcher::match_models`])：
//!    幾何不変量による `Unchanged` 枝刈り、解析曲面一致による `TrimModified` 分離、
//!    点-三角形最短距離による `Modified` 評価、および形状ハッシュキャッシュを行います。
//! 4. **成果物出力** ([`exporter::export_all`])：
//!    パーツ単位マージ済みの glTF 2.0 バイナリ（`diff_result.glb`）、`[triangle_start, triangle_count]`
//!    インデックスを含む `diff_manifest.json`、および B-Rep エッジ（`edges.bin` / `edges.json`）を書き出します。
//!
//! # クイックスタート例
//!
//! ```no_run
//! use std::path::Path;
//! use cadelta_core::DiffEngine;
//! use cadelta_core::types::DiffOptions;
//!
//! # fn main() -> cadelta_core::error::Result<()> {
//! let engine = DiffEngine::new();
//! let opts = DiffOptions::default();
//! let manifest = engine.compare(
//!     Path::new("fixtures/block_old.step"),
//!     Path::new("fixtures/block_new.step"),
//!     Some(Path::new("cadelta_out")),
//!     &opts,
//! )?;
//! println!(
//!     "Unchanged={} TrimModified={} Modified={} max_dev={:.3} mm",
//!     manifest.summary.unchanged_faces,
//!     manifest.summary.trim_modified_faces,
//!     manifest.summary.modified_faces,
//!     manifest.summary.max_deviation_mm,
//! );
//! # Ok(())
//! # }
//! ```

#![warn(missing_docs)]

pub mod aligner;
pub mod error;
pub mod exporter;
pub mod matcher;
pub mod step_loader;
pub mod types;

use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

use aligner::{Aligner, InertiaIcpAligner, row_major_to_mat4};
use error::Result;
use types::{
    BoundingBox, DiffManifest, DiffOptions, DiffStatus, DiffSummary, InspectPartSummary,
    InspectReport, ManifestTolerance,
};

/// 3D CAD STEP 差分比較の高水準ファサード。
///
/// 位置合わせバックエンドは [`Aligner`] トレイト経由で差し替え可能です。
/// 既定の [`DiffEngine::new`] は内蔵の [`InertiaIcpAligner`] を使用します。
///
/// # 例
///
/// ```
/// use cadelta_core::DiffEngine;
/// use cadelta_core::types::{AlignmentMode, DiffOptions};
///
/// let engine = DiffEngine::new();
/// let opts = DiffOptions {
///     alignment: AlignmentMode::Auto,
///     ..DiffOptions::default()
/// };
/// assert_eq!(opts.tolerance.linear_mm, 0.01);
/// drop(engine);
/// ```
pub struct DiffEngine {
    aligner: Box<dyn Aligner>,
}

impl Default for DiffEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl DiffEngine {
    /// 既定の位置合わせ器（[`InertiaIcpAligner`]）でエンジンを生成する。
    #[must_use]
    pub fn new() -> Self {
        Self {
            aligner: Box::new(InertiaIcpAligner),
        }
    }

    /// 任意のカスタム [`Aligner`] 実装を注入してエンジンを生成する。
    ///
    /// # 引数
    ///
    /// * `aligner` - 独自の剛体位置合わせアルゴリズム実装。
    #[must_use]
    pub fn with_aligner(aligner: Box<dyn Aligner>) -> Self {
        Self { aligner }
    }

    /// 単体 STEP ファイルを検査し、パーツ（シェル）構成・面数・形状ハッシュを返す。
    ///
    /// # 引数
    ///
    /// * `step_path` - 検査対象の ISO-10303-21 STEP ファイルパス。
    /// * `linear_deflection` - テッセレーション時の許容弦誤差（mm）。既定は `0.05`。
    ///
    /// # エラー
    ///
    /// ファイル読込失敗時は [`error::CadeltaError::Io`]、構文解析や Truck 変換失敗時は
    /// [`error::CadeltaError::StepParse`]、有効シェルが存在しない場合は
    /// [`error::CadeltaError::EmptyModel`] を返します。
    pub fn inspect(&self, step_path: &Path, linear_deflection: f64) -> Result<InspectReport> {
        let model = step_loader::load_step(step_path, linear_deflection)?;
        let mut unique_hashes = HashSet::new();
        let mut total_faces = 0usize;
        let mut parts = Vec::with_capacity(model.parts.len());

        for p in &model.parts {
            unique_hashes.insert(p.geometry_hash);
            total_faces += p.faces.len();
            parts.push(InspectPartSummary {
                part_id: p.part_id.clone(),
                part_name: p.part_name.clone(),
                face_count: p.faces.len(),
                geometry_hash: p.geometry_hash,
                bbox: p.bbox,
            });
        }

        Ok(InspectReport {
            file: model.path,
            part_count: parts.len(),
            total_faces,
            unique_prototypes: unique_hashes.len(),
            parts,
        })
    }

    /// 旧・新 2 つの STEP ファイルを比較し、必要に応じて成果物を出力して [`DiffManifest`] を返す。
    ///
    /// # 引数
    ///
    /// * `old_step` - 基準（旧）STEP ファイルパス。
    /// * `new_step` - 比較対象（新）STEP ファイルパス。
    /// * `output_dir` - `Some(dir)` を指定すると `diff_manifest.json`・`diff_result.glb`・
    ///   `edges.bin`・`edges.json` を書き出す。`None` の場合はメモリ上でマニフェストのみ返す。
    /// * `options` - 許容誤差・位置合わせ・出力制御オプション。
    ///
    /// # エラー
    ///
    /// STEP 読込・解析失敗または出力ファイル書込失敗時に [`error::CadeltaError`] を返します。
    pub fn compare(
        &self,
        old_step: &Path,
        new_step: &Path,
        output_dir: Option<&Path>,
        options: &DiffOptions,
    ) -> Result<DiffManifest> {
        let t0 = Instant::now();

        let old_model = step_loader::load_step(old_step, options.tolerance.linear_deflection)?;
        let mut new_model = step_loader::load_step(new_step, options.tolerance.linear_deflection)?;

        let alignment = self.aligner.align(&old_model, &new_model, options);
        if alignment.applied {
            let tf = row_major_to_mat4(&alignment.transform_row_major);
            new_model.apply_transform(&tf);
        }

        let match_out = matcher::match_models(&old_model, &new_model, options);

        let mut scene_bbox = BoundingBox::empty();
        scene_bbox.expand_bbox(&old_model.bbox);
        scene_bbox.expand_bbox(&new_model.bbox);

        let mut unique_hashes = HashSet::new();
        for p in old_model.parts.iter().chain(new_model.parts.iter()) {
            unique_hashes.insert(p.geometry_hash);
        }

        let mut summary = DiffSummary {
            total_parts: match_out.parts.len(),
            unique_prototypes: unique_hashes.len(),
            instance_cache_hits: match_out.cache_hits,
            ..DiffSummary::default()
        };

        for part in &match_out.parts {
            for face in &part.faces {
                summary.total_faces += 1;
                summary.max_deviation_mm = summary.max_deviation_mm.max(face.max_deviation_mm);
                match face.status {
                    DiffStatus::Unchanged => summary.unchanged_faces += 1,
                    DiffStatus::TrimModified => summary.trim_modified_faces += 1,
                    DiffStatus::Modified => summary.modified_faces += 1,
                    DiffStatus::Added => summary.added_faces += 1,
                    DiffStatus::Removed => summary.removed_faces += 1,
                }
            }
        }
        summary.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let mut manifest = DiffManifest {
            schema_version: "1.0.0".to_owned(),
            old_file: old_model.path.clone(),
            new_file: new_model.path.clone(),
            glb_file: String::new(),
            edges_bin_file: String::new(),
            edges_json_file: String::new(),
            tolerance: ManifestTolerance::from(options.tolerance),
            alignment,
            scene_bbox,
            summary,
            parts: match_out.parts,
        };

        if let Some(dir) = output_dir {
            exporter::export_all(dir, &old_model, &new_model, &mut manifest, options)?;
        }

        Ok(manifest)
    }
}
