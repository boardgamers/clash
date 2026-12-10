import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import test from 'node:test';
import { layoutSvg, projectHex, validateLayouts } from './build-community-map-previews.mjs';

const layoutsPath =
  process.env.CLASH_MAP_LAYOUTS ?? new URL('../../docs/community-map-layouts.json', import.meta.url);
const canonicalAvailable = existsSync(layoutsPath);

// Unit tests remain runnable before the engine branch lands; never fabricate the
// real preview geometry. The integration test below reads the engine export.
const home = (seat, q = seat * 10) => ({
  type: 'home',
  seat,
  anchor: { q, r: 0 },
  index: seat + 1,
  rotation: 0,
  hexes: [
    { q, r: 0, terrain: 'Fertile', startingCity: true },
    { q: q - 1, r: 1, terrain: 'Mountain' },
    { q: q + 1, r: 0, terrain: 'Forest' },
    { q, r: 1, terrain: 'Barren' },
  ],
});
const fixture = () => ({
  coordinateSystem: 'axial-flat-top',
  layouts: ['Standard', 'CommunityV1'].flatMap((map) =>
    [2, 3, 4].map((players) => ({
      map,
      players,
      homeLayout: 'ClockwiseV1',
      regions: Array.from({ length: players }, (_, seat) => home(seat)),
    })),
  ),
});

test('flat-top axial projection preserves neighbor distances', () => {
  assert.deepEqual(projectHex({ q: 0, r: 0 }), { x: 0, y: 0 });
  for (const [q, r] of [
    [1, 0],
    [1, -1],
    [0, -1],
    [-1, 0],
    [-1, 1],
    [0, 1],
  ]) {
    const { x, y } = projectHex({ q, r });
    assert.ok(Math.abs(Math.hypot(x, y) - Math.sqrt(3)) < 1e-10);
  }
});

test('schema validation rejects duplicate hexes, hidden terrain, missing homes, and six-player substitutions', () => {
  assert.doesNotThrow(() => validateLayouts(fixture()));
  const duplicate = fixture();
  duplicate.layouts[0].regions.push(home(1, 0));
  assert.throws(() => validateLayouts(duplicate), /Duplicate/);
  const hidden = fixture();
  hidden.layouts[0].regions.push({ ...home(2), type: 'unexplored' });
  assert.throws(() => validateLayouts(hidden), /reveal randomized terrain/);
  const seats = fixture();
  seats.layouts[0].regions.pop();
  assert.throws(() => validateLayouts(seats), /Home seats/);
  const six = fixture();
  six.layouts[0].players = 6;
  assert.throws(() => validateLayouts(six), /2, 3, and 4/);
});

test('schematics are original vectors without external images, scripts, or game art', () => {
  const { svg, width, height } = layoutSvg(fixture().layouts[0]);
  assert.equal((svg.match(/<polygon /g) ?? []).length, 8);
  assert.match(svg, />H1</);
  assert.match(svg, />H2</);
  assert.match(svg, /civilization-specific starting regions/);
  assert.match(svg, /No balance or sanction claim/);
  assert.doesNotMatch(svg, /<image|<script|href=|url\(/);
  assert.ok(width <= 1200 && height <= 1200);
});

test('all six previews exactly cover canonical hexes and home seats', { skip: !canonicalAvailable }, () => {
  const data = validateLayouts(JSON.parse(readFileSync(layoutsPath, 'utf8')));
  for (const layout of data.layouts) {
    const { svg } = layoutSvg(layout);
    const actual = [...svg.matchAll(/data-hex="([^"]+)"/g)].map((match) => match[1]).sort();
    const expected = layout.regions.flatMap((region) => region.hexes.map(({ q, r }) => `${q},${r}`)).sort();
    assert.deepEqual(actual, expected);
    assert.equal((svg.match(/>H\d</g) ?? []).length, layout.players);
    assert.equal(
      (svg.match(/>\?</g) ?? []).length,
      layout.regions.filter((region) => region.type === 'unexplored').length * 4,
    );
    assert.equal((svg.match(/>Fertile</g) ?? []).length, layout.players);
    if (layout.map === 'CommunityV1')
      assert.equal(layout.regions.length - layout.players, { 2: 8, 3: 12, 4: 13 }[layout.players]);
    if (layout.map === 'Standard' && layout.players === 4)
      assert.equal(layout.regions.length - layout.players, 14);
  }
});
