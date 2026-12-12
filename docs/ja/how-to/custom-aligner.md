# カスタム `Aligner` 実装とライブラリ組み込み

`cadelta-core` は Pure Rust クレートであるため、C ABI や FFI ラッパーを介さずに独自の Rust アプリケーションやバックエンドサービスへ直接組み込めます。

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

## 2. JSON 入出力とシリアライズ

`DiffOptions` と `DiffManifest` はいずれも `serde::Serialize` / `serde::Deserialize` を実装しているため、設定ファイルの読み込みや、Web ビューア側（`viewer/src/lib/types.ts`）との JSON 受け渡しをそのまま行えます。
