# cadelta

**GPL・LGPL に依存しない、Pure Rust + Truck 製の 3D CAD STEP 形状差分比較ライブラリ・CLI・Web ビューア。**
Rust 製 B-Rep カーネル [Truck](https://github.com/ricosjp/truck)（Apache-2.0）と `nalgebra` のみで動作し、`#![forbid(unsafe_code)]`・初回ビルド 1〜2 分・差分ビルド数秒という現代的な開発体験のまま、STEP モデルの 5 状態面差分（`Unchanged` / `TrimModified` / `Modified` / `Added` / `Removed`）と Web 3D ビューア向け成果物（`diff_manifest.json`・`diff_result.glb`・`edges.bin`）を生成します。

```rust
use std::path::Path;
use cadelta_core::DiffEngine;
use cadelta_core::types::DiffOptions;

let engine = DiffEngine::new();
let manifest = engine.compare(
    Path::new("fixtures/block_old.step"),
    Path::new("fixtures/block_new.step"),
    Some(Path::new("cadelta_out")),
    &DiffOptions::default(),
)?;
```

::::{grid} 1 1 2 2
:gutter: 3

:::{grid-item-card} チュートリアル
:link: tutorials/index
:link-type: doc

手を動かして学びます。同梱フィクスチャ `fixtures/*.step` を使ったクイックスタートから、剛体位置ずれ復元（ICP）・曲面・マルチシェル比較までを通します。
:::

:::{grid-item-card} ハウツーガイド
:link: how-to/index
:link-type: doc

目的別の実践手順です。開発環境セットアップ、許容誤差・位置合わせの調整、カスタム `Aligner` 実装と Tauri 統合、Svelte 5 ビューア運用。
:::

:::{grid-item-card} リファレンス
:link: reference/index
:link-type: doc

調べるための正確な仕様です。`cadelta` CLI オプション、出力ファイル形式（JSON / GLB 2.0 / `edges.bin`）、ワークスペース構成とライセンス一覧、Rustdoc 連携。
:::

:::{grid-item-card} 解説
:link: explanation/index
:link-type: doc

背景と理由を理解します。4 段階の差分アルゴリズム（24 姿勢主軸探索・Point-to-Plane ICP・`TrimModified` 分離）の数理と、Pure Rust + Truck を選んだ設計原則。
:::
::::

## どこから読むか

- **はじめてビルド・動作確認する場合**：{doc}`how-to/install-and-dev` のあと、{doc}`tutorials/quickstart` で `fixtures/*.step` の比較とビューア表示を実行してください。
- **位置ずれした STEP やマルチシェルを扱う場合**：{doc}`tutorials/alignment-and-multishell` と {doc}`how-to/tune-tolerances-and-alignment` を参照してください。
- **Tauri アプリや独自パイプラインに組み込む場合**：{doc}`how-to/custom-aligner-and-tauri` と `cargo doc --workspace --no-deps --open`（Rustdoc API リファレンス）を確認してください。
- **アルゴリズムと出力スキーマを確認したい場合**：{doc}`explanation/diff-pipeline` と {doc}`reference/output-formats` を参照してください。

```{toctree}
:hidden:
:maxdepth: 2

tutorials/index
how-to/index
reference/index
explanation/index
```
