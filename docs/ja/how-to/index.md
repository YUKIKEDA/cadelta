# ハウツーガイド

目的別の実践手順集です。

- **{doc}`install-and-dev`**：Windows / Linux / macOS での Rust 開発環境構築、テスト・Lint・Rustdoc ビルド、`just` タスク実行。
- **{doc}`tune-tolerances-and-alignment`**：`ToleranceConfig` のチューニング指針と `AlignmentMode` の選び分け。
- **{doc}`custom-aligner-and-tauri`**：独自 `Aligner` トレイト実装の注入方法と、Tauri v2 バックエンドへの直接組み込み例。
- **{doc}`viewer-and-workflow`**：Svelte 5 + TypeScript + Three.js ビューアの運用と Oxlint + Oxfmt 開発フロー。

```{toctree}
:maxdepth: 1

install-and-dev
tune-tolerances-and-alignment
custom-aligner-and-tauri
viewer-and-workflow
```
