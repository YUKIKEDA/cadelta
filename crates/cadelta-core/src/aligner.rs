//! 剛体位置合わせ（主軸 24 姿勢探索 ＋ 6 自由度 Point-to-Plane ICP）。
//!
//! 座標系がずれた旧・新 STEP モデル同士を比較する前に、`new_model` を `old_model` 座標系へ
//! 剛体変換 $T \in \mathrm{SE}(3)$ で位置合わせします。
//!
//! 1. **恒等変換ガード（`Auto`）**：変換前の 60% トリム分位 RMSE が許容誤差内なら位置合わせをスキップ。
//! 2. **主軸 24 姿勢探索**：共分散固有ベクトルから正六面体群 $O \subset \mathrm{SO}(3)$ の 24 回転を全評価。
//! 3. **Point-to-Plane ICP**：`nalgebra` の 6 自由度線形化正規方程式＋ロドリゲスの回転公式で精密収束。
//!
//! 独自のアルゴリズムへ差し替える場合は [`Aligner`] トレイトを実装してください。

use nalgebra::{Matrix3, Matrix4, Matrix6, Vector3, Vector6};

use crate::step_loader::{LoadedModel, OrientedPoint};
use crate::types::{AlignmentMode, AlignmentResult, DiffOptions};

/// 剛体位置合わせバックエンドの戦略トレイト。
///
/// [`crate::DiffEngine::with_aligner`] へ注入することで、内蔵の [`InertiaIcpAligner`] を
/// 任意の位置合わせ実装に差し替えられます。
pub trait Aligner: Send + Sync {
    /// マニフェストの `alignment.method` に記録される手法名を返す。
    fn name(&self) -> &'static str;

    /// `new_model` を `old_model` 座標系へ合わせる 4×4 剛体変換を計算する。
    ///
    /// # 引数
    ///
    /// * `old_model` - 基準側モデル。
    /// * `new_model` - 変換対象モデル。
    /// * `options` - 位置合わせモードおよび許容誤差設定。
    ///
    /// # 戻り値
    ///
    /// 適用可否・収束 RMSE・行優先 4×4 変換行列を含む [`AlignmentResult`]。
    fn align(
        &self,
        old_model: &LoadedModel,
        new_model: &LoadedModel,
        options: &DiffOptions,
    ) -> AlignmentResult;
}

/// 内蔵の主軸 24 姿勢＋Point-to-Plane ICP 位置合わせ器。
#[derive(Debug, Default, Clone, Copy)]
pub struct InertiaIcpAligner;

impl Aligner for InertiaIcpAligner {
    fn name(&self) -> &'static str {
        "inertia_icp"
    }

    fn align(
        &self,
        old_model: &LoadedModel,
        new_model: &LoadedModel,
        options: &DiffOptions,
    ) -> AlignmentResult {
        let mut res = AlignmentResult {
            method: self.name().to_owned(),
            ..AlignmentResult::default()
        };

        if options.alignment == AlignmentMode::None {
            return res;
        }

        let target_pts = old_model.collect_oriented_points(options.icp_sample_points);
        let source_pts = new_model.collect_oriented_points(options.icp_sample_points);
        if target_pts.len() < 3 || source_pts.len() < 3 {
            return res;
        }

        let kdtree = KdTree3::build(&target_pts);
        let init_rmse_all = compute_trimmed_rmse(&source_pts, &kdtree, &Matrix4::identity(), 1.0);
        let init_rmse_60 = compute_trimmed_rmse(&source_pts, &kdtree, &Matrix4::identity(), 0.60);
        res.initial_rmse_mm = init_rmse_all;
        res.final_rmse_mm = init_rmse_all;

        // Auto モード: 60% トリム残差が既に許容誤差内なら恒等変換を維持する
        if options.alignment == AlignmentMode::Auto
            && init_rmse_60 <= options.tolerance.linear_mm.max(0.05)
        {
            return res;
        }

        // 1. 主軸 24 姿勢による粗位置合わせ
        let mut best_tf = coarse_align_24(&target_pts, &source_pts, &kdtree);
        let coarse_rmse = compute_trimmed_rmse(&source_pts, &kdtree, &best_tf, 0.80);

        if coarse_rmse > init_rmse_60 && options.alignment == AlignmentMode::Auto {
            best_tf = Matrix4::identity();
        }

        if options.alignment == AlignmentMode::InertiaOnly {
            let final_rmse = compute_trimmed_rmse(&source_pts, &kdtree, &best_tf, 0.80);
            res.applied = true;
            res.final_rmse_mm = final_rmse;
            res.transform_row_major = mat4_to_row_major(&best_tf);
            return res;
        }

        // 2. 6 自由度線形化 Point-to-Plane ICP
        let (refined_tf, iters) = refine_point_to_plane_icp(
            &source_pts,
            &kdtree,
            best_tf,
            options.icp_max_iterations,
            options.tolerance.linear_mm,
        );

        let final_rmse = compute_trimmed_rmse(&source_pts, &kdtree, &refined_tf, 0.80);
        res.applied = true;
        res.icp_iterations = iters;
        res.final_rmse_mm = final_rmse;
        res.transform_row_major = mat4_to_row_major(&refined_tf);
        res
    }
}

/// 4x4 行優先配列から `Matrix4<f64>` を復元する。
#[must_use]
pub fn row_major_to_mat4(arr: &[f64; 16]) -> Matrix4<f64> {
    Matrix4::from_row_slice(arr)
}

fn mat4_to_row_major(m: &Matrix4<f64>) -> [f64; 16] {
    let mut out = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            out[r * 4 + c] = m[(r, c)];
        }
    }
    out
}

fn pca_frame(pts: &[OrientedPoint]) -> (Vector3<f64>, Matrix3<f64>) {
    let n = pts.len() as f64;
    let mean = pts.iter().map(|p| p.point).sum::<Vector3<f64>>() / n;
    let mut cov = Matrix3::<f64>::zeros();
    for p in pts {
        let d = p.point - mean;
        cov += d * d.transpose();
    }
    cov /= n;

    let eig = cov.symmetric_eigen();
    let mut order = [0usize, 1, 2];
    order.sort_by(|&a, &b| {
        eig.eigenvalues[b]
            .partial_cmp(&eig.eigenvalues[a])
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let c0 = eig.eigenvectors.column(order[0]).into_owned();
    let c1 = eig.eigenvectors.column(order[1]).into_owned();
    let mut c2 = eig.eigenvectors.column(order[2]).into_owned();
    let mut frame = Matrix3::from_columns(&[c0, c1, c2]);
    if frame.determinant() < 0.0 {
        c2 = -c2;
        frame = Matrix3::from_columns(&[c0, c1, c2]);
    }
    (mean, frame)
}

fn coarse_align_24(
    target_pts: &[OrientedPoint],
    source_pts: &[OrientedPoint],
    kdtree: &KdTree3,
) -> Matrix4<f64> {
    let (mu_t, u_t) = pca_frame(target_pts);
    let (mu_s, u_s) = pca_frame(source_pts);

    let perms = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let signs = [
        [1.0, 1.0, 1.0],
        [1.0, -1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [-1.0, -1.0, -1.0],
        [-1.0, 1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, -1.0],
    ];

    // 粗探索時は最大 400 点に間引いて高速評価
    let step = (source_pts.len() / 400).max(1);
    let probe: Vec<OrientedPoint> = source_pts.iter().step_by(step).copied().collect();

    let mut best_tf = Matrix4::identity();
    let mut best_score = f64::INFINITY;

    for p in perms {
        for s in signs {
            let mut perm_mat = Matrix3::zeros();
            for (col, (&row, sign)) in p.iter().zip(s).enumerate() {
                perm_mat[(row, col)] = sign;
            }
            if perm_mat.determinant() < 0.5 {
                continue;
            }
            let rot = u_t * perm_mat * u_s.transpose();
            let trans = mu_t - rot * mu_s;
            let tf = compose_se3(&rot, &trans);
            let score = compute_trimmed_rmse(&probe, kdtree, &tf, 0.75);
            if score < best_score {
                best_score = score;
                best_tf = tf;
            }
        }
    }

    best_tf
}

type IcpPair = (Vector3<f64>, Vector3<f64>, Vector3<f64>, f64);

fn refine_point_to_plane_icp(
    source_pts: &[OrientedPoint],
    kdtree: &KdTree3,
    initial_tf: Matrix4<f64>,
    max_iters: usize,
    linear_tol: f64,
) -> (Matrix4<f64>, usize) {
    let mut tf = initial_tf;
    let mut iters_done = 0usize;

    for iter in 0..max_iters {
        let rot = tf.fixed_view::<3, 3>(0, 0).into_owned();
        let trans = Vector3::new(tf[(0, 3)], tf[(1, 3)], tf[(2, 3)]);

        let mut pairs: Vec<IcpPair> = Vec::with_capacity(source_pts.len());
        let mut dists = Vec::with_capacity(source_pts.len());

        for sp in source_pts {
            let q = rot * sp.point + trans;
            let nq = rot * sp.normal;
            let nearest = kdtree.nearest(&q);
            if nq.dot(&nearest.normal) < 0.5 {
                continue;
            }
            let d = (q - nearest.point).norm();
            dists.push(d);
            pairs.push((q, nearest.point, nearest.normal, d));
        }

        if pairs.len() < 6 {
            break;
        }

        dists.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let median_d = dists[dists.len() / 2];
        let floor_d = if iter < 6 { 5.0 } else { 0.5 };
        let thresh = (2.5 * median_d).max(floor_d);

        let mut h = Matrix6::<f64>::zeros();
        let mut b = Vector6::<f64>::zeros();
        let mut inliers = 0usize;

        for (q, p, np, d) in pairs {
            if d > thresh {
                continue;
            }
            let c = q.cross(&np);
            let j = Vector6::new(c.x, c.y, c.z, np.x, np.y, np.z);
            let r = (q - p).dot(&np);
            h += j * j.transpose();
            b -= j * r;
            inliers += 1;
        }

        if inliers < 6 {
            break;
        }

        // Levenberg-Marquardt ダンピング
        h += Matrix6::identity() * 1e-6;
        let Some(xi) = h.lu().solve(&b) else {
            break;
        };

        let omega = Vector3::new(xi[0], xi[1], xi[2]);
        let dt = Vector3::new(xi[3], xi[4], xi[5]);
        let dr = rodrigues(&omega);
        let delta = compose_se3(&dr, &dt);
        tf = delta * tf;
        iters_done = iter + 1;

        if omega.norm() < 1e-7 && dt.norm() < (linear_tol * 1e-3).max(1e-7) {
            break;
        }
    }

    (tf, iters_done)
}

fn rodrigues(omega: &Vector3<f64>) -> Matrix3<f64> {
    let theta = omega.norm();
    if theta < 1e-12 {
        return Matrix3::identity();
    }
    let k = omega / theta;
    let k_mat = Matrix3::new(
        0.0, -k.z, k.y, //
        k.z, 0.0, -k.x, //
        -k.y, k.x, 0.0,
    );
    Matrix3::identity() + k_mat * theta.sin() + (k_mat * k_mat) * (1.0 - theta.cos())
}

fn compose_se3(rot: &Matrix3<f64>, trans: &Vector3<f64>) -> Matrix4<f64> {
    let mut tf = Matrix4::identity();
    tf.fixed_view_mut::<3, 3>(0, 0).copy_from(rot);
    tf[(0, 3)] = trans.x;
    tf[(1, 3)] = trans.y;
    tf[(2, 3)] = trans.z;
    tf
}

fn compute_trimmed_rmse(
    source_pts: &[OrientedPoint],
    kdtree: &KdTree3,
    tf: &Matrix4<f64>,
    trim_fraction: f64,
) -> f64 {
    let rot = tf.fixed_view::<3, 3>(0, 0).into_owned();
    let trans = Vector3::new(tf[(0, 3)], tf[(1, 3)], tf[(2, 3)]);
    let mut sq_dists: Vec<f64> = source_pts
        .iter()
        .map(|sp| {
            let q = rot * sp.point + trans;
            let nearest = kdtree.nearest(&q);
            (q - nearest.point).norm_squared()
        })
        .collect();
    if sq_dists.is_empty() {
        return 0.0;
    }
    sq_dists.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let keep = ((sq_dists.len() as f64) * trim_fraction.clamp(0.1, 1.0)).ceil() as usize;
    let keep = keep.clamp(1, sq_dists.len());
    let mean_sq = sq_dists[..keep].iter().sum::<f64>() / keep as f64;
    mean_sq.sqrt()
}

/// 外部依存なしの軽量 3D KD-Tree（最近傍探索用）。
struct KdTree3 {
    points: Vec<OrientedPoint>,
    nodes: Vec<KdNode>,
}

struct KdNode {
    point_idx: usize,
    axis: usize,
    left: Option<usize>,
    right: Option<usize>,
}

impl KdTree3 {
    fn build(pts: &[OrientedPoint]) -> Self {
        let mut tree = Self {
            points: pts.to_vec(),
            nodes: Vec::with_capacity(pts.len()),
        };
        let mut indices: Vec<usize> = (0..pts.len()).collect();
        tree.build_rec(&mut indices, 0);
        tree
    }

    fn build_rec(&mut self, indices: &mut [usize], depth: usize) -> Option<usize> {
        if indices.is_empty() {
            return None;
        }
        let axis = depth % 3;
        let mid = indices.len() / 2;
        indices.select_nth_unstable_by(mid, |&a, &b| {
            self.points[a].point[axis]
                .partial_cmp(&self.points[b].point[axis])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let point_idx = indices[mid];
        let node_idx = self.nodes.len();
        self.nodes.push(KdNode {
            point_idx,
            axis,
            left: None,
            right: None,
        });
        let left = self.build_rec(&mut indices[..mid], depth + 1);
        let right = self.build_rec(&mut indices[mid + 1..], depth + 1);
        self.nodes[node_idx].left = left;
        self.nodes[node_idx].right = right;
        Some(node_idx)
    }

    fn nearest(&self, query: &Vector3<f64>) -> OrientedPoint {
        let mut best_idx = 0usize;
        let mut best_sq = f64::INFINITY;
        if !self.nodes.is_empty() {
            self.search_rec(0, query, &mut best_idx, &mut best_sq);
        }
        self.points[best_idx]
    }

    fn search_rec(
        &self,
        node_idx: usize,
        query: &Vector3<f64>,
        best_idx: &mut usize,
        best_sq: &mut f64,
    ) {
        let node = &self.nodes[node_idx];
        let p = &self.points[node.point_idx].point;
        let d2 = (p - query).norm_squared();
        if d2 < *best_sq {
            *best_sq = d2;
            *best_idx = node.point_idx;
        }
        let diff = query[node.axis] - p[node.axis];
        let (first, second) = if diff < 0.0 {
            (node.left, node.right)
        } else {
            (node.right, node.left)
        };
        if let Some(child) = first {
            self.search_rec(child, query, best_idx, best_sq);
        }
        if diff * diff < *best_sq
            && let Some(child) = second
        {
            self.search_rec(child, query, best_idx, best_sq);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::*;

    #[test]
    fn row_major_mat4_roundtrip() {
        let m = Matrix4::new(
            1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 0.0, 0.0, 0.0, 1.0,
        );
        let arr = mat4_to_row_major(&m);
        assert_eq!(arr[3], 4.0);
        assert_eq!(arr[7], 8.0);
        assert_eq!(arr[11], 12.0);
        let m2 = row_major_to_mat4(&arr);
        assert!((m - m2).norm() < 1e-12);
    }

    #[test]
    fn rodrigues_rotation_is_proper_so3() {
        let r_zero = rodrigues(&Vector3::zeros());
        assert!((r_zero - Matrix3::identity()).norm() < 1e-12);

        let r_z90 = rodrigues(&Vector3::new(0.0, 0.0, FRAC_PI_2));
        let v = r_z90 * Vector3::new(1.0, 0.0, 0.0);
        assert!((v - Vector3::new(0.0, 1.0, 0.0)).norm() < 1e-12);
        assert!((r_z90.transpose() * r_z90 - Matrix3::identity()).norm() < 1e-12);
        assert!((r_z90.determinant() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn kdtree_nearest_matches_brute_force() {
        let pts: Vec<OrientedPoint> = (0..64)
            .map(|i| {
                let x = f64::from((i * 17) % 23) - 10.0;
                let y = f64::from((i * 31) % 19) - 9.0;
                let z = f64::from((i * 13) % 29) - 14.0;
                OrientedPoint {
                    point: Vector3::new(x, y, z),
                    normal: Vector3::z(),
                }
            })
            .collect();
        let tree = KdTree3::build(&pts);

        for q in [
            Vector3::new(0.1, -0.2, 0.3),
            Vector3::new(9.5, 8.5, -12.0),
            Vector3::new(-10.0, -9.0, 14.0),
        ] {
            let nn = tree.nearest(&q);
            let brute = pts
                .iter()
                .min_by(|a, b| {
                    (a.point - q)
                        .norm_squared()
                        .total_cmp(&(b.point - q).norm_squared())
                })
                .expect("non-empty pts");
            let d_tree = (nn.point - q).norm();
            let d_brute = (brute.point - q).norm();
            assert!((d_tree - d_brute).abs() < 1e-12);
        }
    }
}
