import type { EventEffectKind } from './types.ts';

// Keys come from the engine's static printed-card catalog, not translated rules
// or card names. Unknown effects remain neutral rather than showing a wrong icon.
export function eventPresentation(kind: EventEffectKind | string | null | undefined) {
  switch (kind) {
    case 'PiratesSpawnAndRaid': return { icon: 'ship', label: 'Pirates spawn', tone: 'sea' } as const;
    case 'BarbariansSpawn': return { icon: 'camp', label: 'Barbarians spawn', tone: 'barbarian' } as const;
    case 'BarbariansMove': return { icon: 'march', label: 'Barbarians move', tone: 'barbarian' } as const;
    case 'ExhaustedLand': return { icon: 'land', label: 'Exhausted land.', tone: 'land' } as const;
    case 'GoldDeposits': return { icon: 'gold', label: 'Gold deposits', tone: 'gold' } as const;
    default: return { icon: 'event', label: '', tone: 'neutral' } as const;
  }
}
