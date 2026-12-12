# クレート構成・Rustdoc・ライセンス一覧

## ワークスペース構成

| パス | 種別 | 役割 |
| --- | --- | --- |
| `crates/cadelta-core` | ライブラリ | `DiffEngine`、`step_loader`、`aligner`、`matcher`、`exporter`、`types`、`error` |
| `crates/cadelta-cli` | バイナリ (`cadelta`) | `inspect`・`diff`・`gen-samples` サブコマンド |
| `fixtures/` | テストフィクスチャ | 統合テスト用の ISO-10303-21 STEP ペア 4 組（8 ファイル） |
| `viewer/` | Web アプリ | Svelte 5 + TypeScript + Three.js 3D 差分ビューア（Oxlint + Oxfmt） |

## Rustdoc API リファレンス

全公開モジュール・構造体・メソッドには日本語の Rustdoc コメント（`#![warn(missing_docs)]`＋`RUSTDOCFLAGS="-D warnings"` 検証済み）と実行可能な doctest が付いています。

```bash
$ cargo doc --workspace --no-deps --open
```

## 依存ライブラリとライセンス一覧

GPL 系および LGPL 系ライブラリは一切含まれていません（完全パーミッシブ構成）。詳細は `THIRD_PARTY_NOTICES.md` を参照してください。

| コンポーネント | ライセンス | 用途 |
| --- | --- | --- |
| `cadelta-core` / `cadelta-cli` | Apache-2.0 | コアエンジンおよび CLI（`#![forbid(unsafe_code)]`） |
| `truck-*` (`truck-stepio` 0.3 / `truck-meshalgo` 0.4 / `truck-modeling` 0.6 等) | Apache-2.0 | Pure Rust B-Rep カーネル・STEP I/O・テッセレーション |
| `ruststep` 0.4 | MIT / Apache-2.0 | ISO-10303-21 STEP パーサ |
| `nalgebra` 0.33 | Apache-2.0 | 線形代数・PCA・6 自由度 Point-to-Plane ICP |
| `rayon` / `serde` / `serde_json` / `thiserror` / `clap` | MIT / Apache-2.0 | 並列化・JSON・エラー型・CLI |
| `svelte` / `three` / `vite` / `oxlint` / `oxfmt` | MIT | Web ビューアおよび開発ツール |
