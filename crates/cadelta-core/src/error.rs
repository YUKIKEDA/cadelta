//! `cadelta-core` の型付きエラー定義。
//!
//! STEP パース失敗やカーネル内部パニックの捕捉結果、ファイル I/O エラー、
//! 空モデル検出などをすべて [`CadeltaError`] に集約し、呼び出し側で安全に
//! 分岐・ハンドリングできるようにしています。

use std::path::PathBuf;
use thiserror::Error;

/// `cadelta` コア処理で発生するエラー。
#[derive(Debug, Error)]
pub enum CadeltaError {
    /// ファイル入出力エラー。
    #[error("I/O error at {path}: {source}")]
    Io {
        /// 対象ファイルパス。
        path: PathBuf,
        /// 元となった OS I/O エラー。
        #[source]
        source: std::io::Error,
    },

    /// STEP ファイルの構文解析またはエンティティ変換エラー。
    #[error("STEP parse error in {path}: {message}")]
    StepParse {
        /// 対象 STEP ファイルパス。
        path: PathBuf,
        /// エラー詳細。
        message: String,
    },

    /// 有効な B-Rep シェル／面が存在しないモデル。
    #[error("No valid B-Rep shells found in {path}")]
    EmptyModel {
        /// 対象 STEP ファイルパス。
        path: PathBuf,
    },

    /// JSON シリアライズエラー。
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// `cadelta-core` 標準の Result エイリアス。
pub type Result<T> = std::result::Result<T, CadeltaError>;
