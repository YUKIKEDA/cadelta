/** ViewCube 上のクリック可能領域の種別（面・エッジ・頂点）。 */
export type ViewCubeRegionKind = 'face' | 'edge' | 'corner';

/** ViewCube を構成する 26 領域（6 面 + 12 エッジ + 8 頂点）の 1 要素。 */
export interface ViewCubeRegion {
  /** 一意な領域識別子（例: `face_0_-1_0`, `edge_1_-1_0`, `corner_1_-1_1`）。 */
  id: string;
  /** 領域種別（`face` / `edge` / `corner`）。 */
  kind: ViewCubeRegionKind;
  /** UI ツールチップ用の日本語ラベル（例: `前`, `上-右`, `上-右-前`）。 */
  label: string;
  /** 符号ベクトル `[sx, sy, sz]`（各要素は `-1`, `0`, `1`）。 */
  signs: [number, number, number];
  /** 正規化済みの視線方向ベクトル（ターゲットからカメラへ向かう単位ベクトル）。 */
  direction: [number, number, number];
  /** 単位キューブ `[-0.5, 0.5]³` 内のサブボックス中心座標。 */
  center: [number, number, number];
  /** 単位キューブ `[-0.5, 0.5]³` 内のサブボックス寸法 `[wx, wy, wz]`。 */
  size: [number, number, number];
}

/** ViewCube オーバーレイの表示サイズ（CSS ピクセル）。 */
export const VIEW_CUBE_SIZE_PX = 128;

/** ViewCube オーバーレイの右上マージン（CSS ピクセル）。 */
export const VIEW_CUBE_MARGIN_PX = 14;

/** エッジ・頂点のクリック幅（単位キューブ 1.0 に対する比率）。 */
const BEVEL = 0.18;
const CORE = 1.0 - 2 * BEVEL;
const OUTER_OFFSET = 0.5 - BEVEL / 2;

const X_LABELS: Record<number, string> = { 1: '右', [-1]: '左' };
const Y_LABELS: Record<number, string> = { [-1]: '前', 1: '後' };
const Z_LABELS: Record<number, string> = { 1: '上', [-1]: '下' };

/**
 * 符号ベクトル `[sx, sy, sz]` から ViewCube 領域の日本語ラベルを生成する。
 *
 * @param sx X 軸符号（`+1`: 右, `-1`: 左）
 * @param sy Y 軸符号（`-1`: 前, `+1`: 後）
 * @param sz Z 軸符号（`+1`: 上, `-1`: 下）
 * @returns 表示用ラベル（例: `上-右-前`）
 */
function buildRegionLabel(sx: number, sy: number, sz: number): string {
  const parts: string[] = [];
  if (sz !== 0) parts.push(Z_LABELS[sz]);
  if (sx !== 0) parts.push(X_LABELS[sx]);
  if (sy !== 0) parts.push(Y_LABELS[sy]);
  return parts.join('-');
}

/**
 * 6 面 + 12 エッジ + 8 頂点の計 26 領域からなる ViewCube 分割定義を生成する。
 *
 * 単位キューブ `[-0.5, 0.5]³` の外殻を重なり・隙間なく 26 個の直方体へ分割するため、
 * 標準の Raycaster で面・エッジ・頂点をピクセル精度で判定できる。
 *
 * @returns 26 個の `ViewCubeRegion` 配列
 */
export function buildViewCubeRegions(): ViewCubeRegion[] {
  const regions: ViewCubeRegion[] = [];
  for (const sx of [-1, 0, 1]) {
    for (const sy of [-1, 0, 1]) {
      for (const sz of [-1, 0, 1]) {
        const nonZero = Math.abs(sx) + Math.abs(sy) + Math.abs(sz);
        if (nonZero === 0) continue;

        const kind: ViewCubeRegionKind = nonZero === 1 ? 'face' : nonZero === 2 ? 'edge' : 'corner';
        const len = Math.hypot(sx, sy, sz);
        const direction: [number, number, number] = [sx / len, sy / len, sz / len];
        const center: [number, number, number] = [
          sx * OUTER_OFFSET,
          sy * OUTER_OFFSET,
          sz * OUTER_OFFSET,
        ];
        const size: [number, number, number] = [
          sx === 0 ? CORE : BEVEL,
          sy === 0 ? CORE : BEVEL,
          sz === 0 ? CORE : BEVEL,
        ];

        regions.push({
          id: `${kind}_${sx}_${sy}_${sz}`,
          kind,
          label: buildRegionLabel(sx, sy, sz),
          signs: [sx, sy, sz],
          direction,
          center,
          size,
        });
      }
    }
  }
  return regions;
}

/**
 * 指定した視線方向ベクトルに対して、Z-up `OrbitControls` でジンバルロックを起こさない
 * カメラ配置座標を計算する。
 *
 * `上 (0, 0, 1)` / `下 (0, 0, -1)` の真上・真下視点では `-Y` 側へ微小オフセットを与え、
 * `camera.up = (0, 0, 1)` を維持したまま `+X` が画面右を向く標準 CAD 配置を保証する。
 *
 * @param target 注視点 `[tx, ty, tz]`
 * @param direction ターゲットからカメラへ向かう方向ベクトル（非ゼロ）
 * @param distance 注視点からカメラまでの距離（正の値）
 * @returns 配置先カメラ座標 `[cx, cy, cz]`
 */
export function computeCameraPositionForDirection(
  target: readonly [number, number, number],
  direction: readonly [number, number, number],
  distance: number,
): [number, number, number] {
  let dx = direction[0];
  let dy = direction[1];
  let dz = direction[2];
  const len = Math.hypot(dx, dy, dz) || 1;
  dx /= len;
  dy /= len;
  dz /= len;

  // Z-up 極点（真上・真下）では -Y へ微小傾斜させて +X 右向きを維持しジンバルロックを回避
  if (Math.hypot(dx, dy) < 1e-4) {
    dy = -1e-4;
    const nLen = Math.hypot(dx, dy, dz);
    dx /= nLen;
    dy /= nLen;
    dz /= nLen;
  }

  return [target[0] + dx * distance, target[1] + dy * distance, target[2] + dz * distance];
}

/**
 * 視点遷移アニメーション用の 3 次イーズアウト関数（`0..1` にクランプ）。
 *
 * @param t 正規化経過時間（`0.0`〜`1.0`）
 * @returns イージング適用後の補間係数
 */
export function easeOutCubic(t: number): number {
  const clamped = Math.max(0, Math.min(1, t));
  const inv = 1 - clamped;
  return 1 - inv * inv * inv;
}

/**
 * 2 つのカメラ軌道状態（位置・注視点）を球面補間（SLERP）で滑らかに補間する。
 *
 * 直線補間と異なり、180° 反転（例: `前` → `後`）でもカメラがモデル内部を貫通せず、
 * 一定の軌道半径を保って外周を回り込む。
 *
 * @param startPos 開始カメラ座標
 * @param endPos 終了カメラ座標
 * @param startTarget 開始注視点
 * @param endTarget 終了注視点
 * @param t 正規化経過時間（`0.0`〜`1.0`）
 * @returns 補間後のカメラ座標と注視点
 */
export function interpolateCameraOrbit(
  startPos: readonly [number, number, number],
  endPos: readonly [number, number, number],
  startTarget: readonly [number, number, number],
  endTarget: readonly [number, number, number],
  t: number,
): { position: [number, number, number]; target: [number, number, number] } {
  const k = easeOutCubic(t);
  const target: [number, number, number] = [
    startTarget[0] + (endTarget[0] - startTarget[0]) * k,
    startTarget[1] + (endTarget[1] - startTarget[1]) * k,
    startTarget[2] + (endTarget[2] - startTarget[2]) * k,
  ];

  const o0: [number, number, number] = [
    startPos[0] - startTarget[0],
    startPos[1] - startTarget[1],
    startPos[2] - startTarget[2],
  ];
  const o1: [number, number, number] = [
    endPos[0] - endTarget[0],
    endPos[1] - endTarget[1],
    endPos[2] - endTarget[2],
  ];
  const r0 = Math.hypot(o0[0], o0[1], o0[2]);
  const r1 = Math.hypot(o1[0], o1[1], o1[2]);
  const r = r0 + (r1 - r0) * k;

  if (r0 < 1e-9 || r1 < 1e-9) {
    return {
      position: [
        startPos[0] + (endPos[0] - startPos[0]) * k,
        startPos[1] + (endPos[1] - startPos[1]) * k,
        startPos[2] + (endPos[2] - startPos[2]) * k,
      ],
      target,
    };
  }

  const u0: [number, number, number] = [o0[0] / r0, o0[1] / r0, o0[2] / r0];
  const u1: [number, number, number] = [o1[0] / r1, o1[1] / r1, o1[2] / r1];
  const dot = Math.max(-1, Math.min(1, u0[0] * u1[0] + u0[1] * u1[1] + u0[2] * u1[2]));

  let dir: [number, number, number];
  if (dot > 0.9999) {
    dir = [u0[0] + (u1[0] - u0[0]) * k, u0[1] + (u1[1] - u0[1]) * k, u0[2] + (u1[2] - u0[2]) * k];
  } else if (dot < -0.9999) {
    // 180° 反転時は Z-up と直交する水平軸（または X 軸）経由で外周を回り込む
    const ref: [number, number, number] = Math.abs(u0[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0];
    let ax = u0[1] * ref[2] - u0[2] * ref[1];
    let ay = u0[2] * ref[0] - u0[0] * ref[2];
    let az = u0[0] * ref[1] - u0[1] * ref[0];
    const aLen = Math.hypot(ax, ay, az) || 1;
    ax /= aLen;
    ay /= aLen;
    az /= aLen;
    const angle = Math.PI * k;
    const c = Math.cos(angle);
    const s = Math.sin(angle);
    dir = [u0[0] * c + ax * s, u0[1] * c + ay * s, u0[2] * c + az * s];
  } else {
    const theta = Math.acos(dot);
    const sinTheta = Math.sin(theta);
    const w0 = Math.sin((1 - k) * theta) / sinTheta;
    const w1 = Math.sin(k * theta) / sinTheta;
    dir = [u0[0] * w0 + u1[0] * w1, u0[1] * w0 + u1[1] * w1, u0[2] * w0 + u1[2] * w1];
  }

  const dLen = Math.hypot(dir[0], dir[1], dir[2]) || 1;
  return {
    position: [
      target[0] + (dir[0] / dLen) * r,
      target[1] + (dir[1] / dLen) * r,
      target[2] + (dir[2] / dLen) * r,
    ],
    target,
  };
}
