import type { JournalEntry } from './types.ts';

export interface JournalActionBlock {
  id: string;
  age: number;
  round: number;
  group?: JournalEntry['actionGroup'];
  entries: JournalEntry[];
}

const INFLUENCE_OPTION_RE =
  /^(?:rolls|Rolled) a (.+?) and now has the option to pay (.+?) to increase the dice roll and proceed with the cultural influence$/;
const INFLUENCE_NO_BOOST_RE =
  /^(?:rolls|Rolled) a (.+?) and does not have enough resources to increase the roll$/;
const INFLUENCE_SUCCEEDED_RE = /^Cultural influence succeeded \(rolls (.+?)\)$/;
const INFLUENCE_FAILED_RE = /^Cultural influence failed \(rolls (.+?)\)$/;
const STEEL_CANT_AFFORD_RE = /^Steel Weapons not used: cannot afford (.+)$/;
const HUSBANDRY_RANGE_RE = /^Can collect 2 resources from 2 land spaces away$/;
const DIPLOMACY_SURPRISE_RE = /^Diplomatic relations with (.+?) ended with a surprise attack\.$/;
const CAN_RETREAT_RE = /^.+ can retreat$/;
const INFLUENCE_TITLE_RE = /^(?:cultural influence|influence culture)$/i;
const CONSTRUCT_TITLE_RE = /^construct(?: building)?$/i;

export function isSameActionTitle(entry: JournalEntry, group: JournalEntry['actionGroup']): boolean {
  if (!group?.label || entry.event || entry.combat) return false;
  const bare = entry.title.replace(/^Action card · /i, '').toLowerCase();
  const label = group.label.toLowerCase();
  if (bare === label) return true;
  if (INFLUENCE_TITLE_RE.test(label) && INFLUENCE_TITLE_RE.test(bare)) return true;
  if (CONSTRUCT_TITLE_RE.test(label) && CONSTRUCT_TITLE_RE.test(bare)) return true;
  return false;
}

function condenseNote(title: string, note: string): string {
  const succeeded = note.match(INFLUENCE_SUCCEEDED_RE);
  if (succeeded) return `Rolled ${succeeded[1]}: succeeded`;
  const failed = note.match(INFLUENCE_FAILED_RE);
  if (failed) return `Rolled ${failed[1]}: failed`;
  const noBoost = note.match(INFLUENCE_NO_BOOST_RE);
  if (noBoost) return `Rolled ${noBoost[1]}: failed (cannot boost)`;
  const option = note.match(INFLUENCE_OPTION_RE);
  if (option) return `Rolled ${option[1]}: can boost for ${option[2]}`;
  if (title === 'Steel Weapons') {
    if (note === 'Declined to use Steel Weapons') return 'Declined';
    const cantAfford = note.match(STEEL_CANT_AFFORD_RE);
    if (cantAfford) return `Cannot afford ${cantAfford[1]}`;
  }
  if (title === 'Husbandry' && HUSBANDRY_RANGE_RE.test(note)) {
    return 'Up to 2 spaces away';
  }
  const surprise = note.match(DIPLOMACY_SURPRISE_RE);
  if (surprise) return `Surprise attack ended diplomacy with ${surprise[1]}`;
  return note;
}

function isPlainRow(entry: JournalEntry): boolean {
  return !entry.combat && !entry.event;
}

function compactBlockEntries(rawEntries: JournalEntry[], group?: JournalEntry['actionGroup']): JournalEntry[] {
  const entries = rawEntries.map((entry) => ({
    ...entry,
    tokens: [...entry.tokens],
    notes: [...entry.notes],
  }));

  // 1. Merge paired prompt + decision rows (Cultural Influence roll+boost, Retreat prompt+choice).
  const paired: JournalEntry[] = [];
  for (let i = 0; i < entries.length; i += 1) {
    const entry = entries[i];
    const next = entries[i + 1];
    const optIndex = entry.notes.findIndex((n) => INFLUENCE_OPTION_RE.test(n));
    if (
      optIndex >= 0 &&
      next &&
      next.player === entry.player &&
      isPlainRow(next) &&
      next.notes.length === 1
    ) {
      const match = entry.notes[optIndex].match(INFLUENCE_OPTION_RE)!;
      if (next.notes[0] === 'Declined to pay to increase the dice roll') {
        entry.notes[optIndex] = `Rolled ${match[1]}: failed (declined ${match[2]} boost)`;
        entry.tokens.push(...next.tokens);
        paired.push(entry);
        i += 1;
        continue;
      }
      if (next.notes[0] === 'pays to increase the dice roll') {
        entry.notes[optIndex] = `Rolled ${match[1]}: boosted`;
        entry.tokens.push(...next.tokens);
        paired.push(entry);
        i += 1;
        continue;
      }
    }
    if (
      entry.title === 'Retreat' &&
      entry.tokens.length === 0 &&
      entry.notes.length === 1 &&
      CAN_RETREAT_RE.test(entry.notes[0]) &&
      next &&
      next.player === entry.player &&
      next.title === 'Retreat'
    ) {
      // The following Retreat decision already tells the reader they had the option and what they chose.
      continue;
    }
    paired.push(entry);
  }

  // 2. Condense remaining verbose engine prose while keeping every game fact.
  for (const entry of paired) {
    entry.notes = entry.notes.map((n) => condenseNote(entry.title, n));
  }

  // 3. Fold deferred main-action completion rows back into the opening main-action row
  //    when only passive same-actor bonus rows sit between them (e.g. Construct + Innovator + Gain,
  //    Action card + Philosophy bonus + +1 Philosophy, Advance + Math/Engineering + +1 Engineering).
  const consolidated: JournalEntry[] = [];
  for (const entry of paired) {
    const canFoldIntoEarlier =
      !!group &&
      isPlainRow(entry) &&
      entry.player !== undefined &&
      entry.player === group.player &&
      isSameActionTitle(entry, group) &&
      entry.title !== 'Move';
    if (canFoldIntoEarlier && consolidated.length >= 2) {
      let openerIndex = -1;
      for (let j = consolidated.length - 1; j >= 0; j -= 1) {
        const candidate = consolidated[j];
        if (
          isPlainRow(candidate) &&
          candidate.player === entry.player &&
          candidate.title === entry.title &&
          candidate.notes.length <= 1
        ) {
          openerIndex = j;
          break;
        }
        // Only bridge over passive same-actor bonus/discount rows (never combat, events, or other players).
        const passiveBonus =
          isPlainRow(candidate) &&
          candidate.player === entry.player &&
          !isSameActionTitle(candidate, group) &&
          candidate.notes.length <= 1;
        if (!passiveBonus) break;
      }
      if (openerIndex >= 0 && openerIndex < consolidated.length - 1) {
        consolidated[openerIndex].tokens.push(...entry.tokens);
        consolidated[openerIndex].notes.push(...entry.notes);
        continue;
      }
    }
    consolidated.push(entry);
  }

  // 4. Fold adjacent same-actor rows inside a block (consecutive Move steps, Bartering discard+gold,
  //    Legendary Explorer action+token, Cultural Influence attempt+roll).
  const folded: JournalEntry[] = [];
  for (const entry of consolidated) {
    const prev = folded.at(-1);
    const sameActor =
      !!group &&
      prev &&
      prev.player !== undefined &&
      prev.player === entry.player &&
      isPlainRow(prev) &&
      isPlainRow(entry);
    const sameTitleAdjacent =
      sameActor &&
      prev.title === entry.title &&
      (prev.title === 'Move' || prev.notes.length === 0 || entry.notes.length === 0);
    const influenceRollFollowup =
      sameActor &&
      group.label === 'Cultural influence' &&
      entry.title === 'Influence Culture' &&
      entry.tokens.length === 0 &&
      prev.notes.some((n) => /^Influence /.test(n));
    if (sameTitleAdjacent || influenceRollFollowup) {
      prev.tokens.push(...entry.tokens);
      prev.notes.push(...entry.notes);
      continue;
    }
    folded.push(entry);
  }

  return folded;
}

/**
 * Group chronological journal entries into action blocks and return them
 * newest-first (latest round and latest action at the top) while keeping
 * steps *within* each action in natural top-to-bottom chronological order.
 */
export function journalBlocks(chronological: JournalEntry[]): JournalActionBlock[] {
  const blocks: JournalActionBlock[] = [];
  for (const entry of chronological) {
    const last = blocks.at(-1);
    if (
      entry.actionGroup &&
      last?.group &&
      last.group.id === entry.actionGroup.id &&
      last.age === entry.age &&
      last.round === entry.round
    ) {
      last.entries.push(entry);
    } else {
      blocks.push({
        id: entry.actionGroup ? `block-${entry.actionGroup.id}` : `entry-${entry.id}`,
        age: entry.age,
        round: entry.round,
        group: entry.actionGroup,
        entries: [entry],
      });
    }
  }
  return blocks
    .map((block) => ({
      ...block,
      entries: compactBlockEntries(block.entries, block.group),
    }))
    .reverse();
}
