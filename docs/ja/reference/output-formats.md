# 出力ファイルフォーマット仕様

`DiffEngine::compare()` が出力ディレクトリへ生成する 4 ファイルの仕様です（スキーマバージョン **`1.0.0`**）。

## 1. `diff_manifest.json`

| キー | 型 | 説明 |
| --- | --- | --- |
| `schema_version` | `string` | `"1.0.0"` |
| `old_file` / `new_file` | `string` | 入力された旧・新 STEP ファイルパス |
| `glb_file` | `string` | `"diff_result.glb"`（省略時は空文字） |
| `edges_bin_file` / `edges_json_file` | `string` | `"edges.bin"` / `"edges.json"` |
| `tolerance` | `object` | `linear_mm`, `angular_deg`, `relative_area`, `max_match_distance_mm` |
| `alignment` | `object` | `applied`, `method`, `initial_rmse_mm`, `final_rmse_mm`, `icp_iterations`, `transform_row_major`（行優先 16 要素） |
| `scene_bbox` | `object` | 全体 AABB（`min: [x,y,z]`, `max: [x,y,z]`、単位 mm） |
| `summary` | `object` | `total_parts`, `total_faces`, 5 ステータス別面数, `max_deviation_mm`, `unique_prototypes`, `instance_cache_hits`, `elapsed_ms` |
| `parts` | `array<PartDiff>` | パーツごとの差分詳細（各 `FaceDiff` に `triangle_start`, `triangle_count` を保持） |

## 2. `diff_result.glb`

- 純 Rust の `exporter.rs` が生成する標準 glTF 2.0 バイナリ（先頭マジック `"glTF"`、バージョン `2`、JSON チャンク＋4 バイト境界アライン済み BIN チャンク）。
- パーツ単位でメッシュを結合し、旧モデル側ノードを `old_P<index>`、新モデル側ノードを `new_P<index>` として格納します。
- ビューア側ではヒット三角形インデックス `faceIndex` に対し、`PartDiff.faces` の `[triangle_start, triangle_start + triangle_count)` を $O(\log F)$ 二分探索して `FaceDiff` を特定します。

## 3. `edges.bin` および `edges.json`

- `edges.bin`：リトルエンディアン `IEEE 754 float32` で `x, y, z` を格納し、2 頂点（24 バイト）で 1 本の B-Rep 稜線線分を構成します（`THREE.LineSegments` へ直接転送可能）。
- `edges.json`：各パーツの `node_name`, `part_name`, `side`, `byte_offset`, `vertex_count` を保持し、`edges.bin` の総バイト長は $\sum \text{vertex\_count} \times 12$ に厳密一致します。
