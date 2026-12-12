import type { DiffManifest, DiffStatus, FaceDiff } from './types.js';

/** 結合メッシュ内の 1 面が占有する半開区間 `[start, end)` と面メタデータ。 */
export interface FaceRangeEntry {
  /** 対応する面の差分情報。 */
  face: FaceDiff;
  /** 開始三角形インデックス（含む）。 */
  start: number;
  /** 終了三角形インデックス（含まない）。 */
  end: number;
}

/**
 * ヒットした三角形インデックスから所属する `FaceDiff` を O(log F) の二分探索で特定する。
 *
 * @param ranges 三角形インデックス昇順に並んだ面範囲テーブル
 * @param triIndex Raycaster が返した三角形インデックス（0 始まり）
 * @returns 該当する面情報。範囲外の場合は `null`
 */
export function binarySearchFace(
  ranges: readonly FaceRangeEntry[],
  triIndex: number,
): FaceDiff | null {
  let lo = 0;
  let hi = ranges.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1;
    const r = ranges[mid];
    if (triIndex < r.start) {
      hi = mid - 1;
    } else if (triIndex >= r.end) {
      lo = mid + 1;
    } else {
      return r.face;
    }
  }
  return null;
}

/**
 * `DiffManifest` のサマリーから差分種別ごとの面数マップを取り出す。
 *
 * @param manifest 読み込み済みの差分マニフェスト（未読込時は `null`）
 * @returns 各 `DiffStatus` に対する面数
 */
export function extractStatusCounts(manifest: DiffManifest | null): Record<DiffStatus, number> {
  if (!manifest) {
    return {
      Added: 0,
      Removed: 0,
      Modified: 0,
      TrimModified: 0,
      Unchanged: 0,
    };
  }
  return {
    Added: manifest.summary.added_faces,
    Removed: manifest.summary.removed_faces,
    Modified: manifest.summary.modified_faces,
    TrimModified: manifest.summary.trim_modified_faces,
    Unchanged: manifest.summary.unchanged_faces,
  };
}

/**
 * マニフェスト内の全面を平坦化し、有効な `DiffStatus` フィルタに一致する面だけを抽出する。
 *
 * @param manifest 読み込み済みの差分マニフェスト（未読込時は `null`）
 * @param filter 各 `DiffStatus` の表示オン・オフ設定
 * @returns パーツ表示名と面情報の配列
 */
export function filterManifestFaces(
  manifest: DiffManifest | null,
  filter: Record<DiffStatus, boolean>,
): Array<{ partName: string; face: FaceDiff }> {
  if (!manifest) return [];
  const result: Array<{ partName: string; face: FaceDiff }> = [];
  for (const part of manifest.parts) {
    const label = part.part_name || part.part_id;
    for (const face of part.faces) {
      if (filter[face.status]) {
        result.push({ partName: label, face });
      }
    }
  }
  return result;
}
