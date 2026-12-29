# Clash of Cultures — web viewer

Playtest interface built with Svelte/TypeScript and a Three.js board. The Rust engine remains the rule authority.

## Run locally

Requirements: Node 24+, Rust with `wasm32-unknown-unknown`, and `wasm-bindgen-cli` matching Cargo.lock (currently 0.2.100).

```sh
cd web-client
npm ci
npm run build:bridge
npm run dev
```

Open http://127.0.0.1:8643. The preview binds to loopback and saves its disposable game under `.engine/preview-state.json`. **New game** resets that game and its local chat. Set `CLASH_PREVIEW_SAVE` to use a separate local fixture save. Hotseat follows the active player; the player selector also supports fixed seats and spectators.

The local preview does not modify production games, catalog records, or chat rooms.

## Desktop planning

At widths of 1200px and above, the normal viewer includes a transparent, centered
hand of action, objective and wonder cards, hover/focus previews, and a wider
research dialog using the original detailed components. Mobile and tutorial
layouts are unchanged.

Open `/desktop-planning-preview.html` to compare Classic/Prototype layouts on an
isolated in-memory game. See [controls and checks](docs/desktop-planning-prototype.md).
The comparison toolbar is development-only; normal hand labels are localized.

## Off-turn action queues

After an opponent captures your city, its owner can plan while you place the replacement settler. Technology Trade also lets its owner plan while the recipient chooses their advance. Era of Stability permits planning while opponents choose their mood/culture token rewards, after the owner's own reward and exhausted-land choice have resolved. Queues persist across opponents' reward choices; they do not bypass mood-loss events. Normal controls show the projected board; Undo removes the latest queued action with its payment responses. Wait for choice pauses planning. End turn may be queued last.

Queues are private, stored in the game, and validated by the server. After the earlier response and any nested choices finish, valid queued actions execute in order even if the planning player is offline. Hidden draws, dice, battles and actions requiring another player cannot be queued. An invalid replay stops and reports an error.

Open `/async-preview.html` on the local dev server to test both scenarios with the production controller and engine, switching seats in the test toolbar. Reloading this isolated fixture resets it.

## Implemented controls

- Procedural 3D terrain, cities, settlers, tile selection, orbit/zoom, and a top-down view.
- Named resources, storage limits, action count, city mood, and a short field guide. Select a civilization to see all six victory-point categories from the Rust scoring rules, with a link to its BGS player profile.
- Private wonder hand with card effects, base costs, required research, and building/ownership points. New wonder and objective draws show a dismissible animated card and a sound cue; loading, changing seats, duplicate states, and undo do not replay old draws. Reduced-motion settings suppress the reveal animation.
- City docks show activation counts. Collection and city management show activation availability and the exact next mood, with capacity and angry-city warnings before confirmation.
- Private objective hand with live resource/research/city/unit progress counters from the scoring rules, distinct objective pictograms, resource icons, and concise completion timing (End of age / During play, with explanatory tooltips), read from the Rust definitions. When the engine offers an eligible objective, the player can claim points or keep the card directly in the action panel.
- Collect resources: Rust supplies legal tiles, resource alternatives, capacity, total gain, waste, and an activation warning. Confirming submits the original Rust action format.
- Research: a searchable tree with pictograms, short effect summaries, prerequisite branches, costs, bonuses, and unlocked buildings. Rust supplies the graph, full rules, payments, and action payloads; selecting an advance opens its full rule text before confirmation.
- End turn, undo and redo, with state and journal reconciliation. Redo appears while an undone action is still available.
- Moves whose result is public show immediately: the bundled engine runs them on the seat's filtered state, and only if a copy with resampled hidden piles, dice, unexplored tiles and opponent settings gives the same visible result. Later moves queue and are sent in order. A matching server state changes nothing on screen; a different one replaces the prediction, and a rejection rolls back. Exploration, card draws, battles, the status phase and a save's first recorded move wait for the server with a pending indicator. Tutorials never predict.
- City management: buildings and Port placement, combined recruitment including leaders, supply replacements, and multi-city happiness with legal free-action variants. Payments and legal actions come from Rust; repeat activations warn about mood loss. Size and mood use accessible pictograms. The original capital is identified from the map setup, never city ordering, with a small gold crown on its model.
- Unit selection highlights eligible hexes and opens a shared picker with enlarged portraits of the actual board models. Location tabs, selected counts and passenger labels work for event casualties and movement; selecting passengers clears their carrier, and deselecting all units keeps the hex open. Decision confirmation stays visible on phones; city/player strips make room during map interaction.
- Group movement for settlers, armies, and fleets: legal destinations, attacks, embarkation by carrier, disembarkation, Navigation, movement completion, and founding cities. Destination and collection options highlight their map tiles on hover or keyboard focus. Exploration uses the engine’s forced placements or offers both legal orientations with miniature maps and a board preview before confirmation. Clicking another hex with your units that is not a destination for the current group selects that hex’s units instead. Moves require confirmation after choosing a destination.
- Action cards (civil effects and tactics descriptions), wonder construction, cultural influence (a dedicated map mode: eligible targets and source cities are highlighted, and clicking a city or building chooses it before the cost/roll summary), and available civilization/research/wonder abilities. Free collection and happiness variants use the original engine action type.
- Every persistent request variant has controls: adjustable payments, resource rewards, advances, players, positions, unit types/groups, structures, hand cards, government changes, yes/no, and exploration. Selection previews check membership, counts, special restrictions, and payment validity without executing a move. Combat casualties/tactics, incidents, and end-of-age decisions use these same controls. Civilization selection is also available. The civilization setup dropdown offers **Choose 1 of 2**, **Choose 1 of 3**, and **Choose 1 of 4**, dealing non-overlapping offers. With 15 civilizations, 2–3 players may use any draft size, 4 players may choose two or three, and 6 players may choose two. BGS defaults to three choices when supported and two for six players; Random remains available. All players choose privately at the same time; locks survive reconnects. Civilizations reveal together and the map, starting cards and cities are created only after everyone has locked in.
- Tile, unit and structure decisions (e.g. Heavy Earthquake) are selected directly on the board: clicking a unit or building model chooses exactly that piece, a hex with a single eligible piece is chosen by clicking it, and otherwise the hex opens its portraits or structure list. Selected buildings are marked on the 3D map. Every choice requires confirmation. Mobile decision panels and reference dialogs use compact spacing while keeping rules expandable.
- Civilization emblems, seals and accents distinguish players against neutral light or dark panels.
- All 15 playable civilizations have architecture, ships, clothing and military equipment variants shared by the board and unit portraits. Roofs, temple profiles, hulls, sails, shields and headwear vary while building functions, civilian/military silhouettes and ownership colors stay consistent. Culturally influenced buildings retain the city’s architecture and show their owner on the foundation. Models are generated locally without extra asset downloads.
- BGS registration/lifecycle, player/spectator handling, theme, avatars, and the shared chat controller/panel. Chat sends, failed-send drafts, updates/deletions, mentions, read reports, editing and translation handlers are supplied by the protocol package; the host decides which features are enabled.
- Journal entries use high-contrast text and action and resource pictograms. Setup is summarized as civilization and original starting tile. Text equivalents are published with `replaceLog` so undo cannot leave stale entries.
- Full-width board with floating action controls and dismissible journal/chat panels. The layout stays within the viewport on desktop and mobile; panels scroll internally. City/action controls are keyboard accessible, and the board renders only when changed.
- Small, persistent face icons show each city’s mood on the map; smile, straight mouth, and frown distinguish all three moods without relying on color. They stay visible while choosing units for incidents, card effects and casualties (without intercepting unit picks), and Strategy view shows the same faces in its city summaries. City names and mood text appear on hover or keyboard focus. Map targets highlight on hover; cursors distinguish selection, unavailable targets, and camera dragging. City and unit models are selectable directly. Dragging or pinching cannot accidentally select a tile, and Escape closes floating action, journal, and chat panels.
- The ship map control traces connected seas and Navigation shortcuts along the edge; it is a reading aid, separate from engine-validated movement destinations.
- Quiet, throttled tile/control hover sounds, card-draw cues, and synthesized confirmed-action sounds follow BGS's global `sound` preference. Muting stops active and scheduled notes immediately; sound starts only after interaction, and loading or reconnecting does not play past actions.
- BGS's global `colorBlind` preference adds matching ownership symbols to player cards, city flags, and unit groups, with a distinct player palette. Resources keep their icons and labels; terrain keeps its physical shapes.
- Sound and colorblind toggle buttons sit beside Journal and Chat on desktop and write to BGS's global preferences. The Strategy button switches between 3D and Strategy, saves `mapView` (`3d` or `strategy`) with BGS's `updatePreference` command, and restores it from incoming preferences. Legacy `2d` preferences open Strategy. The Strategy view pans without tilting and keeps your original home side at the bottom, including in replay. Spectators retain the standard orientation. Exhausted tiles have hatching and an explicit badge showing their original terrain in both map views. Player cards stay visible during desktop tile inspection; mobile hides them to leave room for the map. Fullscreen replaces the camera-reset button where the browser supports it; optional unit badges remain in BGS preferences. The standalone preview emulates persistence locally for these same settings.
- Journal entries use civilization emblems and names, signed icon deltas for costs/gains, grouped age/round headings, and a combined research/card-draw entry. Unknown rule details remain visible, and the BGS text journal gets the same faction-based summaries.
- How to Play uses readable, theme-aware text and icons.
- Hover or keyboard-focus journal coordinates to highlight their map tile. Click to center the camera and pin the location without selecting a game action; interacting with the map or pressing Escape clears the marker.

The preview host uses a real iframe and `postMessage` to exchange BGS events. Its chat is local test data, not a connection to a live BGS room. Production BGS integration still needs a staging playtest.

## Build and verify

```sh
npm run check
npm test
npm run build
# From repository root:
cargo test -p server --lib web_view
```

After building, `http://127.0.0.1:8643/?built` loads the production IIFE bundle inside the preview host.

`dist/viewer.js` contains the interface and styles. Upload `dist/server_bg.wasm` beside it for the Rust bridge. It exports `window.clash3d.launch(selector)` and uses string state/move payloads, matching the existing engine. Publish the complete `dist/` asset tree, including separate locale catalogs, tutorial positions and script fonts. Configure `topLevelVariable: "clash3d"`, `fullScreen: true`, `chat: true`, and `replayable: true`. No extra runtime scripts or stylesheets are needed. Latin fonts load from Google Fonts, with system fallbacks. Hindi, Persian, Korean and Traditional Chinese use bundled Noto subsets, downloaded only when their script is used.

## Publish to BGS

After building and verifying, use the admin API token from `BGS_ADMIN_TOKEN` or `~/.bgs`:

```sh
npm run publish:bgs -- --version=1 --dry-run
npm run publish:bgs -- --version=1
```

The script uploads the viewer, verifies the hosted bytes, then updates the version's viewer configuration and preference declarations from `bgs-preferences.json` and civilization setup choices from `bgs-civilization-option.json`, and game length choices from `bgs-length-option.json`. The shared `sound` and `colorBlind` declarations expose BGS's global controls; `mapView` is saved per user for Clash. Obsolete scale, zoom, and color-profile controls are replaced. The script preserves the engine (unless passed `--engine=/path/to/package.tgz`), visibility, and unrelated preference declarations, checks for concurrent changes, and saves the previous version document under `.engine/releases/` for rollback. Publishing is separate from pushing Git commits. The GitHub workflow builds and tests the viewer and retains the bundle as an artifact; it does not publish automatically.

## Remaining playtest work

Automated scenarios cover a complete six-age sequence, mixed rewards, government changes, combat casualties/tactics, wonder construction, action cards, influence, civilization abilities, army/fleet movement and transport, leaders/replacements, and free/multi-city actions. This is playtest coverage, not an exhaustive check of every civilization/card interaction. Ordinary research, construction and recruitment still choose the engine's first valid resource payment; explicit payment requests allow resource adjustments. Models for buildings and units are preliminary. Replay shows the most recent 192 recorded public board positions. Existing saves start recording on their next action; earlier positions are unavailable. Catch-up opens unseen opponent actions with Back/Next, 2.5-second autoplay (longer for battles), a saved per-player autoplay preference, and Skip. The Last turn shortcut opens the latest opponent turn paused; both modes stay open at completion and replay only their selected range. Captions and map highlights use public board changes, and manual steps animate unless reduced motion is enabled. Battles show recorded dice, hits, cancelled hits and casualties in a compact panel, with a pulse on the battlefield. Battle results stay visible during manual stepping, and autoplay allows 4.4 seconds per battle update before continuing. Analysis branches start from the current position, resample hidden state independently, and preserve supported public pending choices; private continuations, remembered Spy information and refilled card piles remain unsupported. The viewer selects its language from BGS preferences and loads only that locale’s catalog. English requires no catalog download. Rule text, references and resource icons use the same engine IDs across languages. Advanced accessibility preferences still need a separate pass.

Before public release: play through unusual civilization/card combinations, verify against an actual BGS staging game (including reconnects, moderation, translation, and read-state persistence), and test larger multiplayer boards on mobile hardware.

## Architecture

`server/src/web_view.rs`, `web_view/actions.rs` and `web_view/decisions.rs` expose read-only rule queries; `game_api_wrapper.rs` exports them to WASM. Queries consume the same player-filtered state BGS sends to the viewer. They neither mutate the game nor send moves. The server always validates actual moves. `src/bridge.ts` initializes the embedded WASM; `.bridge/` and `.engine/` are generated by `build:bridge`.

`src/controller.ts` coordinates state, choices, and the BGS commands. `src/App.svelte` owns the HTML interface. `src/board.ts` owns and disposes the Three.js scene. `src/viewer.ts` is the production entry. `src/local-host.ts` and `scripts/preview-api.ts` are development-only.

The protocol dependency is AGPL-3.0-only. The engine retains its existing licensing.

Viewer releases: see [uploading the complete viewer build](docs/viewer-publishing.md).

Game length defaults to six ages. Epic games use eight ages; existing saves without a length option retain six. The viewer age track follows the saved option. Publish an engine that supports the length option alongside the setup metadata.

The opt-in `skipRazeCity` player setting is saved in the game by the engine. End-of-age processing keeps that player's cities automatically, including when another player advances the game while they are offline. Analysis branches clear automation settings. The viewer migrates an existing enabled account preference the first time the player opens each game after upgrading (an explicit per-game opt-out takes priority). The decision checkbox saves the setting and explicitly answers the current choice after acknowledgement; loading saved preferences or settings never submits a move.

## Tutorials and localization

Twelve independent interactive chapters are grouped into Basics, Expansion, Interaction, Mastery and Platform tools. `launchTutorial(selector, {chapter, locale, onProgress, nextChapter})` uses the BGS tutorial protocol. Each lesson runs the production WASM engine on an isolated starting position; moves never reach a live game. Progress stores validated action history locally, and reconstructs it on restore. Rejected moves and engine failures leave the prior lesson state intact.

Open `/tutorial-preview.html?chapter=cultural-influence&locale=fr` for a chapter preview; add `&built` to test the production bundle. `?locale=fr` also sets the language of the normal development preview. Chapter metadata is declared in `bgs-tutorial.json`; publishing preserves admin edits while chapter IDs and versions are unchanged. Metadata translation is managed separately through BGS admin.

The curriculum and its anonymized evidence are in [docs/tutorial-curriculum.md](docs/tutorial-curriculum.md). Context for translators is in [docs/localization-context.md](docs/localization-context.md). Catalogs are separate files under `src/localization/`, and the URL manifest does not embed their contents in `viewer.js`. `npm run test:locales` checks all supported locale keys and placeholders. `npm run localization:extract` adds source strings; it does not translate them. In-game translations must be written with rule/UI context rather than sent to a generic translation endpoint.

`npm run tutorial:fixtures` regenerates engine-validated starting positions; review the resulting fixtures and run the complete chapter walkthrough tests before publishing. To regenerate Noto font subsets after translation edits, run `python scripts/build-localization-fonts.py --catalog-dir web-client/src/localization --output-dir web-client/src/localization/fonts` from the repository root with `fonttools[woff]` and Noto fonts installed.
