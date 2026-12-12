# Web 3D ビューアの運用と開発フロー

`viewer/` ディレクトリには、Svelte 5（Runes）・TypeScript・バニラ Three.js で構築した 3D 差分ビューアが含まれています。描画コア `src/lib/CadViewer.ts` はフレームワーク非依存に分離されており、Svelte 以外のフロントエンドへもそのまま移植できます。

## 起動とビルド

```bash
$ cd viewer
$ npm install
$ npm run dev      # ローカル開発サーバ（Vite）
$ npm run build    # 本番用ビルド（viewer/dist/）
```

## ビューアの主な機能

| 機能 | 概要 |
| --- | --- |
| **Overlay / Side-by-Side 切替** | 重ね合わせ表示と同一カメラ同期の左右並列表示を切り替えられます。 |
| **差分ステータス別フィルタ・透過度** | `Unchanged`（透過ゴースト）・`TrimModified`・`Modified`・`Added`・`Removed` の表示切替および透過度スライダ。 |
| **面クリック検査（$O(\log F)$ ピッキング）** | Three.js `Raycaster` のヒット三角形インデックスから `triangle_start` / `triangle_count` を二分探索して `FaceDiff` を特定します。 |
| **B-Rep エッジ重畳** | `edges.bin` から読み込んだ稜線折れ線をオーバーレイ表示します。 |
| **断面クリッピング・操作時動的ダウングレード** | X / Y / Z 軸の断面スライダと、カメラ回転中の自動軽量化を備えています。 |

## コード品質管理（Oxlint + Oxfmt + TypeScript）

```bash
$ npm run fmt:check   # Oxfmt によるフォーマット検査
$ npm run fmt         # Oxfmt による自動整形
$ npm run lint        # Oxlint による静的解析
$ npm run check       # tsc --noEmit による型検査
```
