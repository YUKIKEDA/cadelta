//! 2 段階面マッチングおよびパーツ形状キャッシュ。
//!
//! 1. パーツ単位の対応付け（位置不変の形状ハッシュ＋重心距離）。
//! 2. 同一 `(old_hash, new_hash, 相対重心ベクトル)` のペアに対する面比較結果のキャッシュ再利用。
//! 3. 面単位の 2 段階評価（`Unchanged` 枝刈り → 解析曲面一致 `TrimModified` → Ericson 点-三角形最短距離 `Modified` → `Added`/`Removed`）。

use std::collections::HashMap;

use nalgebra::Vector3;

use crate::step_loader::{AnalyticSurface, ExtractedFace, LoadedModel, LoadedPart};
use crate::types::{DiffOptions, DiffStatus, FaceDiff, PartDiff, ToleranceConfig};

/// パーツペアのマッチング結果。
#[derive(Debug, Clone)]
pub struct MatchOutput {
    /// パーツごとの差分結果。
    pub parts: Vec<PartDiff>,
    /// 形状ハッシュキャッシュのヒット数。
    pub cache_hits: usize,
}

/// 2 つの読み込み済みモデルを比較し、パーツ・面単位の 5 状態差分を算出する。
///
/// # 引数
///
/// * `old_model` - 基準（旧）モデル。
/// * `new_model` - 比較対象（新）モデル（必要に応じて位置合わせ変換適用済み）。
/// * `options` - 許容誤差設定を含む比較オプション。
///
/// # 戻り値
///
/// 全パーツの [`PartDiff`] と形状キャッシュヒット数を格納した [`MatchOutput`]。
#[must_use]
pub fn match_models(
    old_model: &LoadedModel,
    new_model: &LoadedModel,
    options: &DiffOptions,
) -> MatchOutput {
    let part_pairs = pair_parts(&old_model.parts, &new_model.parts, &options.tolerance);

    // 同一 (old_hash, new_hash, 相対重心ベクトル) のキャッシュ
    let mut cache: HashMap<(u64, u64, [i64; 3]), Vec<CachedFaceOutcome>> = HashMap::new();
    let mut cache_hits = 0usize;
    let mut parts = Vec::with_capacity(part_pairs.len());

    for (dp_idx, (old_idx, new_idx)) in part_pairs.into_iter().enumerate() {
        let part_id = format!("DP{dp_idx}");
        match (old_idx, new_idx) {
            (Some(oi), Some(ni)) => {
                let op = &old_model.parts[oi];
                let np = &new_model.parts[ni];
                let rel = [
                    ((np.bbox.center()[0] - op.bbox.center()[0]) / options.tolerance.linear_mm)
                        .round() as i64,
                    ((np.bbox.center()[1] - op.bbox.center()[1]) / options.tolerance.linear_mm)
                        .round() as i64,
                    ((np.bbox.center()[2] - op.bbox.center()[2]) / options.tolerance.linear_mm)
                        .round() as i64,
                ];
                let key = (op.geometry_hash, np.geometry_hash, rel);

                let faces = if let Some(cached) = cache.get(&key) {
                    cache_hits += 1;
                    materialize_cached_faces(cached, &part_id, op, np)
                } else {
                    let (computed, cached_entries) =
                        match_part_faces(&part_id, op, np, &options.tolerance);
                    cache.insert(key, cached_entries);
                    computed
                };

                parts.push(PartDiff {
                    part_id,
                    part_name: np.part_name.clone(),
                    old_node_name: format!("old_{}", op.part_id),
                    new_node_name: format!("new_{}", np.part_id),
                    faces,
                });
            }
            (None, Some(ni)) => {
                let np = &new_model.parts[ni];
                let faces = np
                    .faces
                    .iter()
                    .map(|f| {
                        make_face_diff(
                            &part_id,
                            np,
                            f,
                            "new",
                            DiffStatus::Added,
                            "",
                            f.area_mm2,
                            0.0,
                            0.0,
                        )
                    })
                    .collect();
                parts.push(PartDiff {
                    part_id,
                    part_name: np.part_name.clone(),
                    old_node_name: String::new(),
                    new_node_name: format!("new_{}", np.part_id),
                    faces,
                });
            }
            (Some(oi), None) => {
                let op = &old_model.parts[oi];
                let faces = op
                    .faces
                    .iter()
                    .map(|f| {
                        make_face_diff(
                            &part_id,
                            op,
                            f,
                            "old",
                            DiffStatus::Removed,
                            "",
                            -f.area_mm2,
                            0.0,
                            0.0,
                        )
                    })
                    .collect();
                parts.push(PartDiff {
                    part_id,
                    part_name: op.part_name.clone(),
                    old_node_name: format!("old_{}", op.part_id),
                    new_node_name: String::new(),
                    faces,
                });
            }
            (None, None) => {}
        }
    }

    MatchOutput { parts, cache_hits }
}

#[derive(Debug, Clone)]
struct CachedFaceOutcome {
    side: &'static str,
    local_idx: usize,
    matched_other_local: Option<usize>,
    status: DiffStatus,
    area_delta_mm2: f64,
    max_dev: f64,
    mean_dev: f64,
}

fn materialize_cached_faces(
    cached: &[CachedFaceOutcome],
    part_id: &str,
    op: &LoadedPart,
    np: &LoadedPart,
) -> Vec<FaceDiff> {
    cached
        .iter()
        .map(|c| {
            let (part, face, other_side, other_part_id) = if c.side == "new" {
                (np, &np.faces[c.local_idx], "old", op.part_id.as_str())
            } else {
                (op, &op.faces[c.local_idx], "new", np.part_id.as_str())
            };
            let matched_id = c
                .matched_other_local
                .map(|m| format!("{other_side}:{other_part_id}:F{m}"))
                .unwrap_or_default();
            make_face_diff(
                part_id,
                part,
                face,
                c.side,
                c.status,
                &matched_id,
                c.area_delta_mm2,
                c.max_dev,
                c.mean_dev,
            )
        })
        .collect()
}

fn pair_parts(
    old_parts: &[LoadedPart],
    new_parts: &[LoadedPart],
    tol: &ToleranceConfig,
) -> Vec<(Option<usize>, Option<usize>)> {
    let mut old_used = vec![false; old_parts.len()];
    let mut pairs = Vec::new();
    let margin = tol.max_match_distance_mm.max(5.0);

    for (ni, np) in new_parts.iter().enumerate() {
        let nc = Vector3::from(np.bbox.center());
        let mut best_oi = None;
        let mut best_dist = f64::INFINITY;
        for (oi, op) in old_parts.iter().enumerate() {
            if old_used[oi] || !np.bbox.intersects(&op.bbox, margin) {
                continue;
            }
            let d = (nc - Vector3::from(op.bbox.center())).norm();
            if d < best_dist {
                best_dist = d;
                best_oi = Some(oi);
            }
        }
        if let Some(oi) = best_oi {
            old_used[oi] = true;
            pairs.push((Some(oi), Some(ni)));
        } else {
            pairs.push((None, Some(ni)));
        }
    }

    for (oi, &used) in old_used.iter().enumerate() {
        if !used {
            pairs.push((Some(oi), None));
        }
    }
    pairs
}

fn match_part_faces(
    part_id: &str,
    op: &LoadedPart,
    np: &LoadedPart,
    tol: &ToleranceConfig,
) -> (Vec<FaceDiff>, Vec<CachedFaceOutcome>) {
    let mut old_matched = vec![false; op.faces.len()];
    let mut new_matched = vec![false; np.faces.len()];
    let mut results = Vec::with_capacity(np.faces.len() + op.faces.len());
    let mut cached = Vec::with_capacity(np.faces.len() + op.faces.len());

    let cos_ang = tol.angular_deg.to_radians().cos();

    // --- ステージ 1: 幾何不変量による Unchanged 高速マッチング ---
    for (ni, nf) in np.faces.iter().enumerate() {
        let mut best: Option<(usize, f64)> = None;
        for (oi, of) in op.faces.iter().enumerate() {
            if old_matched[oi] || nf.surface_type != of.surface_type {
                continue;
            }
            if !nf.bbox.intersects(&of.bbox, tol.linear_mm * 2.0) {
                continue;
            }
            if nf.normal.dot(&of.normal).abs() < cos_ang {
                continue;
            }
            let rel_area = (nf.area_mm2 - of.area_mm2).abs() / of.area_mm2.max(1e-9);
            if rel_area > tol.relative_area {
                continue;
            }
            let c_dist = (nf.centroid - of.centroid).norm();
            if c_dist > tol.linear_mm * 5.0 {
                continue;
            }
            let (max_d, _mean_d) = face_deviation(nf, of);
            if max_d <= tol.linear_mm * 2.0 && best.is_none_or(|(_, bd)| max_d < bd) {
                best = Some((oi, max_d));
            }
        }
        if let Some((oi, max_d)) = best {
            old_matched[oi] = true;
            new_matched[ni] = true;
            let of = &op.faces[oi];
            let (_, mean_d) = face_deviation(nf, of);
            let matched_id = format!("old:{}:F{}", op.part_id, of.local_index);
            let da = nf.area_mm2 - of.area_mm2;
            results.push(make_face_diff(
                part_id,
                np,
                nf,
                "new",
                DiffStatus::Unchanged,
                &matched_id,
                da,
                max_d,
                mean_d,
            ));
            cached.push(CachedFaceOutcome {
                side: "new",
                local_idx: ni,
                matched_other_local: Some(oi),
                status: DiffStatus::Unchanged,
                area_delta_mm2: da,
                max_dev: max_d,
                mean_dev: mean_d,
            });
        }
    }

    // --- ステージ 2A: 解析的ベース曲面一致判定（TrimModified） ---
    for (ni, nf) in np.faces.iter().enumerate() {
        if new_matched[ni] {
            continue;
        }
        let mut best: Option<(usize, f64)> = None;
        for (oi, of) in op.faces.iter().enumerate() {
            if old_matched[oi] || nf.surface_type != of.surface_type {
                continue;
            }
            if !nf.bbox.intersects(&of.bbox, tol.max_match_distance_mm) {
                continue;
            }
            if analytic_coincident(nf.analytic, of.analytic, tol) {
                let da_abs = (nf.area_mm2 - of.area_mm2).abs();
                if best.is_none_or(|(_, bd)| da_abs < bd) {
                    best = Some((oi, da_abs));
                }
            }
        }
        if let Some((oi, _)) = best {
            old_matched[oi] = true;
            new_matched[ni] = true;
            let of = &op.faces[oi];
            let matched_id = format!("old:{}:F{}", op.part_id, of.local_index);
            let da = nf.area_mm2 - of.area_mm2;
            results.push(make_face_diff(
                part_id,
                np,
                nf,
                "new",
                DiffStatus::TrimModified,
                &matched_id,
                da,
                0.0,
                0.0,
            ));
            cached.push(CachedFaceOutcome {
                side: "new",
                local_idx: ni,
                matched_other_local: Some(oi),
                status: DiffStatus::TrimModified,
                area_delta_mm2: da,
                max_dev: 0.0,
                mean_dev: 0.0,
            });
        }
    }

    // --- ステージ 2B: 近傍偏差による Modified 判定 ---
    for (ni, nf) in np.faces.iter().enumerate() {
        if new_matched[ni] {
            continue;
        }
        let mut best: Option<(usize, f64, f64)> = None;
        for (oi, of) in op.faces.iter().enumerate() {
            if old_matched[oi] || nf.surface_type != of.surface_type {
                continue;
            }
            if !nf.bbox.intersects(&of.bbox, tol.max_match_distance_mm) {
                continue;
            }
            if nf.normal.dot(&of.normal).abs() < 0.7 {
                continue;
            }
            let (max_d, mean_d) = face_deviation(nf, of);
            if max_d <= tol.max_match_distance_mm && best.is_none_or(|(_, bm, _)| max_d < bm) {
                best = Some((oi, max_d, mean_d));
            }
        }
        if let Some((oi, max_d, mean_d)) = best {
            old_matched[oi] = true;
            new_matched[ni] = true;
            let of = &op.faces[oi];
            let matched_id = format!("old:{}:F{}", op.part_id, of.local_index);
            let da = nf.area_mm2 - of.area_mm2;
            results.push(make_face_diff(
                part_id,
                np,
                nf,
                "new",
                DiffStatus::Modified,
                &matched_id,
                da,
                max_d,
                mean_d,
            ));
            cached.push(CachedFaceOutcome {
                side: "new",
                local_idx: ni,
                matched_other_local: Some(oi),
                status: DiffStatus::Modified,
                area_delta_mm2: da,
                max_dev: max_d,
                mean_dev: mean_d,
            });
        }
    }

    // --- 残余面: Added / Removed ---
    for (ni, nf) in np.faces.iter().enumerate() {
        if !new_matched[ni] {
            results.push(make_face_diff(
                part_id,
                np,
                nf,
                "new",
                DiffStatus::Added,
                "",
                nf.area_mm2,
                0.0,
                0.0,
            ));
            cached.push(CachedFaceOutcome {
                side: "new",
                local_idx: ni,
                matched_other_local: None,
                status: DiffStatus::Added,
                area_delta_mm2: nf.area_mm2,
                max_dev: 0.0,
                mean_dev: 0.0,
            });
        }
    }
    for (oi, of) in op.faces.iter().enumerate() {
        if !old_matched[oi] {
            results.push(make_face_diff(
                part_id,
                op,
                of,
                "old",
                DiffStatus::Removed,
                "",
                -of.area_mm2,
                0.0,
                0.0,
            ));
            cached.push(CachedFaceOutcome {
                side: "old",
                local_idx: oi,
                matched_other_local: None,
                status: DiffStatus::Removed,
                area_delta_mm2: -of.area_mm2,
                max_dev: 0.0,
                mean_dev: 0.0,
            });
        }
    }

    (results, cached)
}

fn analytic_coincident(a: AnalyticSurface, b: AnalyticSurface, tol: &ToleranceConfig) -> bool {
    let cos_ang = tol.angular_deg.to_radians().cos();
    match (a, b) {
        (
            AnalyticSurface::Plane {
                normal: na,
                offset: da,
            },
            AnalyticSurface::Plane {
                normal: nb,
                offset: db,
            },
        ) => {
            let dot = na.dot(&nb);
            if dot.abs() < cos_ang {
                return false;
            }
            let signed_diff = if dot >= 0.0 {
                (da - db).abs()
            } else {
                (da + db).abs()
            };
            signed_diff <= tol.linear_mm * 2.0
        }
        (
            AnalyticSurface::Cylinder {
                origin: oa,
                axis: aa,
                radius: ra,
            },
            AnalyticSurface::Cylinder {
                origin: ob,
                axis: ab,
                radius: rb,
            },
        ) => {
            if aa.dot(&ab).abs() < cos_ang || (ra - rb).abs() > tol.linear_mm * 2.0 {
                return false;
            }
            let d = oa - ob;
            let perp = d - aa * d.dot(&aa);
            perp.norm() <= tol.linear_mm * 2.0
        }
        (
            AnalyticSurface::Sphere {
                center: ca,
                radius: ra,
            },
            AnalyticSurface::Sphere {
                center: cb,
                radius: rb,
            },
        ) => (ca - cb).norm() <= tol.linear_mm * 2.0 && (ra - rb).abs() <= tol.linear_mm * 2.0,
        _ => false,
    }
}

fn face_deviation(a: &ExtractedFace, b: &ExtractedFace) -> (f64, f64) {
    if a.samples.is_empty() || b.triangles.is_empty() {
        return (0.0, 0.0);
    }
    let mut max_d = 0.0_f64;
    let mut sum_d = 0.0_f64;
    for s in &a.samples {
        let mut best = f64::INFINITY;
        for tri in &b.triangles {
            let d = point_triangle_distance(&s.point, tri);
            if d < best {
                best = d;
            }
        }
        max_d = max_d.max(best);
        sum_d += best;
    }
    (max_d, sum_d / a.samples.len() as f64)
}

/// 点 `p` と 3D 三角形 `tri` の厳密な最短距離（Ericson の最近接点アルゴリズム）。
fn point_triangle_distance(p: &Vector3<f64>, tri: &[[f64; 3]; 3]) -> f64 {
    let a = Vector3::new(tri[0][0], tri[0][1], tri[0][2]);
    let b = Vector3::new(tri[1][0], tri[1][1], tri[1][2]);
    let c = Vector3::new(tri[2][0], tri[2][1], tri[2][2]);

    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(&ap);
    let d2 = ac.dot(&ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (p - a).norm();
    }

    let bp = p - b;
    let d3 = ab.dot(&bp);
    let d4 = ac.dot(&bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (p - b).norm();
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (p - (a + ab * v)).norm();
    }

    let cp = p - c;
    let d5 = ab.dot(&cp);
    let d6 = ac.dot(&cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (p - c).norm();
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (p - (a + ac * w)).norm();
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (p - (b + (c - b) * w)).norm();
    }

    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    (p - (a + ab * v + ac * w)).norm()
}

#[allow(clippy::too_many_arguments)]
fn make_face_diff(
    part_id: &str,
    part: &LoadedPart,
    face: &ExtractedFace,
    side: &str,
    status: DiffStatus,
    matched_face_id: &str,
    area_delta_mm2: f64,
    max_deviation_mm: f64,
    mean_deviation_mm: f64,
) -> FaceDiff {
    FaceDiff {
        face_id: format!("{side}:{}:F{}", part.part_id, face.local_index),
        part_id: part_id.to_owned(),
        side: side.to_owned(),
        local_face_index: face.local_index,
        status,
        surface_type: face.surface_type,
        matched_face_id: matched_face_id.to_owned(),
        area_mm2: face.area_mm2,
        area_delta_mm2,
        max_deviation_mm,
        mean_deviation_mm,
        centroid: [face.centroid.x, face.centroid.y, face.centroid.z],
        normal: [face.normal.x, face.normal.y, face.normal.z],
        bbox: face.bbox,
        triangle_start: 0,
        triangle_count: face.triangles.len() as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_triangle_distance_interior_edge_vertex_and_degenerate() {
        let tri = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];

        // 内部直上
        let d_int = point_triangle_distance(&Vector3::new(2.0, 2.0, 3.5), &tri);
        assert!((d_int - 3.5).abs() < 1e-12);

        // 辺 AB の外側
        let d_edge = point_triangle_distance(&Vector3::new(5.0, -4.0, 0.0), &tri);
        assert!((d_edge - 4.0).abs() < 1e-12);

        // 頂点 A の外側
        let d_vert = point_triangle_distance(&Vector3::new(-3.0, -4.0, 0.0), &tri);
        assert!((d_vert - 5.0).abs() < 1e-12);

        // 退化三角形（3 点一致）でも NaN にならない
        let deg = [[1.0, 2.0, 3.0], [1.0, 2.0, 3.0], [1.0, 2.0, 3.0]];
        let d_deg = point_triangle_distance(&Vector3::new(1.0, 2.0, 8.0), &deg);
        assert!(d_deg.is_finite());
        assert!((d_deg - 5.0).abs() < 1e-12);
    }

    #[test]
    fn analytic_coincident_plane_cylinder_and_sphere() {
        let tol = ToleranceConfig::default();

        // 同一平面（反転法線含む）
        let p1 = AnalyticSurface::Plane {
            normal: Vector3::z(),
            offset: 20.0,
        };
        let p2 = AnalyticSurface::Plane {
            normal: -Vector3::z(),
            offset: -20.0,
        };
        let p3 = AnalyticSurface::Plane {
            normal: Vector3::z(),
            offset: 22.0,
        };
        assert!(analytic_coincident(p1, p2, &tol));
        assert!(!analytic_coincident(p1, p3, &tol));

        // 同一円筒 vs 半径違い
        let c1 = AnalyticSurface::Cylinder {
            origin: Vector3::new(0.0, 0.0, 0.0),
            axis: Vector3::z(),
            radius: 15.0,
        };
        let c2 = AnalyticSurface::Cylinder {
            origin: Vector3::new(0.0, 0.0, 10.0),
            axis: -Vector3::z(),
            radius: 15.002,
        };
        let c3 = AnalyticSurface::Cylinder {
            origin: Vector3::new(0.0, 0.0, 0.0),
            axis: Vector3::z(),
            radius: 16.0,
        };
        assert!(analytic_coincident(c1, c2, &tol));
        assert!(!analytic_coincident(c1, c3, &tol));

        // 球
        let s1 = AnalyticSurface::Sphere {
            center: Vector3::new(1.0, 2.0, 3.0),
            radius: 10.0,
        };
        let s2 = AnalyticSurface::Sphere {
            center: Vector3::new(1.0, 2.0, 3.005),
            radius: 10.005,
        };
        assert!(analytic_coincident(s1, s2, &tol));
        assert!(!analytic_coincident(p1, s1, &tol));
    }
}
