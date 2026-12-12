# 設計原則：なぜ Pure Rust + Truck なのか

## 1. 現代的なビルド速度とパッチ・フォーク耐性

巨大な C++ 製 CAD カーネル（OpenCASCADE 等）をソースビルドする構成では、依存のマイナーアップデートや脆弱性パッチのたびに全開発者・CI が数時間単位の再ビルドを強いられ、さらに LGPL 境界の維持（動的リンクと改変時のソース公開義務）が運用負荷になります。

`cadelta` は **Pure Rust + Truck（Apache-2.0）** を採用することで、次の開発・運用特性を優先しています。

- `cargo build` が初回 1〜2 分、差分ビルドが数秒で完了する。
- 不具合やセキュリティインシデントが発生した際、Cargo の `[patch.crates-io]` やフォークで即座に修正・再ビルドできる。
- `#![forbid(unsafe_code)]` によりメモリ安全性をコンパイル時に保証し、GPL・LGPL のライセンス汚染を完全に排除する。

## 2. 純 Rust GLB 2.0 ライタ＋パーツ単位マージによる高速描画

面ごとに glTF ノードを分割すると WebGL のドローコール数が爆発するため、`exporter.rs` はパーツ単位の結合メッシュを純 Rust で直接 GLB 2.0 バイナリへ書き出し、各面の所属範囲 `[triangle_start, triangle_count]` を `diff_manifest.json` へ記録します。これにより、外部の C++ glTF ライブラリを一切使わずに 1 パーツ = 1 ドローコールと $O(\log F)$ 面ピッキングを両立しています。

## 3. フレームワーク非依存 `CadViewer` と Tauri 直結

`viewer/` は Svelte 5（Runes）で軽量 UI を構築しつつ、Three.js 描画エンジンを `CadViewer.ts` に完全分離しています。また、コアが Pure Rust であるため、Tauri デスクトップアプリ化する際も C ABI のバインディング層を書かずに `cadelta-core` をそのままリンクできます。
