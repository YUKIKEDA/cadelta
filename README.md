# cadelta

**Pure Rust + Truck 製の 3D CAD STEP 形状差分比較ライブラリ・CLI・Web ビューア。**

Rust 製 B-Rep カーネル [Truck](https://github.com/ricosjp/truck) と `nalgebra` のみで完結する軽量なワークスペース構成を採用し、高速なビルドと容易なメンテナンス性を実現しています。

## 特長

- **Pure Rust (`#![forbid(unsafe_code)]`)**：`cargo build` が初回 1〜2 分、差分ビルド数秒で完了。パッチ適用やフォークも即座に行えます。
- **4 段階の差分パイプライン**：
  1. `truck-stepio` + `truck-meshalgo` による STEP 読込・曲面種別分類・パニックガード付きテッセレーション
  2. 主軸 24 姿勢（$O \subset \mathrm{SO}(3)$）＋ 6 自由度線形化 Point-to-Plane ICP による自動剛体位置合わせ（`Aligner` トレイトで差し替え可能）
  3. 2 段階面マッチング（不変量枝刈り → 解析曲面一致 `TrimModified` → 三角形最短距離 `Modified` → `Added` / `Removed`）＋ 形状ハッシュキャッシュ
  4. 純 Rust 製 GLB 2.0 ライタ（パーツ単位マージ＋`[triangle_start, triangle_count]` で $O(\log F)$ 面ピッキング）＋ B-Rep エッジ `edges.bin` / `edges.json` ＋ `diff_manifest.json`
- **Svelte 5 + TypeScript + バニラ Three.js ビューア（`viewer/`）**：描画コア `CadViewer.ts` をフレームワーク非依存に分離し、Oxlint + Oxfmt で品質管理しています。

## クイックスタート

```bash
# ビルド & テスト（fixtures/ の実 STEP ファイルに対する統合テスト + doctest）
just test

# 同梱フィクスチャで検査・差分比較を実行
cargo run -p cadelta-cli -- inspect fixtures/block_old.step
cargo run -p cadelta-cli -- diff fixtures/aligned_old.step fixtures/aligned_new.step -o ./cadelta_out
```

出力された `./cadelta_out`（`diff_manifest.json` / `diff_result.glb` / `edges.bin` / `edges.json`）は、Web ビューアへドラッグ＆ドロップで読み込めます。

```bash
just viewer-install
just viewer-dev
```

## 開発コマンド（`justfile`）

Windows PowerShell・Linux・macOS いずれでも動作します（`just --list` で全レシピ一覧）。

```bash
# 品質ゲート（CI と同一項目を一括検証）
just gate           # rust-gate + viewer-gate + docs-gate（alias: just ci）
just rust-gate      # fmt-check + clippy (-D warnings) + test + rustdoc（alias: just check）
just viewer-gate    # Oxfmt + Oxlint + tsc --noEmit + vite build（alias: just viewer-check）
just docs-gate      # Sphinx HTML 警告ゼロビルド（= just docs）

# ドキュメント生成・閲覧
just docs-setup     # .venv-docs 作成＋Sphinx 依存インストール
just docs           # Sphinx 日本語ガイドを out/docs/html/ja へ生成
just docs-serve     # Sphinx ビルド後に http://127.0.0.1:8000 で配信
just docs-screenshots # 実ビューアから docs/ja/_images/ を自動再撮影
just rustdoc        # Rustdoc API リファレンス生成（alias: just doc）
just rustdoc-open   # Rustdoc を生成してブラウザで開く

# Web ビューア
just viewer-install # npm --prefix viewer ci
just viewer-dev     # Vite 開発サーバ起動（HMR）
just viewer-build   # 本番ビルド（viewer/dist/）
just viewer-preview # 本番ビルドをローカルプレビュー配信
just gen-samples    # fixtures/ からビューア内蔵サンプルを再生成
```

## ワークスペース構成

| パス | 役割 |
| --- | --- |
| `crates/cadelta-core` | コア差分エンジン（`DiffEngine`・`step_loader`・`aligner`・`matcher`・`exporter`） |
| `crates/cadelta-cli` | `cadelta` CLI（`inspect` / `diff` / `gen-samples`） |
| `fixtures/` | 統合テスト・サンプル生成用の ISO-10303-21 STEP ファイル（4 ペア / 8 ファイル） |
| `viewer/` | Svelte 5 + TypeScript + Three.js 3D 差分ビューア（Oxlint + Oxfmt） |
| `docs/` | 日本語 Diátaxis ドキュメント（Sphinx + Furo + MyST） |
| `scripts/` | ドキュメント用 GUI スクリーンショット自動撮影スクリプト |
| `.github/workflows/` | CI 品質ゲート（`ci.yml`） |

## ライセンス

Apache-2.0（詳細は `LICENSE` および `THIRD_PARTY_NOTICES.md` を参照）。
