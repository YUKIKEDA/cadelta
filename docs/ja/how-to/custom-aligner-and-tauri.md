# カスタム `Aligner` 実装と Tauri 統合

`cadelta-core` は Pure Rust クレートであるため、C ABI や FFI ラッパーを介さずに Tauri バックエンドや独自の Rust ツールへ直接組み込めます。

## 1. カスタム `Aligner` の注入

位置合わせアルゴリズムを差し替える場合は、`cadelta_core::aligner::Aligner` トレイトを実装して `DiffEngine::with_aligner()` へ渡します。

```rust
use cadelta_core::DiffEngine;
use cadelta_core::aligner::Aligner;
use cadelta_core::step_loader::LoadedModel;
use cadelta_core::types::{AlignmentResult, DiffOptions};

struct FixedTransformAligner {
    matrix_row_major: [f64; 16],
}

impl Aligner for FixedTransformAligner {
    fn name(&self) -> &'static str {
        "fixed_transform"
    }

    fn align(
        &self,
        _old_model: &LoadedModel,
        _new_model: &LoadedModel,
        _options: &DiffOptions,
    ) -> AlignmentResult {
        AlignmentResult {
            applied: true,
            method: self.name().to_owned(),
            transform_row_major: self.matrix_row_major,
            ..AlignmentResult::default()
        }
    }
}

let engine = DiffEngine::with_aligner(Box::new(FixedTransformAligner {
    matrix_row_major: [
        1.0, 0.0, 0.0, 10.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ],
}));
```

## 2. Tauri v2 コマンドへの直接統合

`DiffEngine::compare()` は CPU バウンドな同期処理のため、Tauri コマンドからは `tauri::async_runtime::spawn_blocking` 経由で呼び出します。

```rust
use std::path::PathBuf;
use cadelta_core::DiffEngine;
use cadelta_core::types::{DiffManifest, DiffOptions};

#[tauri::command]
async fn run_step_diff(
    old_step: PathBuf,
    new_step: PathBuf,
    out_dir: PathBuf,
    options: Option<DiffOptions>,
) -> Result<DiffManifest, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let engine = DiffEngine::new();
        let opts = options.unwrap_or_default();
        engine
            .compare(&old_step, &new_step, Some(&out_dir), &opts)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
```

`DiffOptions` と `DiffManifest` はいずれも `serde::Serialize` / `serde::Deserialize` を実装しているため、Svelte 5 フロントエンドの TypeScript 型（`viewer/src/lib/types.ts`）とそのまま JSON 往復できます。
