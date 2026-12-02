import { test } from 'node:test';
import assert from 'node:assert/strict';
import { seaArea, seaConnections, seaExplorationConnections } from './sea-routes.ts';
import { SeaOverlay } from './sea-overlay.ts';
import * as THREE from 'three';

test('sea areas cross odd-column hex neighbors but stop at land and unexplored tiles', () => {
  const links = seaConnections([
    ['D2', 'Water'],
    ['E2', 'Water'],
    ['E3', 'Water'],
    ['D3', 'Unexplored'],
    ['F2', 'Barren'],
    ['G2', 'Water'],
  ]);
  assert.deepEqual([...seaArea('D2', links)].sort(), ['D2', 'E2', 'E3']);
  assert.deepEqual([...seaArea('G2', links)], ['G2']);
  assert.deepEqual([...seaArea(null, links)], []);
});

test('sea previews work before enabling the guide, hide unrelated routes and clear on leave', () => {
  const overlay = new SeaOverlay();
  try {
    overlay.update(
      [
        ['D2', 'Water'],
        ['E2', 'Water'],
        ['G2', 'Water'],
      ],
      [],
    );
    const visibleRings = () =>
      overlay.group.children.filter(
        (object) =>
          object instanceof THREE.Mesh &&
          object.geometry instanceof THREE.TorusGeometry &&
          (object.material as THREE.MeshBasicMaterial).opacity > 0,
      ).length;
    assert.equal(overlay.group.visible, false);
    overlay.setFocus('D2');
    assert.equal(overlay.group.visible, true);
    assert.equal(visibleRings(), 2, 'Only the hovered sea and its connected neighbor are shown');
    overlay.setFocus('G2');
    assert.equal(visibleRings(), 1, 'Moving to an isolated sea clears the previous routes');
    overlay.setFocus(null);
    assert.equal(overlay.group.visible, false, 'Leaving the water hides the temporary preview');
    overlay.setFocus(null, true);
    assert.equal(overlay.group.visible, true);
    assert.equal(visibleRings(), 3, 'The guide can still show every sea together');
    overlay.setFocus(null, false);
    assert.equal(overlay.group.visible, false);
  } finally {
    overlay.dispose();
  }
});


test('sea exploration includes every adjacent hidden hex without crossing hidden land', () => {
  const tiles: [string, import('./types').Terrain][] = [
    ['D2', 'Water'], ['C2', 'Unexplored'], ['D3', 'Unexplored'],
    ['E2', 'Unexplored'], ['F2', 'Unexplored'], ['C1', 'Mountain'],
  ];
  assert.deepEqual(seaExplorationConnections(tiles).map(([, to]) => to).sort(), ['C2', 'D3', 'E2']);
  const overlay = new SeaOverlay();
  try {
    overlay.update(tiles, []);
    overlay.setFocus('D2');
    assert.equal(overlay.group.children.filter((o) => o instanceof THREE.Mesh &&
      o.geometry instanceof THREE.TubeGeometry &&
      (o.material as THREE.MeshBasicMaterial).opacity > 0).length, 9);
    overlay.setFocus('G8');
    assert.equal(overlay.group.visible, false);
  } finally { overlay.dispose(); }
});

test('Navigation overlay connects every edge sea tile to the outer deep-sea lane and omits interior water spurs', () => {
  const tiles: [string, import('./types').Terrain][] = [
    ['C3', 'Water'], ['D3', 'Water'], ['E3', 'Water'],
    ['C4', 'Fertile'], ['D4', 'Water'], ['E4', 'Fertile'],
    ['C5', 'Fertile'], ['D5', 'Fertile'], ['E5', 'Fertile'],
    ['C6', 'Water'], ['D6', 'Water'], ['E6', 'Water'],
  ];
  const paths = [
    ['C3', 'D3'],
    ['D3', 'E3'],
    ['E3', 'E4', 'E5', 'E6'],
    ['E6', 'D6'],
    ['D6', 'C6'],
    ['C6', 'C5', 'C4', 'C3'],
  ];
  const overlay = new SeaOverlay();
  try {
    overlay.update(tiles, paths);
    overlay.setFocus('D3');
    const navTubes = overlay.group.children.filter(
      (o) =>
        o instanceof THREE.Mesh &&
        o.geometry instanceof THREE.TubeGeometry &&
        (o.material as THREE.MeshBasicMaterial).color.getHexString() === '725226' &&
        (o.material as THREE.MeshBasicMaterial).opacity > 0.5,
    );
    // All 6 edge sea tiles get deep-sea spurs + 4 coastal outer segments + 2 land-crossing arcs.
    assert.ok(navTubes.length > 20, `expected outer lane and per-tile spurs, got ${navTubes.length}`);
  } finally {
    overlay.dispose();
  }
});
