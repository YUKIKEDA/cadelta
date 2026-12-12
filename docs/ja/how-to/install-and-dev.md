# 開発環境構築とビルド・検証手順

`cadelta` は Pure Rust（`edition = "2024"` / MSRV 1.88）で構成されており、外部の C++ SDK や CMake・vcpkg を必要としません。Windows・Linux・macOS のいずれでも `rustup` と `cargo` だけで 1〜2 分以内にビルドできます。

## 動作要件

| 項目 | 要件 |
| --- | --- |
| Rust ツールチェイン | Rust 1.88 以上（`rustup` 推奨、`clippy`・`rustfmt` コンポーネント含む） |
| Web ビューア（任意） | Node.js 22 以上（LTS） |
| タスクランナー（任意） | `just` |
| ドキュメント生成（任意） | Python 3.11+（Sphinx ユーザーガイド用）、`cargo doc`（Rust API リファレンス用） |

## ビルド・テスト・品質チェック

```bash
$ cargo test --workspace
$ cargo fmt --all --check
$ cargo clippy --workspace --all-targets -- -D warnings
$ RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

`just` を導入している場合は次の一行ですべて実行できます。

```bash
$ just check
```

## Sphinx ドキュメントのビルド

```bash
$ pip install -r docs/requirements.txt
$ sphinx-build -W --keep-going -b html -c docs docs/ja out/docs/html/ja
```

## 既存 Rust プロジェクトへの組み込み

```toml
[dependencies]
cadelta-core = { git = "https://github.com/YUKIKEDA/cadelta", package = "cadelta-core" }
```

依存クレートのパッチ適用やフォークが必要な場合は、通常の Cargo `[patch.crates-io]` で数秒以内に差し替えてビルドできます。
