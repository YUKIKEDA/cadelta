# 開発環境構築とビルド・検証手順

`cadelta` は Pure Rust（`edition = "2024"` / MSRV 1.88）で構成されており、外部の C++ SDK や CMake・vcpkg を必要としません。Windows・Linux・macOS のいずれでも `rustup` と `cargo` だけで 1〜2 分以内にビルドできます。

## 動作要件

| 項目 | 要件 |
| --- | --- |
| Rust ツールチェイン | Rust 1.88 以上（`rustup` 推奨、`clippy`・`rustfmt` コンポーネント含む） |
| タスクランナー | `just`（Windows PowerShell / Linux・macOS bash 両対応） |
| Web ビューア | Node.js 22 以上（LTS） |
| ドキュメント生成 | Python 3.11+（Sphinx ユーザーガイド用）、`cargo doc`（Rust API リファレンス用） |

## 品質ゲート（ローカル / CI 共通）

CI（`.github/workflows/ci.yml`）と同一の検証項目をローカルで一括実行できます。

```bash
$ just gate
```

内訳ごとの個別ゲートも用意しています。

| コマンド | 内容 |
| --- | --- |
| `just rust-gate`（別名 `just check`） | `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` |
| `just viewer-gate`（別名 `just viewer-check`） | `oxfmt --check`、`oxlint`、`tsc --noEmit`、`vite build` |
| `just docs-gate`（別名 `just docs`） | `sphinx-build -W --keep-going -b html -c docs docs/ja out/docs/html/ja` |

## ドキュメントの生成と表示

初回のみ Sphinx 用仮想環境（`.venv-docs`）を構築します。

```bash
$ just docs-setup
$ just docs          # out/docs/html/ja へ HTML 生成（警告ゼロ検証）
$ just docs-serve    # ビルド後 http://127.0.0.1:8000 でローカル配信
```

Rust API リファレンス（Rustdoc）の生成・ブラウザ表示は次のコマンドです。

```bash
$ just rustdoc       # 別名: just doc
$ just rustdoc-open  # 生成して既定のブラウザで開く
```

## Web ビューアのビルドと表示

```bash
$ just viewer-install  # npm --prefix viewer ci
$ just viewer-dev      # Vite 開発サーバ起動（HMR 対応）
$ just viewer-build    # 本番ビルド（viewer/dist/）
$ just viewer-preview  # 本番ビルドをローカルプレビュー配信
$ just gen-samples     # fixtures/ からビューア内蔵サンプルを再生成
```

## 既存 Rust プロジェクトへの組み込み

```toml
[dependencies]
cadelta-core = { git = "https://github.com/YUKIKEDA/cadelta", package = "cadelta-core" }
```

依存クレートのパッチ適用やフォークが必要な場合は、通常の Cargo `[patch.crates-io]` で数秒以内に差し替えてビルドできます。
