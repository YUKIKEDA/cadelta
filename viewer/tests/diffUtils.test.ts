import assert from 'node:assert/strict';
import test from 'node:test';
import {
  binarySearchFace,
  extractStatusCounts,
  filterManifestFaces,
  type FaceRangeEntry,
} from '../src/lib/diffUtils.js';
import type { DiffManifest, DiffStatus, FaceDiff } from '../src/lib/types.js';

function makeFace(id: string, status: DiffStatus, start: number, count: number): FaceDiff {
  return {
    face_id: id,
    part_id: 'DP0',
    side: status === 'Removed' ? 'old' : 'new',
    local_face_index: 0,
    matched_face_id: '',
    status,
    surface_type: 'Plane',
    area_mm2: 100,
    area_delta_mm2: 0,
    max_deviation_mm: 0,
    mean_deviation_mm: 0,
    centroid: [0, 0, 0],
    normal: [0, 0, 1],
    bbox: { min: [0, 0, 0], max: [10, 10, 0] },
    triangle_start: start,
    triangle_count: count,
  };
}

test('binarySearchFace locates exact face boundaries and handles out-of-range', () => {
  const f0 = makeFace('f0', 'Unchanged', 0, 4);
  const f1 = makeFace('f1', 'Modified', 4, 6);
  const f2 = makeFace('f2', 'Added', 10, 2);
  const ranges: FaceRangeEntry[] = [
    { face: f0, start: 0, end: 4 },
    { face: f1, start: 4, end: 10 },
    { face: f2, start: 10, end: 12 },
  ];

  assert.equal(binarySearchFace(ranges, 0)?.face_id, 'f0');
  assert.equal(binarySearchFace(ranges, 3)?.face_id, 'f0');
  assert.equal(binarySearchFace(ranges, 4)?.face_id, 'f1');
  assert.equal(binarySearchFace(ranges, 9)?.face_id, 'f1');
  assert.equal(binarySearchFace(ranges, 10)?.face_id, 'f2');
  assert.equal(binarySearchFace(ranges, 11)?.face_id, 'f2');
  assert.equal(binarySearchFace(ranges, 12), null);
  assert.equal(binarySearchFace(ranges, -1), null);
  assert.equal(binarySearchFace([], 0), null);
});

test('extractStatusCounts and filterManifestFaces respect part_name and status filter', () => {
  const manifest: DiffManifest = {
    schema_version: '1.0.0',
    old_file: 'old.step',
    new_file: 'new.step',
    glb_file: 'diff_result.glb',
    edges_bin_file: 'edges.bin',
    edges_json_file: 'edges.json',
    scene_bbox: { min: [0, 0, 0], max: [100, 60, 22] },
    alignment: {
      applied: false,
      method: 'inertia_icp',
      initial_rmse_mm: 0,
      final_rmse_mm: 0,
      icp_iterations: 0,
    },
    summary: {
      total_parts: 1,
      unique_prototypes: 1,
      instance_cache_hits: 0,
      total_faces: 3,
      unchanged_faces: 1,
      trim_modified_faces: 1,
      modified_faces: 1,
      added_faces: 0,
      removed_faces: 0,
      max_deviation_mm: 2.0,
      elapsed_ms: 10.0,
    },
    parts: [
      {
        part_id: 'DP0',
        part_name: 'Shell_17',
        old_node_name: 'old_P0',
        new_node_name: 'new_P0',
        faces: [
          makeFace('f0', 'Unchanged', 0, 2),
          makeFace('f1', 'TrimModified', 2, 2),
          makeFace('f2', 'Modified', 4, 2),
        ],
      },
    ],
  };

  assert.deepEqual(extractStatusCounts(null), {
    Added: 0,
    Removed: 0,
    Modified: 0,
    TrimModified: 0,
    Unchanged: 0,
  });
  assert.equal(extractStatusCounts(manifest).Modified, 1);
  assert.equal(extractStatusCounts(manifest).TrimModified, 1);

  const onlyChanged = filterManifestFaces(manifest, {
    Added: true,
    Removed: true,
    Modified: true,
    TrimModified: true,
    Unchanged: false,
  });
  assert.equal(onlyChanged.length, 2);
  assert.equal(onlyChanged[0].partName, 'Shell_17');
  assert.deepEqual(
    onlyChanged.map((x) => x.face.face_id),
    ['f1', 'f2'],
  );
});
