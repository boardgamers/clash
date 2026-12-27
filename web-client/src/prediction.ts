/**
 * Local move prediction from the seat's player-filtered state.
 *
 * The browser only has a `stripSecret`ed game: hidden piles are in an
 * arbitrary order, the random stream is reset, unexplored tiles are blank,
 * opponents' hands and settings are masked and undo patches are removed.
 * A move is predicted only when its visible result does not depend on any of
 * that missing information. The server's state always remains authoritative.
 */
export interface PredictionEngine {
  tryMove(state: string, move: string, player: number): string;
  stripSecret(state: string, player?: number): string;
}

const HIDDEN_PILES = ['incidents_left', 'wonders_left', 'action_cards_left', 'objective_cards_left'] as const;
// Any concrete block works: exploring it must produce a different visible map.
const SAMPLE_BLOCK = ['Fertile', 'Forest', 'Mountain', 'Barren'];
// A different, valid u128 random state.
const SAMPLE_RNG = '170141183460469231731687303715884105727';

type Json = Record<string, any>;

/** Comparable public content of a player-filtered state. */
export function fingerprint(raw: string): string {
  const game = JSON.parse(raw) as Json;
  // Hidden pile order is reshuffled by every stripSecret; only sizes are public.
  for (const pile of HIDDEN_PILES) if (Array.isArray(game[pile])) game[pile] = game[pile].length;
  // CollectInfo.choices is a map of Rust HashSets, not ordered selections.
  // A follow-up such as Metallurgy keeps it in the event: Egypt's Flood Plains
  // can serialize [food, wood] or [wood, food] on otherwise identical runs.
  // Normalize only these sets; event order, selected collections, logs, etc.
  // remain significant, as do the resource amounts and options themselves.
  for (const event of game.events ?? []) {
    const choices = event.event_type?.Collect?.choices;
    for (const [position, options] of Object.entries(choices ?? {})) {
      if (Array.isArray(options)) {
        choices[position] = options.map(canonicalJson).sort().map(value => JSON.parse(value));
      }
    }
  }
  delete game.rng;
  delete game.seed;
  delete game.messages;
  return canonicalJson(game);
}

/** Stable map serialization; sequence order remains significant. */
export function canonicalJson(value: unknown): string {
  // Traverse once rather than allocating/sorting Object.entries for every
  // invocation of JSON.stringify's replacer (large histories dominate here).
  function ordered(item: any): any {
    if (Array.isArray(item)) return item.map(ordered);
    if (!item || typeof item !== 'object') return item;
    const result = Object.create(null);
    for (const key of Object.keys(item).sort()) result[key] = ordered(item[key]);
    return result;
  }
  return JSON.stringify(ordered(value));
}

/** The same public state with every kind of masked information resampled. */
export function resampleHidden(raw: string, seat: number): string {
  const game = JSON.parse(raw) as Json;
  for (const pile of HIDDEN_PILES) if (Array.isArray(game[pile])) game[pile] = [...game[pile]].reverse();
  game.rng = SAMPLE_RNG;
  for (const block of game.map?.unexplored_blocks ?? []) block.block = { terrain: SAMPLE_BLOCK };
  for (const player of game.players ?? []) if (player.id !== seat) player.settings = { skipRazeCity: true };
  return JSON.stringify(game);
}

/**
 * Moves whose outcome is decided by other players' secret choices, or that
 * reach rules evaluating masked cards, which the filtered state cannot even
 * run: combat (dice and opponents' tactics cards) and status-phase objective
 * completion (every player's objectives). Other end-of-age choices remain
 * eligible until execution actually reveals hidden information.
 */
function excluded(raw: string, move: unknown, seat: number) {
  const game = JSON.parse(raw) as Json;
  // Older hosts do not publish the stable history identity before the first move.
  if (!game.board_history?.id) return true;
  if ((game.events ?? []).some((event: Json) => event.event_type?.StatusPhase === 'CompleteObjectives'))
    return true;
  // Spy reveals another player's masked hand as its fee/target resolves.
  if ((game.events ?? []).some((event: Json) => {
    const type = event.event_type;
    return [7, 8].includes(type?.PayAction?.action?.ActionCard) ||
      [7, 8].includes(type?.ActionCard?.id);
  })) return true;
  if (typeof move !== 'object' || move === null) return false;
  // Cross-seat offers, card marks and live responses depend on the other seat's
  // private holdings. Always wait for the authoritative host snapshot.
  if ('Trade' in move) return true;
  // Ending a turn in the last round may start the status phase.
  if ((move as Json).Playing === 'EndTurn' && game.round >= 3) {
    const humanIds = game.players
      .filter((p: Json) => !['Barbarians', 'Pirates'].includes(p.civilization))
      .map((p: Json) => p.id as number);
    const teamsActive =
      game.options?.teams === true ||
      game.options?.teams === 'opposite' ||
      game.options?.teams === 'adjacent';
    const ring =
      teamsActive && humanIds.length === 4
        ? [0, 2, 1, 3]
        : teamsActive && humanIds.length === 6
          ? [0, 2, 4, 1, 3, 5]
          : humanIds;
    const pos = ring.indexOf(game.current_player_index);
    if (pos >= 0 && ring.length > 0) {
      let step = (pos + 1) % ring.length;
      for (
        let skipped = 0;
        skipped < ring.length &&
        ring[step] !== game.starting_player_index &&
        game.dropped_players?.includes(ring[step]);
        skipped++
      )
        step = (step + 1) % ring.length;
      if (ring[step] === game.starting_player_index) return true;
    }
  }
  if ('ChooseCivilization' in move || 'CalendarBury' in move) return true;
  if ((game.events ?? []).some((e: Json) => e.event_type?.CustomAction?.action?.action === 'Calendar') &&
      (move as Json).Response?.Payment?.some((p: Json) => Object.values(p).some(Boolean))) return true;
  // Calendar's tentative look does not change the authoritative RNG or pile.
  // Two samples can coincidentally reveal the same card, so always wait for the
  // owner-only server prompt rather than previewing the shuffled browser deck.
  if ((move as Json).Playing?.Custom?.action === 'Calendar') return true;
  const destination = (move as Json).Movement?.Move?.destination;
  if (!destination) return false;
  // Capturing undefended settlers or cities is deterministic and stays eligible.
  return (game.players ?? []).some(
    (player: Json) =>
      player.id !== seat &&
      // Explicit peaceful fleet boarding claims allied pirates without combat.
      // The engine still validates Pirate Allies, every assignment and capacity
      // in both hidden-state samples; other opponents remain excluded.
      !(player.civilization === 'Pirates' &&
        (move as Json).Movement?.Move?.boarding?.some((group: Json) => group.embark_pirate !== undefined)) &&
      player.units?.some((unit: Json) => unit.position === destination && unit.unit_type !== 'Settler'),
  );
}

export type Prediction = { raw: string; print: string } | { reason: 'hidden' | 'rejected' | 'unsupported' };

/**
 * Executes `move` twice: on the received state and on a copy whose hidden
 * piles, random stream, unexplored tiles and opponent settings differ. Only an
 * identical visible result is a prediction. Returns the predicted state in the
 * same filtered form the server sends.
 *
 * Engine traps (`WebAssembly.RuntimeError`) are rethrown: the caller must stop
 * predicting, because a trapped module should not be exercised further.
 */
export function predictMove(engine: PredictionEngine, raw: string, move: unknown, seat: number): Prediction {
  if (excluded(raw, move, seat)) return { reason: 'unsupported' };
  const serialized = JSON.stringify(move);
  let predicted: string;
  try {
    const result = engine.tryMove(raw, serialized, seat);
    const before = JSON.parse(raw) as Json, after = JSON.parse(result) as Json;
    // A filtered simulation cannot supply a first-turn/acquisition disclosure.
    // Wait for the host rather than briefly enabling Undo across that knowledge.
    const owner = after.players?.[seat];
    const turn = (after.log ?? []).flatMap((a: Json) => a.rounds ?? []).reduce((n: number, r: Json) => n + r.turns.length, 0);
    if (after.current_player_index === seat && after.state === 'Playing' && !(after.events?.length) &&
        owner?.civilization === 'Maya' && owner.advances?.includes('Astronomy') &&
        (after.calendar_knowledge?.player !== seat || after.calendar_knowledge?.turn !== turn)) {
      return { reason: 'hidden' };
    }
    // Never guess a roll or hidden draw, even if two sampled outcomes happen
    // to coincide. Check before stripSecret resets the random stream.
    if (before.rng !== after.rng ||
        (before.dice_roll_log?.length ?? 0) !== (after.dice_roll_log?.length ?? 0) ||
        HIDDEN_PILES.some(pile => (after[pile]?.length ?? 0) < (before[pile]?.length ?? 0))) {
      return { reason: 'hidden' };
    }
    predicted = engine.stripSecret(result, seat);
  } catch (error) {
    if (isTrap(error)) throw error;
    return { reason: 'rejected' };
  }
  let print: string;
  try {
    const sample = engine.stripSecret(engine.tryMove(resampleHidden(raw, seat), serialized, seat), seat);
    print = fingerprint(predicted);
    if (fingerprint(sample) !== print) return { reason: 'hidden' };
  } catch (error) {
    if (isTrap(error)) throw error;
    return { reason: 'hidden' };
  }
  return { raw: predicted, print };
}

export function isTrap(error: unknown) {
  return typeof WebAssembly !== 'undefined' && error instanceof WebAssembly.RuntimeError;
}

const lastTurn = (game: Json) => game.log?.at(-1)?.rounds?.at(-1)?.turns?.at(-1);

/**
 * Undo restores a previously received state, but the engine keeps the undone
 * action (without its results) in the log so it can be redone.
 */
export function predictUndo(previous: string, current: string): string | null {
  const before = JSON.parse(previous) as Json,
    after = JSON.parse(current) as Json;
  if (before.log_index !== after.log_index - 1) return null;
  // Native Undo keeps live trade metadata rather than restoring it from the
  // action's undo patch. Marks can change on either seat's turn without a log
  // action, and even mark-then-unmark advances the monotonic trade revision.
  // An older browser snapshot cannot safely reconstruct those edits (or the
  // ownership-based mark pruning done by the engine), so wait for the host.
  const tradeDefaults: Json = {
    trade_marks: [], trade_offers: [], next_trade_id: 0, trade_asks_this_turn: 0,
  };
  for (const [field, empty] of Object.entries(tradeDefaults)) {
    if (canonicalJson(before[field] ?? empty) !== canonicalJson(after[field] ?? empty)) return null;
    // Missing legacy fields and explicit empty fields mean the same thing,
    // but the native result retains the *current* serialization convention.
    if (after[field] !== undefined) before[field] = after[field];
    else delete before[field];
  }
  if (after.calendar_knowledge?.incident == null && after.calendar_knowledge &&
      before.calendar_knowledge?.incident == null) return null;
  const log = structuredClone(after.log);
  const actions = lastTurn({ log })?.actions;
  const undone = actions?.[after.log_index - 1];
  if (!undone) return null;
  delete undone.items;
  delete undone.log;
  delete undone.combat_stats;
  delete undone.undo;
  before.log = log;
  // Rule-version boundaries are excluded from native undo patches too. Keep
  // the current boundary when undoing the first action of an upgraded save.
  for (const field of [
    'asynchronous_combat_from',
    'finalized_combat_from',
    'routing_casualties_from',
    'china_cancellation_from',
    'immortals_payment_from',
    'great_architect_action_cost_from',
    'aggressor_eligibility_from',
    'provinces_from',
    'barbarian_movement_from',
    'barbarian_reinforcement_from',
    'wonderful_eligibility_from',
    'wonderful_instant_from',
    'final_objectives_from',
    'battle_objectives_from',
    'great_battle_retreat_from',
    'retreat_objectives_from',
    'roads_retreat_from',
    'ship_conversion_movement_from',
    'synergy_ship_construction_from',
    'pandemics_contributions_from',
    'legacy_obelisk_color_from',
    'warmonger_eligibility_from',
    'brutus_rules_from',
    'action_modifier_scope_from',
    'cultural_influence_validation_from',
    'trade_route_markets_from',
    'plague_rules_from',
    'great_person_discard_from',
    'draft_objective_from',
    'map_regions_from',
    'mausoleum_draws_from',
    'six_player_layout',
  ]) {
    if (after[field] !== undefined) before[field] = after[field];
    else delete before[field];
  }
  delete before.early_choice_update;
  // Calendar may let the triggering action be undone while sealing everything
  // before it, as if the owner had peeked first. Knowledge is not rewound.
  // Knowledge is monotonic; do not restore a replacement card from an older snapshot.
  if (after.calendar_knowledge) before.calendar_knowledge = { ...after.calendar_knowledge,
    incident: after.calendar_knowledge.incident ?? before.calendar_knowledge?.incident ?? null };
  before.undo_limit = Math.max(before.undo_limit ?? 0, after.undo_limit ?? 0);
  // Playback history is outside the undo patch: Undo only trims later frames.
  if (after.board_history) {
    const cursor = logLength(after) - 1;
    before.board_history = {
      ...after.board_history,
      ...(after.board_history.frames
        ? { frames: after.board_history.frames.filter((frame: Json) => frame.cursor <= cursor) }
        : {}),
      ...(after.board_history.deltas
        ? { deltas: after.board_history.deltas.filter((delta: Json) => delta.cursor <= cursor) }
        : {}),
    };
  } else delete before.board_history;
  return JSON.stringify(before);
}

/** The engine's linear action log length, which is also the playback cursor. */
function logLength(game: Json) {
  const turns = (game.log ?? []).flatMap((age: Json) => age.rounds.flatMap((round: Json) => round.turns));
  return turns.reduce(
    (sum: number, turn: Json, i: number) =>
      sum +
      (i + 1 === turns.length
        ? Math.min(game.log_index, turn.actions?.length ?? 0)
        : (turn.actions?.length ?? 0)),
    0,
  );
}
