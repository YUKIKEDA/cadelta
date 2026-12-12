# 解説

`cadelta` の背後にある差分アルゴリズムの数理と、Pure Rust + Truck 構成を採用した設計判断を解説します。

- **{doc}`diff-pipeline`**：4 段階の差分比較パイプライン（STEP 展開・24 姿勢主軸探索＋Point-to-Plane ICP・2 段階面マッチングと `TrimModified` 分離・形状ハッシュキャッシュ）の数理詳細。
- **{doc}`design-principles`**：完全 Apache-2.0・高速ビルド・即座にパッチ／フォーク可能な Pure Rust + Truck 設計と、パーツ単位 GLB＋フレームワーク非依存 `CadViewer` のトレードオフ。

```{toctree}
:maxdepth: 1

diff-pipeline
design-principles
```
