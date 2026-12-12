//! 公開データ型・許容誤差設定・差分マニフェスト定義。
//!
//! 本モジュールの型はいずれも `serde::Serialize` / `serde::Deserialize` を実装しており、
//! `diff_manifest.json`（スキーマバージョン `1.0.0`）および `viewer/src/lib/types.ts` と
//! 1 対 1 で対応します。

use serde::{Deserialize, Serialize};

/// 面の 5 段階差分ステータス。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DiffStatus {
    /// 形状・位置・境界トリムがいずれも許容誤差内で一致。
    Unchanged,
    /// 基底の解析曲面は一致するが、穴あけ・フィレット等で境界トリム（面積）が変化。
    TrimModified,
    /// 面そのものが移動・オフセット・変形。
    Modified,
    /// 新モデルのみに追加された面。
    Added,
    /// 旧モデルのみに存在する削除された面。
    Removed,
}

impl DiffStatus {
    /// 文字列表現を返す。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unchanged => "Unchanged",
            Self::TrimModified => "TrimModified",
            Self::Modified => "Modified",
            Self::Added => "Added",
            Self::Removed => "Removed",
        }
    }
}

/// B-Rep 面の曲面種別。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SurfaceType {
    /// 平面。
    Plane,
    /// 円筒面。
    Cylinder,
    /// 円錐面。
    Cone,
    /// 球面。
    Sphere,
    /// トーラス面。
    Torus,
    /// B-Spline / NURBS 自由曲面。
    BSpline,
    /// 押し出し・回転スイープ曲面。
    Swept,
    /// その他の曲面。
    Other,
}

impl SurfaceType {
    /// 文字列表現を返す。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Plane => "Plane",
            Self::Cylinder => "Cylinder",
            Self::Cone => "Cone",
            Self::Sphere => "Sphere",
            Self::Torus => "Torus",
            Self::BSpline => "BSpline",
            Self::Swept => "Swept",
            Self::Other => "Other",
        }
    }
}

/// 剛体位置合わせモード。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AlignmentMode {
    /// 位置合わせを行わない。
    None,
    /// 60% トリム残差が `linear_mm` を超える場合のみ主軸＋ICP を自動実行（既定）。
    #[default]
    Auto,
    /// 主軸 24 姿勢による粗位置合わせのみ実行。
    InertiaOnly,
    /// 常に主軸 24 姿勢＋Point-to-Plane ICP を実行。
    InertiaPlusIcp,
}

/// 幾何比較およびテッセレーションの許容誤差設定。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ToleranceConfig {
    /// 距離一致判定の許容誤差（mm）。既定: `0.01`。
    pub linear_mm: f64,
    /// 法線・軸方向一致判定の許容角度（deg）。既定: `0.5`。
    pub angular_deg: f64,
    /// `Unchanged` 判定における相対面積誤差の許容比率。既定: `0.001`（0.1%）。
    pub relative_area: f64,
    /// 2 次マッチングで `Modified` として対応付ける最大探索距離（mm）。既定: `5.0`。
    pub max_match_distance_mm: f64,
    /// テッセレーションおよびエッジ離散化の許容弦誤差（mm）。既定: `0.05`。
    pub linear_deflection: f64,
}

impl Default for ToleranceConfig {
    fn default() -> Self {
        Self {
            linear_mm: 0.01,
            angular_deg: 0.5,
            relative_area: 0.001,
            max_match_distance_mm: 5.0,
            linear_deflection: 0.05,
        }
    }
}

/// [`crate::DiffEngine::compare`] の動作オプション。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffOptions {
    /// 許容誤差およびテッセレーション設定。
    pub tolerance: ToleranceConfig,
    /// 剛体位置合わせモード。
    pub alignment: AlignmentMode,
    /// Point-to-Plane ICP の最大反復回数。
    pub icp_max_iterations: usize,
    /// 位置合わせ時の目標サンプル点数。
    pub icp_sample_points: usize,
    /// `diff_result.glb` を出力するか。
    pub export_glb: bool,
    /// `edges.bin` および `edges.json` を出力するか。
    pub export_edges: bool,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            tolerance: ToleranceConfig::default(),
            alignment: AlignmentMode::Auto,
            icp_max_iterations: 40,
            icp_sample_points: 4000,
            export_glb: true,
            export_edges: true,
        }
    }
}

/// 3 次元軸並行バウンディングボックス（AABB、単位 mm）。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct BoundingBox {
    /// 最小座標 `[xmin, ymin, zmin]`。
    pub min: [f64; 3],
    /// 最大座標 `[xmax, ymax, zmax]`。
    pub max: [f64; 3],
}

impl BoundingBox {
    /// 無効な初期バウンディングボックスを返す。
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            min: [f64::INFINITY; 3],
            max: [f64::NEG_INFINITY; 3],
        }
    }

    /// 1 点を包含するよう拡張する。
    pub fn expand_point(&mut self, p: [f64; 3]) {
        for ((min_v, max_v), coord) in self.min.iter_mut().zip(&mut self.max).zip(p) {
            if coord < *min_v {
                *min_v = coord;
            }
            if coord > *max_v {
                *max_v = coord;
            }
        }
    }

    /// 別のバウンディングボックスを包含するよう拡張する。
    pub fn expand_bbox(&mut self, other: &Self) {
        if other.is_valid() {
            self.expand_point(other.min);
            self.expand_point(other.max);
        }
    }

    /// 有効な範囲を持つか判定する。
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.min[0] <= self.max[0] && self.min[1] <= self.max[1] && self.min[2] <= self.max[2]
    }

    /// 中心座標を返す。
    #[must_use]
    pub fn center(&self) -> [f64; 3] {
        [
            f64::midpoint(self.min[0], self.max[0]),
            f64::midpoint(self.min[1], self.max[1]),
            f64::midpoint(self.min[2], self.max[2]),
        ]
    }

    /// 対角長を返す。
    #[must_use]
    pub fn diagonal(&self) -> f64 {
        if !self.is_valid() {
            return 0.0;
        }
        let dx = self.max[0] - self.min[0];
        let dy = self.max[1] - self.min[1];
        let dz = self.max[2] - self.min[2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    /// 指定マージンで拡張した状態で他の AABB と交差するか判定する。
    #[must_use]
    pub fn intersects(&self, other: &Self, margin: f64) -> bool {
        self.min[0] - margin <= other.max[0]
            && self.max[0] + margin >= other.min[0]
            && self.min[1] - margin <= other.max[1]
            && self.max[1] + margin >= other.min[1]
            && self.min[2] - margin <= other.max[2]
            && self.max[2] + margin >= other.min[2]
    }
}

/// 剛体位置合わせの結果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignmentResult {
    /// 実際に剛体変換が適用されたか。
    pub applied: bool,
    /// 使用された位置合わせ手法名。
    pub method: String,
    /// 変換前の RMSE（mm）。
    pub initial_rmse_mm: f64,
    /// 変換後の RMSE（mm）。
    pub final_rmse_mm: f64,
    /// 実行した ICP 反復回数。
    pub icp_iterations: usize,
    /// 新モデル座標系から旧モデル座標系への 4x4 剛体変換行列（行優先 16 要素）。
    pub transform_row_major: [f64; 16],
}

impl Default for AlignmentResult {
    fn default() -> Self {
        Self {
            applied: false,
            method: "inertia_icp".to_owned(),
            initial_rmse_mm: 0.0,
            final_rmse_mm: 0.0,
            icp_iterations: 0,
            transform_row_major: [
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ],
        }
    }
}

/// 面単位の差分情報。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceDiff {
    /// 一意識別子（例: `"new:P0:F5"`）。
    pub face_id: String,
    /// 所属するパーツ差分 ID（例: `"DP0"`）。
    pub part_id: String,
    /// `"new"` または `"old"`。
    pub side: String,
    /// パーツ内での 0 始まり面インデックス。
    pub local_face_index: usize,
    /// 差分分類ステータス。
    pub status: DiffStatus,
    /// 曲面種別。
    pub surface_type: SurfaceType,
    /// 対応する相手側の `face_id`（未対応時は空文字）。
    pub matched_face_id: String,
    /// 表面積（mm^2）。
    pub area_mm2: f64,
    /// 面積差（新 − 旧、mm^2）。
    pub area_delta_mm2: f64,
    /// 最大距離偏差（mm）。
    pub max_deviation_mm: f64,
    /// 平均距離偏差（mm）。
    pub mean_deviation_mm: f64,
    /// 面の重心座標（mm）。
    pub centroid: [f64; 3],
    /// 代表単位法線ベクトル。
    pub normal: [f64; 3],
    /// 面の AABB。
    pub bbox: BoundingBox,
    /// `diff_result.glb` 内パーツメッシュにおける開始三角形インデックス。
    pub triangle_start: u32,
    /// 当該面を構成する三角形数。
    pub triangle_count: u32,
}

/// パーツ単位の差分情報。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartDiff {
    /// パーツ差分 ID（例: `"DP0"`）。
    pub part_id: String,
    /// パーツ表示名。
    pub part_name: String,
    /// 旧モデル側ノード名（例: `"old_P0"`、追加パーツ時は空文字）。
    pub old_node_name: String,
    /// 新モデル側ノード名（例: `"new_P0"`、削除パーツ時は空文字）。
    pub new_node_name: String,
    /// パーツ内の面差分一覧。
    pub faces: Vec<FaceDiff>,
}

/// マニフェスト全体の集計サマリ。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiffSummary {
    /// パーツ数。
    pub total_parts: usize,
    /// 総面数。
    pub total_faces: usize,
    /// `Unchanged` 面数。
    pub unchanged_faces: usize,
    /// `TrimModified` 面数。
    pub trim_modified_faces: usize,
    /// `Modified` 面数。
    pub modified_faces: usize,
    /// `Added` 面数。
    pub added_faces: usize,
    /// `Removed` 面数。
    pub removed_faces: usize,
    /// 全モデル中の最大距離偏差（mm）。
    pub max_deviation_mm: f64,
    /// ユニーク形状ハッシュ数。
    pub unique_prototypes: usize,
    /// 形状キャッシュヒット数。
    pub instance_cache_hits: usize,
    /// 総処理時間（ms）。
    pub elapsed_ms: f64,
}

/// マニフェスト出力用許容誤差サマリ。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ManifestTolerance {
    /// 距離許容誤差（mm）。
    pub linear_mm: f64,
    /// 角度許容誤差（deg）。
    pub angular_deg: f64,
    /// 相対面積許容比率。
    pub relative_area: f64,
    /// `Modified` 最大探索距離（mm）。
    pub max_match_distance_mm: f64,
}

impl From<ToleranceConfig> for ManifestTolerance {
    fn from(t: ToleranceConfig) -> Self {
        Self {
            linear_mm: t.linear_mm,
            angular_deg: t.angular_deg,
            relative_area: t.relative_area,
            max_match_distance_mm: t.max_match_distance_mm,
        }
    }
}

/// `diff_manifest.json` のトップレベル構造体（スキーマ `1.0.0`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffManifest {
    /// スキーマバージョン（`"1.0.0"`）。
    pub schema_version: String,
    /// 旧 STEP ファイルパス。
    pub old_file: String,
    /// 新 STEP ファイルパス。
    pub new_file: String,
    /// 出力 GLB ファイル名。
    pub glb_file: String,
    /// 出力エッジバイナリファイル名。
    pub edges_bin_file: String,
    /// 出力エッジインデックス JSON ファイル名。
    pub edges_json_file: String,
    /// 適用した許容誤差設定。
    pub tolerance: ManifestTolerance,
    /// 剛体位置合わせ結果。
    pub alignment: AlignmentResult,
    /// モデル全体の AABB。
    pub scene_bbox: BoundingBox,
    /// 集計サマリ。
    pub summary: DiffSummary,
    /// パーツごとの差分詳細。
    pub parts: Vec<PartDiff>,
}

/// `cadelta inspect` の単体パーツ概要。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectPartSummary {
    /// パーツ ID（例: `"P0"`）。
    pub part_id: String,
    /// パーツ名。
    pub part_name: String,
    /// 面数。
    pub face_count: usize,
    /// 形状フィンガープリントハッシュ。
    pub geometry_hash: u64,
    /// パーツ AABB。
    pub bbox: BoundingBox,
}

/// `cadelta inspect` の検査レポート。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectReport {
    /// 対象ファイルパス。
    pub file: String,
    /// パーツ（シェル）数。
    pub part_count: usize,
    /// 総面数。
    pub total_faces: usize,
    /// ユニーク形状ハッシュ数。
    pub unique_prototypes: usize,
    /// 各パーツの詳細。
    pub parts: Vec<InspectPartSummary>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounding_box_empty_expand_and_metrics() {
        let mut bb = BoundingBox::empty();
        assert!(!bb.is_valid());
        assert_eq!(bb.diagonal(), 0.0);

        bb.expand_point([10.0, -5.0, 2.0]);
        assert!(bb.is_valid());
        assert_eq!(bb.center(), [10.0, -5.0, 2.0]);
        assert_eq!(bb.diagonal(), 0.0);

        bb.expand_point([13.0, -1.0, 2.0]);
        assert_eq!(bb.min, [10.0, -5.0, 2.0]);
        assert_eq!(bb.max, [13.0, -1.0, 2.0]);
        assert_eq!(bb.center(), [11.5, -3.0, 2.0]);
        assert!((bb.diagonal() - 5.0).abs() < 1e-12);
    }

    #[test]
    fn bounding_box_expand_bbox_and_intersects() {
        let mut a = BoundingBox::empty();
        a.expand_point([0.0, 0.0, 0.0]);
        a.expand_point([10.0, 10.0, 10.0]);

        // 無効な BBox をマージしても変化しない
        a.expand_bbox(&BoundingBox::empty());
        assert_eq!(a.max, [10.0, 10.0, 10.0]);

        let mut b = BoundingBox::empty();
        b.expand_point([11.0, 0.0, 0.0]);
        b.expand_point([20.0, 10.0, 10.0]);

        assert!(!a.intersects(&b, 0.0));
        assert!(!a.intersects(&b, 0.5));
        assert!(a.intersects(&b, 1.0));
    }

    #[test]
    fn diff_status_and_surface_type_strings_and_serde() {
        for (st, expected) in [
            (DiffStatus::Unchanged, "Unchanged"),
            (DiffStatus::TrimModified, "TrimModified"),
            (DiffStatus::Modified, "Modified"),
            (DiffStatus::Added, "Added"),
            (DiffStatus::Removed, "Removed"),
        ] {
            assert_eq!(st.as_str(), expected);
            let json = serde_json::to_string(&st).expect("serialize DiffStatus");
            let back: DiffStatus = serde_json::from_str(&json).expect("deserialize DiffStatus");
            assert_eq!(back, st);
        }

        for (ty, expected) in [
            (SurfaceType::Plane, "Plane"),
            (SurfaceType::Cylinder, "Cylinder"),
            (SurfaceType::Cone, "Cone"),
            (SurfaceType::Sphere, "Sphere"),
            (SurfaceType::Torus, "Torus"),
            (SurfaceType::BSpline, "BSpline"),
            (SurfaceType::Swept, "Swept"),
            (SurfaceType::Other, "Other"),
        ] {
            assert_eq!(ty.as_str(), expected);
            let json = serde_json::to_string(&ty).expect("serialize SurfaceType");
            let back: SurfaceType = serde_json::from_str(&json).expect("deserialize SurfaceType");
            assert_eq!(back, ty);
        }
    }
}
