# cadelta

**GPL・LGPL に依存しない、Pure Rust + Truck 製の 3D CAD STEP 形状差分比較ライブラリ・CLI・Web ビューア。**

OpenCASCADE などの巨大 C++ カーネルのソースビルド（数時間）や LGPL 動的リンク制約を廃し、Rust 製 B-Rep カーネル [Truck](https://github.com/ricosjp/truck)（Apache-2.0）と `nalgebra` のみで完結する高速・安全なワークスペース構成を採用しています。

## 特長

- **完全 Apache-2.0 / Pure Rust (`#![forbid(unsafe_code)]`)**：`cargo build` が初回 1〜2 分、差分ビルド数秒で完了。パッチ適用やフォークも即座に行えます。
- **4 段階の差分パイプライン**：
  1. `truck-stepio` + `truck-meshalgo` による STEP 読込・曲面種別分類・パニックガード付きテッセレーション
  2. 主軸 24 姿勢（$O \subset \mathrm{SO}(3)$）＋ 6 自由度線形化 Point-to-Plane ICP による自動剛体位置合わせ（`Aligner` トレイトで差し替え可能）
  3. 2 段階面マッチング（不変量枝刈り → 解析曲面一致 `TrimModified` → 三角形最短距離 `Modified` → `Added` / `Removed`）＋ 形状ハッシュキャッシュ
  4. 純 Rust 製 GLB 2.0 ライタ（パーツ単位マージ＋`[triangle_start, triangle_count]` で $O(\log F)$ 面ピッキング）＋ B-Rep エッジ `edges.bin` / `edges.json` ＋ `diff_manifest.json`
- **Svelte 5 + TypeScript + バニラ Three.js ビューア（`viewer/`）**：描画コア `CadViewer.ts` をフレームワーク非依存に分離し、Oxlint + Oxfmt で品質管理しています。

## クイックスタート

```bash
# ビルド & テスト
cargo test --workspace

# サンプル STEP の生成・検査・差分比較
cargo run -p cadelta-cli -- gen-samples ./samples
cargo run -p cadelta-cli -- inspect ./samples/block_old.step
cargo run -p cadelta-cli -- diff ./samples/aligned_old.step ./samples/aligned_new.step -o ./cadelta_out
```

出力された `./cadelta_out`（`diff_manifest.json` / `diff_result.glb` / `edges.bin` / `edges.json`）は、`viewer/` の Web ビューアへドラッグ＆ドロップで読み込めます。

```bash
cd viewer
npm install
npm run dev
```

## ワークスペース構成

| パス | 役割 |
| --- | --- |
| `crates/cadelta-core` | コア差分エンジン（`DiffEngine`・`step_loader`・`aligner`・`matcher`・`exporter`） |
| `crates/cadelta-cli` | `cadelta` CLI（`inspect` / `diff` / `gen-samples`） |
| `viewer/` | Svelte 5 + TypeScript + Three.js 3D 差分ビューア（Oxlint + Oxfmt） |

## 開発コマンド

`just` を導入している場合はリポジトリ直下の `justfile` から一括実行できます。

```bash
just check        # fmt --check + clippy (-D warnings) + test + doc
just viewer-check # Oxfmt + Oxlint + tsc + vite build
```

## ライセンス

Apache-2.0（詳細は `LICENSE` および `THIRD_PARTY_NOTICES.md` を参照）。
