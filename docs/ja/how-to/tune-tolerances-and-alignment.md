# 許容誤差と剛体位置合わせの調整

部品スケールや設計変更の規模に応じて `ToleranceConfig` と `AlignmentMode` を調整することで、誤検出や見逃しを抑えられます。

## `ToleranceConfig` のチューニング指針

| パラメータ | 既定値 | 役割と調整の目安 |
| --- | --- | --- |
| `linear_mm` | `0.01` | 距離一致しきい値（mm）。精密部品は `0.001〜0.005`、大型板金・鋳造品は `0.05〜0.1` に広げます。 |
| `angular_deg` | `0.5` | 法線・円筒軸の角度一致しきい値（deg）。緩やかな抜き勾配変更を拾いたい場合は `0.1〜0.2` に狭めます。 |
| `relative_area` | `0.001` | `Unchanged` 判定の相対面積誤差（0.1%）。微小な面取り・穴あけを `TrimModified` として確実に拾うには既定値以下を維持します。 |
| `max_match_distance_mm` | `5.0` | 2 次マッチングで `Modified` ペアとして対応付ける最大探索距離（mm）。5 mm 超のオフセット変更を追跡したい場合は `10.0〜20.0` に広げます。 |
| `linear_deflection` | `0.05` | `truck-meshalgo` のテッセレーション弦誤差（mm）。曲面が多い大型モデルで GLB 容量を抑えたい場合は `0.1〜0.3` に上げます。 |

## `AlignmentMode` の選び分け

| モード | CLI フラグ | 用途 |
| --- | --- | --- |
| `AlignmentMode::Auto`（既定） | `--align auto` | 60% トリム残差が許容誤差内なら恒等変換を維持し、座標系がずれている場合のみ主軸 24 姿勢＋ICP を実行します。 |
| `AlignmentMode::None` | `--align none` | 座標系が一致している前後リビジョンの比較や、意図的な平行移動そのものを差分として検出したい場合に使います。 |
| `AlignmentMode::InertiaOnly` | `--align inertia` | 主軸 24 姿勢による粗合わせのみを高速に試したい場合。 |
| `AlignmentMode::InertiaPlusIcp` | `--align icp` | 初期残差の大きさに関わらず、常に主軸探索＋Point-to-Plane ICP を強制実行します。 |
