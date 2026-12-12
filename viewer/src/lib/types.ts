/** 面の差分分類ステータス。 */
export type DiffStatus = 'Unchanged' | 'TrimModified' | 'Modified' | 'Added' | 'Removed';

/** 3D ビューアの表示モード（重ね合わせ / 左右並列比較）。 */
export type ViewMode = 'overlay' | 'side-by-side';

/** 断面クリッピングの対象軸。 */
export type SectionAxis = 'none' | 'x' | 'y' | 'z';

/** カメラの標準視点プリセット。 */
export type CameraPreset = 'iso' | 'front' | 'top' | 'right';

/** カメラの投影方式（CAD 標準の平行投影 / パース付き透視投影）。 */
export type ProjectionMode = 'orthographic' | 'perspective';

/** 3 次元軸平行バウンディングボックス（mm）。 */
export interface BoundingBox {
  /** 最小座標 `[x, y, z]`（mm）。 */
  min: [number, number, number];
  /** 最大座標 `[x, y, z]`（mm）。 */
  max: [number, number, number];
}

/** 差分判定に使用した許容誤差設定（`diff_manifest.json` 由来）。 */
export interface ManifestTolerance {
  /** 距離許容誤差（mm）。 */
  linear_mm: number;
  /** 法線角度許容誤差（deg）。 */
  angular_deg: number;
  /** 相対面積許容比率。 */
  relative_area: number;
  /** `Modified` 判定の最大探索距離（mm）。 */
  max_match_distance_mm: number;
}

/** 単一 B-Rep 面の差分結果と結合メッシュ内の三角形範囲。 */
export interface FaceDiff {
  /** 一意な面識別子（例: `new:P0:F3`）。 */
  face_id: string;
  /** 所属パーツ識別子（例: `DP0`）。 */
  part_id: string;
  /** 所属側（`new` または `old`）。 */
  side: 'new' | 'old';
  /** パーツ内ローカル面インデックス（0 始まり）。 */
  local_face_index: number;
  /** 対応する相手側の面 ID（対応なし時は空文字）。 */
  matched_face_id: string;
  /** 差分分類ステータス。 */
  status: DiffStatus;
  /** 解析曲面種別（`Plane` / `Cylinder` / `Sphere` / `Cone` / `Torus` / `Freeform` 等）。 */
  surface_type: string;
  /** 面の表面積（mm²）。 */
  area_mm2: number;
  /** 旧面に対する面積差分（mm²）。 */
  area_delta_mm2: number;
  /** 最大偏差距離（mm）。 */
  max_deviation_mm: number;
  /** 平均偏差距離（mm）。 */
  mean_deviation_mm: number;
  /** 面の重心座標 `[x, y, z]`（mm）。 */
  centroid: [number, number, number];
  /** 面の代表単位法線 `[nx, ny, nz]`。 */
  normal: [number, number, number];
  /** 面の軸平行バウンディングボックス。 */
  bbox: BoundingBox;
  /** パーツ結合メッシュ内での開始三角形インデックス。 */
  triangle_start: number;
  /** この面が占める三角形数。 */
  triangle_count: number;
}

/** パーツ（B-Rep シェル）単位の差分情報。 */
export interface PartDiff {
  /** 差分パーツ識別子（例: `DP0`）。 */
  part_id: string;
  /** STEP 由来のパーツ表示名。 */
  part_name: string;
  /** GLB 内の旧モデル側ノード名（存在しない場合は空文字）。 */
  old_node_name: string;
  /** GLB 内の新モデル側ノード名（存在しない場合は空文字）。 */
  new_node_name: string;
  /** このパーツに属する全差分面の配列。 */
  faces: FaceDiff[];
}

/** `cadelta-core` が出力する `diff_manifest.json` のルート型。 */
export interface DiffManifest {
  /** マニフェストのスキーマバージョン（例: `1.0.0`）。 */
  schema_version: string;
  /** 基準（旧）STEP ファイル名。 */
  old_file: string;
  /** 比較対象（新）STEP ファイル名。 */
  new_file: string;
  /** 出力された GLB ファイル名（省略時は空文字）。 */
  glb_file: string;
  /** 出力された B-Rep エッジバイナリファイル名（省略時は空文字）。 */
  edges_bin_file: string;
  /** 出力された B-Rep エッジメタデータ JSON ファイル名（省略時は空文字）。 */
  edges_json_file: string;
  /** 差分判定に使用した許容誤差設定。 */
  tolerance: ManifestTolerance;
  /** シーン全体の軸平行バウンディングボックス。 */
  scene_bbox: BoundingBox;
  /** 剛体位置合わせの結果メタデータ。 */
  alignment: {
    /** 剛体変換を適用したか。 */
    applied: boolean;
    /** 適用された位置合わせ手法名。 */
    method: string;
    /** 位置合わせ前の初期 RMSE（mm）。 */
    initial_rmse_mm: number;
    /** 位置合わせ後の最終 RMSE（mm）。 */
    final_rmse_mm: number;
    /** ICP 反復回数。 */
    icp_iterations: number;
    /** 行優先 4×4 剛体変換行列（16 要素）。 */
    transform_row_major?: number[];
  };
  /** 差分サマリー統計。 */
  summary: {
    /** 比較対象パーツ総数。 */
    total_parts: number;
    /** 一意な形状プロトタイプ数。 */
    unique_prototypes: number;
    /** 形状ハッシュキャッシュのヒット数。 */
    instance_cache_hits: number;
    /** 総面数。 */
    total_faces: number;
    /** 変化なし（`Unchanged`）面数。 */
    unchanged_faces: number;
    /** トリム・穴変更（`TrimModified`）面数。 */
    trim_modified_faces: number;
    /** 形状変更（`Modified`）面数。 */
    modified_faces: number;
    /** 追加（`Added`）面数。 */
    added_faces: number;
    /** 削除（`Removed`）面数。 */
    removed_faces: number;
    /** 全体最大偏差距離（mm）。 */
    max_deviation_mm: number;
    /** 差分計算の所要時間（ms）。 */
    elapsed_ms: number;
  };
  /** パーツ単位の差分リスト。 */
  parts: PartDiff[];
}

/** `edges.json` のメタデータ構造（`edges.bin` 内のパーツ別オフセット表）。 */
export interface EdgesMetadata {
  /** スキーマバージョン。 */
  schema_version: string;
  /** 対応するバイナリファイル名（通常 `edges.bin`）。 */
  binary_file: string;
  /** バイナリエンコーディング形式（`float32_xyz_line_segments_le`）。 */
  format: string;
  /** パーツごとの線分頂点レンジ情報。 */
  parts: Array<{
    /** 対応する GLB ノード名。 */
    node_name: string;
    /** パーツ表示名。 */
    part_name: string;
    /** 所属側（`old` または `new`）。 */
    side: 'old' | 'new';
    /** `edges.bin` 内の開始バイトオフセット。 */
    byte_offset: number;
    /** 頂点数（2 頂点で 1 線分）。 */
    vertex_count: number;
  }>;
}
