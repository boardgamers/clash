# Desktop planning and comparison preview

Viewer 0.2.9 enables the approved desktop layout in the normal viewer at widths
of 1200px and above. Mobile and tutorial layouts remain unchanged. The separate
comparison host below is development-only and never connects to live games.

## Open it

With dependencies and the WASM bridge installed as described in the README:

```sh
cd web-client
npm run dev -- --port 8657
```

Open <http://127.0.0.1:8657/desktop-planning-preview.html>.

- **Classic / Prototype** compares layouts without resetting the local game.
- **View as** switches between Rome, Greece and a spectator. Each switch creates
  a fresh viewer and loads only that seat's filtered snapshot.
- **Dark theme / Light theme** tests both themes.
- **Reset demo** restores the disposable starting position.
- **Local moves** counts accepted engine commands. Browsing, hovering, pinning,
  selecting an advance and filtering do not send moves. An explicit Play may
  include the existing controller's automatic quoted-payment continuation, so
  one click can account for more than one command.

The host creates a two-player game in memory and seeds the active player's hand,
resources and research for inspection. Subsequent actions use the real engine
and production controller. It does not connect to BGS or persist/change live
games. Reloading discards this local game. Audio is disabled initially.

## Layout

At widths **1200px and above**, the desktop layout provides:

- The original research components in an almost full-window dialog (12px outer
  margin), with slightly tighter spacing. Full summaries, costs, bonuses, prerequisite/civilization links,
  government rules and alternative research offers are preserved. No simplified
  cards or line clamping; the original filters and confirmation flow are reused.
- One centered row of action, objective and wonder cards, each with a type icon.
  The hand has no bar background, heading or duplicate Advances shortcut.
  It uses the gap between the left city/hex controls and right map controls.
  Cards stay 180px wide and overlap as needed; the hovered/focused card is raised.
  If controls leave too little room, the hand lifts above them instead.
  Action cards show their resource fees (including culture) and action cost.
- Hover or keyboard focus previews a card directly above its chip; click/Enter
  pins it; Escape or Close dismisses it. A hoverable gap lets the pointer move
  into the preview without dismissing it. **Only the explicit Play button submits
  the card's action.** Objective previews link to the normal objective dialog.
  Wonders reuse the existing WonderCard component and link to the normal Wonders
  dialog for city selection/construction. Base wonder costs are never submitted
  as final quoted payments.
- Neither expanded nor collapsed hands reserve a bottom bar. Collapsing leaves
  just a small floating expand button. The hand is hidden for spectators, replay,
  public inspection and civilization setup; pins do not survive seat changes.

Below 1200px, the original hand dialogs and research layout remain. Pending/free
research choices and early queued choices also retain the existing research flow.
No decorative card redesign is included.

The research dialog uses additional desktop width to show more columns, but
fitting every advance at once is not a requirement. Internal scrolling is
preferred over truncating information or shrinking text.

## Checks

Against the running development server:

```sh
node scripts/desktop-planning-smoke.mjs
```

Optional environment variables:

- `CLASH_PROTOTYPE_URL`: alternate preview URL.
- `CLASH_PROTOTYPE_SCREENSHOTS`: screenshot path prefix (directory must exist).

The smoke covers original research content/unclipped summaries, the unified hand
and culture costs, fixed-width overlap between map controls, compact collapse,
pointer travel into every card preview, focus/pin/Escape, objective progress,
wonder previews and navigation, full-window dialog sizing, locked inspection, filtering, real
research and card play, dark theme, seat/spectator privacy, Classic comparison
and 390px mobile fallback.

Also run `npm run check`, `npm run test:vitest`, `npm run build`, and the existing
research/card tests before changing the implementation.

## Production coverage

The production viewer enables this layout; the Classic comparison remains
available only in the local host. New hand labels are included in all 17 locale
catalogs. The local host toolbar intentionally stays untranslated.

`node scripts/desktop-hand-smoke.mjs` exercises the actual production IIFE without
a dev server, including desktop/mobile layouts, private hands, wonder navigation,
large-hand scrolling and research content. CI runs it in the cards-ships shard.
The ordinary research/payment/construction components remain authoritative;
this release does not change engine rules or saved games.
