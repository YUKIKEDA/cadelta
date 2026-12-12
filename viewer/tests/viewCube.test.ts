import assert from 'node:assert/strict';
import test from 'node:test';
import {
  buildViewCubeRegions,
  computeCameraPositionForDirection,
  easeOutCubic,
  interpolateCameraOrbit,
} from '../src/lib/viewCube.js';

test('buildViewCubeRegions produces exactly 6 faces, 12 edges, and 8 corners', () => {
  const regions = buildViewCubeRegions();
  assert.equal(regions.length, 26);

  const faces = regions.filter((r) => r.kind === 'face');
  const edges = regions.filter((r) => r.kind === 'edge');
  const corners = regions.filter((r) => r.kind === 'corner');
  assert.equal(faces.length, 6);
  assert.equal(edges.length, 12);
  assert.equal(corners.length, 8);

  const ids = new Set(regions.map((r) => r.id));
  assert.equal(ids.size, 26);
});

test('all ViewCube regions have unit directions and lie tightly inside [-0.5, 0.5]^3', () => {
  const regions = buildViewCubeRegions();
  for (const r of regions) {
    const norm = Math.hypot(r.direction[0], r.direction[1], r.direction[2]);
    assert.ok(Math.abs(norm - 1.0) < 1e-9, `direction not unit for ${r.id}`);
    assert.ok(r.label.length > 0, `empty label for ${r.id}`);

    for (let axis = 0; axis < 3; axis++) {
      assert.ok(r.size[axis] > 0, `non-positive size for ${r.id}`);
      const minBound = r.center[axis] - r.size[axis] / 2;
      const maxBound = r.center[axis] + r.size[axis] / 2;
      assert.ok(minBound >= -0.5 - 1e-9 && maxBound <= 0.5 + 1e-9, `out of unit cube: ${r.id}`);
    }
  }

  const front = regions.find((r) => r.signs[0] === 0 && r.signs[1] === -1 && r.signs[2] === 0);
  assert.equal(front?.label, '前');
  const iso = regions.find((r) => r.signs[0] === 1 && r.signs[1] === -1 && r.signs[2] === 1);
  assert.equal(iso?.label, '上-右-前');
});

test('computeCameraPositionForDirection preserves distance and avoids Z-up gimbal lock', () => {
  const target: [number, number, number] = [10, 20, 30];
  const dist = 200;

  const front = computeCameraPositionForDirection(target, [0, -1, 0], dist);
  assert.ok(Math.abs(front[0] - 10) < 1e-9);
  assert.ok(Math.abs(front[1] - (20 - dist)) < 1e-9);
  assert.ok(Math.abs(front[2] - 30) < 1e-9);

  // 真上 (0, 0, 1) は -Y へ微小傾斜しつつ距離 dist を厳密に保つ
  const top = computeCameraPositionForDirection(target, [0, 0, 1], dist);
  const topDist = Math.hypot(top[0] - target[0], top[1] - target[1], top[2] - target[2]);
  assert.ok(Math.abs(topDist - dist) < 1e-6);
  assert.ok(top[1] < target[1], 'top view must tilt slightly toward -Y for +X right');
  assert.ok(top[2] > target[2] + dist * 0.999);

  // 真下 (0, 0, -1) も同様にジンバルロック回避
  const bottom = computeCameraPositionForDirection(target, [0, 0, -1], dist);
  const botDist = Math.hypot(bottom[0] - target[0], bottom[1] - target[1], bottom[2] - target[2]);
  assert.ok(Math.abs(botDist - dist) < 1e-6);
  assert.ok(bottom[1] < target[1]);
  assert.ok(bottom[2] < target[2] - dist * 0.999);
});

test('interpolateCameraOrbit smoothly orbits 90deg and 180deg without collapsing through origin', () => {
  assert.equal(easeOutCubic(-0.2), 0);
  assert.equal(easeOutCubic(0), 0);
  assert.equal(easeOutCubic(1), 1);
  assert.equal(easeOutCubic(1.5), 1);
  assert.ok(easeOutCubic(0.5) > 0.5);

  const origin: [number, number, number] = [0, 0, 0];

  // 90° 回転（前 -> 右）の途中でも距離 100 を保つ
  const mid90 = interpolateCameraOrbit([0, -100, 0], [100, 0, 0], origin, origin, 0.5);
  const r90 = Math.hypot(mid90.position[0], mid90.position[1], mid90.position[2]);
  assert.ok(Math.abs(r90 - 100) < 1e-6);
  assert.ok(mid90.position[0] > 0 && mid90.position[1] < 0);

  // 180° 反転（前 -> 後）でも原点を通らず距離 100 の外周を回り込む
  const mid180 = interpolateCameraOrbit([0, -100, 0], [0, 100, 0], origin, origin, 0.35);
  const r180 = Math.hypot(mid180.position[0], mid180.position[1], mid180.position[2]);
  assert.ok(Math.abs(r180 - 100) < 1e-6);
  assert.ok(Math.abs(mid180.position[0]) > 10, 'must orbit around outside on 180deg flip');

  const end180 = interpolateCameraOrbit([0, -100, 0], [0, 100, 0], origin, origin, 1.0);
  assert.ok(Math.abs(end180.position[1] - 100) < 1e-6);
});
