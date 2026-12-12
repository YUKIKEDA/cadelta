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

function makeManifest(): DiffManifest {
  return {
    schema_version: '1.0.0',
    old_file: 'old.step',
    new_file: 'new.step',
    glb_file: 'diff_result.glb',
    edges_bin_file: 'edges.bin',
    edges_json_file: 'edges.json',
    tolerance: {
      linear_mm: 0.01,
      angular_deg: 0.5,
      relative_area: 0.001,
      max_match_distance_mm: 5.0,
    },
    scene_bbox: { min: [0, 0, 0], max: [100, 60, 22] },
    alignment: {
      applied: false,
      method: 'inertia_icp',
      initial_rmse_mm: 0,
      final_rmse_mm: 0,
      icp_iterations: 0,
    },
    summary: {
      total_parts: 2,
      unique_prototypes: 2,
      instance_cache_hits: 0,
      total_faces: 4,
      unchanged_faces: 1,
      trim_modified_faces: 1,
      modified_faces: 1,
      added_faces: 1,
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
      {
        part_id: 'DP1',
        part_name: '',
        old_node_name: '',
        new_node_name: 'new_P1',
        faces: [makeFace('f3', 'Added', 0, 4)],
      },
    ],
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

test('binarySearchFace returns null inside gaps between non-contiguous ranges', () => {
  const f0 = makeFace('f0', 'Added', 0, 2);
  const f1 = makeFace('f1', 'Removed', 5, 3);
  const ranges: FaceRangeEntry[] = [
    { face: f0, start: 0, end: 2 },
    { face: f1, start: 5, end: 8 },
  ];

  assert.equal(binarySearchFace(ranges, 1)?.face_id, 'f0');
  assert.equal(binarySearchFace(ranges, 2), null);
  assert.equal(binarySearchFace(ranges, 4), null);
  assert.equal(binarySearchFace(ranges, 5)?.face_id, 'f1');
  assert.equal(binarySearchFace(ranges, 7)?.face_id, 'f1');
  assert.equal(binarySearchFace(ranges, 8), null);
});

test('extractStatusCounts handles null manifest and populated summary', () => {
  assert.deepEqual(extractStatusCounts(null), {
    Added: 0,
    Removed: 0,
    Modified: 0,
    TrimModified: 0,
    Unchanged: 0,
  });

  const counts = extractStatusCounts(makeManifest());
  assert.equal(counts.Unchanged, 1);
  assert.equal(counts.TrimModified, 1);
  assert.equal(counts.Modified, 1);
  assert.equal(counts.Added, 1);
  assert.equal(counts.Removed, 0);
});

test('filterManifestFaces respects status toggles and falls back to part_id', () => {
  const manifest = makeManifest();
  const onlyChanged = filterManifestFaces(manifest, {
    Added: true,
    Removed: true,
    Modified: true,
    TrimModified: true,
    Unchanged: false,
  });

  assert.equal(onlyChanged.length, 3);
  assert.equal(onlyChanged[0].partName, 'Shell_17');
  assert.equal(onlyChanged[2].partName, 'DP1');
  assert.deepEqual(
    onlyChanged.map((x) => x.face.face_id),
    ['f1', 'f2', 'f3'],
  );
});

test('filterManifestFaces returns empty array for null manifest or all-off filter', () => {
  const allOff: Record<DiffStatus, boolean> = {
    Added: false,
    Removed: false,
    Modified: false,
    TrimModified: false,
    Unchanged: false,
  };
  assert.deepEqual(filterManifestFaces(null, allOff), []);
  assert.deepEqual(filterManifestFaces(makeManifest(), allOff), []);
});
