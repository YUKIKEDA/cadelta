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
