//! `truck-stepio` と `truck-meshalgo` を用いた STEP ローダおよび幾何抽出。
//!
//! ISO-10303-21 STEP ファイルを解析して B-Rep シェルを展開し、各面について
//! 三角形メッシュ・面積重み付き重心・法線・AABB・解析曲面パラメータ・B-Rep 稜線折れ線を
//! 抽出します。不正な STEP 入力でプロセスが異常終了しないよう、カーネル呼び出しは
//! `std::panic::catch_unwind` で保護しています。

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use nalgebra::{Matrix4, Point3, Vector3};
use truck_meshalgo::prelude::{Faces, PolygonMesh, RobustMeshableShape, StandardVertex};
use truck_stepio::r#in::{
    Table,
    alias::{ElementarySurface, Surface},
};

use crate::error::{CadeltaError, Result};
use crate::types::{BoundingBox, SurfaceType};

/// 法線付き表面サンプル点（位置合わせ・偏差計測用）。
#[derive(Debug, Clone, Copy)]
pub struct OrientedPoint {
    /// 3 次元座標（mm）。
    pub point: Vector3<f64>,
    /// 単位法線ベクトル。
    pub normal: Vector3<f64>,
}

/// 面の解析的幾何パラメータ（`TrimModified` 判定用）。
#[derive(Debug, Clone, Copy)]
pub enum AnalyticSurface {
    /// 平面: `normal.dot(p) = offset`。
    Plane {
        /// 単位法線。
        normal: Vector3<f64>,
        /// 原点からの符号付き距離。
        offset: f64,
    },
    /// 円筒面。
    Cylinder {
        /// 軸上の 1 点。
        origin: Vector3<f64>,
        /// 単位軸方向ベクトル。
        axis: Vector3<f64>,
        /// 半径（mm）。
        radius: f64,
    },
    /// 球面。
    Sphere {
        /// 中心座標。
        center: Vector3<f64>,
        /// 半径（mm）。
        radius: f64,
    },
    /// 一般曲面（非解析または自由曲面）。
    General,
}

/// 抽出された 1 面分のメッシュ・不変量データ。
#[derive(Debug, Clone)]
pub struct ExtractedFace {
    /// パーツ内での 0 始まりインデックス。
    pub local_index: usize,
    /// 曲面種別。
    pub surface_type: SurfaceType,
    /// 解析曲面パラメータ。
    pub analytic: AnalyticSurface,
    /// 表面積（mm^2）。
    pub area_mm2: f64,
    /// 面積重み付き重心（mm）。
    pub centroid: Vector3<f64>,
    /// 面積重み付き単位法線。
    pub normal: Vector3<f64>,
    /// 面の AABB。
    pub bbox: BoundingBox,
    /// 三角形リスト（各三角形は 3 頂点の `[f64; 3]`）。
    pub triangles: Vec<[[f64; 3]; 3]>,
    /// 偏差計測・位置合わせ用の面積重み付きサンプル点。
    pub samples: Vec<OrientedPoint>,
}

/// 抽出された 1 パーツ（STEP シェル単位）。
#[derive(Debug, Clone)]
pub struct LoadedPart {
    /// パーツ ID（例: `"P0"`）。
    pub part_id: String,
    /// パーツ名。
    pub part_name: String,
    /// 形状フィンガープリント（相対変換キャッシュ用）。
    pub geometry_hash: u64,
    /// パーツ全体の AABB。
    pub bbox: BoundingBox,
    /// 構成面リスト。
    pub faces: Vec<ExtractedFace>,
    /// B-Rep エッジ線分ペア `[(p0, p1), ...]`。
    pub edge_segments: Vec<([f32; 3], [f32; 3])>,
}

/// 読み込み済み STEP モデル全体。
#[derive(Debug, Clone)]
pub struct LoadedModel {
    /// 元ファイルパス。
    pub path: String,
    /// パーツ一覧。
    pub parts: Vec<LoadedPart>,
    /// モデル全体の AABB。
    pub bbox: BoundingBox,
}

impl LoadedModel {
    /// モデル全体に剛体変換行列をインプレース適用する。
    pub fn apply_transform(&mut self, mat: &Matrix4<f64>) {
        let rot = mat.fixed_view::<3, 3>(0, 0).into_owned();
        let trans = Vector3::new(mat[(0, 3)], mat[(1, 3)], mat[(2, 3)]);
        let mut model_bbox = BoundingBox::empty();

        for part in &mut self.parts {
            let mut part_bbox = BoundingBox::empty();
            for face in &mut part.faces {
                face.centroid = rot * face.centroid + trans;
                let n = rot * face.normal;
                face.normal = if n.norm() > 1e-12 { n.normalize() } else { n };

                face.analytic = match face.analytic {
                    AnalyticSurface::Plane { normal, .. } => {
                        let rn = rot * normal;
                        let rn = if rn.norm() > 1e-12 {
                            rn.normalize()
                        } else {
                            rn
                        };
                        AnalyticSurface::Plane {
                            normal: rn,
                            offset: rn.dot(&face.centroid),
                        }
                    }
                    AnalyticSurface::Cylinder {
                        origin,
                        axis,
                        radius,
                    } => {
                        let ra = rot * axis;
                        let ra = if ra.norm() > 1e-12 {
                            ra.normalize()
                        } else {
                            ra
                        };
                        AnalyticSurface::Cylinder {
                            origin: rot * origin + trans,
                            axis: ra,
                            radius,
                        }
                    }
                    AnalyticSurface::Sphere { center, radius } => AnalyticSurface::Sphere {
                        center: rot * center + trans,
                        radius,
                    },
                    AnalyticSurface::General => AnalyticSurface::General,
                };

                let mut fbbox = BoundingBox::empty();
                for tri in &mut face.triangles {
                    for v in tri.iter_mut() {
                        let p = rot * Vector3::new(v[0], v[1], v[2]) + trans;
                        *v = [p.x, p.y, p.z];
                        fbbox.expand_point(*v);
                    }
                }
                for s in &mut face.samples {
                    s.point = rot * s.point + trans;
                    let sn = rot * s.normal;
                    s.normal = if sn.norm() > 1e-12 {
                        sn.normalize()
                    } else {
                        sn
                    };
                }
                face.bbox = fbbox;
                part_bbox.expand_bbox(&fbbox);
            }

            for (a, b) in &mut part.edge_segments {
                let pa =
                    rot * Vector3::new(f64::from(a[0]), f64::from(a[1]), f64::from(a[2])) + trans;
                let pb =
                    rot * Vector3::new(f64::from(b[0]), f64::from(b[1]), f64::from(b[2])) + trans;
                *a = [pa.x as f32, pa.y as f32, pa.z as f32];
                *b = [pb.x as f32, pb.y as f32, pb.z as f32];
            }

            part.bbox = part_bbox;
            model_bbox.expand_bbox(&part_bbox);
        }
        self.bbox = model_bbox;
    }

    /// モデル全体から位置合わせ用の法線付き点群を収集する。
    #[must_use]
    pub fn collect_oriented_points(&self, max_points: usize) -> Vec<OrientedPoint> {
        let total: usize = self
            .parts
            .iter()
            .flat_map(|p| p.faces.iter())
            .map(|f| f.samples.len())
            .sum();
        if total == 0 {
            return Vec::new();
        }
        let step = (total / max_points.max(1)).max(1);
        let mut pts = Vec::with_capacity(total.min(max_points));
        let mut idx = 0usize;
        for part in &self.parts {
            for face in &part.faces {
                for &s in &face.samples {
                    if idx.is_multiple_of(step) {
                        pts.push(s);
                    }
                    idx += 1;
                }
            }
        }
        pts
    }
}

/// STEP ファイルを読み込み、各シェルの面・三角形・B-Rep エッジを抽出する。
///
/// # 引数
///
/// * `path` - 読み込む ISO-10303-21 STEP ファイルのパス。
/// * `linear_deflection` - `truck-meshalgo` テッセレーション時の許容弦誤差（mm）。
///
/// # 戻り値
///
/// 全シェルのメッシュ・解析曲面・B-Rep 稜線・全体 AABB をまとめた [`LoadedModel`]。
///
/// # エラー
///
/// * [`CadeltaError::Io`] - ファイルが開けない場合。
/// * [`CadeltaError::StepParse`] - STEP 構文解析またはシェル変換に失敗した場合。
/// * [`CadeltaError::EmptyModel`] - 有効な面を含むシェルが 1 つも見つからない場合。
pub fn load_step(path: &Path, linear_deflection: f64) -> Result<LoadedModel> {
    let content = std::fs::read_to_string(path).map_err(|source| CadeltaError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    let exchange = ruststep::parser::parse(&content).map_err(|e| CadeltaError::StepParse {
        path: path.to_path_buf(),
        message: format!("{e}"),
    })?;

    let Some(data_section) = exchange.data.first() else {
        return Err(CadeltaError::EmptyModel {
            path: path.to_path_buf(),
        });
    };

    let table = Table::from_data_section(data_section);
    let mut shell_entries: Vec<(u64, _)> = table.shell.iter().map(|(&id, s)| (id, s)).collect();
    shell_entries.sort_by_key(|(id, _)| *id);

    let tol = linear_deflection.clamp(1e-4, 5.0);
    let mut parts = Vec::new();
    let mut model_bbox = BoundingBox::empty();

    for (part_idx, (step_id, step_shell)) in shell_entries.into_iter().enumerate() {
        let compressed =
            match catch_unwind(AssertUnwindSafe(|| table.to_compressed_shell(step_shell))) {
                Ok(Ok(c)) => c,
                Ok(Err(e)) => {
                    return Err(CadeltaError::StepParse {
                        path: path.to_path_buf(),
                        message: format!("shell #{step_id}: {e}"),
                    });
                }
                Err(_) => {
                    return Err(CadeltaError::StepParse {
                        path: path.to_path_buf(),
                        message: format!("truck-stepio panicked while converting shell #{step_id}"),
                    });
                }
            };

        let Ok(meshed) = catch_unwind(AssertUnwindSafe(|| compressed.robust_triangulation(tol)))
        else {
            return Err(CadeltaError::StepParse {
                path: path.to_path_buf(),
                message: format!("truck-meshalgo panicked while triangulating shell #{step_id}"),
            });
        };

        let mut part_bbox = BoundingBox::empty();
        let mut faces = Vec::with_capacity(compressed.faces.len());

        for (local_idx, (orig_face, meshed_face)) in
            compressed.faces.iter().zip(meshed.faces.iter()).enumerate()
        {
            let Some(poly) = &meshed_face.surface else {
                continue;
            };
            let triangles = extract_triangles(poly);
            if triangles.is_empty() {
                continue;
            }

            let (area_mm2, centroid, normal, fbbox, samples) =
                compute_face_metrics(&triangles, orig_face.orientation);
            let surface_type = classify_surface(&orig_face.surface);
            let analytic = build_analytic_surface(
                &orig_face.surface,
                surface_type,
                centroid,
                normal,
                &triangles,
            );

            part_bbox.expand_bbox(&fbbox);
            faces.push(ExtractedFace {
                local_index: local_idx,
                surface_type,
                analytic,
                area_mm2,
                centroid,
                normal,
                bbox: fbbox,
                triangles,
                samples,
            });
        }

        if faces.is_empty() {
            continue;
        }

        let mut edge_segments = Vec::new();
        for edge in &meshed.edges {
            let pts = &edge.curve.0;
            for win in pts.windows(2) {
                let a = [win[0].x as f32, win[0].y as f32, win[0].z as f32];
                let b = [win[1].x as f32, win[1].y as f32, win[1].z as f32];
                edge_segments.push((a, b));
            }
        }

        let geometry_hash = compute_part_hash(&faces);
        model_bbox.expand_bbox(&part_bbox);

        parts.push(LoadedPart {
            part_id: format!("P{part_idx}"),
            part_name: format!("Shell_{step_id}"),
            geometry_hash,
            bbox: part_bbox,
            faces,
            edge_segments,
        });
    }

    if parts.is_empty() {
        return Err(CadeltaError::EmptyModel {
            path: path.to_path_buf(),
        });
    }

    Ok(LoadedModel {
        path: path.to_string_lossy().into_owned(),
        parts,
        bbox: model_bbox,
    })
}

fn classify_surface(surf: &Surface) -> SurfaceType {
    match surf {
        Surface::ElementarySurface(es) => match es.as_ref() {
            ElementarySurface::Plane(_) => SurfaceType::Plane,
            ElementarySurface::CylindricalSurface(_) => SurfaceType::Cylinder,
            ElementarySurface::ConicalSurface(_) => SurfaceType::Cone,
            ElementarySurface::Sphere(_) => SurfaceType::Sphere,
            ElementarySurface::ToroidalSurface(_) => SurfaceType::Torus,
        },
        Surface::BSplineSurface(_) | Surface::NurbsSurface(_) => SurfaceType::BSpline,
        Surface::SweptCurve(_) => SurfaceType::Swept,
    }
}

fn build_analytic_surface(
    _surf: &Surface,
    surface_type: SurfaceType,
    centroid: Vector3<f64>,
    normal: Vector3<f64>,
    triangles: &[[[f64; 3]; 3]],
) -> AnalyticSurface {
    match surface_type {
        SurfaceType::Plane => {
            let n = if normal.norm() > 1e-12 {
                normal.normalize()
            } else {
                Vector3::z()
            };
            AnalyticSurface::Plane {
                normal: n,
                offset: n.dot(&centroid),
            }
        }
        SurfaceType::Sphere => {
            // 球面頂点から中心・半径を簡易推定（最小二乗球フィッティングの軽量近似）
            let mut r_sum = 0.0;
            let mut count = 0usize;
            for tri in triangles {
                for v in tri {
                    let p = Vector3::new(v[0], v[1], v[2]);
                    r_sum += (p - centroid).norm();
                    count += 1;
                }
            }
            let radius = if count > 0 { r_sum / count as f64 } else { 0.0 };
            AnalyticSurface::Sphere {
                center: centroid,
                radius,
            }
        }
        SurfaceType::Cylinder => fit_cylinder_from_triangles(triangles, centroid),
        _ => AnalyticSurface::General,
    }
}

fn fit_cylinder_from_triangles(
    triangles: &[[[f64; 3]; 3]],
    centroid: Vector3<f64>,
) -> AnalyticSurface {
    // 各三角形法線の共分散行列の最小固有ベクトルが円筒軸方向に対応する
    let mut cov = nalgebra::Matrix3::<f64>::zeros();
    let mut n_count = 0usize;
    for tri in triangles {
        let a = Vector3::new(tri[0][0], tri[0][1], tri[0][2]);
        let b = Vector3::new(tri[1][0], tri[1][1], tri[1][2]);
        let c = Vector3::new(tri[2][0], tri[2][1], tri[2][2]);
        let n = (b - a).cross(&(c - a));
        let len = n.norm();
        if len > 1e-12 {
            let u = n / len;
            cov += u * u.transpose();
            n_count += 1;
        }
    }
    if n_count < 2 {
        return AnalyticSurface::General;
    }
    let eig = cov.symmetric_eigen();
    let mut min_idx = 0;
    for i in 1..3 {
        if eig.eigenvalues[i] < eig.eigenvalues[min_idx] {
            min_idx = i;
        }
    }
    let axis = eig.eigenvectors.column(min_idx).into_owned().normalize();

    // 軸に垂直な平面へ投影して平均半径を算出
    let mut r_sum = 0.0;
    let mut p_count = 0usize;
    for tri in triangles {
        for v in tri {
            let d = Vector3::new(v[0], v[1], v[2]) - centroid;
            let perp = d - axis * d.dot(&axis);
            r_sum += perp.norm();
            p_count += 1;
        }
    }
    let radius = if p_count > 0 {
        r_sum / p_count as f64
    } else {
        0.0
    };
    AnalyticSurface::Cylinder {
        origin: centroid,
        axis,
        radius,
    }
}

fn extract_triangles(poly: &PolygonMesh) -> Vec<[[f64; 3]; 3]> {
    let positions = poly.positions();
    let faces: &Faces<StandardVertex> = poly.faces();
    let mut tris = Vec::new();

    for tri in faces.tri_faces() {
        let p0 = positions[tri[0].pos];
        let p1 = positions[tri[1].pos];
        let p2 = positions[tri[2].pos];
        tris.push([[p0.x, p0.y, p0.z], [p1.x, p1.y, p1.z], [p2.x, p2.y, p2.z]]);
    }
    for quad in faces.quad_faces() {
        let p0 = positions[quad[0].pos];
        let p1 = positions[quad[1].pos];
        let p2 = positions[quad[2].pos];
        let p3 = positions[quad[3].pos];
        tris.push([[p0.x, p0.y, p0.z], [p1.x, p1.y, p1.z], [p2.x, p2.y, p2.z]]);
        tris.push([[p0.x, p0.y, p0.z], [p2.x, p2.y, p2.z], [p3.x, p3.y, p3.z]]);
    }
    for ngon in faces.other_faces() {
        if ngon.len() >= 3 {
            let p0 = positions[ngon[0].pos];
            for i in 1..(ngon.len() - 1) {
                let p1 = positions[ngon[i].pos];
                let p2 = positions[ngon[i + 1].pos];
                tris.push([[p0.x, p0.y, p0.z], [p1.x, p1.y, p1.z], [p2.x, p2.y, p2.z]]);
            }
        }
    }
    tris
}

fn compute_face_metrics(
    triangles: &[[[f64; 3]; 3]],
    orientation: bool,
) -> (
    f64,
    Vector3<f64>,
    Vector3<f64>,
    BoundingBox,
    Vec<OrientedPoint>,
) {
    let mut total_area = 0.0;
    let mut centroid_acc = Vector3::zeros();
    let mut normal_acc = Vector3::zeros();
    let mut bbox = BoundingBox::empty();
    let mut samples = Vec::with_capacity(triangles.len().min(64) * 2);

    let sign = if orientation { 1.0 } else { -1.0 };

    for tri in triangles {
        for v in tri {
            bbox.expand_point(*v);
        }
        let a = Point3::new(tri[0][0], tri[0][1], tri[0][2]);
        let b = Point3::new(tri[1][0], tri[1][1], tri[1][2]);
        let c = Point3::new(tri[2][0], tri[2][1], tri[2][2]);

        let cross = (b - a).cross(&(c - a)) * sign;
        let area = 0.5 * cross.norm();
        if area <= 1e-14 {
            continue;
        }
        let tri_centroid = (a.coords + b.coords + c.coords) / 3.0;
        let tri_normal = cross.normalize();

        total_area += area;
        centroid_acc += tri_centroid * area;
        normal_acc += tri_normal * area;

        samples.push(OrientedPoint {
            point: tri_centroid,
            normal: tri_normal,
        });
    }

    let centroid = if total_area > 1e-14 {
        centroid_acc / total_area
    } else {
        Vector3::from(bbox.center())
    };
    let normal = if normal_acc.norm() > 1e-12 {
        normal_acc.normalize()
    } else {
        Vector3::z()
    };

    // 面のサンプル数が多すぎる場合は均等間引き（最大 64 点）
    if samples.len() > 64 {
        let step = samples.len() / 64;
        samples = samples.into_iter().step_by(step.max(1)).take(64).collect();
    }

    (total_area, centroid, normal, bbox, samples)
}

fn compute_part_hash(faces: &[ExtractedFace]) -> u64 {
    // 位置不変の形状フィンガープリント（面数・曲面種別・量子化面積のソート列）
    let mut sigs: Vec<(u8, i64)> = faces
        .iter()
        .map(|f| (f.surface_type as u8, (f.area_mm2 * 100.0).round() as i64))
        .collect();
    sigs.sort_unstable();
    let mut hasher = DefaultHasher::new();
    sigs.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn fixture_path(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(name)
    }

    #[test]
    fn load_step_reports_io_error_for_missing_file() {
        let err = load_step(Path::new("/nonexistent/cadelta_missing.step"), 0.05)
            .expect_err("expected Io error");
        assert!(matches!(err, CadeltaError::Io { .. }));
    }

    #[test]
    fn load_step_reports_parse_error_for_corrupt_content() {
        let tmp = std::env::temp_dir().join(format!("cadelta_bad_{}.step", std::process::id()));
        std::fs::write(&tmp, "NOT A VALID STEP FILE AT ALL").expect("write corrupt step");
        let err = load_step(&tmp, 0.05).expect_err("expected StepParse error");
        let _ = std::fs::remove_file(&tmp);
        assert!(matches!(err, CadeltaError::StepParse { .. }));
    }

    #[test]
    fn load_step_reports_empty_model_when_no_shells() {
        let tmp = std::env::temp_dir().join(format!("cadelta_empty_{}.step", std::process::id()));
        let empty_step = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('empty.step','',(''),(''),'','','');\nFILE_SCHEMA(('AP203_CONFIGURATION_CONTROLLED_3D_DESIGN_OF_MECHANICAL_PARTS_AND_ASSEMBLIES_MIM_LF'));\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";
        std::fs::write(&tmp, empty_step).expect("write empty step");
        let err = load_step(&tmp, 0.05).expect_err("expected EmptyModel error");
        let _ = std::fs::remove_file(&tmp);
        assert!(matches!(err, CadeltaError::EmptyModel { .. }));
    }

    #[test]
    fn apply_transform_shifts_bbox_while_preserving_geometry_hash() {
        let mut model = load_step(&fixture_path("block_old.step"), 0.05).expect("load block_old");
        let orig_hash = model.parts[0].geometry_hash;
        let orig_min = model.bbox.min;
        let orig_max = model.bbox.max;

        let tf = Matrix4::new_translation(&Vector3::new(50.0, -25.0, 10.0));
        model.apply_transform(&tf);

        assert!((model.bbox.min[0] - (orig_min[0] + 50.0)).abs() < 1e-6);
        assert!((model.bbox.min[1] - (orig_min[1] - 25.0)).abs() < 1e-6);
        assert!((model.bbox.max[2] - (orig_max[2] + 10.0)).abs() < 1e-6);
        // 形状ハッシュは並進不変
        let recomputed = compute_part_hash(&model.parts[0].faces);
        assert_eq!(recomputed, orig_hash);
    }
}
