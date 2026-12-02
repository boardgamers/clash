import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  allExplorerTokens,
  belovedSummary,
  cityBelovedProtection,
  cityDruidicMarker,
  druidicSummary,
  explorerTokensAt,
  explorerTokenSummary,
} from './map-tokens.ts';

const egypt = {
  id: 0,
  civilization: 'Egypt',
  custom_data: {
    'Beloved:C3': { Number: 2 },
    'Beloved:F3': { Number: 0 },
  },
};
const vikings = {
  id: 1,
  civilization: 'Vikings',
  custom_data: {
    explorer: { Positions: ['G4', 'G6', 'G4'] },
  },
};
const celts: { id: number; civilization: string; custom_data?: Record<string, { Number?: number; Positions?: string[] }> } = {
  id: 2,
  civilization: 'Celts',
};
const barbarians = { id: 3, civilization: 'Barbarians' };
const players = [egypt, vikings, celts, barbarians];

test('cityBelovedProtection reads positive Beloved token counts and ignores zero or missing entries', () => {
  assert.equal(cityBelovedProtection(egypt, 'C3'), 2);
  assert.equal(cityBelovedProtection(egypt, 'F3'), 0);
  assert.equal(cityBelovedProtection(egypt, 'D4'), 0);
  assert.equal(cityBelovedProtection(celts, 'C3'), 0);
  assert.equal(cityBelovedProtection(undefined, 'C3'), 0);
});

test('cityDruidicMarker resolves Druidic Influence marker owners safely', () => {
  assert.deepEqual(cityDruidicMarker({ influence_marker: 2 }, players), {
    owner: 2,
    civilization: 'Celts',
  });
  assert.equal(cityDruidicMarker({ influence_marker: 99 }, players), null);
  assert.equal(cityDruidicMarker({}, players), null);
  assert.equal(cityDruidicMarker(undefined, players), null);
});

test('allExplorerTokens and explorerTokensAt collect deduplicated explorer token positions', () => {
  assert.deepEqual(allExplorerTokens(players), [
    { position: 'G4', owner: 1, civilization: 'Vikings' },
    { position: 'G6', owner: 1, civilization: 'Vikings' },
  ]);
  assert.deepEqual(explorerTokensAt(players, 'G4'), [{ owner: 1, civilization: 'Vikings' }]);
  assert.deepEqual(explorerTokensAt(players, 'G5'), []);
});

test('summary helpers format accessible labels cleanly', () => {
  assert.equal(belovedSummary(0), '');
  assert.equal(belovedSummary(2), 'Beloved · 2 culture to attack');
  assert.equal(druidicSummary(null), '');
  assert.equal(druidicSummary({ civilization: 'Celts' }), 'Celts · Druidic Influence');
  assert.equal(explorerTokenSummary([]), '');
  assert.equal(explorerTokenSummary([{ civilization: 'Vikings' }]), 'Vikings · Explorer Token');
});
