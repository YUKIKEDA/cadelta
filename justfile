# SPDX-License-Identifier: Apache-2.0
# クロスプラットフォーム（Windows PowerShell / Linux・macOS bash）対応のタスク定義。

set shell := ["bash", "-cu"]
set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

# レシピ一覧を表示
default:
    @just --list

# ---------------------------------------------------------------------------
# 品質ゲート（CI と同一項目をローカルで一括実行）
# ---------------------------------------------------------------------------

# 全ゲートを一括実行（Rust + Viewer + Sphinx Docs）
gate: rust-gate viewer-gate docs-gate

alias ci := gate
alias check := rust-gate

# Rust 品質ゲート（フォーマット・Clippy・テスト・Rustdoc）
rust-gate: fmt-check clippy test rustdoc

# フロントエンド品質ゲート（フォーマット・Oxlint・型検査・ビルド）
viewer-gate: viewer-fmt-check viewer-lint viewer-typecheck viewer-test viewer-build

# ドキュメント品質ゲート（Sphinx 警告ゼロビルド）
docs-gate: docs

# ---------------------------------------------------------------------------
# Rust ビルド・テスト・API ドキュメント
# ---------------------------------------------------------------------------

# ワークスペースをビルド（デバッグ）
build:
    cargo build --workspace

# ワークスペースをビルド（リリース）
build-release:
    cargo build --workspace --release

# Rust コードを自動フォーマット
fmt:
    cargo fmt --all

# Rust フォーマット検証
fmt-check:
    cargo fmt --all --check

# Clippy 静的解析（全ターゲット・警告をエラー扱い）
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# ユニットテスト・STEP 統合テスト・doctest を実行
test:
    cargo test --workspace

# Rustdoc API リファレンスを生成（警告をエラー扱い）
[unix]
rustdoc:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

[windows]
rustdoc:
    $env:RUSTDOCFLAGS = "-D warnings"; cargo doc --workspace --no-deps

alias doc := rustdoc

# Rustdoc を生成してブラウザで開く
[unix]
rustdoc-open:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --open

[windows]
rustdoc-open:
    $env:RUSTDOCFLAGS = "-D warnings"; cargo doc --workspace --no-deps --open

# ---------------------------------------------------------------------------
# Sphinx ユーザーガイド（docs/ja）
# ---------------------------------------------------------------------------

# Sphinx 用 Python 仮想環境（.venv-docs）を作成して依存を導入
[unix]
docs-setup:
    if [ ! -x .venv-docs/bin/python ]; then python3 -m venv .venv-docs; fi
    .venv-docs/bin/python -m pip install --upgrade pip
    .venv-docs/bin/python -m pip install -r docs/requirements.txt

[windows]
docs-setup:
    if (-not (Test-Path .venv-docs\Scripts\python.exe)) { python -m venv .venv-docs }
    & .venv-docs\Scripts\python.exe -m pip install --upgrade pip
    & .venv-docs\Scripts\python.exe -m pip install -r docs/requirements.txt

# Sphinx 日本語ドキュメントをビルド（未導入なら自動で .venv-docs を構築・警告をエラー扱い）
[unix]
docs:
    if [ ! -x .venv-docs/bin/sphinx-build ] && ! command -v sphinx-build >/dev/null 2>&1; then just docs-setup; fi
    if [ -x .venv-docs/bin/sphinx-build ]; then .venv-docs/bin/sphinx-build -W --keep-going -b html -c docs docs/ja out/docs/html/ja; else sphinx-build -W --keep-going -b html -c docs docs/ja out/docs/html/ja; fi

[windows]
docs:
    if (-not (Test-Path .venv-docs\Scripts\sphinx-build.exe) -and -not (Get-Command sphinx-build -ErrorAction SilentlyContinue)) { just docs-setup }
    if (Test-Path .venv-docs\Scripts\sphinx-build.exe) { & .venv-docs\Scripts\sphinx-build.exe -W --keep-going -b html -c docs docs/ja out/docs/html/ja } else { sphinx-build -W --keep-going -b html -c docs docs/ja out/docs/html/ja }

# 実ビューアをヘッドレスブラウザで撮影し docs/ja/_images/ を再生成
[unix]
docs-screenshots: viewer-build
    python3 scripts/capture_docs_screenshots.py

[windows]
docs-screenshots: viewer-build
    python scripts/capture_docs_screenshots.py

# Sphinx ドキュメントをビルドしてローカル HTTP サーバ（http://127.0.0.1:8000）で配信
[unix]
docs-serve port="8000": docs
    python3 -m http.server {{port}} --bind 127.0.0.1 --directory out/docs/html/ja

[windows]
docs-serve port="8000": docs
    python -m http.server {{port}} --bind 127.0.0.1 --directory out/docs/html/ja

# ---------------------------------------------------------------------------
# Web 3D ビューア（viewer/ : Svelte 5 + TypeScript + Three.js）
# ---------------------------------------------------------------------------

# フロントエンド依存をロックファイル通りにインストール
viewer-install:
    npm --prefix viewer ci

[unix]
_viewer-ensure-deps:
    if [ ! -d viewer/node_modules ]; then npm --prefix viewer ci; fi

[windows]
_viewer-ensure-deps:
    if (-not (Test-Path viewer\node_modules)) { npm --prefix viewer ci }

# ビューア開発サーバを起動（HMR 対応・初回は自動で npm ci）
viewer-dev: _viewer-ensure-deps
    npm --prefix viewer run dev

# ビューアを本番ビルド（viewer/dist/）
viewer-build: _viewer-ensure-deps
    npm --prefix viewer run build

# ビューア本番ビルドをローカルプレビュー配信
viewer-preview: viewer-build
    npm --prefix viewer run preview

# ビューアコードを自動フォーマット（Oxfmt）
viewer-fmt: _viewer-ensure-deps
    npm --prefix viewer run fmt

# ビューアフォーマット検証（Oxfmt）
viewer-fmt-check: _viewer-ensure-deps
    npm --prefix viewer run fmt:check

# ビューア静的解析（Oxlint）
viewer-lint: _viewer-ensure-deps
    npm --prefix viewer run lint

# ビューア TypeScript 型チェック（tsc --noEmit）
viewer-typecheck: _viewer-ensure-deps
    npm --prefix viewer run check

# ビューアユニットテスト（node:test）
viewer-test: _viewer-ensure-deps
    npm --prefix viewer run test

alias viewer-check := viewer-gate

# ---------------------------------------------------------------------------
# サンプル成果物の再生成・クリーン
# ---------------------------------------------------------------------------

# fixtures/ の STEP ファイルからビューア用サンプル成果物を再生成
gen-samples:
    cargo run -p cadelta-cli -- diff fixtures/block_old.step fixtures/block_new.step -o viewer/public/samples/plate
    cargo run -p cadelta-cli -- diff fixtures/multishell_old.step fixtures/multishell_new.step -o viewer/public/samples/asm

# ビルド生成物を削除
[unix]
clean:
    cargo clean
    rm -rf out viewer/dist

[windows]
clean:
    cargo clean
    if (Test-Path out) { Remove-Item -Recurse -Force out }
    if (Test-Path viewer\dist) { Remove-Item -Recurse -Force viewer\dist }
