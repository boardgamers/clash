# Publishing the viewer

Reference links are declared in `bgs-reference-links.json`. Run `node scripts/update-reference-links.mjs --dry-run` to inspect them and omit `--dry-run` to update BGS metadata without uploading a viewer or engine. The script preserves other links, saves a metadata backup, and verifies the rules, links, engine, and viewer after updating. The English rules link opens WizKids' February 5 PDF directly, as requested, instead of a BGG download page. The BGG game link uses Monumental Edition.

Upload both `web-client/dist/viewer.js` and `web-client/dist/server_bg.wasm`. `npm run publish:bgs` now uploads and verifies the whole build before switching the viewer.

Run `npm run build`, then `npm run publish:bgs -- --dry-run` to review the target and `npm run publish:bgs` to publish. All assets share one immutable bundle directory. The script verifies their public contents before switching the viewer and saves the old metadata for rollback. It also removes the obsolete `undo` lobby option; the engine always locks undo when information is revealed. Existing saves with unrestricted undo seal their previous undo history once on load.

BGS compresses the JavaScript and WASM automatically. Send original bytes; do not create `.gz` files. The publisher sets `scriptBytes` for the progress indicator. Keep the engine bridge compatible with the deployed engine; this packaging change does not require an engine upload.

Engine 0.4.27 adds per-player `skipRazeCity` settings and automatic end-of-age responses. Publish that engine (or newer) with `bgs-settings.json` and the matching viewer. The publisher moves the old declaration out of account preferences, preserves unrelated settings, and verifies the saved settings metadata along with the viewer and engine. Existing opted-in account preferences migrate once when each game is opened.

Engine 0.4.28 allows revising a private civilization draft choice while other players are still choosing. Publish the matching viewer and engine together; the engine exports `canMoveOutOfTurn` and `isLiveUpdate` so replacements do not grant another time increment.

Engine 0.4.29 fixes Star Catalogues offering Great Mausoleum's event discard choice to players who do not own that wonder. Star Catalogues still grants its reward before drawing an event, and Mausoleum owners retain their discard choice.

Engine 0.4.30 makes admin replay throw for saves without supported `action_log` history, empty histories, invalid targets, and illegal recorded moves. Current `log` saves cannot be replayed yet; rejecting them prevents a fresh setup state from overwriting the game. Successful legacy replay remains supported.

Engine 0.4.31 replaces the legacy replay reader with current `log` history. Targets use the history length shown by BGS, the active undo cursor excludes undone moves, and draft civilization choices are reconstructed from setup turns. Recorded actions use normal rule validation; an invalid action or incomplete target throws without returning a partial game. Old `action_log` saves are unsupported.

Engine 0.4.32 allows Great Explorer to grant a free Seafaring advance when no adjacent unexplored region remains. Its optional exploration step no longer prevents playing the card.

Engine 0.4.33 replaces Great Lighthouse's standalone free activation with an optional ship reward after its city activates. Placing the ship costs no additional action or resources and does not activate the city again.

Engine 0.4.34 supplies cultural influence context and upfront costs throughout the attempt. Publish the matching viewer: target and source selection show the full cost, one confirmation carries through the accepted action fee and range payment, and optional rerolls and culture boosts remain explicit choices with the target and roll visible.

Engine 0.4.35 adds public action/event card rules for journal references, discarded card previews including affected players, and Draft's actual Shogunate cost. The matching viewer shows building effects and other civilizations' research, offers Shogunate drafting in Abilities, removes empty raze replay steps, and grounds terrain decorations on their tiles. Great Prophet's Temple cost and Shogunate's independent allowances are explicit in the rules text.

Engine 0.4.36 exposes public pirate spawn positions using the same rules as incident placement. The matching viewer adds an incident-player map guide for first and second ships, and strengthens resource icon colors while preserving the existing city mood styling in normal mode. Color-blind mode uses yellow happy faces to distinguish them from red angry faces.

Engine 0.4.37 exposes public barbarian spawn, reinforcement and movement guides and a validated Free Education research quote. The matching viewer adds horned helmet symbols for barbarians in color-blind mode, an upfront Free Education choice, early Pottery bonus hints, and an initial map orientation with the player’s home at the bottom. Myths protection wording states the number of affected cities. Pirates keep their existing flag.

Engine 0.4.38 clarifies single-city Myths protection as “your affected city”, including already pending payments. The matching viewer gives barbarian infantry and mounted riders curved ivory horns on their helmets, preserving the existing city flag and color-blind symbols.

The viewer update following 0.4.38 makes home-at-bottom rotation an account preference, disabled by default in both 3D and Strategy views. Publish the updated preference declarations with the viewer. Change this preference in the BGS platform settings; the viewer immediately resets the orientation when it changes. Manual camera rotation remains available. The engine is unchanged.

The next viewer update makes barbarian unit badges follow the unit-badge preference in color-blind mode. Horned helmets on the models and barbarian city flags remain visible when badges are disabled. The engine is unchanged.

The following viewer update skips empty end-turn, raze-city and other phase transitions in visual replay and “Since your last turn”. Turn boundaries remain available to select the recap range; actual rewards, card draws, combat and board changes remain replay steps. City dock tiles use less padding and smaller decorative icons. The engine is unchanged.

The next viewer update formats victory points consistently to one decimal at most, preserving Great Pyramid’s extra 0.1 without floating-point tails in player cards, score breakdowns or wonder details. The engine is unchanged.

Viewer 0.1.21 fixes Teach Us event warnings in the bundled rules bridge, highlights eligible research choices, and places the Peltasts result beside the tactics card in combat journals. Map pieces open inspection until Move is selected; city dock buttons open the same city details as the map. Ongoing movement stays highlighted with a persistent Finish Move control, and barbarian movement arrows have a contrasting outline. This viewer remains compatible with engine 0.4.39; no engine upload is required.

Viewer 0.1.22 makes possible new barbarian city sites visible without relying on color: thick light/dark hex outlines, a translucent fill, and a city-plus marker with a checkmark for the selected site. The same markers appear in the map guide and incident placement prompts, in both 3D and Strategy view. Engine 0.4.39 is unchanged.

Viewer 0.1.23 keeps Move city visible but disabled for Hunnic cities stopped by entering mountains this turn, with an explanation in the city details. The message follows the saved restriction and disappears when it clears. Engine 0.4.39 is unchanged.

Viewer 0.1.24 previews Undo immediately when the exact preceding state was already received for the current player and turn. The server still confirms every Undo; controls remain locked with a Confirming label, failures restore the last confirmed state, and unavailable snapshots use the normal server path. The bounded in-memory cache is cleared on seat/turn changes and pruned on history branches. Engine 0.4.39 is unchanged.

Viewer 0.1.25 replaces Yes/No prompts with the actual outcomes and explains consequences for optional card and civilization abilities, including Guillotine's permanent loss of unused leaders. Recruitment and civilization details retain unavailable leaders with their status: already on the board, previously killed or replaced, or removed by Guillotine. All supported locales include the new wording. Engine 0.4.39 is unchanged; the bundled viewer rules bridge supplies these presentation changes.

Viewer 0.1.26 stacks descriptive choices in full-width rows so outcome labels and consequences are easier to read. Only plain Yes/No pairs retain the compact side-by-side layout. Engine 0.4.39 is unchanged.

Viewer 0.1.27 uses inline resource icons in choice buttons and their consequence text. Amounts use compact icon-and-number labels while the button keeps its complete accessible name. Unnumbered mood and culture references also receive the appropriate token icon. Engine 0.4.39 is unchanged.

Viewer 0.1.28 colors chat authors by player, adjusting shades for contrast in light and dark themes and respecting custom colors and color-blind symbols. Author buttons still open player profiles. System events appear as centered dividers with a timestamp and no chat author label. The shared BGS chat controller and its editing, translation, mentions and scrolling behavior remain in use. Engine 0.4.39 is unchanged.

Viewer 0.1.29 opens finished games directly on the final state and closes automatic catch-up when a game finishes during playback. Manual replay remains available. Publish with engine 0.4.40, which removes the duplicate game-ended/winner chat announcement while retaining the winner in the journal; BGS supplies the end-of-game system message.

Viewer 0.1.30 replaces the cavalry symbol with a recognizable horse head, consistently across combat dice, journals and unit summaries. Engine 0.4.40 is unchanged.

Viewer 0.1.31 and engine 0.4.41 make the Gold deposits event rule explicitly say “Gain 2 gold”, with the usual inline resource icon in journal rules and translations in every locale. Fire now actually deducts 1 wood when the triggering player has no forest cities, recording a structured resource loss instead of a text-only claim. Existing game history is preserved.

Viewer 0.1.32 and engine 0.4.42 offer retreat only after both armies have resolved their casualties and round-end effects. The map therefore shows the surviving defenders before the attacker chooses whether to continue. Saves already waiting at the previous retreat prompt still accept their answer, apply the remaining casualties once, and do not repeat the same round's retreat question. Publish the matching viewer and engine together.

Viewer 0.1.33 and engine 0.4.43 explain automatic exploration rotations in the journal. When only one orientation of a revealed block is legal, the log names the deciding rule (land units cannot enter water, revealed water must connect to the ships' sea or to existing water, or must touch the map edge), translated in every locale. Rotations the player chooses are unchanged and remain undoable. Publish the matching viewer and engine together.

Viewer 0.1.34 responds to player feedback; engine 0.4.43 is unchanged. Moves that don't depend on hidden information — including Undo, Redo and End turn — are predicted with the bundled engine and shown immediately, then reconciled silently with BGS (`move:result` rejections roll back at once); exploration, draws, dice, battles and the status phase still wait, with a "Confirming…" indicator. Card targets such as Heavy Earthquake's buildings and casualty units can be clicked on the map, and cultural influence has its own map mode for choosing the target and source before rolling. A new **Confirm unit moves** preference (on by default) lets players move on a single click; attacks, exploration, paid routes and ambiguous destinations still confirm. City mood faces stay visible during unit choices and appear in Strategy view, and city buildings, wonders and Port docks no longer clip into the city center. Publish with the updated `bgs-preferences.json`.

Viewer 0.1.35 and engine 0.4.44 explain why a Settler cannot found a city. Instead of the generic "Move to an empty land tile", the found-city button names the actual blocker: an enemy Huns army within 2 spaces (Raiders, unless your own army shares the space), Barren or exhausted land, a Settler still aboard a ship, or the city limit. Translated in every locale. Publish the matching viewer and engine together.

Viewer 0.1.36 and engine 0.4.45 fix collecting multiple resources from a single tile by selecting another tile in between. The engine totals all selections by position, regardless of their order. In normal collection, clicking another resource on the same tile replaces its previous choice, even at full city capacity; Production Focus still permits repeated collections within its limits. The controls, bonus hints and storage previews share the same selection logic. Publish the matching viewer and engine together.

Viewer 0.1.37 and engine 0.4.46 skip the payment prompt when New Ideas or Synergies researches a resource-free advance, including Math, Astronomy and Priesthood discounts. Research bonuses still resolve, New Ideas still grants 2 ideas, and Priesthood's once-per-turn use is recorded. The research confirmation says Free for these choices. Already-saved zero-cost payment prompts remain valid and are labelled Free. Publish the matching viewer and engine together.

Viewer 0.1.38 and engine 0.4.47 explicitly confirm attacks that break Great Diplomat agreements, explaining the 2-culture cost and card discard with resource icons. Capturing an undefended city or settlers now ends the agreement and discards its owner's Great Diplomat, just like a battle with defenders. Empty cities also require the diplomatic payment. Attacks involving a third party preserve the agreement. All supported locales include the confirmation. Publish the matching viewer and engine together.

Viewer 0.1.39 removes the redundant Cancel button from the diplomatic attack warning. The existing movement controls cancel the move; the warning and explicit attack confirmation remain. Engine 0.4.47 is unchanged.

Viewer 0.1.40 keeps full-game replay under the BGS toolbar: the extra bottom recap panel and card/objective notifications are hidden while seeking through the game. Battle results remain available, and ongoing-game last-turn recaps keep their controls and notifications. Engine 0.4.47 is unchanged.

Viewer 0.1.41 restores the player cards and their civilization details in full-game replay, while keeping last-turn recap controls and notifications hidden. Scores and civilization details continue to describe the saved game; board-history frames contain the historical map and pieces. Engine 0.4.47 is unchanged.

Viewer 0.1.42 splits Barbarians and Pirates in How to play and explains their battle rewards with resource icons, including the additional barbarian city reward, pirate rewards even when losing, and the Carthage exception. The wording follows the official Monumental Edition rulebook, pages 27 and 32, and is translated in every locale. Publish with engine 0.4.48, which corrects Epidemics to affect players with exactly two units, as confirmed by the printed E2 card linked in `docs/card-text-audit.json`. Sanitation protection and the extra loss for Roads, Navigation, or Trade Routes remain unchanged. Completed historical events are not replayed or repaired by this release.

Viewer 0.1.43 and engine 0.4.49 fix Sparta comparing unit IDs instead of fighting-unit counts. Its tactics restriction now uses the number of fighters, for both attacking and defending Greece, and logs both army sizes. The combat journal explicitly labels tactics blocked by Sparta, Trojan Horse, Battering Rams, or Mighty Army, including older public logs. Steel Weapons records when its ore-or-gold activation cannot be afforded or is declined; free Metallurgy activation remains explained with the combat bonus. Anarchy explains which Man God abilities are lost with their Theocracy advances, including Absolute Power from Conversion. New explanations are translated in every locale. Publish the matching viewer and engine together; existing historical battle outcomes are preserved.

Viewer 0.1.44 and engine 0.4.50 enforce Technology Trade’s 2-space range when choosing a partner, using the same unit-or-city proximity check as card availability and Inspiration. Both copies of the card exclude distant players even when another nearby player makes the card playable. Regression coverage includes unit and city contact at exactly 2 spaces and at 3 spaces. Publish the matching viewer and engine together. Already-selected trade partners in saved games are preserved.

Viewer 0.1.45 uses the printed English Monumental Edition names for Objectives, Actions, Tactics, Events and Wonders, verified against all 38 objective, 42 action, 58 event and 8 wonder card scans recorded in `docs/card-text-audit.json`. The Markets objective is Mercantile; the three-route objective is Trader. Names are corrected in hands, decisions, completed objectives, journal references, combat and replay, including Great Pyramids. Saved engine names, card IDs, commands, objective readiness and historical outcomes remain unchanged; Great Migration is distinguished from the Migration event. Existing locale keys remain available alongside printed-name aliases. Engine 0.4.50 is unchanged.

Viewer 0.1.46 and engine 0.4.51 add an Effects indicator with a count and a rules dialog for active public effects, including Trojan Horse, Great Diplomat agreements, Negotiations and public wonders. Scopes distinguish shared effects, affected players and the current player's temporary action effects. Great Seer assignments remain private. Public-wonder draw choices display the wonder's effect, construction cost, required advance and points; Great Mausoleum discard previews include event rules and both uses of action cards. Trojan Horse now requires another human player's defended city, as stated on printed E42, and is no longer offered against barbarians. Existing saved activation prompts remain valid: decline an already-pending barbarian activation to continue without paying. Publish the matching viewer and engine together; historical battle outcomes are preserved. Cultural influence warns before rolling when another eligible city has a lower range cost, offers a source switch with the culture saving, and requires an explicit second click to retain the more expensive source. Automatic movement-group selection and switching seats during movement now select the whole compatible group instead of only its first unit.

Viewer 0.1.47 and engine 0.4.52 label active effects with their source event or action card. Source names use the same quiet link style as advance references and open the full source rules without changing the game. Event sources include their printed E number; action-card sources use the played copy from public history, ignoring undone actions. Older effects without a recoverable copy show the common action rules without inventing a battle use. Each effect has its own padded block with spacing between blocks. Saved effect data and game outcomes are unchanged.

# Viewer 0.1.48

Component styles are bundled into the viewer script because BGS does not load a separate stylesheet. This restores active-effect spacing and source-label layout, as well as the cultural-influence warning styles, in the published game.

# Viewer 0.1.49 / engine 0.4.53

Fanaticism's free infantry now requires losing a battle fought in a city with a Temple. The engine records the Temple condition before capture, so it still applies when that city changes hands. The destination may be any eligible city you own. The advance text now says “If you lose that battle” to make the shared condition explicit. Source: official Monumental Edition rulebook, page 31.

# Viewer 0.1.50

Replay keeps the action toolbar and Journal/Chat controls visible. Research, city management, collection, movement, happiness and available abilities can be opened for inspection; submitting actions, undoing and ending the turn remain disabled. Replay transport and the journal have separate space above the bottom controls on desktop and mobile.

# Viewer 0.1.51 / engine 0.4.54

Single-route trade rewards include Alphabet's 2-idea option. The compact reward picker now lists complete engine-validated conversions instead of assuming every choice contains one resource. Existing saves and historical rewards are preserved.

# Viewer 0.1.52

The action bar selects an available free Collect or Increase happiness variant first, including Free Economy and Voting. Drawn action cards appear in the existing card reveal queue with their action and battle rules, including end-of-age draws. The Confirm unit moves preference has been removed from BGS and the viewer; moves always wait for confirmation, including for accounts with a previously disabled preference. Engine 0.4.54 is unchanged.

# Viewer 0.1.53 / engine 0.4.55

Assimilator requires winning as the attacker in a Barbarian city defended by at least two army units. Defending your own city no longer offers this objective, and non-army units do not count toward its threshold. Barbarian reinforcement skips city-order decisions when all remaining placements are forced Infantry and supply is sufficient for every city. Limited supply and unit-type choices still require a decision. Owned custom abilities remain visible with disabled controls and their engine availability reason, both in Abilities and leader details. Passive effects keep their automatic behavior. Golden Age controller coverage and all 45 leaders under each government are checked. Existing completed objectives and game history are preserved.

Recruit remains open for inspection when recruiting is unavailable, with a muted label and eye icon, including after all actions have been spent and during replay.

# Viewer 0.1.54

Abilities uses a muted label and eye icon when no custom action, cultural influence or Shogunate draft can be activated. Owned unavailable abilities remain inspectable, including during replay. Engine 0.4.55 is unchanged.

# Viewer 0.1.55

Clicking a movement destination submits immediately, including attacks, embarking, disembarking and Move here shortcuts. If several routes or carriers share a destination, selecting one submits it directly. The removed Confirm unit moves setting never adds a confirmation step. Deterministic status-phase decisions, including pirate placements, payments and Undo, now predict locally and queue without waiting for the backend. Objective completion, combat and hidden draws still wait when masked information is required. Engine 0.4.55 is unchanged.

# Viewer 0.1.56 / engine 0.4.56

Ordinary actions predict locally from the first recorded move, using a stable public playback identity published by the engine. Construction, recruitment, happiness, research, abilities, movement, collection, payments, turn changes and available Undo can continue while earlier deterministic moves await confirmation. Slow confirmations retain the predicted position and queued moves instead of rolling them back after eight seconds. The last round only waits at the actual end-of-age objective boundary. Dice rolls, hidden draws and Spy hand reveals require server results; random-number use and shrinking hidden decks are checked explicitly before accepting a prediction. Server rejection or a different authoritative result still corrects the position and cancels unsent moves.

# Viewer 0.1.57

Huns movement defaults to movable units when a settler shares the focused city. The Move city control can be toggled off without deselecting accompanying units, so a settler can leave while the city stays in place. Changing the selection recomputes legal destinations without submitting a move. City-only and combined Nomads movement remain available. Engine 0.4.56 is unchanged.

# Viewer 0.1.58

Exploration requires two destination clicks: the first outlines all four tiles in the unrevealed region, and the second submits the move. A translated hint explains the second click without adding a confirmation button. Changing destinations or the selected units requires a fresh preview. Ordinary movement and attacks remain immediate. Engine 0.4.56 is unchanged.

# Viewer 0.1.57

Happiness stays open for inspection with the same muted label and eye icon as other unavailable actions. Availability checks affordable happiness increases across all action variants, including free Voting, so spending the last regular action does not incorrectly mute a usable free action. Replay remains inspection-only. Engine 0.4.56 is unchanged.

# Viewer 0.1.58 / engine 0.4.57

Nomads city relocations collapse their matching Move journal entry, retaining resource rewards, action costs and accompanying unit movement. Separate actions, routes and players remain separate; historical structured and legacy logs use the same presentation fix.

Philosophy awards its Science idea before Free Education offers the optional extra payment, so that newly gained idea can pay for the mood token. The research purchase must still spend at least one idea or gold. Food-only purchases and free advances remain ineligible, and declining the payment keeps the Philosophy idea.

# Viewer 0.1.59

Attack destinations now use the exploration-style preview: the first click shows the defending units, leaders and city buildings; clicking the destination again or the Attack button commits the move. Changing the group, route or game state requires a fresh preview. Diplomatic costs remain visible before committing. Ordinary movement remains immediate. Engine 0.4.57 is unchanged.

# Viewer 0.1.60 / engine 0.4.58

Paid Roads moves no longer add Mountain or Forest restrictions at their destination. A group can move again in a new Move action during the same turn, provided it has not fought a battle; unrelated existing restrictions remain intact. The route preview states that Roads ignores those terrain penalties instead of incorrectly warning of a destination stop.

# Viewer 0.1.61 / engine 0.4.59

Steel Weapons activates and adds combat value only in land battles. Naval battles against players or pirates no longer request its ore payment or receive its free Metallurgy bonus. Existing invalid naval modifiers are ignored on subsequent rounds, and the viewer does not describe a Steel Weapons benefit at sea. Troops disembarking into a land battle still qualify normally.

# Viewer 0.1.62 / engine 0.4.60

Action sounds have a higher master level and longer click/action envelopes; hover cues remain subtle and the existing sound preference still mutes everything.

A Trade Routes icon joins the map guides. It draws the selected civilization's current eligible trade pairings using the engine's reward-route calculation, with a civilization selector, endpoint links and empty/unresearched explanations. It is read-only and mutually exclusive with sea, pirate and barbarian guides. Routes reflect the current board and are recalculated when the player's next turn starts.


# Viewer 0.1.63 / engine 0.4.61

Recruitment logs attribute Draft, Sanitation, Sparta and Mercenaries only when the actual payment needs those substitutions. Ambiguous payments retain a single consistent explanation. Old availability-only messages are hidden in the journal without modifying saves. Split primary action rows are combined within the same action and actor; recruitment discount explanations are included in the Recruit row. Separate events, battles, refunds and other players remain distinct.


# Viewer 0.1.64 / engine unchanged (0.4.61)

Trade Routes reward amounts now swap directly between engine-approved combinations. Raising mood, gold or another reward reduces food first, preserves other choices when possible, and always keeps a complete legal reward. Taxes and other reward allocations retain their existing limits. Desktop/mobile smoke coverage exercises India's food/gold/mood choices and verifies the submitted reward.


# Viewer 0.1.65 / engine unchanged (0.4.61)

Prediction and server-acknowledgement fingerprints now canonicalize nested object fields, preserving array order and all visible values. Rust map serialization order could previously make equivalent states compare unequal, intermittently forcing deterministic actions such as Theaters to wait for the backend. Regression coverage checks semantic differences and completing Theaters before either server acknowledgement. The browser smoke test can also accept a local pre-Theaters state via THEATERS_STATE; no live game moves are submitted.


# Viewer 0.1.66 / engine 0.4.62

Wonders shows a Great Architect suggestion when the player holds that card, explaining its culture discount and advance waiver while retaining Engineering. Its button uses the engine-provided card action and remains disabled with the normal reason when unavailable. Undo's retained-action comparison also uses canonical object ordering, so equivalent host serialization cannot discard a valid prior snapshot. Undo also handles historic turns with no action array, which previously threw and forced a server wait. Browser coverage exercises undoing Theaters without a server acknowledgement, and confirms Advance skips its already-quoted culture payment and opens research.

Separation of Power protects only its owner as defender. Wonders no longer make a city count as foreign-influenced, restoring those cities as cultural influence sources, including India’s Proselytism range from settlers. Influence reserves the Arts fee after including interchangeable mood from Great Arena, avoiding unsigned underflow when culture is empty.


# Viewer 0.1.67 / engine unchanged (0.4.62)

Recap captions replace generic choice/payment labels with recorded outcomes: unit placements and losses by player and location, research, gained buildings, payments, happiness changes, and public card-draw effects. Existing saved frames use only their public historical interval, never current hands. Existing action grouping retains follow-up payments without merging different players or combat/event boundaries.

# Viewer 0.1.68 / engine 0.4.63

BGS logSlice now returns entries with public readable text and player metadata alongside the original action. Only the requested active-history interval is summarized; log length, inclusive slice bounds, Undo truncation and saved replay actions are unchanged. The ongoing-game list can use the latest summary without a viewer being open. Empty StartTurn bookkeeping is marked as a phase so it cannot displace the preceding real move. Draw summaries expose card types only, never private card names or private log prose. Existing stored list summaries update on the next move.

# Viewer 0.1.69 / engine 0.4.64

Surviving defenders who fight during their own turn now receive the battle movement restriction, including event-triggered barbarian attacks and attacker retreats. The restriction expires at turn end and is not applied to out-of-turn defenses, uninvolved naval passengers, or ships with Longships. It is applied before combat-end rewards so newly awarded units remain free. Regression coverage includes repeated defenses, turn expiry, saved battles, passengers and Longships.

# Viewer 0.1.70 / engine unchanged (0.4.64)

Map geometry and permanent labels now depend only on visible map content, ownership, capitals and display preferences. Resource changes, research, action availability, activation counters and battle restrictions no longer recreate the whole board. Interaction highlights and tooltips still update normally. Journal rows and their card/research links are rendered only while the journal is open, preserving its scroll position; stable game/view references also prevent unrelated panel updates from recalculating history or rerunning Happiness/Abilities availability queries. Browser regression coverage exercises Theaters/payment/Undo without server acknowledgements and checks that board labels are retained and the journal still opens.

# Viewer 0.1.71 / engine 0.4.65

Read-only WASM view/preview queries retain one parsed game keyed by the exact serialized snapshot, avoiding repeated deserialization and rule initialization while selecting units, resources or payments. Move execution stays isolated. Regression checks cover seat changes, changed snapshots, returning to old states, fresh-query equivalence and non-mutation by queries or moves. Prediction's canonical comparison traverses JSON once without a stringify replacer, and its verified fingerprint is reused for server reconciliation instead of computed again. Hidden-information checks, array ordering, Undo and server validation are retained. Desktop/mobile Theaters/payment/Undo smoke passes without server acknowledgements.

Viewer 0.1.72 / engine 0.4.66 enforces Free Education once per turn, as marked on the player board. Paying consumes the allowance; declining does not. The allowance resets at end of turn, and research previews and descriptions show the same restriction. Publish the matching viewer and engine together.


# Viewer 0.1.73 / engine 0.4.67

Research shows playable action cards beside eligible advances, with card details and direct play. Tech Synergy (engine name Synergies) appears on groups where two advances can be researched at normal resource costs; eligibility comes from the same engine helpers as the card prompt. Aqueduct adds Rome’s normal-cost, free-action Sanitation option to Research, including after regular actions run out.

Payment and reward choice pickers preserve the edited resource amount and automatically rebalance the others among legal combinations. Payment selection avoids unnecessary extra resources, including Carthage’s discounted gold payment for drafting ships. Verified with engine-backed regression tests and desktop/mobile browser checks for research card details/play, Aqueduct and trade rewards. Publish the matching viewer and engine together.


# Viewer 0.1.74 / engine 0.4.68

Selecting a land group and a friendly fleet now offers boarding against the fleet’s combined available capacity. The viewer automatically submits validated embarkation steps without asking players to assign permanent ships; continuation from the same origin/destination consumes only one group move. Capacity and unit movement restrictions remain engine-validated, including when predictions are unavailable or a server acknowledgement is delayed.

Hanno’s Navigator checks whether the ships have moved, without rejecting Hanno for earlier movement. Any eligible ships in his sea space can carry him; internal carrier IDs no longer prevent using another ship, and passenger redistribution preserves capacity. Once-per-turn and post-Navigator ship restrictions remain. Source: printed Hanno card (https://boardgamegeek.com/image/9490516); naval casualty capacity is confirmed by the official rulebook, p. 23, and remains pooled across surviving ships.

Verified with 718 frontend/engine tests, type checks, production build, and desktop/mobile browser checks against both a fixture and a local copy of Stellar-tornado-4358. No moves were submitted to the live game.


# Viewer 0.1.75 / engine unchanged (0.4.68)

Clicking a friendly fleet now immediately boards the selected land group across its available capacity. Removed the redundant Board all confirmation. Desktop/mobile browser and controller tests cover immediate boarding with and without optimistic prediction, while retaining one group-move cost.

# Viewer 0.1.76 / engine unchanged (0.4.68)

Sea spaces occupied by or adjacent to pirates now have persistent dashed red borders with a pale outline in both 3D and Strategy views. Hover and tile details explain that collection and Trade Routes are blocked. The guide follows live and replayed pirate positions, excludes land and unexplored spaces, and ignores escorted Pirate Allies controlled by Carthage. Thumbnail exports omit the overlay. All 16 locales include the explanation; the rules engine is unchanged. Verified with 721 tests, locale validation, type checks, and light/dark browser previews.

Viewer 0.1.77 lowers the pirate blockade border to the sea-tile surface, with minimal clearance to prevent flickering. Engine 0.4.68 is unchanged.


# Viewer 0.1.78 / engine unchanged (0.4.68)

When Port has multiple legal sea spaces, city construction offers Choose port location on map. The dialog closes, eligible sea spaces are highlighted, and clicking one constructs the port with the selected payment. Cancel returns to city management without submitting; changed game states discard stale placement choices. Single-location ports retain direct construction. Verified controller payment/cancel/state-change checks and desktop/mobile browser map clicks.


# Viewer 0.1.79 / engine unchanged (0.4.68)

Public event triggers open a dismissible explanation with official display names, engine-provided rules and resource icons, including events that resolve without a decision. Joining during a pending event also shows its rules. Acknowledgements do not repeat the popup; undo removes withdrawn notices. Research-choice dialogs include the notice so it remains visible above the modal.

Replay displays event explanations only for the displayed historical action interval, including since-my-turn recap and full replay. Recap autoplay pauses at a new event so the rules can be read, then resumes with Play. Public log origins disambiguate same-name cards; incomplete old records show only shared rules rather than guessing a variant. Verified live/replay desktop and mobile browser tests, controller autoplay/acknowledgement checks and history/undo tests.

# Viewer 0.1.80 / engine 0.4.69

Provinces only offers its happiness payment if the captured city still belongs to the attacker. Captures automatically razed at the seven-city limit no longer offer an impossible choice. Existing saved Provinces prompts for missing cities resolve safely; any culture payment is refunded before continuing combat-end rewards. Capture and razing gold remain unchanged.

Verified both responses against a local copy of Willful-vertex-9913 without submitting live moves. Five regression tests cover retained-city happiness, obsolete prompts and automatic razing; all 732 tests, locale validation, type checks and production build pass.

# Viewer 0.1.81 / engine unchanged (0.4.69)

Opening Chat, including switching from Journal, scrolls its message feed to the newest message after the panel becomes visible. Scrolling back while Chat remains open is preserved; pending scrolls are cancelled on close or teardown. Verified with desktop/mobile browser checks using an overflowing message history, type checks and production build.

# Viewer 0.1.82 / engine 0.4.70

Siegecraft is offered only to the attacker. Legacy defender prompts finish without cancelling fortress abilities, refund any selected payment, and explain the skipped ability in the journal. Verified declining and paying against a local copy of Willful-vertex-9913; no live moves submitted.

Movement exposes all affordable payment combinations instead of selecting the first valid payment. Roads therefore offers food/ore and gold substitutions before committing the move. Attack destinations retain their preview after payment selection, and alternative payments remain available in the panel. Regression checks cover attacker/defender Siegecraft, legacy prompts, and choosing Roads payment before submitting an attack.

All 737 tests, locale validation, type checks and production build pass. Desktop/mobile browser checks confirm four payment choices and no submitted move before the attack preview.

# Viewer 0.1.83 / engine 0.4.71

Caesar's Proconsul grants infantry only when its one-gold payment is made. Previously the callback checked the payment list instead of its resource amount, granting an infantry even on decline. The latest D2 capture in a read-only copy of Willful-vertex-9913 confirms that exact sequence; the existing live unit was not removed. Paid/declined regression tests and all 739 tests, locale validation, type checks and production build pass.

# Viewer 0.1.84 / engine unchanged (0.4.71)

Combat dice whose matching unit ability was prevented by High Ground or Mighty Army show a red border and crossed-circle marker in the journal and battle recap. A visible explanation and tooltip name the blocking effect. Matching respects available unit counts and does not flag unrelated or excess faces; historical rolls lacking a recorded roster are not guessed. Combat values and outcomes are unchanged.

Collect preselects one resource choice per eligible tile when the number of distinct tiles exactly equals city capacity, on opening or switching cities. The engine validates the full selection before it appears, and resource choices remain editable. Opening Collect from one of those tiles does not immediately deselect it. Collection is never submitted automatically. Verified blocked-dice desktop/mobile browser checks, selection/payment regression tests, type checks and production build.

# Viewer 0.1.85 / engine unchanged (0.4.71)

Carthage's two routes to a pirate-occupied sea space are explicitly labelled Sail peacefully and Attack pirates. The peaceful option previously appeared only as Water. Verified on a read-only local copy of ClashoftheTitans: ship 4 and its settler move from A8 to E8 with no combat. Desktop/mobile browser clicks submit the peaceful action, and type checks and production build pass. No live move was submitted.

# Viewer 0.1.86 / engine unchanged (0.4.71)

Movement animations follow successive terrain-compatible tile centers instead of interpolating directly across the board. Ships and carried units stay on connected sea spaces; Navigation-capable players can follow the same perimeter waypoints as the sea-route guide. Land units traverse intermediate land tiles. Animation speed scales with route length, intermediate positions respect terrain surfaces, and unavailable historical routes snap to their destination rather than drawing an invalid shortcut. Reduced-motion behavior is preserved; rules and action costs are unchanged.

Verified sea/land routing, reverse travel and Navigation perimeter regressions (745 tests), type checks, production build, and desktop/mobile ship movement using a local copy of ClashoftheTitans without submitting live moves.

Viewer 0.1.87 / engine 0.4.72 ends a game immediately when dropping leaves only one active human player, clears pending decisions, and ranks withdrawn players below remaining players regardless of points. Full admin replay also repairs existing unfinished saves with only one remaining player; replaying to an earlier move does not prematurely end it. Multiplayer pending-choice/turn-skipping handling remains separate from this last-player victory fix.

Viewer 0.1.88 / engine 0.4.73 restores ship exploration beside any reachable sea space, including the destination sea area after Navigation. Unrevealed tiles remain endpoints, and enemy ships still block traversal. Verified against a local copy of ClashoftheTitans; no live move was submitted.

Viewer 0.1.89 adds Influence to the main action bar. Its map flow chooses a destination and specific building first, preselects the cheapest eligible source, then explicitly presents Arts/Influence Culture and their upfront costs before rolling. A single available method still requires confirmation. Desktop, mobile and Strategy browser checks cover building selection, method changes, and no submission before confirmation. Engine remains 0.4.73.

Viewer 0.1.90 / engine 0.4.74 fixes Earthquake's reported target scope: its mood continuation uses the same target as its destruction step. Ordinary Earthquake is shown as affecting only its triggering player; Heavy Earthquake still affects all players. Journal eligibility explanations no longer list unrelated civilizations for ordinary Earthquake.

Viewer 0.1.91 / engine 0.4.75 labels the optional end-of-age government payment as “Decide whether to change government” in the public waiting status, instead of “Choose a payment”.

Viewer 0.1.92 omits empty optional payments from journal prose, including older saved entries. Declining a government change now reads “Keep current government” without the stray “Pay ,” prefix. Actual payments and engine history are unchanged; engine remains 0.4.75.

Viewer 0.1.93 shows public action-card hand counts with a card icon on civilization panels and in civilization details. Counts use the already-redacted public hand arrays; no card identities are exposed. Replay frames without historical hand counts omit the number instead of showing current information. Engine remains 0.4.75.

Viewer 0.1.94 extends public hand counts to objective cards still in hand and unbuilt wonder cards. Each type has its own icon and tooltip on the player panel and an explicit label in civilization details. These counts exclude completed objectives and built wonders; historical frames without counts do not substitute current hands. Engine remains 0.4.75.

Viewer 0.1.95 preserves played civil action-card identities in journal payments and results, with an explicit action-card label and an exact-card rules link. Public hand sizes are removed from player tiles and grouped under a compact Cards in hand row in civilization details. Engine remains 0.4.75. Validated with 756 tests, Svelte checks, production build, and desktop/mobile browser checks including opening the played card from the journal.

Viewer 0.1.96 / engine 0.4.76 prefixes BGS platform move summaries with the acting civilization, including resource gains and fallback labels such as Ended turn. Other affected civilizations retain their recipient labels; the existing 240-character limit includes the prefix. Validated with five Rust platform-log tests and the WASM protocol integration test.

Viewer 0.1.97 / engine 0.4.77 adds a Regions map guide using the engine's public map setup. Region perimeters are outlined in both map views; the selected civilization's starting region is gold. The guide counts other regions containing that civilization's cities for Ruler of the World. The mobile map toolbar uses an icon-only Strategy toggle to keep the guides visible. Validated with 758 tests, type checks, map partition checks for 2/3/4 players, and desktop/mobile 3D plus Strategy browser checks.

Viewer 0.1.98 keeps the region city count inline and only shows that count and the Ruler of the World combat explanation for the selected Greek civilization. Persia instead shows its count including the starting region and explains King of Persia, including its city-size limit. The region boundary guide remains available to all civilizations. Engine remains 0.4.77.

Viewer 0.1.99 / engine 0.4.78 fixes Revolution's independent sacrifices: the first prevents action loss and the second prevents government change. Step two no longer overwrites step one's result, and the government prompt checks the second sacrifice. Saved games already awaiting step two recover the first sacrifice from active (not undone) history. The journal explicitly names the consequence prevented. Validated all four sacrifice combinations and saved-step compatibility, plus the reported game's local copy; no live moves were submitted.

Viewer 0.1.100 fixes mobile map controls wrapping into a tall block and overlapping activity controls. The map toolbar stays on one compact row, with journal/chat above it. Smaller outer margins and an explicit width cap preserve a gap between player panels and the action bar. Redo no longer adds a toolbar column: Undo's menu arrow, long press, context menu, or keyboard Down opens Redo. Verified layout at 320/360/393/430px in both map views, keyboard access, and long-press without accidental Undo. Engine remains 0.4.78.

Viewer 0.1.101 names publicly played action cards in Since your last turn summaries, retaining resource and other outcomes. It resolves the card from the frame's public Playing ActionCard log entry and the public catalog; drawn/hidden cards are never used to infer a name. Checked replay tests and existing public game-history examples. Engine remains 0.4.78.

Viewer 0.1.102 / engine 0.4.79 labels Spies hand choices by current owner, including the opponent whose hand remains redacted in public state. Mixed hands are grouped by civilization and card type while preserving original selection indices. Objective choices show progress for their current owner and end-of-age condition status. Checked ownership/progress against both owners' private views, lack of choice exposure to the opponent, and desktop/mobile layouts.

Viewer 0.1.103 fixes journal “Action card · Card 0” entries. Redacted card-removal records now use the same actor's public Playing ActionCard ID for the name and exact-card link. Genuinely hidden discards stay generic. Verified the reported game's history for all three seats and regression coverage for redacted plays versus hidden discards. Engine remains 0.4.79.

Viewer 0.1.104 removes the duplicate Cultural Influence entry from Abilities and keeps its dedicated action-bar button. Abilities availability now depends only on abilities, and the influence tutorial targets the dedicated button. Checked Svelte and desktop/mobile influence selection flows. Engine remains 0.4.79.

Viewer 0.1.105 / engine 0.4.80 allows reclaiming influenced buildings from another eligible city with normal range and roll boosts. Self-targeted attempts remain unboostable and now say so in the payment preview. Regression coverage verifies remote reclaim and boosting, self-target failure without spending, and rejection of another influenced source.

Viewer 0.1.106 simplifies cultural influence confirmation: editable source/target fields, payment choices with combined costs, no duplicate action and empty-range rows, and a pinned roll summary/button. The influence panel has room for its choices on mobile while longer content scrolls independently. Desktop/mobile map selection and confirmation checks pass, including visible roll-button bounds. Engine remains 0.4.80.

Viewer 0.1.107 simplifies move/attack previews: coordinates appear once in the route, payment choices are labelled and selected visibly, defenders have a compact heading, and terrain details expand on demand. The final move/attack button includes the selected cost and stays outside the scrolling content. Desktop/mobile Roads attack checks verify payment selection does not submit prematurely and confirmation stays visible. Engine remains 0.4.80.

Viewer 0.1.108 / engine 0.4.81 fixes pirate events when Carthage controls pirate ships. Removal only recycles neutral ships; placement checks remaining supply before each ship. All four allied ships suppress placement, and three allies permit only one new pirate. Tests cover zero to four allied ships with both empty and full remaining neutral supply, including supply released by Hegemony.

Viewer 0.1.109 defaults reclaim attempts to the cheapest eligible other city that permits roll boosts. Self-targeting remains available and is the fallback when no boostable city exists; explicit source selections are preserved. The cheaper-source warning no longer recommends losing roll boosts just to save range cost. Influence regression tests and Svelte/build checks pass. Engine remains 0.4.81.

Viewer 0.1.110 splits cultural influence into map-only hex selection, a building choice limited to that hex when needed, source selection, and payment. Single eligible buildings skip the second choice. Undo/Back navigates setup locally. Payment has one direct Influence/Arts button per method with its cost and maximum roll boost; same-hex sources show a no-boost warning. Regression checks cover map-only selection, backwards navigation without submission, and desktop/mobile confirmation. Engine remains 0.4.81.

Viewer 0.1.111 replaces influence payment action text with a numeric action cost and the shared action icon, retaining accessible labels and tooltips. Action details and maximum boost share a row on desktop, with responsive wrapping when space is limited. Engine remains 0.4.81.

Viewer 0.1.112 adds Hand, Discarded actions and Discarded events tabs to Cards. Discards show engine pile order with the top card first, counts and expandable full rules including battle uses. Verified both piles in the local saved-game preview; Svelte and production build pass. Engine remains 0.4.81.

Viewer 0.1.113 / engine 0.4.82 fixes embarked naval defenders rolling dice and being eligible as direct combat casualties. Sea battles now admit only ships as fighters; excess passengers still resolve separately after ship losses. Verified against the reported Joyful-kraken-3479 battle and all 20 combat integration tests, including ship-only dice and remaining transport capacity.

Viewer 0.1.114 / engine 0.4.83 corrects E17 (A Splendid Year) to grant its stated 3 food instead of 2. Printed English card E17 confirms the 3-food reward. Also fixes Conversion when reclaiming an influenced building: the acting player is not treated as their own defender, and attempt listeners run once. Regression coverage checks the food reward and reclaim roll bonus.

Viewer 0.1.115 / engine 0.4.84 separates the natural influence die roll from advance bonuses in journal messages, for example “rolls a 2 (+1 bonus = 3)”, including success and failure outcomes.

Viewer 0.1.116 / engine 0.4.85 shortens influence roll bonuses to “rolls a 2 (+1)”.

Viewer 0.1.117 makes hover more audible, sustains action sounds longer, and adds battle-roll, unit-loss and ship-sinking cues. Action sounds wait for browser audio to resume and respect mute cancellation. Adds a local-only sound tester. Engine remains 0.4.85.

Viewer 0.1.118 shows floating resource icons for bartering, research rewards and other gains without a map origin. City and collection gains retain their map locations; other rewards identify the civilization without inventing a city. Storage waste is excluded. Engine remains 0.4.85.

Viewer 0.1.119 queues brief public-action notices while watching other players live, naming their civilization and research, buildings, moves or rewards. Spectators see all players. Initial snapshots, own actions, repeated states and undo do not produce notices. Replay uses its existing captions. Engine remains 0.4.85.

Viewer 0.1.120 keeps chat accessible during civilization selection: a non-modal picker includes a Chat shortcut and hides while table activity is open, preserving selection when returning. Verified opening chat and returning in a fresh draft. Engine remains 0.4.85.

Viewer 0.1.121 keeps civilization selection beside chat on screens at least 1100px wide, switching between panels on smaller screens. Verified both panels remain visible without overlap on desktop. Engine remains 0.4.85.

Viewer 0.1.122 / engine 0.4.86 fixes Bartering to allow an action, objective, or wonder card from hand, including when no action cards remain. Public cards in play are excluded. Updates advance wording and verifies all three discard types, resource reward, action cost, and once-per-turn restriction.

Viewer 0.1.123 / engine 0.4.87 fixes Rapid Recruitment crashing when Vercingetorix is recruited alongside infantry. Leader placement prompts use the leader name. Existing pending recruitment choices can continue without replay or saved-data edits. Regression coverage checks keeping and deploying both newly recruited units.

Viewer 0.1.124 / engine 0.4.88 corrects Rapid Recruitment timing: recruiting Vercingetorix does not trigger his own ability for him or accompanying units. A later Recruit action in his city, including in the same turn, remains eligible. Clarifies the ability text and tests both cases. Community timing discussion (not an official designer ruling): https://boardgamegeek.com/thread/2814396.

Viewer 0.1.125 / engine 0.4.89 extends the agreed leader-city timing to Leonidas: his own recruitment grants no culture, but subsequent recruitment in his city does. Regression tests also confirm Imhotep gains no idea from his own recruitment and does gain one on a subsequent recruitment. Recruitment listener audit found no other leader-specific post-recruit reward besides Leonidas and Vercingetorix; cost discounts and Imhotep activation already inspect the pre-recruit position.

Viewer 0.1.126 / engine 0.4.90 fixes Loyalty tactics rendering using the Celtic controller as the combat participant. Eligibility now uses the Barbarian army and its combat role while cards remain from the Celtic hand. Regression uses disjoint unit IDs; existing pending choices need only a refresh.

Viewer 0.1.127 / engine 0.4.91 counts Mercenaries targets by distinct Barbarian army hex, not individual units, so selection limits and payment are per army. The prompt explains the grouping. Revolt waiting text explicitly asks for a city for the free infantry.

Viewer 0.1.128 / engine 0.4.92 prefers human-city trade routes over Barbarian routes for Celts with Currency, after maximizing route count. This preserves food/gold options in actual rewards and prevents false unavoidable-food-waste forecasts.

Viewer 0.1.129 names publicly completed objectives in replay and live action captions, including existing recorded frames, without duplicating their completion effect.

Viewer 0.1.130 / engine 0.4.93 preserves mixed mood/culture allocations for variable token payments such as Uprising, while ordinary costs still remove unnecessary resources.

Viewer 0.1.131 / engine 0.4.94 allows New Colonies to disembark into adjacent unexplored regions using land exploration, including orientation choices, terrain effects and the reveal undo boundary.

Viewer 0.1.132 / engine 0.4.95 treats undefended city captures as battles for Captivi, Embalming, Heroic General and battle objectives. Fast War separately requires opposing Army units; defended-city and casualty objective requirements remain intact.

Viewer 0.1.133 shortens the Barbarian map guide and removes its two trailing caveats to leave more map visible on mobile.

Viewer 0.1.134 lets the Barbarian, Pirate, Trade Routes and Regions guides collapse to a title bar while keeping their map overlays visible.

Viewer 0.1.135 / engine 0.4.96 exposes Rituals happiness payment allocation and allows food-distribution events to target other players at their storage limit; excess food is wasted normally.

Viewer 0.1.136 shows current food / storage limit with the food icon beside each food-distribution recipient, without warning text or disabling full recipients.

Viewer 0.1.137 aligns recipient food counts beside the selection checkbox rather than stretching the count across half the row.

Viewer 0.1.140 adds the Market trade-income bonus and its per-opponent-turn limit to the compact building description in every supported language.

Viewer 0.1.141 adds arrows from sea spaces to every adjacent unexplored hex in the sea-route guide, alongside existing Navigation perimeter routes.

Viewer 0.1.142 / engine 0.4.99 removes claimed Great People from the Event discard and excludes Great People in the Action discard from Event reshuffles. Existing saved games are not migrated.

Viewer 0.1.143 uses printed card names in waiting-status labels, matching event popups (for example Major Earthquake).

Viewer 0.1.144 / engine 0.4.100 adds combat estimates to attack confirmation and selected tactics, Siegecraft and Steel Weapons choices. An isolated worker runs 2,048 battles with the real engine, an independent random stream, public information only, and explicit no-retreat / no-additional-tactics and casualty assumptions. Attack previews compare affordable Siegecraft options and declining Steel Weapons. Unsupported decisions show no estimate. Results are cached, selection changes cancel old workers, and simulations stop before capture rewards.

Viewer 0.1.145 enriches cultural-influence recap captions with success/failure, target civilization and building (or unit), without coordinates. Pending rolls stay pending until the boost response resolves; existing public recordings are supported. No engine or saved-data changes.

Viewer 0.1.147 / engine 0.4.101 restricts Great Gardens' resource choices to the city containing the wonder. Plains reached through Husbandry still qualify, other terrain keeps its normal resources, and both previews and submitted collections use the same city-specific rule. The rule applies to existing saves when loaded; completed historical collections are unchanged.

Full-game replay no longer reserves room below chat for the hidden last-turn recap. On mobile this restores a usable message viewport and composer. Last-turn recaps retain their panel spacing. Verified with collection/wonder regressions, 827 frontend tests, all locales, type checking, production build, and phone-sized embedded chat previews. The broader advances test suite still has an unrelated stale cultural-influence log expectation (`rolls a 2` versus `rolls a 1 (+1)`).

Viewer 0.1.148 / engine 0.4.102 uses Anarchy's remaining cubes when forecasting government research events. Eligible government advances no longer show an event warning; ordinary research still does, and the general warning is hidden when available choices have different outcomes. The journal also records the unchanged event counter. Anarchy resolution now preserves other players' cubes and does not add an event marker for card-granted advances that already bypass the counter. No historical games are rewritten.

Verified with 832 frontend/engine tests, Anarchy and Dogma Rust regressions, locale validation, type checking, production build, and a browser preview of Dogma with one event marker remaining. Rule source: the printed Revolution: Anarchy card in the English event deck scan linked in `docs/card-text-audit.json`.

Viewer 0.1.149 / engine 0.4.103 restores missing Anarchy cubes when loading saves affected by the old cross-player removal bug. Surviving Anarchy victory points give the exact unused cube count; recovery adds only missing cubes per player and preserves existing effects and scores. This repairs both research previews and execution without replaying historical moves. Verified against a private backup of the reported game, including Dogma research and Undo, plus 835 frontend/engine tests, targeted Rust Anarchy tests, all locales, type checking and production build.

Viewer 0.1.150 / engine 0.4.104 fixes tactics listener ordering (including High Ground against Flanking) and preserves older pending tactics responses. Blockade now requires two ships together at another human player's port. Forced Labor permits construction in an unactivated angry city while retaining its one-activation limit. Viking ship conversion takes priority over passenger-only map landings, explicitly labels conversion, and counts transported armies only once against the stacking limit. Historical game results are not rewritten.

Verified against the reported finished game's public combat log, 95 targeted Rust tests, 836 frontend/engine tests, locale validation, type checking and a production build. Rules: publisher's Monumental Edition rulebook pp. 31 (Forced Labor) and 35 (Shipcraft). The broader advances suite retains the previously documented unrelated cultural-influence log snapshot mismatch.

Viewer 0.1.151 / engine 0.4.105 separates Carthage Draft payments from leader tokens and limits Draft to one unit per Recruit action, including mixed ship/infantry recruitment. Cartography resets for each Move action, including Hanno’s free Navigator move. Civil War now resolves exactly one branch and Myths protects mood without preventing the required infantry loss. Qin Shi Huang’s Tactician can be paid once per battle, with declines leaving it available in later rounds.

Replay and spectator hex inspection now show public units and buildings from the displayed frame. Transported units remain visible in ship-stack badges and are marked aboard in hex details. The mobile movement heading uses separate control and route rows. Shipping Routes was checked: its objective calculation considers ships independently of settler routes. No historical game data was edited.

Verified with 846 frontend/engine tests, 54 incident/tactics Rust tests, 16 locales, type checking, production build, and 390px browser checks for movement, spectator inspection and historical passenger counts. Printed sources: Carthage board https://boardgamegeek.com/image/7553246 (gold replaces Draft tokens only), Qin card https://boardgamegeek.com/image/9490518 (once per battle), Civil War event scan recorded in docs/card-text-audit.json.

Viewer 0.1.152 renders transported units as individual 3D pieces alongside their ships, with spacing for mixed stacks. Nested and flattened passenger records are deduplicated. Removed the forced passenger badge; normal badge preferences still apply. Verified in a browser with two ships and two passengers, plus 847 frontend tests, locale validation, type checking and production build. Engine remains 0.4.105.

Viewer 0.1.153 prefers an eligible free collection when opening Collect from a city or terrain shortcut, including Free Economy and Acamapichtli's Tributes. City-specific eligibility prevents selecting Tributes outside his city. When all available tiles fit collection capacity, single-choice tiles are preselected while multiple-choice tiles such as Ports remain open for the player's resource choice. Verified with 849 frontend/engine tests, including both controller regressions, locale validation, type checking and production build. Engine remains 0.4.105.

Viewer 0.1.154 keeps an additional collection tile visibly selected when it exceeds capacity. Collect stays disabled until the player removes a selection; invalid quotes also clear stale action previews while retaining the draft. Bonus and storage forecasts continue to consider only legal additions. Verified with 850 frontend/engine tests, including over-selection and recovery, locale validation, type checking and production build. Engine remains 0.4.105.

Viewer 0.1.155 / engine 0.4.106 measures effect ranges along revealed spaces, never through unexplored regions or off-board gaps. This fixes Tech Exchange/Inspiration, Mercenaries, civilization and leader proximity abilities, and distance-based objectives, Provinces and Knut scoring. Revealed detours count normally; disconnected positions do not supply a measurable distance. Trade routes, cultural influence, Husbandry and movement retain their existing path-specific restrictions. Existing recorded results are not rewritten.

Rule source: the official Monumental Edition rulebook, page 36, “Spaces”: https://wizkids.com/posters/repository/wizkids/Clash-of-Cultures---Rulebook---WEB---2021-02-05-compressed.pdf. Verified with 850 frontend/engine tests, 55 targeted Rust tests, locale validation, type checking and production build. Regression cases cover blocked paths, longer revealed detours, sea paths, off-board gaps, Tribute Empire and Colony. Synthetic range fixtures now place their contacts and connecting paths on revealed board spaces.

Viewer 0.1.156 / engine 0.4.107 lets combat estimates resolve the fixed “Pirate ship destroyed” gold reward between rounds, including zero-gold rewards. Estimates now continue from attack confirmation and tactics selection against pirates. Live game state and post-combat reward choices remain unchanged. Verified with 851 frontend/engine tests, deterministic non-mutation and tactics-step regression coverage, locale validation, type checking and production build.

Viewer 0.1.157 simplifies Great Person acquisition prompts: the Take card button carries the culture cost once, with a separate Pass button and an effect preview. Great Diplomat is labeled active when taken; hand cards show their action cost. Acquisition instructions are collapsible in event explanations, and public Great Person text no longer repeats them in the effect. Verified with 851 frontend tests, locale validation, type checking, production build and an approved local browser preview. Engine remains 0.4.107; no saved-data changes.

Viewer 0.1.158 / engine 0.4.108 checks City States against the original city's size and mood when activated, before construction changes its size. Requirements survive deferred rewards and reloads, and exhausted substitute cities are excluded. Pirate token rewards now count destroyed ships across the battle, allow a mood/culture split, and grant nothing for a retreat without kills. Existing per-ship gold rewards are retained. Completed historical actions are not rewritten.

Sources: official Monumental Edition rulebook, page 33 (City States explicitly allows size 2 growing to size 3 with a size-2 substitute) and page 27 (one gold and one mood/culture per pirate eliminated, regardless of winner). Verified with 32 Greek/combat Rust tests, 851 frontend/engine tests, 17 locales, type checking and production build. Regressions include Observatory card draw plus reload, both fleets wiped out, mixed token rewards, and zero-kill retreat.

Viewer 0.1.159 defaults both city shortcuts and main action entry points to eligible free Collect and Increase Happiness variants, including Voting. Happiness defaults are validated against the selected city, costs and leader restrictions. Explicit paid selections remain available. Verified with 851 frontend/engine tests, locales, type checking and production build. Engine remains 0.4.108.

### 0.1.160 — Translated action labels

Shorten French toolbar labels and constrain translated labels to their own buttons,
with ellipsis for overflow and full action names retained in tooltips. Verified the
French preview, Svelte checks, all 17 locale catalogs, and the production build.

### 0.1.161 — Compact combat preview

Keep battle odds and a Details expander on one row, with losses, assumptions and
comparisons inside. Group defenders inline and remove duplicate leader/estimate
dividers in movement confirmation. Verified collapsed/expanded combat preview,
Svelte checks, locale checks, and production build.

### 0.1.162 / engine 0.4.109 — Captives in wonder payments

Apply civilization payment conversions to wonder costs before checking availability.
Human Sacrifice can now pay wonder culture costs directly with captives, including
through the normal wonder construction button. Verified a local copy of the reported
Placid-estuary-1587 purchase, regression coverage for availability and spending,
frontend/engine tests, locales, type checking and production build. No saved data edited.

### 0.1.163 / engine 0.4.110 — Explorers supply explanation

Explorers writes “No free settler gained: none left in supply.” to the journal when
all four settlers are in play. Verified exhausted and available supply paths,
frontend/engine tests, locale checks, type checking and production build.

### 0.1.164 / engine 0.4.111 — Great People with Idol and Shogunate

Great People remain playable for an available free advance even when their secondary
effect cannot be used. Idol checks card prerequisites after its own event resolves
and with the free action allowance; Great Engineer checks its optional construction
against the same follow-up state. This includes Great Engineer through Alexander
and Shogunate at zero actions. Verified both abilities, advance-only and construction
paths, frontend/engine tests, locales, type checking and production build.
Rules reference: https://wizkids.com/posters/repository/wizkids/Clash-of-Cultures---Rulebook---WEB---2021-02-05-compressed.pdf (p. 34).

### 0.1.165 / engine 0.4.112 — Tributes collection availability

Acamapichtli's Tributes only enables collection when he occupies an owned city
of size 3 or less that can still activate. At zero actions, being outside a city
no longer enables the Collect button. Verified eligible, oversized and exhausted
cities, normal paid collection, all 856 tests, locales, type checking and build.

### 0.1.166 / engine 0.4.113 — Diplomacy, boarding, pirate raids and Epic length

Great Diplomat leaves the playable hand and has a separate regular action to end
its treaty, without Subterfuge or Shogunate. Historical card declarations remain
replayable. Boarding across several ships cannot move a land unit twice in one
Move action. Claiming a Great Person no longer skips pirate raids on later players.
Epic now ends after 8 ages; setup labels, the age track and final-turn warnings agree.
Verified regression tests, reported-game local reproductions, locale validation,
Svelte checking, status-phase tests and the production build. No live saves edited.

### 0.1.168 / engine 0.4.115 — Persisted action queues

The current turn owner can plan while another player places a replacement settler
or makes Technology Trade's final advance choice. The real decision stays pending;
normal controls display a projected board, the action-bar Undo edits the queue,
and Wait for choice pauses planning. Private queues are stored in the game and
revalidated/executed by the server after all earlier reactions finish, including
when the planner is offline. End turn is a terminal intent. Battles, random draws,
exploration and actions requiring another player stop planning. Failed replay
retains the suffix and reports an error, with an explicit discard control.

The local `/async-preview.html` tests both cases through the production controller
and engine. The research chooser no longer repeats its advance-selection hint.
Validated 886 web tests, 48 engine unit tests, 21 action-card tests, 6 queue tests,
17 locales, Svelte checks, build, and engine protocol/replay/undo checks. The broad
Rust suite still has an unrelated cultural-influence log snapshot mismatch, also
reproduced on the pre-release main revision. The Raiders UI test now selects a
revealed two-space path, matching the existing revealed-distance rule.

### 0.1.169 — Continue queued movement after capture

Keep movement queries on the projected planning board when the server confirms
a predicted undefended-city capture. Previously the confirmation restored the
pending settler response as the query state while the UI still showed planning,
so other groups lost their destinations. Regression coverage checks the complete
capture/confirmation/queue/settler-response sequence, including remaining group
moves at zero actions. The local async preview now retains the in-progress Move.

On mobile, Finish Move has its own row; the waiting civilization, choice and queue
count share the full panel width above the Wait button. Verified with 888 web tests,
17 locale catalogs, Svelte checks, production build and a phone-sized reconstruction
of Gemmed-swan-9447's public board position. Engine remains 0.4.115; live saves are unchanged.

### 0.1.170 — Compact pending-choice label

Show the waiting civilization and its pending choice together, separated by a dot,
wrapping naturally when space is limited. The queued count remains below, and the
Wait button keeps its own row on mobile. Verified Svelte checks, production build
and the mobile preview. Engine remains 0.4.115.

### 0.1.171 / engine 0.4.116 — Wonder and Defiance objectives

Wonder qualifies immediately only after the game's first Wonder construction, or
at status phase when its owner was the only player to construct Wonders in the
last round. Construction history survives captures and destruction. Defiance
requires winning as defender and eliminating at least two enemy units; it is no
longer restricted to barbarians or city battles. Updated descriptions in all 17
locales. Verified 31 objective/wonder tests, 888 frontend tests, localization
validation, Svelte checks, production build and engine compatibility checks.

### 0.1.172 / engine 0.4.117 — Pakal, diplomatic payments and Roads

Payment search now tries every resource-conversion alternative, allowing Pakal to
construct with one culture and one remaining resource in his city. Breaking Great
Diplomat transfers two culture to the defender, including undefended captures,
and records the gain. Roads offers paid one-space moves to or from owned cities;
route execution honors the chosen payment and terrain exception, allowing units
to regroup in a later Move action. Updated diplomat text in all 17 locales.
Verified 890 frontend tests, targeted payment, Roads, Rome and Great Person Rust
tests, Svelte checks, locales, production build and engine compatibility checks.
The broader advances suite retains its known unrelated cultural-influence log
snapshot mismatch. Existing game history is not repaired.

### 0.1.173 / engine 0.4.118 — Queue free research after turn three

The Research menu offers the next free advance as soon as a player has finished
round three, while later players finish their turns. The private, editable choice
survives entry into status phase and resolves only when that player's real research
request is reached. Invalid choices ask again; earlier rounds and the final age do
not offer this queue. Previously saved status-phase choices remain compatible.
Verified 894 frontend/engine tests, locales, Svelte checks, production build and
engine compatibility checks.

### 0.1.174 — Preserve the research availability filter

Opening research no longer overrides the saved availability filter. Queued free
research previously forced Available, while ordinary research forced All. Both
entry points now honor the player's saved preference, including after refresh.
Verified preference persistence tests, Svelte checks and production build.
Engine remains 0.4.118.

## Viewer 0.1.175 / engine 0.4.119

Restore Great Library's borrowed advance listeners when loading saved games.
Borrowed effects such as Free Education remain usable across requests and expire
without crashing End turn. Loading does not grant the advance's one-time bonus.
Verified a reload/payment/end-turn regression and the reported Gemmed-swan save
locally. The existing Great Gardens error-message assertion also fails on the
unchanged baseline. No live game data repair is included.

## Viewer 0.1.176

Keep player avatars, names and supporter badges on one line. Long names use an
ellipsis instead of wrapping below the avatar; the card tooltip retains the full
name. Verified desktop and mobile layouts and Svelte checks. Engine stays 0.4.119.

## Viewer 0.1.177 / engine 0.4.120

Exhausted-land placement now excludes spaces containing any player's units,
including the active player's own units. When no eligible empty space remains,
the placement is skipped. Regression coverage includes friendly and enemy
infantry and settlers; all 39 incident tests pass.

## Viewer 0.1.178 / engine 0.4.121

Negotiations now protects the partner's cities even when no units occupy them,
including cities defended only by a fortress. Regression tests verify that both
fortified and unfortified cities are reachable before Negotiations but blocked
on the opponent's turn while the effect is active.

## Viewer 0.1.179

Generic resource gains appear above the civilization's oldest remaining city in
the displayed board state. Tile-specific gains keep their existing positions;
players without cities retain the screen-position fallback. Replay uses its
historical cities. All 14 resource tests and UI checks pass. Engine stays 0.4.121.

## Viewer 0.1.180 / engine 0.4.122

Allow the turn owner to queue safe actions while another player considers a
passed Great Person, chooses a Great Diplomat partner, or places a settler from
Population Boom or Migration. The existing Wait for choice control remains
available. Preserve queued actions and the Wait preference as the unresolved
Great Person offer passes between players. Verified 10 engine queue tests and
3 browser-controller tests covering queueing, Undo, Wait and resumed execution.

## Viewer 0.1.181 / engine 0.4.123

Correct Revolution: “Et tu, Brute?” (formerly Guillotine). Choosing a replacement
leader preserves other unused leaders; only taking 2 VP prevents future leaders.
With no unused leaders remaining, the event grants no VP. Update the card name
and choice explanations. Verified the incident regression and eight bridge tests,
including recruitment availability after replacement death and reload.

## Viewer 0.1.182 / engine 0.4.124

Tribal Allies selects barbarian armies on the map before offering payment.
The selection shows the total one-food cost; skipping or declining payment costs
nothing. Food and gold substitution remain supported. Previously pending payments
continue into an army selection. Includes a restartable local preview and six
regressions covering selection, payment, cancellation, and old pending payments.

## Viewer 0.1.183

Disable End turn and remove its ready highlight once End turn is queued while
waiting for another player's choice. Close any end-turn confirmation in that
state. Undo remains available to remove the queued End turn and enable it again.
No engine update required.

## Viewer 0.1.184

Highlight Autocracy abilities granted by Man God in the research tree with an
“Ability active · Man God” badge. Explain that these abilities are not researched
advances and grant no extra advance or victory points. Preserve research locks,
ownership and availability. Includes dark-mode styling, all supported translations,
and regression coverage for partial grants, removed grants and Great Library loans.
No engine update required.

## Viewer 0.1.185

Enforce collection capacity for map and resource-choice interactions, preserving
the valid selection and preview when an extra tile is rejected. Selected
dual-resource tiles can be deselected from the map; resource replacement remains
available through the resource list. Add regressions for the four-tile limit,
dual-resource choices, deselection and Ballcourts capacity. No engine update required.

## Viewer 0.1.186 / engine 0.4.125

Filter Scouts when the opponent cannot play tactics or the attacker has passed,
while preserving attacking Scouts and Viriatus's Loyalty. Show the opponent's
public tactics commitment without exposing the card identity. Correct private
card-log filtering and hide pending tactics in both combat state and discard piles.

Allow action planning during opponents' Era of Stability token rewards, but not
its exhausted-land choice or mood-loss events. Preserve queued actions across
recipients. Normalize unordered collection-resource alternatives so Egypt's Flood
Plains collection and Metallurgy choices can be queued while waiting for a settler.

Export cumulative BGS time increments: credit genuine information reveals and
player handoffs, not deterministic sub-actions, queue edits, Undo or Redo. Existing
saves start from zero counters; credits survive history navigation and reload.

Prune impossible wonder-payment conversion branches without limiting legal
payments. Architecture payment views that took seconds now take roughly 9–10 ms
in the local WASM benchmark. Publish the matching viewer and engine together.

Verified 913 frontend tests, 199 targeted Rust tests, locale and type checks,
engine protocol/timing checks, wonder-payment benchmarks, and desktop/mobile
tactics browser checks. Broader Rust suites retain unrelated influence-log and
Great Gardens error-text snapshot mismatches; those fixtures were not changed.

## Viewer 0.1.187 / engine 0.4.126

Fix City Development's free Temple construction when State Religion is available.
Only apply State Religion when the building cost contains food to waive; free
Temples neither require an impossible food discount nor consume its once-per-turn
use. Preserve normal construction, Great Engineer, Architecture substitutions,
Temple rewards and Dogma follow-ups. Regression coverage includes both card copies,
Egypt/Greece, and used/unused State Religion. Publish the matching engine and viewer.

## Viewer 0.1.188 / engine unchanged (0.4.126)

Resource reward choices use a compact Gain resources heading and accessible icon
controls for Back and Cancel. Great Prophet exposes eligible Temple choices in
Cities even after the final action, without normal construction activation or
mood-loss warnings. Choosing the city continues to the card's optional payment
rather than submitting a normal Construct action. Regression coverage includes
neutral and angry activated cities, zero actions, declining, payment, and opponent
views. These presentation changes ship in the viewer's bundled rules bridge;
the deployed game engine remains unchanged.

## Viewer 0.1.189 / engine unchanged (0.4.126)

Anchor the chat composer and Send button at the bottom of the activity panel,
letting the message list fill and scroll within the remaining space. Browsers
without `::details-content` retain the protocol's bounded message list. Position
the activity close button in the top-right corner with a 44px touch target, reserve
space for it in the tabs, and separate the mobile minimize control from it.
Includes desktop/mobile browser layout regression checks with empty, short and
long chat histories. No engine or bundled rules bridge changes.

## Viewer 0.1.190 / engine unchanged (0.4.126)

Refresh all 17 localization catalogs with 455 current messages per catalog and
translate 18 existing user-facing errors. Include complete objective restrictions,
updated rules, queue controls, combat estimates and dynamic captions. Repair Rust
continued-string extraction, add a read-only source drift gate, and test shipped
catalogs against current rules. Bound generic template matching to avoid partial
prose translation, retain player names, and fix nested tooltip translation.

Show an accessible retry notice when a language download fails. Use stable close
control markers instead of translated labels for mobile panel layout. Verified
938 frontend tests, 3 extraction tests, catalog/placeholder and source checks,
type checks, production build, and desktop/mobile French objective, retry and
Chinese language-switching browser checks. No engine update required.

## Viewer 0.1.191 / engine 0.4.127

Great Wall now applies its first-round -2 combat value to the attacker, not the
owner's defending army, and attributes the modifier to the correct combat log.
Preserve the happy-city condition and automatic defense against Barbarians.

Vercingetorix's Rapid Recruitment accounts for available adjacent deployment
capacity when recruiting from a full city stack. Require enough placements to
leave legal final stacks without changing normal recruitment limits, costs or
leader timing. Direct placement remains distinct from movement, with no terrain
entry restrictions or movement use; newly placed units may subsequently move.

Barbarian spawning excludes adjacency to other human players' cities, not other
Barbarian settlements. The sanitized Celts/Maya board regression now offers B4,
C2, C3 and E2 while correctly excluding C5 beside the Maya city. Preserve normal
distance-two priority, adjacent fallback and terrain/occupancy restrictions for
both Tribal Allies and incident spawning. No live game moves or history edits.

Verified 941 frontend tests, 224 targeted Rust tests, extraction/catalog checks,
type checks and matching engine/viewer builds. Existing unrelated Great Gardens
error-text and Builder Epic-length test expectations remain unchanged.

## Viewer 0.1.192 / engine unchanged (0.4.127)

Translate the complete Great Person acquisition rule as one message, preserving
both culture-cost icons in all 17 catalogs. Share the rule between active event
decisions, off-turn card offers and Calendar previews. Fix source extraction so
punctuation-prefixed visible Svelte prose is no longer mistaken for a selector.

Calendar's Great Person preview now separates the name, civil effect, event
effects and card acquisition. Put the civil effect first for mobile readability,
and use explicit keep-on-top / put-at-bottom controls with the actual payment.
Ordinary Calendar events retain their previous presentation. Preview metadata
comes only from the inspecting player's already-visible request, never the
private shuffled deck; opponent and spectator views remain redacted.

The Rust changes are presentation metadata in the viewer's rebuilt WASM bridge;
no game rules or deployed engine update is required. Regression coverage includes
947 frontend tests, 4 source-extraction tests, all-locale resource preservation,
private previews, free/paid keep-bury responses, zero-culture cases, public/free
Great Persons, and desktop/mobile browser checks in English and French. Retain
French objective/retry and Chinese locale-switching browser regressions too.

## Viewer 0.1.193 / engine 0.4.128

Calendar look-only previews are bounded live updates. Opening, keeping the top
card, or cancelling with Undo adds no committed actions, journal entries, board
frames or clock credits. Preview requests remain owner-only, and speculative
empty-deck shuffles leave the authoritative deck and RNG unchanged. Looking seals
prior committed undo history; cancelling only closes the preview. A paid burial
commits the existing start/payment action pair, preserving payment Undo/Redo
until another reveal. Saved previews, legacy recorded prompts, private queues
and current-state replay retain their respective history and privacy boundaries.

Research now advertises legal card and leader alternatives for each advance,
including Great Scientist, Merchant and Warlord, the other direct research Great
Persons, research action cards, and applicable leader abilities. Explicit source
buttons use the existing card/ability flow and show action/token costs separately
from research resource costs. Ordinary research stays a separate deliberate
purchase; selecting an advance never automatically spends a source. Availability,
prerequisites, ownership, Shogunate limits and private hands are respected, and
existing free-advance decisions do not show redundant alternatives. Aqueduct and
Synergies retain their dedicated explanations.

Publish the matching engine and viewer together. All 17 catalogs include the
new wording. Regression checks cover repeated look/cancel cycles, payment
Undo/Redo, replay and privacy, prediction safety, empty-log state refreshes,
research-source eligibility and explicit purchases, plus English/French desktop
and mobile browser flows. Existing Great Person localization, Synergies/Aqueduct,
French objective/retry and Chinese locale-switching browser checks are retained.
No live game moves or historical game-state repairs are part of this release.

## Viewer 0.1.194 / engine 0.4.129

Civilization advances tied to a specific government advance now unlock immediately
when that advance is acquired. In particular, Babylonia's Dogma installs Ziggurats
without needing a save/reload, so changing away from Theocracy no longer tries to
remove a missing listener. Reacquiring Dogma restores the Temple payment benefit.
The generic any-government unlock path remains available for other civilizations.
Publish the matching engine and viewer together; existing saves and history are
not rewritten.

The accompanying CI repair handles private queue actions in the native log
renderer, applies the pinned Rust formatter, refreshes stale test expectations,
and keeps snapshot checking read-only to avoid races between parallel fixture
readers and writers. Native regression coverage exercises the live government
change and reacquisition sequence rather than relying on reload to repair it.

## Viewer 0.1.195 / engine 0.4.130

Spy's player picker shows Action, Objective, and Wonder card counts beside each
eligible target, including zero counts. Counts describe the cards Spy can inspect
and exchange: private Great Person cards count as Action cards, while public
Great Person cards remain excluded. Only counts are exposed before choosing a
target; card identities and rules stay hidden until the existing reveal step.

The compact count rows reuse existing localized labels, wrap on narrow screens,
and are included in each target button's accessible description. Selecting a
player still requires the existing Confirm step. Regression coverage includes
both Spy copies, three- and four-player games, redaction and spectator privacy,
public-card exclusions, and English/French desktop and mobile layouts. Publish
the matching engine and viewer together; rules and game history are unchanged.

## Viewer 0.1.196 / engine 0.4.131: Calendar incident undo, event food distribution and tactics localization

An existing Calendar lets its owner undo an action that draws the current top
event during their turn, without requiring an explicit preview first. Their own
incident choices remain undoable until control passes to another player or a
new hidden-information boundary is crossed. Dice, other card draws, replacement
events and empty-deck reshuffles still seal undo. The implicit preview seals
older actions, so undoing the trigger cannot also refund Astronomy or a prior
paid burial. Acquiring Calendar in the triggering research does not qualify,
including an incident deferred through Great Mausoleum. Undo prediction keeps
this knowledge boundary; undo/redo cannot farm clock credits.

Tactics restrictions are now translated separately from the complete card effect,
using the engine's bounded restriction grammar. This prevents broad translation
templates from corrupting phrases such as “Requires your Army in the battle”
when punctuation and an effect follow them. Existing catalog translations and
resource icons are preserved, including Army-or-Ship alternatives. Regression
coverage checks all 16 tactics descriptions across all 17 catalogs, plus the
built English/French desktop and mobile viewer.

Food distributed to other players by A good year, An awesome year and A fantastic
year must go to a recipient with room whenever possible. Eligibility is checked
again after each individual food award, using that player's actual food limit.
Repeated awards to the same player remain legal while they have capacity; normal
waste remains possible only when all eligible opponents are full. The active
player and NPC Barbarians/Pirates do not count as recipients. Fixed rewards for
all players are unchanged.

## Viewer 0.1.198 / engine 0.4.133: avoid redundant one-step Roads payments

The movement preview omits a paid Roads route when a legal ordinary route
reaches the same adjacent hex without a useful terrain benefit. This includes
one-step attacks, where battle stops movement regardless of the terrain, and
non-Mountain/non-Forest destinations. One-step Roads still appears when it alone
makes the move legal (for example, bypassing an existing Mountain restriction),
or when entering a Mountain or Forest without combat can avoid that terrain's
future movement restriction. Two-space Roads routes, alternative payment
methods, and the server's validation of saved actions are unchanged.

## Viewer 0.1.197 / engine 0.4.132: benefit-aware cultural-influence sources

Reselecting the same influence destination—through the map or its building
button—keeps an explicitly selected source while it remains eligible. Clicking
an already selected target's hex no longer clears its building/source when the
hex has multiple buildings. Changing the destination or losing source eligibility
still resets the choice. Switching between Arts and ordinary influence for the
same destination also preserves a valid source.

At equal upfront resource and action cost, defaults compare the exact chance of
success without paying for a roll boost (including roll bonuses and an available
Buddhism reroll), then the option to boost, then source-dependent success rewards.
Darius's city therefore wins otherwise equivalent attempts for Cultural Unity's
extra mood token, including Arts and Zoroastrianism unit conversion. The source
buttons and payment summary show that bonus. Payment buttons grow to fit wrapped
labels and boost limits on narrow screens. Common rewards such as Conversion
and Code of Laws do not distinguish sources. Mood tokens have no storage cap.

The existing reclaim preference for another boostable city remains, even if it
has a range fee; outside that existing exception the default does not buy extra
range or spend an extra action for a potential benefit. Explicit choices always
win, including a city without Ashoka or Darius. Equal outcomes retain stable
ordering. Cheaper-source recommendations no longer suggest sacrificing success
chances, boosting, or a source reward merely to save range cost.

The engine supplies source-dependent success rewards through the same pure
helper used to grant them, with no RNG inspection or state mutation. This changes
preview metadata and selection, not influence rules, saved states or history.
Regression coverage includes real Arts and unit conversions, Darius's exact
position, moved/missing leaders, uncapped rewards, Ashoka plus Conversion and
used rerolls, manual selections, map/list reselection, and English/French desktop
and mobile browser flows. Publish the matching viewer and engine together.

# Viewer 0.1.199 / engine unchanged (0.4.133)

Research highlights missing advances required by wonders in the viewing player's
private hand, without exposing opponents' cards or highlighting requirements
already satisfied. The compact two-line hint reads “Required for [wonder name]”
and “Wonder in your hand”, translated in every supported locale.
Alternative research cards and abilities use a compact inline
layout with numeric action costs and action icons. Research payment allocation
omits redundant explanatory text and totals while retaining explicit confirmation;
other payment pickers are unchanged. Regression coverage includes private-hand
filtering and English/French desktop/mobile research flows.

# Viewer 0.1.200 / engine 0.4.134

Player hovercards now open only over the player's name/avatar, not the surrounding
civilization tile. Live combat decisions share a compact journal-style force table:
only engaged attacker IDs count, alongside surviving defenders, dice and public
combat-value effects. Fortress round-one dice/protection and activated versus
conditional Steel Weapons use the engine's existing rules. Unresolved choices,
tactics and dice-symbol effects are excluded explicitly in the tooltip. Duplicate
totals and the generic tactics instruction are removed.

The read-only public projection shares pure combat listeners without executing
payments, tactics, rolls or mutations. Existing battle resolution and saved history
are unchanged. New UI strings are translated in all 17 locales. Publish the matching
viewer and engine together.

# Viewer 0.1.201 / engine 0.4.135

Cultural Takeover removes barbarian units and offers a replacement unit only after
successfully taking over an eligible size-one barbarian city center. Successful
influence of a Market or another building no longer removes the barbarian army or
creates an infantry unit. Eligibility is captured before city ownership changes;
failed attempts and empty settlements retain their existing behavior. The card's
next-attempt effect is still consumed normally. Five regression tests cover
building influence, defended and empty settlements, failures, and ineligible
city centers. Publish the matching viewer rules bridge and engine together.
Existing game history is not replayed or repaired.

# Viewer 0.1.202 / engine 0.4.136

Calendar now persists owner-only known-top state at the first legal turn boundary. Reopening a known card, Keep and Cancel are local: no backend move, history entry or clock credit. Replacement cards require an explicit new inspection; stale-safe paid burial records the existing actions. Historical views omit private knowledge, and reload/reconstruction preserve knowledge and undo floors.

Voting’s activation fee remains separate from Rituals’ city happiness conversions. Sparta can replace Draft tokens but cannot convert a recruited leader’s own mood fee. Both fees retain general Colosseum conversions. Publish the matching viewer and engine together; no production game repair or historical rewrite is needed.

# Viewer 0.1.203 / engine 0.4.137

Publish the matching engine, viewer and game-length creation options together.
Shorter adds four ages, two starting settlers and two free-advance passes;
Roll to End and Wonderful Ending use the official seven-age track and their
respective dice/construction ending windows. Normal retains serialized Standard
and the six-age default; legacy Epic remains eight ages. The accessible AgeTrack
provides localized mode rules and ending captions on desktop and mobile.
No existing games are migrated or replayed. See
[implementation and verification](../../docs/monumental-game-length.md).

# Viewer 0.1.204 / engine unchanged (0.4.137)

Battle popups now match the journal: discarded dice explicitly recorded with the
`re-roll` effect have muted, struck-through values and a reroll icon. Final rolls,
inactive leader faces and blocked abilities retain their normal presentation.
Accessible labels identify rerolled dice. Combat values, hits, rules and saved
history are unchanged. Regression coverage retains repeated discarded rolls and
the final result exactly once; the battle-dice browser smoke checks 1400, 390 and
320px widths with animation enabled and reduced motion.

Publish only the viewer, preserving engine 0.4.137 and the current creation
options, including the exact game-length labels and Standard default. No live
game changes or smaller-city experiment are included.

Verified with 1,029 frontend tests, locale checks, Svelte checks, production build
and the focused battle-dice browser smoke. The older `combat-smoke.mjs` still
fails its unrelated map-label expectation (`Battle · C1` versus the existing
`Battle · Round 1`); this release does not change that label or suppress the test.

# Viewer 0.1.205 / engine 0.4.138

Subterfuge shows the publicly declared action card’s complete civil rules and
opens its exact printed copy, including the correct battle use. The read-only
`pendingActionCard` decision field comes exclusively from the public
DeclareActionCard event; opponent hands remain redacted. Scoped header spacing
keeps the title, action cost and rules readable at desktop and narrow widths.
No game rules, historical outcomes or saved games change.

Publish the matching engine and viewer together. Build with
`npm run build:bridge`, package the generated Node bridge as
`@boardgamers/clash-server` 0.4.138 (server.js and server_bg.wasm), then run
`npm run build` and `npm run publish:bgs -- --engine=/absolute/path/to/package.tgz`
(first with `--dry-run`). Preserve all creation options, including exact
game-length labels/order and the Standard default. No live game mutations or
smaller-city experiment are included.

Regression coverage checks both Inspiration IDs, cancel/allow resolution,
hidden-hand privacy, and exact battle-side lookup; the Subterfuge browser smoke
checks full rules, card dialog and spacing at 1400, 390 and 320px.

Verified with the full native workspace tests, pinned Rust 1.94.1 build/format/
Clippy checks, 1,031 frontend tests, locales, Svelte checks and production build.
The packed-engine civilization suite passes 226 tests, including both Inspiration
copies and privacy/cancel/allow coverage. Both copies pass the browser smoke at
all three widths; battle-dice smoke also passes. The pre-existing combat smoke
still expects `Battle · C1` instead of `Battle · Round 1`; it remains unchanged.

# Viewer 0.1.206 / engine unchanged (0.4.138)

“Since your last turn” is a compact 350px left dock inside the board layout on
wide desktop screens and short landscape screens. The action heading, battle
recap and event explanations share a bounded content scroller; Back, Next,
Play/Pause/Replay, autoplay preference and Skip/Back to game stay visible outside
it. Each new action resets the content to its heading without remounting the
transport controls. Narrow screens retain the bottom recap above the toolbar.
Full-game replay keeps its existing root event overlay and never gets the recap
dock. Chat/Journal no longer reserve bottom-recap space when the dock is active.

Publish only the viewer with `npm run publish:bgs` (first with `--dry-run`),
preserving engine 0.4.138's exact package URL and all unrelated metadata, including
the exact game-length labels/order and Standard default. No game rules, saved
data, live game moves or smaller-city experiment are included.

The new `node web-client/scripts/recap-layout-smoke.mjs` uses repository battle
fixtures with the real engine and built viewer. It covers eight viewport sizes,
English and French, overflowing event rules, stable controls and scroll reset,
all recap transport actions, and recap/full-replay isolation across resizes.
For a read-only local preview, add `--serve --port 8673`; `?stress` adds overflow,
`?locale=fr` selects French and `?theme=light` selects the light theme.

Verified 1,031 frontend tests, 17 locale catalogs and four extraction tests,
Svelte checks (zero errors/warnings), the rebuilt WASM bridge and production
build, all eight recap smoke sizes, battle-dice smoke, and engine protocol checks.
Rust 1.94.1 build/format/Clippy and all 465 native workspace tests pass (one
existing ignored test); Clippy retains existing warnings. The legacy combat
smoke still expects `Battle · C1` rather than `Battle · Round 1`, and the legacy
playback smoke still expects the board toolbar to be hidden. Both failures were
reproduced against the hash-verified published 0.1.205 viewer and engine 0.4.138;
neither assertion was changed or suppressed.

# Viewer 0.1.207 / engine 0.4.139

Printed Defiance (objective cards 27 and 28, internally `Resistance`) is available
immediately after defending a battle and eliminating at least two opposing army
units, including barbarian armies. Winning is not required: defensive losses and
draws qualify. Infantry, cavalry, elephants and leaders count; settlers, ships
and the defender's own casualties do not. The card adds no land-only restriction.
The separate internal `Defiance` objective, printed Against All Odds, is unchanged.
Both card copies and all 17 locale catalogs use the corrected rule.

Publish the matching viewer and engine together. Package the generated Node
bridge as `@boardgamers/clash-server` 0.4.139, then run
`npm run publish:bgs -- --engine=/absolute/path/to/package.tgz` (first with
`--dry-run`). Preserve all unrelated metadata and creation options, including
the exact game-length labels/order and Standard default. Existing saves and
completed objectives remain compatible; historical battles are not replayed or
repaired. No live game moves or smaller-city experiment are included.

Verified with Rust 1.94.1 build/format/Clippy and 471 native workspace tests (one
existing ignored test), 1,034 frontend tests against the packed engine, all 17
locale catalogs and four extraction tests, Svelte checks (zero errors/warnings),
production build and engine protocol checks. Seven native Defiance tests and
WASM regressions cover both cards, casualty types, attacker/nonbattle exclusions,
real defensive losses/draws, pending-choice persistence and one claim per battle.
Combat, playback, recap-layout, battle-dice and Subterfuge browser smokes all pass
against the packed engine. The previously stale combat/playback assertions were
corrected separately in `786352b3` to retain coverage of current behavior. Clippy
retains existing warnings; expected invalid-move rejection tests log WASM panics.

# Viewer 0.1.208 / engine 0.4.140

Printed Great Discoverer (E18, internally `Great Explorer`, action card 118)
uses the same player-aware founding terrain rule as Settlers. Egypt with
Irrigation/Flood Plains may place its city on Barren land in the newly explored
region; other civilizations and Egypt without Irrigation may not. Water,
exhausted land, occupied city sites and tiles outside that region remain excluded.
No Settler is consumed. Settler-only restrictions are unchanged.

The printed **2-food placement cost is retained**, including normal gold
substitutions and mandatory selected-payment validation. The complete card rule
now states that fee in all 17 locale catalogs (source: the English E18 scan linked
in `docs/card-text-audit.json`). If the player cannot afford the fee or has no
city pieces left, placement is skipped with its existing translated reason before
any location is offered. Exploration and the free Seafaring advance remain;
declining exploration or placement costs nothing. The separate optional-advance
wording/timing audit is out of scope and the advance flow is unchanged.

Older pending location choices are revalidated before recording a decision to
build. Older invalid supply/site payment choices finish without placing a city
and refund the validated payment. Existing history is not rewritten, and no live
game moves, replay repairs or smaller-city experiments are included.

Publish the matching viewer and engine together. Package the fresh generated Node
bridge as `@boardgamers/clash-server` 0.4.140, then run
`npm run publish:bgs -- --engine=/absolute/path/to/package.tgz` (first with
`--dry-run`). Preserve all unrelated metadata and creation options, including the
exact game-length labels/order and Standard default.

Verified with Rust 1.94.1 build/format/Clippy and 480 native workspace tests (one
existing ignored test), including nine new real-flow regressions and the original
Great Explorer 2-food payment fixture. All 1,044 frontend tests against the packed
engine, 17 locale catalogs, four extraction tests, Svelte checks, production build
and engine protocol checks pass. Desktop/mobile Great Discoverer browser coverage
checks map eligibility, Barren placement, mandatory food/gold payments, skipping,
unaffordability and exhausted city supply. Combat, playback, recap-layout and
Subterfuge browser smokes pass against the packed engine; the standalone
battle-dice smoke also passes. Clippy retains existing warnings; expected
invalid-move rejection tests log WASM panics.

# Viewer 0.1.209 / engine 0.4.141

Combat journals and battle playback distinguish nominal hits from capped
casualties. For example, 29 combat value against three fighters with a Fortress
shows 5 → 4 hits and 3 casualties, not a misleading cancellation caused by the
unit cap. Elephant and WarShips cancellation quantities combine correctly;
successfully paid Fireworks and Qin Shi Huang's Tactician update the existing
battle cue without replaying its dice. Declined or unaffordable abilities do not
invent cancellations. Extra hits remain uncancellable.

The engine appends public `CombatHitReport` arithmetic after each roll and after
late hit modifiers, before casualty choices. Original roll records and casualty
resolution are unchanged. Older saves remain readable; legacy displays infer
nominal hits only when explicit cancellation quantities reconcile with the
recorded capped result. Unknown modifiers remain conservative. Historical golden
tests exclude only these new public action-log items; dedicated native and packed
engine tests verify both reports, serialization, seat/spectator visibility,
paid/declined/unaffordable reductions and unchanged earlier roll records.

Publish the matching viewer and engine together. Package the fresh Node bridge
as `@boardgamers/clash-server` 0.4.141, then run `npm run publish:bgs --
--engine=/absolute/path/to/package.tgz` (first with `--dry-run`). Preserve all
unrelated metadata, especially game-length labels/order and the Standard default.
All 17 catalogs include the five new messages (5,283 source strings). No live game
moves, historical repairs or smaller-city experiments are included.

Verified with Rust 1.94.1 build/format/Clippy and all 482 native workspace tests
(one existing ignored test), 1,052 frontend tests against the packed engine,
17 locale catalogs and four extraction tests, Svelte checks (zero errors/warnings)
and the production build. Clippy retains existing warnings; intentional rejected
moves in the regression suite emit expected WASM panic diagnostics.

# Viewer 0.1.210 / engine 0.4.142

New Goals (canonical New Plans, cards 31/32) separates newly drawn objectives to
keep from current objectives to return. Each group allows one selection, with
independent highlights and complete card faces. Explicit **Exchange objectives**
and **Keep current objectives** controls replace generic confirmation; keeping
always submits an empty selection, regardless of highlights. Toolbar and panel
use the printed card name. All 17 locales include the new wording.

The private decision bridge supplies optional `objectiveExchange` and per-option
`exchangeRole` metadata only to the active player. Canonical card enums and move
payloads are unchanged. Existing generic card choices, including Spies and Great
Oracle, retain their behavior. The rules still charge one action and one culture
and allow exchanging exactly one objective or none; no saved history is changed.

Card-choice browser coverage also caught a pre-existing 320px collection-list
layout bug: flex shrinking placed tile choices beneath the sticky Collect button.
The expanded list now retains its height in the scrolling panel. Real pointer
clicks verify Free Economy without forced interaction.

Publish the matching bridge as `@boardgamers/clash-server` 0.4.142 using
`npm run publish:bgs -- --engine=/absolute/path/to/package.tgz` (dry-run first).
Preserve unrelated metadata, including game-length labels/order and Standard as
the default. Coverage includes all 482 native workspace tests (one existing
ignored test), 1,054 frontend tests against the packed engine, 17 locales and four
extraction tests, Svelte checks, and the production build. Browser checks cover
both copies in English/German at 1400/390/320px, generic card choices, combat and
playback. Existing Clippy warnings and expected rejected-move WASM panic
diagnostics remain. No live moves or historical repairs are performed.


Viewer 0.1.211 / engine 0.4.143 labels foreign-owned structures in selection prompts
with their owning civilization, without an “Owner:” prefix. Ownership is compared with
the containing city, not the acting player, so ordinary city-owned buildings, centers
and wonders stay uncluttered. Public decision metadata reports actual existing piece
owners; unbuilt construction candidates do not invent ownership. Older metadata remains
supported. Earthquake and cultural-influx coverage includes selection in another
player's city; accessible button names include the foreign civilization. Event rules,
scoring and existing game history are unchanged. Publish the matching viewer and engine
together.

Viewer 0.1.212 / engine 0.4.144 fixes withdrawal while Persia is choosing its
standalone Banking start-of-turn reward. The unresolved personal reward and
remaining start-of-turn sequence are cancelled, the departed turn is cleaned up,
and the next surviving seat starts exactly once. No gold/culture is selected on
behalf of the departed player. Stable seats, first-seat changes, round boundaries,
opponent withdrawals and last-survivor victory retain their existing behavior.
Repeated withdrawal notifications are idempotent.

Loading also deterministically normalizes the confirmed legacy shape: a dropped
Banking owner, a pointer already advanced to the next surviving seat, and a latest
turn log still owned by the departed seat. Recovery is limited to non-boundary
Playing saves with exactly one unsubmitted Banking event. The successor's normal
start effects run once; subsequent loads and moves use that normalized state.
This includes the reported Fossil-cyclone-9455 shape. Engine reads do not persist a
repaired save or update BGS's separately stored currentPlayers/timers; a platform
refresh/recovery action may still be required. No live move or repair is performed
by this release.

This is intentionally not a general withdrawal-decision policy: combat, mandatory
payments (including Viking Raids), shared choices, nested events, draft choices,
and ambiguous legacy round-boundary saves are not automatically resolved. Full
historical replay cannot in general reconstruct unlogged withdrawal timing; this
release does not change that separate limitation. Tests use synthetic setups only;
production saves are not committed. Publish the matching bridge and viewer while
preserving the existing gallery and all unrelated metadata, including game-length
labels/order and Standard as default.

# Viewer 0.1.213 / engine 0.4.145

Default payments conserve wildcard gold when ordinary resources can cover the
cost, including research using food or ideas. A bounded gold-allowance search
reuses the existing legality checks and keeps required printed gold, separate
fees, discounts and native-resource preferences. Affordability-only checks avoid
the preference search. Alternative-payment enumeration order and reward semantics
are unchanged; this changes the recommendation, not the list of legal choices.
Manual gold payments remain valid and survive ordinary host refreshes.

Publish the matching engine, bridge and viewer. Preserve the existing gallery and
all unrelated metadata, including game-length option labels/order and Standard as
default. This release performs no live game moves or historical repairs.

# Viewer 0.1.214 / engine 0.4.146

Carthage's Warbeasts now applies its mandatory gold-or-culture replacement to
all existing recruitment prices, preserving Mercenaries' one-unit Draft
alternatives when Elephants and Ships or Infantry are recruited together without
a Market. Every branch still replaces at least one resource per Elephant; the
regular price remains the default branch. Civil Liberties' mixed gold/mood
payments and leaders' reserved mood costs remain separate. With a Market,
ship-only recruitment and gold-conserving payment recommendations are unchanged.

Publish the matching engine, bridge and viewer. Preserve the existing gallery and
all unrelated metadata, including game-length option labels/order and Standard as
default. This release performs no live game moves or historical repairs.

# Viewer 0.1.215 / engine 0.4.147

Centralized paid-choice ordering lists lower-gold payments first, then the native
recommendation among equal-gold choices, retaining stable ties. Research and the
shared web payment enumerator use the same policy. Roads offers food/ore,
ore/gold, food/gold, then two gold; explicitly selecting gold remains valid for
both routes and attacks. Carthage recruitment retains all legal alternatives.
Empty choices retain their positions, optional declines remain unchanged, and
rewards bypass ordering. Legality, default recommendations, route ordering and
oversized-enumeration fallback are unchanged; no extra exhaustive enumeration is
introduced.

Publish the matching engine, bridge and viewer. Preserve the existing real-game
gallery and all unrelated metadata, including game-length labels/order and
Standard as default. No live game moves or historical repairs are performed.

Release checks also caught an unused inline WASM fallback in the combat worker.
The existing external-WASM build transform now runs in worker builds too, keeping
the engine out of the inline worker script. Worker initialization still receives
the explicit external engine URL. The bundle smoke checks a single WASM request
and ready event on desktop/mobile.

Verified with Rust 1.94.1: 500 native workspace tests pass (one existing ignored),
1,062 frontend tests against the packed engine, gallery checks, all 17 locales,
extraction checks, Svelte (zero errors/warnings), and production build. Existing
Clippy warnings and expected rejected-move WASM diagnostics remain.

# Viewer 0.1.216 / engine 0.4.148

Explorers (A21 and A22) can be played for its free Settler even when no eligible
unrevealed region remains. The printed cards independently allow one or both
benefits; see `docs/explorers-eligibility.md` for the checked source and locations.
Exploration alone remains available with exhausted Settler supply, and a card
with neither benefit remains unavailable. Empty exploration is skipped; optional
choices, the action and culture costs, Japan's Shogunate exceptions, and placement
without city activation are preserved.

Publish the matching engine, bridge and viewer. Preserve the real-game gallery,
all unrelated metadata, and game-length labels/order with Standard as default.
No live game moves, historical repairs or Fossil refresh are part of this release.

Verified with Rust 1.94.1: 501 native workspace tests pass (one existing ignored),
1,064 frontend tests against the packed engine, gallery and locale checks, Svelte
with zero errors/warnings, and production build. Eight desktop/mobile browser
cases cover Japan/Rome and both cards through real card play, culture payment,
map city selection and Settler confirmation. Packed-engine protocol and split
WASM bundle checks pass. Existing Clippy warnings and expected rejected-move
WASM diagnostics remain.

# Delivered engine 0.4.151 / achievement manifest revision 2

**Independently approved and delivered; see [delivery receipt](achievements-0.4.151-receipt.md).**
The following records the preparation and guarded publication procedure used.
Clash of Cultures (`clash/1`) gains 15 canonical civilization-win achievements,
8 individual surviving wonder-build-record feats and `complete-builder`;
`seven-cities` replaces the removed `four-cities` definition. Standard length
achievement wording is simply Standard. There are 41 definitions. No migration/backfill, rule, practice-policy or viewer
release is included. See `docs/achievements.md` for predicates and eligibility.

Artwork preparation uses the existing source symbols and locked Lucide components:

```sh
npm --prefix web-client run build:achievement-assets
npm --prefix web-client run test:achievement-assets
node web-client/scripts/publish-achievement-assets.mjs # offline dry run only
```

The source/integrity manifest is `release/achievement-assets.json`; generated
256px PNGs, a light/dark contact sheet and their SHA-256 receipt remain ignored
under `.engine/achievement-assets/`. Four legacy PNGs use the explicitly authorized
`verified-existing-project-asset` route, pinned to source paths/hashes, import
commits and identical production-use evidence. Their per-item licenses remain
unverified; neither CC0 nor blanket MIT is asserted. Lucide notices are included
verbatim. The guard permits only these four established identities through this route.

Before any PUT, original metadata and version snapshots must be durably saved in
unique 0700 `.engine/releases/achievement-assets/run-*` directories with 0600 files.
The per-run receipt references backup paths/hashes, never credentials. Persistence
failure stops uploads; retries preserve previous originals. No broad restore is provided.

After the code, provenance and exact artwork receipt have independent approval,
upload named assets through the dedicated helper with its explicit publish flag
and reviewed receipt hash. It must verify all 15 public images under the durable
`achievements/clash/achievement-faction-<slug>/...` namespace before the engine
manifest is activated. BGS re-encodes PNG uploads to WebP: verify the **downloaded
WebP** hash and byte length against its URL/metadata, not against the input PNG.
Preserve gallery, other assets and all unrelated metadata. Never change bucket
policy or point icons at viewer-bundle files as a workaround.

Only then release the exact reviewed 0.4.151 engine archive and matching source
using the existing engine-only procedure below. Its packaging/activation receipt
must record source HEAD, both artwork and engine hashes, canonical remote commit,
41 revision-2 definitions, public album visibility, and unchanged hosted viewer.

# Engine 0.4.150 (viewer stays 0.1.217)

Engine-only release for **Clash of Cultures: Monumental edition**, BGS `clash/1`.
Adds the revision-1 catalog of 17 achievements and the two optional engine hooks.
See `docs/achievements.md` for exact final-state predicates and the destroyed-wonder
caveat. No rules, saved games, history, practice policy, or creation options change.

Build with the pinned Rust 1.94.1 toolchain using `npm run build:bridge`, then run
`node scripts/package-engine.mjs` from `web-client`. The tracked package identity
is `release/engine-package.json`; the ignored artifact lands in `.engine/releases`.
Test the unpacked package and its named exports, including the official protocol
0.11.0 achievement schemas, before upload.

Artifact/source integrity recipe (run from a clean, committed release checkout):

```sh
git status --porcelain # must be empty
git rev-parse HEAD     # record this source commit with the artifact hash
rustup run 1.94.1 rustc --version
wasm-bindgen --version # must match Cargo.lock: 0.2.105
RUSTUP_TOOLCHAIN=1.94.1 npm --prefix web-client run build:bridge
node web-client/scripts/package-engine.mjs
```

The bridge build uses `cargo --locked` and the packager copies only the declared
Node bridge files plus LICENSE; it runs `npm pack --ignore-scripts` and reports
the archive SHA-256. It does not build, upload or publish a viewer, install an
engine, or push Git. It packages existing `.engine` outputs, so **do not skip the
fresh build above**. Unpack the archive and byte-compare every declared file to
`.engine`, run protocol/fixture tests against its `server.js` via dynamic import,
and retain the source commit, toolchain versions and artifact SHA-256 together.
These checks establish **same-build source/artifact integrity**, not bit-for-bit
reproducibility: wasm-bindgen output can differ between invocations even with the
same compiled input. Once an archive has been independently approved, preserve
and upload that exact SHA-256; do not repackage later ignored `.engine` outputs.
Runtime/package source edits require a fresh build and review before publication;
post-delivery receipt-only documentation does not change the approved artifact.
See [the 0.4.150 delivery receipt](achievements-0.4.150-receipt.md).

For this engine-only release, use the existing authenticated admin endpoint
`POST /api/admin/gameinfo/clash/1/engine` with the raw npm tarball and
`Content-Type: application/octet-stream`. Read credentials from `~/.bgs` in memory;
never put them in source or command arguments. Do not run `publish.mjs`, which also
uploads a viewer. Preserve the engine entry point, viewer, gallery, options,
preferences, settings and tutorial. Verify hosted artifact bytes, then wait for
the asynchronous installer to publish `achievementManifest` revision 1 with all
17 definitions. Check the public `/badges/games/clash` album without creating games.
Commit and non-force push the matching source/version to canonical `main` in the
same delivery task.

# Viewer 0.1.217 / engine 0.4.149

Permanent piece-loss journal notes now name the destroyed city center or building
and its owner's remaining total capacity, including pieces already on the board.
Earthquake, Major Earthquake and Vulcan retain their structure and victory-point
entries. Rune Stone conversion reports the reduced Obelisk capacity without
calling conversion destruction. Automatic capture razing explicitly explains
when no city center is available; normal captures and voluntary razing are unchanged.
All 17 locales in both clients include the four new messages.

Publish the matching engine, bridge and viewer. Piece availability calculations,
ownership, points and rules are unchanged; existing history is not rewritten.
Preserve the real-game gallery and unrelated BGS metadata, including game-length
labels/order and Standard as default. No live moves, history repairs or Fossil
refresh are part of this release.

Verified with Rust 1.94.1: 503 native workspace tests pass (one existing ignored),
1,066 frontend tests against the packed engine, gallery and both 17-locale
catalogs, extraction checks, Svelte with zero errors/warnings, formatting and
production build. Desktop/mobile browser checks exercise actual engine journal
notes, foreign building ownership, prior capacity losses and forced razing;
protocol, split-WASM bundle and combat journal checks also pass. Existing Clippy
warnings and expected rejected-move WASM diagnostics remain. The first native
random-actions run hit the existing Tributes eligibility rejection; a complete
workspace rerun passed. No Tributes rules or unrelated snapshots were changed.

# Viewer 0.1.218 / engine unchanged (0.4.152)

Famine and Drought show one food-loss badge when the engine records a structured
food-only loss immediately followed by its identical “Lost N food” explanation.
Suppression is limited to that adjacent explanation within the same action,
incident, player and amount. Resource records are never deduplicated; legacy
prose, separate actions/effects, other players, gains and mixed losses remain.
Rules and protection details stay available in the expanded event journal.

After fetching main, production was already on achievement engine 0.4.152 (not
the earlier 0.4.149). Preserve that exact engine URL/package with a viewer-only
publication; do not pass `--engine`. No engine source or gameplay changes, live
moves, history repairs or Fossil refresh are included. Preserve all gallery,
achievement and unrelated metadata, including game-length labels/order and
Standard defaults.

Verified: 1,079 frontend tests, four gallery tests, 19 achievement publication
checks (two existing artifact-dependent skips), locale validation and extraction,
Svelte with zero errors/warnings, and a production build from the current bridge.
The built-viewer offline famine regression runs at 1400px and 390px, asserting
one food badge and complete expanded rules/protection text. Journal, combat,
event-explanation, piece-loss and split-WASM bundle browser checks also pass.
Engine-backed tests cover Drought 52 and Famine 7 reducing food from one to zero
without presentation mutating history. Expected rejected-move diagnostics remain.

Integration also repairs the stale revision-2 achievement test on main to check
the already-shipped revision-3 catalog and both artwork sets. The artwork input
lockfile hash is refreshed solely for the viewer version bump; dependencies and
artwork bytes are unchanged. No achievement publication is performed.

# Viewer 0.1.219 / engine unchanged (0.4.152)

Every city building, including waterfront Ports, uses its actual owner's normal
civilization model and material palette, rather than the host city's architecture.
City centers, city flags, same-owner buildings, ships and placement are unchanged.
Strategy view shows foreign buildings using their owner-colored icons; no extra
on-board civilization text, outlines or flags are added. City hover details name
only foreign building owners (for example, “Temple · Greece”), including Ports;
same-owner buildings remain uncluttered. Owner lookup uses player IDs, with a safe
host-city fallback for missing owners. No prototype URL switches remain.

This is viewer-only: preserve the deployed 0.4.152 engine URL and bytes. Publish
without `--engine`, preserving achievements, real-game gallery, preferences,
settings, tutorial and game-length labels/order/default Standard. No live moves,
history repairs, Fossil refresh, or unrelated rules changes are included. The
artwork manifest's lockfile hash changes only for the viewer version bump.

Regression coverage includes owner lookup and malformed IDs, actual Temple,
Academy and Port geometry/indices/material equality with normal Greek models
(and inequality with Roman models), all six Port orientations, city and water-route
picking, a four-ship harbor, plus built-viewer desktop/mobile 3D and Strategy hover
ownership and same-owner controls. These fixtures are isolated from live games
and do not replace the public gallery.

Verified locally: 1,081 frontend tests, four gallery tests, 19 achievement checks
(two existing artifact-dependent skips), both clients' 17-locale catalogs and
extraction, Svelte with zero errors/warnings, and production build. Ownership
browser checks also verify every building kind and English/German hover names;
existing tile-hover, structure-owner and split-WASM bundle checks pass.

# Viewer 0.1.220 / engine 0.4.153

Waiting combatants can privately queue a tactics card in the ordinary Tactics
panel after their own combat-start decisions (including Steel Weapons) finish.
The normal printed card names, battle rules and Combat Forces are reused, without
an Abilities detour or extra opening step. Own Steel Weapons remains the live
payment prompt first; unresolved opposing Steel Weapons is shown as pending,
with its conditional bonus. Queue tactics saves or replaces the choice, Cancel
removes it, and Skip queues no tactics. The redundant “Discards the selected
card” footer is removed from both queued and live tactics; actual card effect
rules and discard decisions are unchanged. Monte Carlo estimates remain on live
choices, not provisional queued decisions.

Queues are battle-round scoped private metadata: they do not move cards, spend
resources, advance time or append history. The normal tactics handler revalidates
and consumes the saved choice exactly once, preserving face-down commitments,
reveal order, effects and normal replay actions. Missing cards and late Scout
ineligibility return to the ordinary prompt. Skipped abilities, completed rounds,
and undo/redo cannot carry a plan into another battle. Opponents and spectators
receive neither queued content nor its bookkeeping flag. The viewer adapter only
accepts single authorized cards present in the owner's hand, never placeholder 0.

The disposable localhost match has a real-engine Steel/tactics fixture, readable
native selectors in both themes, and persisted fixture restart across tabs. The
rejected standalone simulated queue prototype and its unused EarlyChoices hooks
are not included. No production moves, game repairs, achievement/gallery updates,
Fossil refresh, or unrelated card/rules changes are part of this release.

Verification includes the complete Rust 1.94.1 workspace suite, 11 focused native
queue tests, frontend and packed-engine queue/privacy/replay regressions, both
17-locale catalogs and source extraction, Svelte, bridge and production builds.
Built-viewer queue/edit/cancel/skip and live tactics checks run at 1400, 390 and
320px, including absence of the removed footer. Existing Steel payment, combat
forces, journal, playback and split-WASM browser regressions are also exercised.
Achievement artwork is generated locally solely to exercise the two otherwise
artifact-dependent validation tests; it is not republished. Existing Clippy
warnings and expected rejected-move WASM diagnostics remain.

Publish only after matching main-branch CI passes, using the supported publisher
with the tested 0.4.153 engine package. Independently compare every hosted viewer
asset and the engine package against the frozen tested build; preserve all other
BGS metadata, especially real-game gallery, achievements, and game-length
labels/order with the Standard default.

Local result: 528 native tests passed (one existing ignored); 1,086 frontend
tests, four gallery checks, 21 achievement checks with no artifact-dependent
skips, and four localization-source tests passed. One full native rerun hit the
pre-existing random-actions Tributes eligibility rejection; a subsequent complete
workspace rerun passed without skipping or changing it. No Tributes rule changes
are included. Svelte reports zero errors/warnings.

# Viewer 0.1.221 / engine 0.4.154 — prepared locally

Replaces combat tactics queues with committed ordinary preparation: attacker
battle-start abilities and tactics, then defender battle-start abilities and
tactics, then reveal/effects/rolls. Eligibility, Scouts, Loyalty (including a third
player's Barbarian card), Martyr sacrifice and later-round rules are unchanged.
No production moves or save repairs are involved. Other early-choice queues are
retained; obsolete combat plans are pruned and never auto-consumed.

Old open combats retain legacy order. Historical replay uses its recorded format
boundary (or legacy order when absent), then clamps the boundary to the returned
cursor's next action. This permits new battles on both full and partial replay
branches without reinterpreting old recorded responses. Undo/redo retains the
recorded mode; replacing an undone future starts a new branch. The frozen synthetic
217-action history was independently reconstructed by production engine 0.4.153;
actual engine.replay regression checks compare its board, players, events and RNG.
See `docs/asynchronous-combat-preparation.md` for the exact ordering contract.

Release preparation includes Rust 1.94.1 formatting/lint/native tests, Svelte,
frontend/localization tests, bridge and production builds, packaged-engine
protocol/replay/privacy checks, and built-viewer combat/payment/forces, tactics,
journal, playback and split-WASM browser regressions. Local-host regression pays
both Steel Weapons choices, commits both normal Tactics choices, checks opponent
and spectator privacy, and asserts actual dice rolls with no combat queue.

Package-lock version and achievement source-integrity manifest are updated;
artwork is generated only for validation, not published. Gallery, achievements,
other game metadata and game-length labels/order/Standard default must remain
unchanged. No special-rule changes, Fossil refresh or unrelated edits are included.

**Not yet shipped.** Frozen artifacts and verification evidence are prepared in
`/tmp/release221`. Publish only after the matching source commit is pushed and
both Check and Web viewer CI succeed. Use the supported publisher with the frozen
0.4.154 tarball, then independently compare every hosted viewer asset and engine
byte and run downloaded-engine checks. Do not reuse the 0.1.220 publish script.

Local verification result: **530 native tests passed, one existing ignored**,
including 13 focused preparation/replay/undo tests. **1,090 frontend tests**,
four gallery tests, 21 achievement tests without artifact-dependent skips, and
four localization-source tests passed. Svelte reports zero errors/warnings;
both 17-language catalogs validate. Rust 1.94.1 Clippy completes with existing
warnings. Six actual-engine preparation tests also run against the extracted
release tarball. No production publication is implied by these local results.


# Viewer 0.1.223 / engine 0.4.156

Adds Five Objectives (`five-objectives`): complete at least five objective records
in one eligible finished authoritative game, regardless of winning. Cards in hand
and objective victory points do not count. Catalog revision 4 has 42 definitions;
the existing 41 definitions and all eligibility/privacy rules are unchanged.
Reuses the existing `achievement-three-objectives` named artwork without upload.

Publish the matching tested engine and viewer together. The supported engine POST
activates the installer-owned achievement metadata (generic metadata PUTs strip
`achievementManifest`). Verify the public and admin revision-4 catalog against the
packaged engine, including every old definition and the shared asset URL/bytes.
Gallery, options (including Standard length), settings and unrelated metadata must
remain unchanged. No backfill or live-game mutation is part of this release.

# Viewer 0.1.224 / engine 0.4.157

Adds 60 Points (`score-60`), Seven Objectives (`seven-objectives`) and Thirty
Advances (`thirty-advances`) to catalog revision 5 (45 definitions). Inclusive
thresholds use canonical final VP, completed-objective records and regular
advances, respectively. Eligible authoritative finished non-dropped human seats
qualify regardless of winning; held objectives, objective bonus VP and civilization
special advances do not count toward their respective record/advance thresholds.
The previous 42 definitions remain unchanged. All three reuse existing named
category artwork, with no artwork upload or changed bytes.

Publish the matching frozen engine and viewer only after main-branch Check and
Web viewer pass. Wait for installer-owned activation and verify public/admin
revision 5 with exactly 45 definitions; an accepted upload alone is not activation.
Independently download and compare every viewer asset, engine archive and all 58
existing named assets. Preserve real-game gallery, game-length labels/order and
Standard default, plus all unrelated metadata. No historical award backfill,
live-game moves, history repair or Fossil refresh is included.

# Viewer 0.1.225 / engine 0.4.158

Adds 50 Points at canonical final VP >= 50 for eligible finished, non-dropped human
seats, independent of winning, reusing `achievement-score-40`. Achievement catalog
revision 6 has 46 definitions: points 30/40/50/60, Seven Cities, advances 20/30,
objectives 3/5/7, Two Wonders Built, Captured Leader, then the unchanged remaining
groups. All 45 prior definitions retain identical content; only catalog/award-array
order changes, not profile earned-badge or chronological feed order. There are still
41 unique achievement artwork keys and 58 named assets; no artwork upload is needed.

Push matching source to main and require green Check and Web viewer CI before
publishing the frozen tested viewer/engine. Independently download and byte-verify
the full viewer bundle and engine, then verify installer-owned revision 6 and the
exact ordered catalog in both public and admin metadata. Preserve gallery, Standard
length default and unrelated metadata. No backfill, live-game moves, history repair
or Fossil refresh. See `docs/achievements.md` for the catalog contract.

# Viewer 0.1.226 / engine 0.4.159 — wonder title cleanup

The eight individual wonder titles now contain only their wonder names (no
“: Recorded as Built” suffix). All 46 definitions retain their revision-6 IDs,
descriptions, conditions, icons and order; evaluator and award behavior are unchanged.
Publish the matching viewer and engine after both release-commit CI workflows pass.
Verify installer-owned revision 7 in public and admin metadata against the exact
46-definition engine catalog. Download and byte-verify the frozen viewer and engine
and all 58 existing named assets; upload no artwork. Preserve gallery, Standard
length default and unrelated metadata. No backfill, live-game changes, history repair
or Fossil refresh. Historical fixtures and activation receipts remain untouched.

# Viewer 0.1.227 / engine unchanged (0.4.159)

Exhausted terrain retains its underlying trees, mountains and terrain colors in
3D, with small foreground depletion hatches. Strategy tiles keep the original
terrain icon and prominence with corner hatches; inspection explicitly names the
exhausted terrain, including beneath cities. A real-engine local preview and
regression/smoke coverage distinguish visual identity from engine legality.

This is a visual-only release: the pending exhausted-terrain movement rules bug
is not fixed. Preserve the deployed engine bytes, revision-7 achievement catalog
(46 definitions), all artwork, gallery and unrelated metadata. Require main-branch
Check and Web viewer CI before publishing the tested viewer bundle. No live-game
moves, saved-game migration, history repair, achievement backfill or Fossil refresh.

# Viewer 0.1.228 / engine 0.4.160 — exhausted terrain movement

Exhaustion now retains underlying terrain for movement, matching the official
[rulebook](https://wizkids.com/posters/repository/wizkids/Clash-of-Cultures---Rulebook---WEB---2021-02-05-compressed.pdf),
pp.14 and 25: entered Forest prevents later army attacks that turn (not peaceful
moves); entered Mountain prevents later ordinary moves that turn. This is per
unit and cleared at turn end, not merely at the end of a Move action. Starting on
a tile does not count as entering it. Exhausted Plains also retains the Great
Gardens restriction (p.28); exhaustion changes collection/founding, not terrain.

Only movement classification unwraps Exhausted. Collection, founding and barbarian
spawn rules keep the wrapper. Huns Nomads stops on exhausted Mountains but gains
no resource. Roads paid adjacent routes and ordinary terrain warnings use the
same underlying classification. Roads rules/description text and translations
are unchanged; the viewer-227 terrain display already identifies exhaustion.
Hannibal with elephants and Maya Terracing retain their existing exceptions (the
repository implements Terracing for Maya, not a separate Inca civilization).
Battle and Navigator stops remain non-bypassable.

Native regressions reproduce the exhausted-Forest attack bug before the fix and
exercise separate Move actions, same-action identity, mixed groups, untouched
units, settlers and turn clearing. `scripts/exhausted-movement-check.mjs` runs
real WASM actions/queries for both ordinary and exhausted terrain, leaders,
Great Gardens, paid Roads, Hannibal, Terracing and Nomads. It also accepts
`CLASH_ENGINE=/absolute/path/server.js` for testing the frozen/downloaded engine.

Require green main-commit Check and Web viewer CI before publishing the frozen
matching viewer/engine; independently byte-verify all hosted files and engine.
Preserve revision-7 catalog (46 definitions), all 58 named assets, gallery and
unrelated metadata. No production moves, save migration, history repair, backfill
or Fossil refresh. The exact user game was not provided or verified.

# Viewer 0.1.231 / engine 0.4.163 — postcombat objective planning

Private action plans now survive the settler → optional postcombat objective
handoff, with stable redacted keys, explicit Wait and serialized combat-turn
provenance. Unsupported legacy prompts remain fail-closed; no saved-game repair.
The queue label is translated in all 17 locales. See
[postcombat objective queue](../../docs/postcombat-objective-queue.md).

Also fixes the release-blocking AI Tributes bug: choose a collection modifier per
eligible city instead of applying the player's preferred modifier to all cities.
The authoritative Acamapichtli/size/fee rules are unchanged. Deterministic native
and normal/queue WASM regressions accompany the fix; random testing is not skipped.

Require green main-commit Check and Web viewer CI before BGS publication.
Preserve revision-8 catalog (46 definitions), revision-4 artwork, 60 named assets,
gallery, Standard settings/preferences and all unrelated metadata. No production
moves, rewinds, backfill, migration or history changes.

# Viewer 0.1.232 — resource journal prose echoes (engine unchanged)

Normalize only a trailing resource prose echo beside its structured transaction in
one action, with the same player, nonempty origin and complete normalized pile.
Pay/Lose compatibility is limited to the audited Pandemics (49) and Viking Raids
listeners. Structured transactions are never merged: two real equal payments
still show twice. Preserve legacy text-only history, collection bundles, objective
context and explanatory notes; recognize Paid/Gained and captive badges.

This is display-only: no resource charges, balances, rules or saved history change.
Publish viewer only, retaining engine 0.4.163, achievement catalog revision 8 (46
entries), artwork revision 4 and all 60 named assets. The Web viewer CI runs both
the resource-echo and Famine offline built-viewer regressions on desktop/mobile,
in addition to the complete frontend suite and WASM regressions.

# Viewer 0.1.233 / engine 0.4.164 — clockwise homes and printed action names

New games persist ClockwiseV1 home assignment; absent layout fields retain Legacy
on load and seed/history replay. Whole home blocks change physical assignment for
three/four players without changing logical turns, deals or RNG consumption.
Existing games are not rearranged or migrated. See
[home-layout compatibility](../../docs/home-layout-compatibility.md).

Action controls and new history captions use Advance / Construct, with legacy
Research / Build captions still recognized. All 17 locale catalogs retain old
keys and add the current labels. The construction smoke explicitly selects its
already-activated fixture city instead of relying on the toolbar's fresh-city
preference; all warning, final-mood and layout assertions remain enabled. CI now
runs the full construction and research-card smokes. The availability smoke also
explicitly enables the opt-in filter rather than assuming it is the default,
and selects the fixture's settler group independently of unit-view ordering;
compatible units are selected on group changes, as the controller tests require.
The mobile minimize/restore fixture supplies the Settler's actual 2-food cost
before editing recruitment; its preceding collection deliberately remains
unsubmitted. It targets named map controls instead of overlapping canvas pixels
or DOM-order labels, and checks the current Happiness map tray rather than the
obsolete modal tab. None of these smoke fixes bypasses disabled controls or changes rules.

Require green main-commit Check and Web viewer CI before BGS publication. Download
and byte-verify all 39 viewer files and the actual engine package, then exercise
home placement, legacy replay and desktop/mobile construction/advance controls.
Preserve catalog revision 8 (46 definitions), artwork revision 4, all 60 named
asset bytes, gallery, preferences/settings and Standard options. The faction
artwork manifest's lockfile integrity hash changes only for the viewer version
bump; no artwork is republished. No production moves, history edits or rewinds.

# Viewer 0.1.234 / engine 0.4.165 — local multi-carrier boarding

Adds an optional, backward-compatible `MoveUnits.boarding` assignment list. A
single confirmed move boards one land group onto multiple adjacent co-located
ships, validating atomically on a cloned game before committing. Pirate IDs map
into the owned namespace only during successful all-space claims. Existing cargo,
Longships, Tactics, Navigator, movement allocations and pirate ship limits remain
validated. The old sequential client queue is removed; the normal movement panel
shows passenger selectors and requires **Board ship** confirmation.

See [fleet boarding](../../docs/fleet-boarding.md) for payload constraints and
regression coverage. Web viewer CI runs the durable WASM suite and desktop/mobile
physical-click boarding, existing embark and landing smokes. The civilization
smoke uses the current `Abilities` control label rather than its obsolete name.

Release gate: push matching source to main and require green Check and Web viewer
CI **before** BGS publication. Verify all hosted viewer files and downloaded engine
bytes, run boarding on those actual artifacts, and preserve catalog revision 8 /
46 definitions, artwork revision 4, all 60 named assets and gallery/settings/
preferences/Standard options. Only the frozen artwork manifest's lockfile integrity
pin changes for the viewer version bump; no artwork or catalog is republished.
No production moves, migrations, history edits or rewinds are involved.


# Viewer 0.1.235 / engine 0.4.166 — finalized combat rounds

Both sides now finish Horse Master and other hit-changing round-end abilities
before final hit reports, casualty choices and casualty-dependent rewards.
Attila's activated Cavalry conversion retains the original dice and displays
adjusted CV without a fake reroll. Existing open battles and historical outcomes
keep legacy timing; no losses are repaired or saves backfilled. Replay branches
adopt finalized timing only for new battles. See `docs/combat-round-finalization.md`
for the listener audit and regression coverage. Publish matching viewer and engine
only after the source push and green CI. Achievement catalog 8 / 46 entries,
nonfaction art revision 4 and the 60 registered assets are unchanged.

# Viewer 0.1.236 / engine 0.4.167 — Mercenaries payment recommendations

Eligible Carthaginian Mercenaries recruitment recommends the fewest total items,
then least gold, then native deterministic conversion order. Printed costs and
manual legal payments remain unchanged; all other payments retain native policy.
Old costs without recommendation metadata default to Native. Abundant-token ties
can recommend 2 culture + 1 mood; no extra token-conservation policy is introduced.
See `docs/mercenaries-payment-recommendation.md`. Publish matching viewer and engine
only after both exact-commit Check and Web viewer workflows succeed. No saved-game
migration, backfill, or live-game writes are required. Catalog and art are unchanged.

# Viewer 0.1.237 / engine 0.4.168 — Raiders and spectator map controls

Public per-civilization `raidedSettlers` view metadata reuses the existing Huns
predicate, including passengers; no rules, save schema, replay or private hands
change. The trade guide and tile inspection show one concise Settler-icon line,
with grounded orange contours and valid Ship route lines preserved. Spectators
retain public civilization inspection and an on-screen map toolbar without a
participant action row or seat mutation. All 17 locales include the label.
See [Raiders verification](raiders-trade-guide.md). Publish the matching viewer and
engine together; achievement catalog 8 (46 entries), art 4, all 60 named assets,
gallery, Standard variant and existing settings/preferences/options remain intact.

# Viewer 0.1.238 / engine 0.4.169 — explicit withdrawal progress

Only explicit platform withdrawal authorizes deterministic completion of pending
mandatory decisions and declining optional commitments for that seat. Living
responders keep control; normal dropped turns are skipped, not played by an AI.
Responses are recorded with their actual actor, clock increments are preserved,
and new withdrawal boundaries reconstruct in replay. See
[withdrawal policy and limits](../../docs/withdrawal-progress.md) for bounded
search, old-save limitations and fixture coverage (not universal scenario coverage).

Push matching source and require exact-commit Check and Web viewer CI green
before publishing the frozen viewer and engine together. Catalog 8 / 46 entries,
artwork 4, all 60 named assets, gallery, Standard options, settings and preferences
remain unchanged. The artwork lockfile pin changes only for the viewer version.
This code release cannot repair BGS responder metadata on already-blocked games;
no production save reconciliation, batch replay, forced moves or clock edits are
authorized or performed.

# Viewer 0.1.239 / engine 0.4.170 — Viking leader cargo logging

Ship Construction supplies game context when printing unloaded cargo, so Ragnar
and other leaders have readable names instead of panicking after conversion.
This is a logging-only fix: unit IDs, cargo unloading, Infantry/Settler choices,
movement accounting and rules are unchanged. Fresh moves and saved pending
conversion prompts use the same corrected callback; no historical save is rewritten.
Native tests cover leader-only/mixed cargo, both choices, live/resumed prompts at
seat 1; four actual WASM regressions and desktop/mobile normal-viewer clicks cover
both responses and readable, exactly-once unload logging.

Require exact-commit Check and Web viewer CI green before publishing the frozen
viewer and engine together. Preserve catalog 8 / 46 definitions, artwork 4, all
60 named assets, gallery, Standard options, settings and preferences. Only the
artwork manifest's lockfile integrity pin changes; no artwork is republished and
no production game edits, repairs, backfills or history rewrites are performed.

# Viewer 0.1.240 / engine 0.4.171 — Aggressor and Great Architect

Aggressor now requires starting a land battle against another human player and
eliminating at least two army units, without requiring victory. Great Architect
remains a free public modifier with its three-culture discount and prerequisite
waiver, but ordinary wonder construction costs one action. Engineering and the
existing city-specific Nebuchadnezzar/Qin exemptions remain unchanged; Shogunate
does not waive this construction. Independent persisted boundaries preserve old
awards, historical replay and already-started Architect operations, while new
branches adopt the corrections. Legacy Builder caches retain historical Aggressor
claims without changing seeded deals. Native and web undo retain all four rule
boundaries. See `docs/aggressor-eligibility.md` and
`docs/great-architect-action-cost.md` for scope and frozen old-engine evidence.

Require exact-commit Check and Web viewer CI green before publishing matching
frozen artifacts. Verify 39 viewer files and engine bytes, catalog 8 / 46 entries,
artwork 4, all 60 named assets and unchanged gallery, Standard options, preferences
and settings. Only the artwork manifest's lockfile pin changes. No production
moves, repairs, backfills, point changes or historical save writes are performed.

# Viewer 0.1.241 / engine 0.4.172 — Rome Provinces

Provinces makes retained captured cities Neutral even with no culture available;
optional Happy payment still supports Great Arena. Historical captures retain
legacy replay behavior through an independent action boundary; existing Angry
cities are not repaired. See `docs/rome-provinces.md` for scope and regressions.

# Viewer 0.1.242 / engine 0.4.173 — Barbarian movement and disembarkation

Barbarian incidents and Mercenaries now move only units that have not already
moved, and destination previews use the unmoved stack size when enforcing the
four-unit limit. New Barbarian movement has an independent replay boundary;
historical saves retain their legacy behavior. Disembarking army groups now
enforce the destination stacking limit, while Xerxes's five-unit allowance,
Settlers, and legacy replay behavior remain intact.

The Polish Aqueduct translation now correctly says Higienę for Sanitation, with
localization regression coverage. Require exact-commit Check and Web viewer CI
green before publishing the frozen viewer and engine together. Preserve catalog
8 / 46 definitions, artwork 4, all 60 named assets, gallery, Standard options,
settings and preferences. Only the artwork manifest's lockfile integrity pin
changes; no artwork is republished and no production moves, repairs, backfills
or historical rewrites are performed.

# Viewer 0.1.243 / engine 0.4.173 — Cultural influence thought bubbles and centered color-blind symbols

Cities with foreign buildings now display a compact cultural-influence thought
bubble in both 3D and Strategy views showing each influencing civilization's
color-coded emblem medallion, a count pip when a civilization holds multiple
foreign buildings, and an accessible hover/screen-reader summary without placing
civilization text labels on the board. Color-blind ownership symbols (`●`, `▲`,
`■`, `◆`, `✚`, `✕`) now render via dead-center geometric paths/SVGs across 3D
flag badges, thought-bubble symbol pills, Strategy badges, and player cards
(with bounding-box centering fallback for custom symbols).

Engine 0.4.173 is unchanged since 0.1.242 and publishes alongside viewer
0.1.243. Require exact-commit Check and Web viewer CI green before publishing
the frozen viewer and engine together. Preserve catalog 8 / 46 definitions,
artwork 4, all 60 named assets, gallery, Standard options, settings and
preferences. Only the artwork manifest's lockfile integrity pin changes; no
artwork is republished and no production moves, repairs, backfills or
historical rewrites are performed.

# Viewer 0.1.244 / engine 0.4.174 — Auto-continuation and Great Arena payment quotes

Engine web-view payment quotes for collect actions, action cards, custom
abilities, and cultural influence now select the player's first valid payment
option (falling back to the default payment) so Great Arena substitutions such
as paying culture for Free Economy or mood for Arts quote an affordable payment
automatically. The viewer preserves quoted action-fee, cultural-influence range,
and Free Education continuations across optimistic outbox reconciliation and
passes upfront action payments from `CityPanel` and `ResearchTree`, while
clearing continuations on seat switches or mismatched prompts.

Require exact-commit Check and Web viewer CI green before publishing the frozen
viewer `0.1.244` and engine `0.4.174` together. Preserve catalog 8 / 46
definitions, artwork 4, all 60 named assets, gallery, Standard options,
settings, and preferences. Only the artwork manifest's lockfile integrity pin
changes; no artwork is republished and no production moves, repairs, backfills,
or historical rewrites are performed.

# Viewer 0.1.245 / engine 0.4.175 — Wonderful objective and queued response recovery

Engine objective `Wonderful` (`O32`, internal `"Magnificent Culture"`) now uses
an independent `wonderful_eligibility_from` rule boundary so new and upgraded
games evaluate the Status Phase across the whole current Age (excluding undone
redo-buffer entries) and allow immediate completion whenever the constructing
player is the sole Wonder builder in the game, while preserving legacy replay
determinism. All 17 viewer localization catalogs are updated to match `"this Age"`.
The viewer controller records pending decision identity on queued `Response`
outbox entries and safely re-submits a matching user response (such as
Metallurgy after Collect or Free Economy Collect) across an outbox prediction
mismatch instead of dropping it and reopening the popup, while discarding queued
responses whenever the authoritative state presents a different decision or no
matching prompt.

Require exact-commit Check and Web viewer CI green before publishing the frozen
viewer `0.1.245` and engine `0.4.175` together. Preserve catalog 8 / 46
definitions, artwork 4, all 60 named assets, gallery, Standard options,
settings, and preferences. Only the artwork manifest's lockfile integrity pin
changes; no artwork is republished and no production moves, repairs, backfills,
or historical rewrites are performed.

# Viewer 0.1.246 / engine 0.4.177 — Roll-to-End visibility and log polish

Engine `0.4.177` logs Roll-to-End threshold-6 rolls as `Roll to End: {roll} (end on 6)`
instead of `6–6`, exposes Roll-to-End results in `platform_log_slice` instead of
falling back to `Started turn`, and builds on the early-withdrawal achievement
withholding shipped in `0.4.176`. The viewer displays the current Roll-to-End
result pill and per-round roll history table in the Age Track, keeps Roll-to-End
frames in "Since your last turn" recap and playback captions (normalizing legacy
`6–6` to `6`), avoids duplicating the `Roll to End:` prefix in Journal notes, and
updates all 17 localization catalogs.

Require exact-commit Check and Web viewer CI green before publishing the frozen
viewer `0.1.246` and engine `0.4.177` together. Preserve catalog 8 / 46
definitions, artwork 4, all 60 named assets, gallery, Standard options,
settings, and preferences. Only the artwork manifest's lockfile integrity pin
changes; no artwork is republished and no production moves, repairs, backfills,
or historical rewrites are performed.

# Viewer 0.1.250 / engine 0.4.180 — Async earned objectives, boarding clarity, adjacent-sea embarkation guard, and StartTurn Undo fix

Engine `0.4.180` lets players continue asynchronous planning immediately after
earning an instant objective during a turn and surfaces a private waiting hint
in the viewer (`App.svelte` / `SettlerPanel.svelte`, translated across all 17
localization catalogs). Boarding displays the leader's name instead of a generic
label and hides redundant ship-selector dropdowns when only a single ship
assignment applies. Adjacent-sea ship-to-ship embarkation is blocked outside
historical replay (preserving legacy replay compatibility), and `Action::StartTurn`
/ `/messages` Undo no longer panics when rolling back across turn-start
boundaries.

Require exact-commit Check and Web viewer CI green before publishing the frozen
viewer `0.1.250` and engine `0.4.180` together. Preserve catalog 8 / 46
definitions, artwork 4, all 60 named assets, gallery, Standard options,
settings, and preferences. Only the artwork manifest's lockfile integrity pin
changes; no artwork is republished and no production moves, repairs, backfills,
or historical rewrites are performed.

# Viewer 0.1.251 / engine 0.4.181 — Sea-space transport pool and one-click fleet boarding

Engine `0.4.181` treats co-located friendly ships in a sea space as a pooled
transport capacity: embarking, splitting fleets, sailing with passengers, and
disembarking redistribute passengers across eligible carriers without binding
land units to a single ship ID, while preserving carrier capacity limits,
Longships, Hanno's Navigator, combat estimates, and historical replay
compatibility. The viewer simplifies fleet boarding to one-click boarding with a
compact `Cargo: X / Y` capacity summary and localized validation messages across
all 17 locale catalogs, removing per-ship passenger dropdown selectors.

Require exact-commit Check and Web viewer CI green before publishing the frozen
viewer `0.1.251` and engine `0.4.181` together. Preserve catalog 8 / 46
definitions, artwork 4, all 60 named assets, gallery, Standard options,
settings, and preferences. Only the artwork manifest's lockfile integrity pin
changes; no artwork is republished and no production moves, repairs, backfills,
or historical rewrites are performed.

# Viewer 0.1.252 / engine 0.4.182 — Clickable Tactics rules and Routing/Peltasts die-roll visibility

Engine `0.4.182` logs the exact die values rolled for Routing (internal
`Encircled`) hits and misses (`rolls a {roll} and added a hit that cannot be
ignored`, `rolls a {roll} (no 5 or 6)`) as well as Peltasts failed rolls
(`Peltasts rolls no 5 or 6 ({rolls})`), building on the sea-space transport
pool changes in `0.4.181`. The viewer makes Tactics card names in the Battle
table clickable buttons that open a modal showing the card's printed battle
rules, surfaces Routing and Peltasts exact die rolls inline in the Tactics
effect row (while retaining legacy log parsing), and adds the new messages
across all 17 locale catalogs.

Require exact-commit Check and Web viewer CI green before publishing the frozen
viewer `0.1.252` and engine `0.4.182` together. Preserve catalog 8 / 46
definitions, artwork 4, all 60 named assets, gallery, Standard options,
settings, and preferences. Only the artwork manifest's lockfile integrity pin
changes; no artwork is republished and no production moves, repairs, backfills,
or historical rewrites are performed.

# Engine 0.4.183 / viewer unchanged (0.1.252) — Wonder construction chat

Completed Wonder construction posts the builder and Wonder name to game chat,
like the start-of-age system message. Announcements survive message draining and
undo: rebuilding or redoing the same Wonder by that player does not spam chat,
while construction itself remains undoable. Chat entries already delivered to
BGS are not removed when a Wonder is undone. This engine-only release preserves
the existing viewer, gallery, options, preferences, settings and tutorial.

# Viewer 0.1.253 / engine 0.4.184 — Retreat decision odds

At the attacker's retreat prompt, show approximate win/draw/loss percentages for
**Continue battle**, using surviving forces after the resolved round. The existing
worker simulates the remaining combat with public state and a separate random
stream; the Retreat choice does not receive odds. Preserve the existing estimate
assumptions (hidden tactics excluded, optional abilities declined), and never
change combat results, saved choices, or undo. This release also inventories the
already-shipped Wonder announcement in all 17 locale catalogs (chat text remains
untranslated) and updates the achievement-artwork lockfile integrity pin; no
artwork is republished.

# Engine 0.4.185 / viewer unchanged (0.1.253) — Keyed chat messages & replay cleanup

Age, Wonder, and withdrawal chat announcements now emit keyed BGS engine
messages (`{ id, text }`) so the platform deduplicates them per game across
undo, redo, and rebuilds without tracking `announced_wonders` in engine state.
Legacy saves with plain-string messages or `announced_wonders` continue to load
cleanly. `replay` clears queued messages before returning so reconstructed
states do not carry historical announcements. This engine-only release preserves
the existing viewer, gallery, options, preferences, settings, and tutorial.

# Viewer 0.1.257 / engine 0.4.186 — Navigation deep-sea edge movement

Ships with **Navigation** can now exit any reachable map-edge sea space directly
into deep sea (bypassing enemies on other edge spaces of the starting sea group)
and enter the next sea group at any of its map-edge sea spaces (bypassing an
enemy on the first edge space). Sole edge exits from interior sea tiles, sole
edge entrances to interior water, and unexplored perimeter tiles still block
Navigation as required by the rules, and direct non-Navigation sea routes retain
precedence for Cartography. Publish both the engine package and the viewer
bundling the updated WASM bridge together.

# Viewer 0.1.260 / engine 0.4.187 — Solar Eclipse player-vs-player only

**Solar Eclipse** now triggers only in land battles between human players (never
against Barbarians or other NPCs) and remains active until the next PvP land
battle. Updated its rules text across all 17 viewer locales. Publish both the
engine package and the viewer bundling the updated WASM bridge together.

# Viewer 0.1.262 / engine 0.4.188 — Public spectator inspection

Spectators follow the active player's public resources, storage limits and hand
counts, with a compact “Spectating” header and the regular player toolbar.
Eye buttons reuse the existing panels in read-only mode; Influence is also
inspectable while waiting for another player. No private hands, private choice
eligibility or executable actions are exposed by the public inspection DTO.
Reference recruitment costs retain mandatory transformations, and influence
range references are independent of another player's turn-use restriction.
Publish the engine and viewer together with the rebuilt WASM bridge.

# Viewer 0.1.266 / engine 0.4.192 — Public discards and waiting action markers

Actual discarded Objectives and Wonders now have public, persistent piles in the
Cards dialog, alongside Action and Event discards. True discard identities appear
in the journal; spectators can inspect the public piles without a Hand tab.
New Goals returns and unchosen offers remain private and are shuffled back into
the draw deck, not discarded. Completed Objectives and destroyed built Wonders
remain separate. Objective recycling clears its public pile, and forced Wonder
retrieval removes the recovered discard. Missing fields in older saves default
to empty; historical pile membership is not reconstructed.

Waiting players and spectators retain the current player's remaining main-action
markers during movement, independently of remaining group moves. Replay and
non-turn response/status phases do not show misleading action counts.
Publish the engine package and viewer together with the rebuilt WASM bridge.

# Viewer 0.1.267 / engine 0.4.193 — Legend and Pyramids Tiebreaker

Legend now requires attacking with 3+ Army units against either a size-5 city or
a city containing a Wonder, regardless of battle outcome. Pre-capture city facts
survive conquest, loss of city pieces and razing; voluntary and forced retreats
also qualify without granting unrelated victory rewards. The description is
updated in all 17 viewer languages. See `docs/legend-objective.md`.

Achievement catalog revision 9 adds Pyramids Tiebreaker: win a tie for the highest
real VP using the Great Pyramids, without a 50-VP minimum. Upload and publicly
verify `achievement-pyramids-tiebreaker` before installing the paired engine and
viewer. Preserve all prior 46 definitions and 60 named assets, then verify the
installer-owned 47-entry catalog in both public and admin metadata. See
`docs/achievements.md` for scoring and asset verification requirements.

Release CI also exposed a pre-existing AI recruitment mismatch for Carthage:
allied pirates count toward a port's four-Ship stack but not colored Ship supply.
AI candidates now use the same stack validator as execution, retaining smaller
legal recruits instead of offering an oversized fleet. Four deterministic
regressions cover allied/unclaimed pirates, shared ports, and legal alternatives.

Combat reaction cards (including Fireworks) show both sides' current combat value
and hits dealt above their controls, including modifiers already applied by
previous responses. These totals come from the active committed combat-round
state, not a prediction or a stale journal report. Pre-roll tactics stay private.
The compact table is checked on 390px mobile and desktop layouts.

The header no longer repeats age, round or personal-turn text beneath the game
title; the age track remains the single display. Replay retains a read-only
resource bar using public resource snapshots from the displayed frame. Legacy
frames without recorded balances show unavailable values rather than totals
inferred from an incomplete resource journal.

# Viewer 0.1.269 / engine 0.4.195 — Cultural Awe and Warmonger

Cultural Awe (internal Cultural Takeover, cards 15/16) now creates an owner-scoped
pending influence action. Only that player can use it, it resolves once on the
next influence attempt, and ending the turn forfeits it. The matching viewer
opens the real influence selector after authoritative card resolution, never on
prediction or Subterfuge cancellation, without automatically selecting, paying,
or rolling. Legacy markers are recovered only from trustworthy current-turn
structured history; stale or ambiguous markers are removed. See
`docs/cultural-awe-scope.md`.

Warmonger (O3/O4) requires the claimant's own turn and actual participation in two
eligible Army/city battles, with at least one victory/capture. Unrelated battles
and lone-Settler captures cannot supply eligibility. Invalid pending claims are
removed without consuming cards or awarding points; completed historical awards
remain intact. Recorded legacy history retains its original results, while new
branches enforce corrected rules. Unusable redo continuations are disabled
rather than left pointing at removed choices. The separate pre-existing retreat
history limitation remains documented in `docs/warmonger-objective.md`.

All three revised descriptions/restrictions are translated in all 17 languages.
Regression coverage includes both card copies, actual claims and city takeovers,
old saved states, historical replay and Undo/Redo, Subterfuge, and the real mobile
and desktop influence picker. Publish the rebuilt engine and viewer together.

# Viewer 0.1.270 / engine 0.4.196 — Wonderful instant eligibility and live recovery

Wonderful (O32, internal Magnificent Culture) now checks its printed ongoing
condition: on your turn, you are the only player to have constructed a Wonder
this game. Great Statue can draw the card and immediately offer it; later draws
and later own turns also qualify. The separate Status Phase condition still
requires the sole builder across the whole current Age. Both timing windows and
the corrected rule are shown in the viewer/native client and all 17 languages.

Full live saves are checked on load, so an eligible player in a still-open turn
gets the normal optional claim/skip prompt without another action or ending the
turn. Claiming awards the usual 2 points; skipping retains the card and does not
repeat the prompt that turn. A Status Phase decline does not suppress the next
own-turn offer. Pending unrelated events finish first. Private offer bookkeeping
is removed from opponent and spectator views.

The independent `wonderful_instant_from` boundary preserves retained historical
behavior while recreating load-generated prompts before their recorded responses,
including synthetic StartTurn cursors. Undo/Redo and branches preserve the rule
boundary. Completed historical moves and awards are not rewritten.

Verified locally with the affected game: claim and skip preserve resources,
actions and the existing 521-action history, change score by +2/+0 respectively,
and survive full and partial replay. No production move or direct game-state
repair is submitted. See `docs/wonderful-objective.md`; publish the rebuilt engine
and viewer together.

# Viewer 0.1.271 / engine 0.4.197 — Trade Routes Market selection

Players can now choose which opponents' Markets to trade with when forming Trade
Routes at the start of their turn (and via Great Merchant), instead of always
triggering enemy Market gold automatically.

- **Automatic avoidance & 3+ player alliance opt-in**: `find_trade_routes`
  minimizes enemy Market gold by default whenever the same routes and bonuses
  (Hiram, Pygmalion, Prosperity, Tribal Trade, Viking Raiding) can be achieved
  without them. In 2-player games, unnecessary Markets are skipped automatically
  with no prompt. In 3+ player games, opponents below their gold cap with
  reachable Markets remain selectable (unchecked by default) so players can
  intentionally trade with an ally's Market.
- **UI**: Reuses `DecisionPanel` (`SelectPlayers`) and activates `TradeOverlay`
  live on the 3D board as opponents are toggled, showing each opponent's emblem,
  Market cities, current gold stock, active `+1` Market gold pill, live route
  count, special-ability notes, storage-limit waste warning, and 1-click
  **Skip Markets** / **Confirm** actions across desktop and mobile in all 17
  languages.
- **Compatibility**: Gated by `trade_route_markets_from` so historical replays
  stay deterministic and pre-update live saves paused on Trade Routes rewards
  resume without double-granting Market gold. Publish the rebuilt engine and
  viewer together.

# Viewer 0.1.272 / engine 0.4.198 — Off-turn action queuing for all-player events

The private turn-owner action queue (`action_queue::offer`) now stays available
while opponents resolve their own prompts during all-player game events after
the turn owner has finished their own choices (`players_used` contains the turn
owner):

- **Pirates**: Opponent city mood loss (`priority 101`) in addition to pirate
  bribe payments (`priority 102`).
- **All-player loss/mood events**: Pandemics (units, hand cards, and resources),
  Epidemics, Black Death, Major/Heavy Earthquake (structures, Myths, mood),
  Pestilence, Major/Heavy Flood, Famine: Vermin, Fire, and Aztec Marqzen's
  Storm Master restore prompt (`priority -1000`).
- **Privacy & safety**: Strips `SelectHandCards` choices/descriptions from plan
  key hashes on all events so authoritative and secret-stripped keys match
  without exposing opponent hands. Reformation, passed/replaced events, status
  phase, nested events, and all `safe_step` / `resume()` revalidation guards
  remain closed. Planning banners display printed event names (e.g. Major
  Earthquake, Major Flood). Publish the rebuilt engine and viewer together.

# Viewer 0.1.273 / engine 0.4.199 — Faster replay and undo snapshots

Undo-diff snapshots no longer clone, serialize or compare the full accumulated
history only to discard its patch entries. Actions that cannot retain undo also
skip the second snapshot and diff. This removes the dominant growing-history
cost from server replay and benefits the viewer's bundled action engine too.

Local full-replay benchmarks on the three saves reported in admin engine-hangs
were 6.9–10.3 times faster than engine 0.4.198, with identical reconstructed
states and undo patches. Partial replay, undo/redo, save/reload and branching
retain their existing behavior. No rules, save format, migration boundaries or
timeout settings change; no live game replay or repair is required.

Publish the rebuilt engine and viewer together. See
[`docs/replay-performance.md`](../../docs/replay-performance.md) for measurements,
regression coverage and the reusable local benchmark.

# Viewer 0.1.274 — Undo button inside reversible DecisionPanel prompts

`DecisionPanel` now shows an **Undo last action** button in its header whenever
native `view.canUndo` is available (outside planning, playback, and inspection),
not only for `CustomAction` / `canCancelAbility` prompts.

Previously on mobile (`<= 760px` or landscape mobile), opening the Tactics
decision (`decision.tacticsSelection`) hid `.board-toolbar` (and therefore
`<UndoControl>`), leaving no reachable Undo control after initiating an attack
or after using BGS's async buffer undo back to `AttackerTactics`. Both mobile
and desktop players can now step back from `AttackerTactics` and
`AttackerAbilities` to undo the attack completely. Viewer-only release; engine
remains `0.4.199`.

# Viewer 0.1.275 / engine 0.4.200 — Plague, two-pass advance queues, and exploration after withdrawal

Plague now installs its global construction ban even when the drawing player has
Sanitation. Players without Sanitation cannot construct buildings or wonders,
including Great Prophet's Temple, until the drawing player triggers their next
event. Sanitation still exempts each player individually. The `plague_rules_from`
boundary preserves historical replay and undo/redo behavior; old unscoped
`Pestilence` effects remain readable without inventing a missing expiry owner.
Completed historical outcomes are not rewritten.

Shorter games now offer separate first- and second-pass free-advance queue slots.
Second choices can depend on the queued first advance, are revalidated when their
pass arrives, and never consume an event marker. Both full turn-order passes are
preserved. The research panel shows independent edit/clear controls, and saved
second choices survive first-pass decisions, events, and historical replay.

Great Discoverer and both Explorer cards now determine region adjacency from the
original human seat count, including withdrawn players, instead of treating a
four-player map as a smaller board after withdrawal. All new wording is translated
in all 17 languages. Publish the rebuilt engine and viewer together.

# Viewer 0.1.276 / engine 0.4.201 — Public effect announcements in chat

Public chat now announces Assassination's target and lost action, Negotiations'
start and expiry, Great Diplomat treaties and their voluntary or paid attack
termination, Pestilence's onset and actual expiry, and Trojan Horse and Solar
Eclipse becoming available and resolving. Announcements name the affected players
and explain the public consequences without revealing private cards or choices.
All 14 message templates are translated in all 17 locale catalogs.

Effect messages use stable keys derived from the recorded action cursor and
involved seats: draining messages, saving/reloading, and Undo/Redo retain the same
identity, while later uses get new keys. Regressions cover multi-player targets,
off-turn Great Diplomat choices, repeated Plague, resumed event responses, and
actual effect removal. This is a chat-only rules-engine change: gameplay rules,
including existing multiple-Negotiations expiry behavior, are unchanged.

Publish the rebuilt engine and viewer together. Build with Rust 1.94.1 and
wasm-bindgen 0.2.105. The viewer version-only lockfile change refreshes the
achievement input integrity hash and generated receipt; all 15 faction badge PNGs
remain byte-identical, with no artwork or achievement metadata changes.

# Viewer 0.1.277 / engine 0.4.202 — Carthage recruitment replacements

Recruitment no longer offers Carthage's allied pirate ships as replacement pieces
in either the web or native client. The shared engine cost validator rejects
pirate replacements, including mixed regular/pirate selections: allied pirates do
not consume colored supply and therefore cannot provide a colored piece for a
new recruit. Normal ship replacements remain available, preserving the four-piece
colored supply and the separate four-ships-per-space limit.

Regression coverage includes four colored ships plus two allied pirates, quotes
and submitted actions, mixed replacements, normal replacements, supply, fleet
limits, and save/reload with Undo/Redo. Already-recorded pirate replacements retain
historical replay/Redo compatibility; the internal historical-action flag is not
serialized and cannot authorize a fresh live action after loading. Existing games
with five colored ships are not automatically repaired. Negotiations and other
mechanics are unchanged.

Publish the rebuilt engine and viewer together using Rust 1.94.1 and wasm-bindgen
0.2.105. The version-only lockfile change refreshes the achievement input hash and
generated receipt; all 15 faction badge PNGs remain byte-identical, with no artwork
or achievement metadata changes.

# Viewer 0.1.278 / engine 0.4.203 — Community maps

New games can choose Standard (the unchanged default) or Community maps for 2, 3,
or 4 players. `CommunityV1` freezes the layouts proposed in discussion post 7;
existing saves and their recorded geometry are unchanged. Replay and region
lookups retain the selected layout. Six-player maps are not supported. The
four-player Community map has 13 unexplored regions versus Standard's 14 and is
not fourfold symmetric; these community alternatives are not claimed balanced.

The setup option links to the Clash-scoped [Community maps guide](https://boardgamers.space/page/clash/alternative-maps)
and the original discussion. The guide includes six original Standard/Community
comparison diagrams generated from `docs/community-map-layouts.json` (SHA-256
`2216316c386a1d5063711b42d35922d518211a681abb3ac91569e8d22e536ced`).
Publish its immutable preview assets and public English page using
`community-map-publication.md`, alongside the matching engine/viewer release.

Build the combined bridge with Rust 1.94.1 and wasm-bindgen 0.2.105. Enable actual
new-engine map integration tests with `CLASH_MAP_TEST_ENGINE`; run the 12-view
2/3/4-player desktop/mobile 3D/Strategy smoke. The version-only lockfile change
refreshes the achievement input hash and generated receipt; all 15 faction badge
PNGs remain byte-identical, with no artwork or achievement metadata changes.

# Viewer 0.1.279 — Community map guide and setup copy cleanup

Tightens the Clash community-map guide, diagram captions, setup option label, and
in-game How to play notice to remove extraneous disclaimers and em dashes. The
setup option now links `Map layout` directly to the guide page and labels the
choices `Standard` and `Community`; the discussion thread is linked from the
guide page. Engine `0.4.203` is unchanged.

# Viewer 0.1.280 / engine 0.4.204 — Aztec Growth wonder payments

Wonder construction now supplies the selected city's position to cost modifiers.
Acamapichtli's Growth therefore counts captives toward wonder affordability and
allows each captive to replace two resources in his city. Other cities receive no
Growth substitution; culture costs and other construction requirements remain.

Regression tests cover an otherwise unaffordable wonder, mixed captive/resource
payment, rejecting underpayment, releasing spent captives, and rejecting the
substitution in another city. Publish the rebuilt engine and viewer bridge
together. No live game moves or historical outcomes are rewritten.

# Viewer 0.1.281 / engine 0.4.205 — Draft objective and Great Person discards

Draft objective detection now follows validated recruitment payment attribution,
including Carthage's Ship/gold substitutions, Sparta's culture payment, and
Shogunate's card purchase. Unrelated leader or Sanitation mood costs do not count.
Two Draft uses must still be separate Recruit actions in the same turn; ambiguous
payments retain the existing journal attribution policy. See
`docs/draft-objective-payments.md` for compatibility and regression coverage.

Discarded Great People return to the Event discard pile, preventing Great
Mausoleum from taking them during an Action draw. Live authoritative loads repair
old misplaced discards without duplicating cards, update pending Mausoleum
choices, and seal obsolete Undo/Redo patches. Independent history boundaries
preserve recorded pre-fix behavior. Predicted Undo retains both new boundaries,
matching native Undo and keeping queued move acknowledgements consistent. See
`docs/great-person-discard.md` for the migration ordering and replay policy.

Publish the rebuilt engine and viewer bridge together. Version-only lockfile
changes refresh the achievement asset input hash and generated receipt; badge
artwork and achievement metadata are unchanged.

# Viewer 0.1.282 / engine 0.4.206 — 2v2 Team Variant

Adds the 4-player (2v2) **Teams** option (`options.teams`, `requiredPlayers: [4]`,
`teamLayout: { "4": ["A", "A", "B", "B"] }`), linking to the Clash-scoped
[Team Variant guide](https://boardgamers.space/page/clash/team-variant). Team A
occupies lobby seats 1–2 and Team B occupies lobby seats 3–4; teammates start on
opposite corners of both Standard and Community 4-player maps and take turns in
alternating clockwise order (`A1 → B1 → A2 → B2`).

Engine `0.4.206` exports `teams(game)` (`["A", "A", "B", "B"]` in 4p team games,
`undefined` otherwise), blocks attacks and Cultural Influence against teammates
(including enemy-influenced buildings in allied cities and Zoroastrianism unit
conversion), allows Trade Routes with teammates while skipping Viking Raiding on
allies, scores teams by combined VP with standard 6-category tiebreakers, returns
shared competition team rankings (`[1, 1, 3, 3]`), awards winning achievements to
all non-dropped teammates, and finishes immediately on full-team withdrawal while
continuing 2v1 on single-player drops. Existing saves remain 100% compatible.

Viewer `0.1.282` displays the `Teams` badge, combined team scoreboard, compact
inline team pills in alternating clockwise turn order on the HUD, combined team
standings and category subtotals in `ScoreDialog`, team tags in civilization
draft, and routes chat controls to BGS's multi-channel `All` + private `Team`
chat when `platformChat` is enabled. All 17 localization catalogs are updated.
Publish the rebuilt engine, viewer, options, and team guide page together. Version-only
lockfile changes refresh the achievement asset input hash; badge artwork and
achievement metadata are unchanged.

# Viewer 0.1.283 / engine 0.4.207 — King Slayer and Win Teams

Fixes the reported King Slayer failure when a leader dies aboard the final ship
sunk in a naval battle. Synchronous passenger casualties now reach the active
combat statistics, instead of being lost when the saved event copy is replaced.
Explicit passenger choices are still recorded exactly once. King Slayer also
requires winning the battle and the appropriate land-army or naval-ship threshold.
The persisted `brutus_rules_from` boundary preserves old casualty accounting and
objective-response cursors during replay; native and predicted Undo retain it.
Existing completed battles are not rewritten or awarded retroactively.

Adds **Win Teams** (`win-teams`) to achievement catalogue revision **10** (48
entries), awarded to both eligible teammates on the winning team. Draws, dropped
players and early-withdrawal victories remain excluded by the existing eligibility
policy. The new original `achievement-win-teams` badge shows two crowned allied
shields. See `docs/achievements.md` for award and asset details.

Publish and anonymously verify the new badge before activating the matching engine
and rebuilt viewer. Existing named assets are preserved. Version-only lockfile
changes refresh the faction input hash and generated receipt without changing
faction artwork. The updated King Slayer rule text is localized in all viewer
catalogues.

# Viewer 0.1.284 / engine 0.4.208 — standard Viking Raiding in team games

Removes only the Viking Raiding exception for allied Trade Route destinations,
following the community's minimal-rule-change consensus (discussion posts 19–20).
Trade Routes with teammates remain allowed, and Viking Raiding now triggers
normally on allied and opposing cities. Standard teammate attack and Viking
unloading restrictions remain unchanged.

The team regression tests cover both allied and opposing routes and automatic
raids; guide publication tests require the matching rule text. Publish the rebuilt
engine and viewer bridge, options, and updated `clash:team-variant` guide together.
These patch versions follow the already-published King Slayer/Win Teams release
(0.4.207 / 0.1.283). Version-only lockfile changes refresh the achievement asset
input hash without changing badge artwork or achievement metadata.

# Viewer 0.1.285 — persistent mobile turn actions

Adds a compact mobile HUD line below the round showing the current turn owner's
civilization and exact remaining action count. It stays visible during opponent
turns, open reaction prompts (including Subterfuge), and minimized prompts; zero
and extra actions are shown explicitly. The owner comes from `current_player_index`,
not the active responder, and the budget comes from public `actions_left`.
Replay, setup, status phase, and finished games do not show a live turn budget.
Desktop action pips are unchanged. Light/dark mobile coverage includes 320px and
390px views, with normal, reaction, minimized, zero-action, and Leadership states.

Publish viewer-only; engine 0.4.208 is unchanged. The version-only lockfile update
refreshes the achievement asset input hash without changing or republishing artwork.

# Viewer 0.1.286 — inline mobile action pips, zero added height

Replaces 0.1.285's extra mobile turn-status row with the existing filled/spent
`action-marker` dots immediately beside `Round X/3`. Three empty dots represent
zero actions; extra actions (including Leadership's fourth action) add dots. The
title and accessible label identify the current turn owner and exact remaining
budget, including during another player's Subterfuge response. Desktop pips and
layout are unchanged.

The personal round-three hints (`Final turn complete`, `Your final turn`, and
`Final turn ahead`) describe the viewing seat, not necessarily the owner of the
public action budget. On mobile they remain accessible and in the round tooltip,
but are visually hidden so the round-and-pips row stays strictly single-line.
Desktop still displays these hints.

Playwright compares 122 matching fixtures against the pre-status-row baseline
`b1c857c4`, covering 390px/320px light and dark themes, open/minimized Subterfuge,
zero and three actions, Leadership to four actions, all final-round hints, and
RollToEnd/WonderfulEnding; 761px/1400px desktop geometry is unchanged. Every
header and age-track height delta is exactly 0px. Standard mobile headers remain
162.296875px tall and age tracks 56.296875px; the variable-ending controls retain
their existing 166.296875px/60.296875px heights. Run the comparison with
`BASELINE_DIST=/path/to/baseline/dist node scripts/mobile-turn-actions-smoke.mjs`.

Publish viewer-only; engine 0.4.208 and existing BGS gameinfo/options are unchanged.
Rebuild the viewer bridge from the unchanged engine source with Rust 1.94.1 and
wasm-bindgen 0.2.105. The version-only lockfile update refreshes the achievement
asset input hash and generated receipt without changing or republishing artwork.

# Viewer 0.1.287 / engine 0.4.209 — team hands and mobile polish

Teammates can inspect each other's Action, Objective, and Wonder hands in labeled,
read-only sections of the existing dialogs. Toolbar counts remain personal. Only
those three hands are shared: opponents and spectators retain hidden cards, while
private historical transfers, queued choices, settings, and undo barriers remain
protected. Publish the matching engine, viewer bridge, and team-variant guide.

Mobile team score pills use A/B labels with full accessible names; 8.5, 19.5, and
102.5 fit at both 320px and 390px. Desktop keeps Team A/Team B. The chat badge uses
optional `chat:state.unread` as BGS's authoritative total across All + Team channels,
never adding locally tracked unread messages. Older hosts that omit it fall back
to the primary channel's unread IDs. A validated schema shim preserves the field
until the installed protocol supports it; native snapshot totals take precedence.

Run `node scripts/team-polish-smoke.mjs` for mobile score geometry, authoritative
unread/zero/older-host fallback, personal counts, and non-interactive teammate
hands. All locale catalogs include the shared-hand labels. The lockfile and
achievement input checksum are refreshed for the version and schema dependency;
no badge artwork or achievement metadata is changed or republished.

# Viewer 0.1.288 / engine 0.4.210 — automatic final objectives

The final status phase automatically completes each player's highest-scoring
legal combination of eligible objectives, without card-selection prompts. It
respects shared cards, duplicate names and incompatible pairs, prefers fewer
payments on equal scores, and resolves free conditions before resource payments.
All game lengths and variable/no-city endings use the same path. Earlier status
phases and instant objectives remain manual.

Publish the matching engine and viewer bridge. The `final_objectives_from` action
boundary preserves old manual replay responses and survives native and predicted
Undo. Already-open legacy objective prompts are left intact. See
[final-objective behavior and compatibility](../../docs/final-objectives.md).
The version-only lockfile update refreshes achievement input checksums without
changing or republishing artwork.

# Viewer 0.1.289 / engine 0.4.211 — battle objectives before Settlers

Newly finishing city battles offer eligible objectives for both participants
before replacement Settler placement. This includes Defiance (internal
Resistance), Naval Assault, and Warlord; Martyr casualties retain their normal
army-loss accounting. Combat-end rewards and checks finish before the objective
checkpoint. Queued actions and End turn remain suspended until both objectives
and Settler placement resolve; a queued response can complete the owner's own
objective when it becomes active.

Publish the matching engine and viewer bridge. `battle_objectives_from` preserves
historical response order and survives native/predicted Undo. The timing flag on
an active CombatEnd is frozen at creation: already-open legacy Settler prompts
keep their original order and are not migrated. No live-game repair is included.
See [postcombat objective timing and planning](../../docs/postcombat-objective-queue.md).

Native regressions cover Martyr, claim/skip, both seat orders, queued End turn,
legacy continuation, and recorded old/new response reconstruction. The full
frontend/WASM suite and desktop/390px mobile queue smoke pass. The lockfile-only
version change refreshes the achievement input hash/receipt; artwork and public
metadata are unchanged.

# Viewer 0.1.290 / engine unchanged (0.4.211) — forward replay across cursor gaps

Full-game replay now rounds forward seeks up to the next recorded board frame,
so Next from cursor 282 and jumps to 285 reach frame 287. Backward seeks still
round down, and initial seeks retain their previous rounding behavior. Exact
cursor hits and replay boundaries are preserved; BGS receives the landed cursor.
Full-game replay retains quiet frames, including after state refreshes, while
last-turn and catch-up recaps continue to filter them.

Regression coverage uses cursors 0, 282, 287 and 402 and checks stepping, jumping,
clamping, recap transitions, refreshes and replay-info reporting. Publish only the
viewer to clash/1; preserve the deployed engine and all existing options and
metadata. The version-only lockfile change refreshes the achievement input hash;
no artwork or achievement metadata is changed or republished.

# Viewer 0.1.291 / engine unchanged (0.4.211) — dismiss single queued advance

Saving a queued free advance closes the research window when only one advance
slot is available, including Standard and Epic games. The queued choice remains
saved and can be reopened for editing. With two advance slots, the window stays
open so the other slot can be edited. Controller regressions cover saving and
editing a single slot and preserve the existing two-slot save/clear behavior.
Run `node scripts/free-advance-queue-smoke.mjs` for desktop/390px browser coverage
of Standard, Epic and Shorter; `CLASH_VIEWER_URL` also verifies the hosted build.

Publish viewer-only to clash/1, retaining engine 0.4.211 and existing public
metadata. The version-only lockfile change refreshes the achievement input hash
and generated receipt without changing or republishing artwork.

# Viewer 0.1.292 / engine 0.4.212 — one-space Roads retreats

Attacking via a two-space Roads route now retains its validated intermediate
land space. Voluntary and forced retreats move surviving attackers there without
another payment or movement action; accompanying settlers move with the group.
Adjacent attacks and ships retain their original retreat destinations, and
victory/defeat handling is unchanged.

Publish the matching engine and viewer bridge. `roads_retreat_from` preserves
historical execution and native/predicted Undo; each new combat saves its Roads
retreat position. Already-open legacy battles retain their original behavior.
See [Roads retreat behavior and tests](../../docs/roads-retreat.md).

The full Rust workspace (921 passing tests), frontend/WASM suite, and focused
history/retreat tests passed. Refresh achievement input checksums and the generated
receipt for the version-only lockfile change; do not republish artwork.

# Viewer 0.1.293 / engine unchanged (0.4.212) — explicit Viking conversion choices

Single-ship Ship Construction conversions now offer **Convert · Infantry** and
**Convert · Settler** directly. Multi-ship conversions display the resulting
Settler/Infantry counts and use **Convert**, not the misleading **Skip** label
when no ships are selected as Settlers. Engine validation remains authoritative.

This changes presentation only: any eligible ship could already become either
unit type, regardless of its original type. Piece supply and army stack limits
still apply; event and response formats are unchanged. See
[Viking Ship Construction choices](../../docs/viking-ship-construction.md).

Regression tests cover cross-type conversions, originally built ships, supply
and stack limits. `node scripts/viking-cargo-smoke.mjs` verifies single and mixed
conversions with cargo at desktop and touch-enabled 390px mobile widths.
Publish viewer-only to clash/1, retaining engine 0.4.212 and existing metadata.
Refresh the lockfile input checksum and generated achievement receipt for the
version bump; do not republish artwork or achievement metadata.

# Viewer 0.1.294 / engine 0.4.213 — Viking landing terrain and cargo movement

Ship Construction now applies arrival terrain restrictions to the final land
unit types and unloaded passengers. Forest armies cannot attack later that turn;
Mountain stops ordinary further movement. Unloaded passengers count as moved in
the current Move action. Ordinary sea transport and later explicit disembarking
are unchanged. Forced all-Infantry conversion with no available Settler pieces
also resolves correctly instead of leaving ships on land.

Publish the matching engine and viewer bridge. `ship_conversion_movement_from`
preserves recorded historical effects and survives native/predicted Undo.
New live responses to saved pending conversions use corrected landing effects;
completed old landings are not retroactively rewritten. See
[Viking landing behavior and tests](../../docs/viking-ship-construction.md).

The full Rust workspace (932 passing tests), frontend/WASM suite, and eight
desktop/touch-mobile conversion scenarios passed. Refresh the achievement input
checksum and generated receipt for the version-only lockfile change; do not
republish artwork or achievement metadata.

# Viewer 0.1.295 / engine 0.4.214 — recruitment stacks after replacements

Recruitment stack validation now counts surviving local army units plus the new
recruits. A retiring leader at the recruiting city frees its slot; retiring a
leader elsewhere does not. Xerxes grants five slots only while surviving in the
city or when he is the incoming leader. Availability previews account for local
pieces that must be replaced, while final queries and execution validate the
actual replacement IDs. Draft attribution uses the same replacement-aware quote.

Publish the matching engine and viewer bridge. Recruitment execution and action
formats are unchanged, and previously legal actions remain legal; no new replay
boundary or live-game repair is needed. See
[recruitment replacements](../../docs/recruitment-replacements.md).

The full Rust workspace (940 passing tests), frontend/WASM suite, and four
desktop/touch-mobile recruitment scenarios passed. The browser regression is
included in CI. Refresh the achievement input checksum and generated receipt
for the version-only lockfile change without republishing artwork or metadata.

# Viewer 0.1.296 / engine 0.4.215 — team seating and teammate trading

Published to BGS `clash/1` together with the updated 3-way `teams` select option
(`bgs-teams-option.json`) and the updated Team Variant guide
(`https://boardgamers.space/page/clash/team-variant`).

Teams is now a three-way lobby selection: None, Opposite, or Side by side.
Legacy boolean saves remain compatible (`true` means Opposite; `false` or an
omitted value means None). Both enabled modes retain lobby teams A/A/B/B and
the alternating turn ring 0 → 2 → 1 → 3; only home placement differs.

Both modes add free 1:1 teammate trades (up to 5 completed trades and 3 Ask now
requests per turn, and 8 open Leave open offers per player): Ask now invites an
immediate Accept/Decline response while keeping the proposer's clock running,
Leave open leaves a persistent offer, and Tradable card marks grant advance
permission to swap same-category cards. Resources, tokens,
Action cards (including Great People in hand), Objectives, and Wonders balance
separately. Captives cannot be traded. Offers and marks are teammate-private;
execution revalidates ownership, conserves cards and updates Objective listeners.
Trades and teammate decisions establish undo boundaries. Live offer/mark edits
do not advance turns, clocks, or history. See [Team Variant](../../docs/team-variant.md).

Published artifacts (verified byte-for-byte against the local build):
- Viewer (`0.1.296`, 39 assets): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-49be8da40c4d776efc61/viewer.js`
- Engine (`0.4.215`, SHA-256 `8e28b049fd38ea0f695aca8f447818f37b4fea0c10b9f726f8e6e318a880856a`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/8e28b049fd38ea0f/boardgamers-clash-server-0.4.215.tgz`
- Team Variant guide (SHA-256 `04ffbf3afbc40236b45b4910b7db11df7ee0f1de61cf89e5f9fa6501313e506b`): `https://boardgamers.space/page/clash/team-variant`

The achievement manifest's lockfile checksum matches the Vitest dependency and
viewer version; no artwork or achievement metadata publication was required.

# Viewer 0.1.297 / engine unchanged (0.4.215) — default Aztec Captives selection

Post-battle Aztecs **Captives** prompts now preselect defeated non-leader enemy
army pieces up to the remaining captive capacity (prioritizing rarer unit types
when losses exceed remaining slots). The decision panel displays unit icons, a
compact `Captives` slot count (`held → next/4`), a primary **Keep captives**
action, and a secondary **Take no captives** opt-out instead of a primary
**Skip** button. **Human Sacrifice** captive spending is never preselected.

This changes viewer presentation only; engine rules, validation, and replay
history are unchanged. All 17 locales include the new strings, and the full
`svelte-check`, Vitest, and `web-client` test suites passed.

Published viewer (`0.1.297`, SHA-256 `b000957aeb7f6c7f79c2721666b94e9ebc51ef338fe2241e8f98556427b21ec8`):
`https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-d3a41f39286fb05ca327/viewer.js`
(retaining engine `0.4.215` and existing BGS metadata). The achievement
manifest's lockfile checksum matches the viewer version bump; no artwork or
achievement metadata publication was required.

# Viewer 0.1.298 / engine unchanged (0.4.215) — teammate objective progress

Shared Objective cards show **Your progress** and **Teammate's progress**
separately, including end-of-age condition readiness, to help decide which cards
to trade. Counters use each player's current state; instant objectives are not
retroactively completed by trading. Cards remain owner-only for scoring and
private to teammates. The Team Variant guide describes the comparison.

Research hides the empty **Free Advance / Not queued** summary and its helper
text when no choice is queued. Saved choices keep their edit/clear controls;
two-slot games retain a compact first/second free-advance switch.

The viewer's bundled WASM bridge supplies the new read-only progress data.
Authoritative engine rules and saved games are unchanged; keep engine 0.4.215.
All 17 viewer locales include the progress labels and explanation. The
achievement manifest's lockfile checksum is refreshed for the version bump;
no artwork or achievement metadata publication is required.

Published and byte-verified on BGS `clash/1`:
- Viewer (`0.1.298`, SHA-256 `d4d04eb5ae0b45fb5a0499cee3c3a8de909cf60e783613bc436d5c167c236efe`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-0ddb9f8f03ee237a7e8b/viewer.js`
- Team Variant guide (SHA-256 `d9a764324cf7863b185b23bc1ff44de2326013ea00e1914d82f6f5d0d60acb87`): `https://boardgamers.space/page/clash/team-variant`
- Engine remains `0.4.215`.

Validation passed: 24 targeted Rust tests, Svelte checks, Vitest, the full
frontend/WASM suite, all locale checks, production bridge/viewer builds, and
desktop/mobile objective-comparison and free-advance queue smoke tests.

# Viewer 0.1.299 / engine unchanged (0.4.215) — cleaner queued free-advance UI

Removed the full-width queued-advance banner and floating `Clear` text from the
Research dialog:
- Single-slot games (Standard / Epic) show no top queued-advance bar at all.
  The queued advance card displays a compact `Queued` badge, and the bottom
  detail bar shows `Queued` + `Cancel queued choice` when viewing the already-
  queued advance (instead of a redundant active `Queue free advance` button).
- Two-slot games (Shorter) use compact side-by-side slot switcher pills with an
  integrated clear button and a quiet muted pass subtitle under the heading.

Viewer presentation only; engine rules, WASM bridge, and saved games are
unchanged (retaining engine `0.4.215`). Reuses existing translations across all
17 locales. The achievement manifest's lockfile checksum is refreshed for the
version bump; no artwork or achievement metadata publication is required.

Published and byte-verified on BGS `clash/1`:
- Viewer (`0.1.299`, SHA-256 `773704b8b639a9fddcd37c61d83cafcb2c45a7e8bfe9bcb7cd8ff914ceacae78`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-f552a002140dadf0ad29/viewer.js`
- Engine remains `0.4.215`.

Validation passed: Svelte checks, Vitest, full `npm test` (including all 17
locales and achievement asset verification), production build, and desktop/mobile
`free-advance-queue-smoke.mjs`.

# Viewer 0.1.300 / engine 0.4.216 — Routing after Protector and casualties

Routing now waits for both players' hit modifiers (including Pygmalion's
Protector), then ordinary casualty removal. Equal losses include 0–0. On a 5 or
6, Routing removes one additional unit; that hit cannot be canceled. Opposing
Routing cards compare the same ordinary casualty counts. Extra casualties finish
before retreat, Dido's survivor ability, and Solar Eclipse's winner reward.

An independent `routing_casualties_from` boundary preserves historical replay and
already-started battle response/dice sequences. No live game is repaired. The
viewer bridge and authoritative engine must be published together. All 17 locale
catalogs include the corrected timing text. See
[Routing after casualties](../../docs/routing-casualties.md) for rule provenance,
phase ordering, and regression coverage.

The viewer version-only lockfile change refreshes the achievement input checksum;
no artwork or achievement metadata publication is required.

Published and byte-verified on BGS `clash/1` from source
`baa06e2ab2c14f7b2b3626888e9304b613d8101a` (Rust 1.94.1, wasm-bindgen 0.2.105):
- Engine (`0.4.216`, SHA-256 `692db4cc917e994800bf13bec35fc7c9ce8d076975aa0a73ea95e24367f69223`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/692db4cc917e9948/boardgamers-clash-server-0.4.216.tgz`
- Viewer (`0.1.300`, SHA-256 `6df0a7aa38639073777f6ba1c50030d01398c7611e4bcabb7912ed933725250b`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-15adb482ead6332769ff/viewer.js`
- Viewer bridge SHA-256: `f706ad689d2f93d0cdf340f23e32809c9390bcb97be03e5ad8f419cc01bb94ff`.

The archive's declared files were compared to the fresh Node bridge and checked
via dynamic import and the protocol inspector. Hosted engine, viewer, and bridge
bytes match the approved local artifacts. Options, preferences, settings,
tutorials, gallery, assets, achievement manifest, visibility, and status were
verified unchanged. Matching source was pushed without force to `origin/main`
and the `coyogit/main` mirror.

Validation passed: pinned-toolchain full Rust workspace tests, formatting and
Clippy (existing warnings); Svelte checks, Vitest, full `npm test`, both locale
catalogs; release engine checks and packaged-engine achievement regressions;
production builds; desktop/mobile combat-hit, Horse Master, and combat smoke
tests. GitHub Actions for the source commit were still running at publication.

## Tradable marks and normal Undo — engine 0.4.217 / viewer 0.1.301

Marking or unmarking a card Tradable, including off-turn teammate edits, no longer
locks normal/native Undo. Undo preserves the latest live marks and monotonic
trade revision, pruning marks whose ownership is no longer valid. Actual trades
and offer/response decisions retain their undo boundaries, as do the platform's
cross-seat rewind guards. No historical patches or live saves are repaired.

The viewer declines optimistic Undo when live trade metadata differs from its
snapshot and waits for the authoritative result instead. Regression coverage
also confirms both Negotiations cards can be received through a marked swap or
AskNow exchange and played before the first normal action or movement, with the
normal culture payment and after any pending decision is completed. This card's
rules implementation is unchanged. The public team-variant guide documents both
behaviors and is published with this release.

The version-only lockfile change refreshes the achievement input checksum; no
artwork or achievement metadata publication is required.

Published and byte-verified on BGS `clash/1` from runtime source
`d62fb5feda3a8796e6493449775361ee52c6001f` (Rust 1.94.1, wasm-bindgen 0.2.105):
- Engine (`0.4.217`, SHA-256 `ebded4cd8e7187134fbbc6e247b45af37403be8cffef32525bec55201217d47b`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/ebded4cd8e718713/boardgamers-clash-server-0.4.217.tgz`
- Viewer (`0.1.301`, SHA-256 `1e5a58a67d98fa6e7ab693ac31ab95ed0b745f5f358e305a0f2c4a093f629d41`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-54bcf9571dcf795cf23e/viewer.js`
- Viewer bridge SHA-256: `0ac46e188a19e1c4d37a31b1bc85c59ea37c63c933da26c99fef93b7d712e77d`.
- Public [team-variant guide](https://boardgamers.space/page/clash/team-variant), verified against the source Markdown: SHA-256 `57fbc35ded41b12c2e694eb93f14c181bdc3b69c25d6bfb9d7168ba4bcdccac0`.

The archive's declared files and LICENSE match the fresh bridge/source; dynamic
import, protocol inspection, 17 packaged-engine team-trading tests and five
packaged-engine achievement tests passed. Hosted engine, viewer and bridge bytes
match the approved artifacts. Options, preferences, settings, tutorials, gallery,
assets, achievement manifest, visibility and status were verified unchanged.
Matching source and the test-only smoke selector correction
`8a8300b2878467152fafaa1877a0544c0fa57983` were pushed without force and verified on
both `origin/main` and `coyogit/main` before publication.

Validation passed: 988 native server tests (two ignored), workspace check,
formatting, Clippy (existing warnings), Svelte checks, eight Vitest tests, full
`npm test` (including 1,388 primary viewer/WASM tests), localization checks,
release engine checks, production builds and desktop/mobile team-trading smoke.
The smoke's outdated ambiguous Objectives help-note selector was corrected; a
subsequent run hit a seat-switch dialog timeout, then an unchanged rerun passed
both viewports. GitHub Check and Web viewer workflows for `8a8300b2` were still
running at publication.

# Viewer 0.1.302 / engine unchanged (0.4.217) — teammate trade storage warnings

Trade drafts and incoming/outgoing Ask now and Leave open offers show the exact
storage loss for each recipient, labeled by civilization. Warnings use the
existing localized storage-limit wording and resource icons, update from current
holdings, and account for outgoing resources and each recipient's individual
caps. They remain informational: legal trades can still be submitted/accepted.
Tokens and card-only exchanges do not produce storage warnings.

Tradable marks and Leave open offers already persist across turn, round, and age
changes while their ownership and terms remain valid. A WASM regression now
explicitly carries both through a full four-player turn cycle in each team mode
and verifies both teammates can still see them. Ask now remains an immediate,
blocking request rather than a persistent offer.

This is a viewer-only release; retain authoritative engine 0.4.217 and rebuild
the viewer bridge from the integrated release source. The version-only lockfile
change refreshes the achievement input checksum without publishing artwork or
achievement metadata.

Published and byte-verified on BGS `clash/1` from release source `f517e668`:
- Viewer (`0.1.302`, SHA-256 `812c6a7346f19deb78bd89d8b4bed92c9033f84b4b355e3bb8be272817a6e113`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-ffd0ca251a66e1acd8d7/viewer.js`
- Viewer bridge SHA-256: `1376450da2d690abbd100d0049f54823fa212a66af4edc52a93afdd69ab6c120`.
- Authoritative engine remains `0.4.217`; all non-viewer game metadata was
  compared against the pre-publication snapshot and verified unchanged.

Validation passed: Svelte checks (zero warnings/errors), 11 Vitest tests, full
`npm test` including the cross-turn WASM regressions and all 17 locale catalogs,
achievement input/output verification, pinned Rust 1.94.1 bridge build,
production viewer build, and desktop/mobile team-trading smoke tests. Source was
pushed without force to `origin/main` and `coyogit/main` before publication.

# Viewer 0.1.303 / engine unchanged (0.4.217) — own-hand objective comparison

Objectives in your own hand now show **Your progress** and **Teammate's progress**,
with independent counters and condition-met indicators, just like cards in your
teammate's hand. Both hand sections always use the viewer's perspective. The
comparison grants no scoring actions, does not retroactively complete instant
objectives, and leaves non-team games unchanged. The public Team Variant guide
now describes comparisons in both hands.

The viewer's rebuilt WASM bridge supplies the read-only comparison. Keep the
existing authoritative engine 0.4.217: rules, action formats and saved games are
unchanged. Existing translations cover all labels. Refresh the achievement
input checksum and generated receipt for the viewer version-only lockfile
change; do not republish artwork or achievement metadata.

Published and byte-verified on BGS `clash/1` from release source `9eb439bd`:
- Viewer (`0.1.303`, SHA-256 `2656e53818fa58185c8f2c06b8be97e38c4fde6cc51db28533efb4977d86cf6a`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-ab9d1472380ef0b842a2/viewer.js`
- Viewer bridge SHA-256: `d5c11e5c7d595aac5d6d6c2ce4e6120bdcbdb6a173235d1db91e6ba468b49441`.
- Public [Team Variant guide](https://boardgamers.space/page/clash/team-variant),
  verified against source: SHA-256 `be7c1220475aad21d585f1104421bff268dfa2006536036ee1bc2dbcb1a4b6cd`.
- Authoritative engine remains `0.4.217`; all non-viewer game metadata was
  compared against the pre-publication snapshot and verified unchanged.

Validation passed: 22 Rust team-variant tests, formatting, Svelte checks, 11
Vitest tests, full `npm test` (including objective presentation tests, all 17
locale catalogs and achievement input/output verification), pinned Rust 1.94.1
bridge build, production viewer build, and desktop/mobile team-polish and
team-trading browser tests. Matching source was pushed without force to
`origin/main` and `coyogit/main` before publication.

# Viewer 0.1.304 / engine unchanged (0.4.217) — zero live resource balances

Live resource headers now show zero when the engine omits an entirely empty
resource pile, including after paying the last resource to pirates. The same
normalization applies to nonacting players, public inspection and spectators.
Legacy replay frames without recorded historical balances remain unavailable
instead of displaying invented zeros or current live resources.

This is a viewer-only display fix; authoritative engine 0.4.217, the viewer
bridge, rules and saves are unchanged. The version-only lockfile change refreshes
the achievement input checksum without publishing artwork or metadata.

Published and byte-verified on BGS `clash/1` from release source `9d93285d`:
- Viewer (`0.1.304`, SHA-256 `37d95dacf71730c284a95a7c7fd88bc6ba325e515f4167165f25326bf1d0dbaf`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-7298bdc548dadd36fcfd/viewer.js`
- Unchanged viewer bridge SHA-256: `d5c11e5c7d595aac5d6d6c2ce4e6120bdcbdb6a173235d1db91e6ba468b49441`.
- Engine remains `0.4.217`; all non-viewer game metadata was compared against
  the pre-publication snapshot and verified unchanged.

Validation passed: Svelte checks, 11 Vitest tests, full `npm test` (including 17
header-resource tests, all locale checks and achievement verification), production
build, and desktop/mobile pirate-queue and header-replay browser tests. Matching
source was pushed without force to `origin/main` and `coyogit/main` before
publication.

# Viewer 0.1.305 / engine 0.4.218 — trade-safe Undo and queued choices

Posting, canceling, and declining unexecuted teammate trades no longer erase the
active player's native Undo/Redo, including off-turn updates from the other team.
Only completed exchanges establish that boundary. Undo retains current valid
offers and marks, prunes those no longer backed by restored holdings, and filters
stale trade-field operations from persisted patches. Revoked offers never return.
Existing cleared undo history is not reconstructed or reopened.

An Ask now request still blocks normal gameplay until answered or canceled, and
the viewer hides Undo/Redo while it waits. Independent private queue edits remain
available: queuing, changing, or canceling a free advance now follows the same
validation used by platform off-turn authorization instead of panicking in the
production WASM move entrypoint. Platform turn-handoff rewind safeguards remain
unchanged. No live game replay or repair is required by this release.

Publish the authoritative engine and matching viewer/bridge together, plus the
updated Team Variant guide. The version-only lockfile update refreshes achievement
input integrity without publishing artwork or achievement metadata.

Validation: full server suite (992 passed, 2 ignored), Svelte checks, 11 Vitest
tests, full JavaScript/WASM tests, production build, desktop/mobile browser
regressions for Undo/Redo after another team's offer and queued-advance edits
while that team's Ask now is pending, and read-only offline reproduction against
the reported save.

Published and byte-verified on BGS `clash/1` from release source `2a4cc42f`:
- Viewer (`0.1.305`, SHA-256 `fb667bd817d2ad0e568b74424917d02cb53a732c58a2d977f51d706bbefc1360`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-638186ccbd2de5146a79/viewer.js`
- Viewer bridge SHA-256: `dbd97967b29fde2fe0799b3d073754b828ce49219229c2b7da69003a434e4fa8`.
- Engine (`0.4.218`, SHA-256 `8cbd2a8526b52ec228cec2a698a704dd23659c2169d3c27376ccfee814547fc0`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/8cbd2a8526b52ec2/boardgamers-clash-server-0.4.218.tgz`
- Public [Team Variant guide](https://boardgamers.space/page/clash/team-variant),
  verified against source: SHA-256 `066bec81de80118658bde19de34995ed54e95c504632a4211e75036161094675`.

The engine package was unpacked and byte-compared with the freshly built Node
bridge; all 23 trade protocol tests and 17 protocol achievement-hook tests passed
against that package. Final-version desktop/mobile browser regressions passed.
Other game metadata was verified unchanged. Matching source was pushed without
force and verified on `origin/main` and `coyogit/main` before publication. GitHub
Check and Web viewer workflows for the source commit were still running at
publication; no live game was replayed or modified.

# Viewer 0.1.306 / engine unchanged (0.4.218) — always prompt Free Education after research

Removed the upfront Free Education checkbox and automatic Free Education
continuation from the research dialog so Free Education always opens its normal
post-research decision prompt, matching Synergies, Aqueduct, leader abilities,
and action-fee research flows. The unaffordable payment hint remains when the
selected research payment would leave no idea for Free Education.

This is a viewer-only change; authoritative engine 0.4.218, the viewer bridge,
rules, and saves are unchanged. The version-only lockfile update refreshes the
achievement input checksum without publishing artwork or achievement metadata.

Published and byte-verified on BGS `clash/1` from release source `b176071a`:
- Viewer (`0.1.306`, SHA-256 `f6fe50bf53a43e7cc46f6599520c75ac2217e519b5e73c927ad77d69b4feab66`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-2c3fd39b18b66ac8a224/viewer.js`
- Unchanged viewer bridge SHA-256: `dbd97967b29fde2fe0799b3d073754b828ce49219229c2b7da69003a434e4fa8`.
- Engine remains `0.4.218`; all non-viewer game metadata was compared against
  the pre-publication snapshot and verified unchanged.
- Active game `Carmine-lance-1881` (`6b13edff13e60886696c799a`) was replayed on
  BGS with Free Education paid (`1 idea` → `1 mood token`) after researching
  Medicine in Age 4 Round 1.

Validation passed: Svelte checks (0 errors/warnings), 11 Vitest tests, full
`npm test` (including locale checks and achievement verification), production
build, and Playwright verification of the post-research Free Education prompt.
Matching source was pushed without force to `origin/main` and `coyogit/main`
before publication.

# Viewer 0.1.307 / engine 0.4.219 — automatic card trades and empty-city reinforcements

The trade builder reuses the existing Tradable badge for teammate cards. Card-only
Ask now offers complete immediately when every requested card is marked tradable,
including multi-card exchanges; these count as one trade without consuming an
Ask now request. Mixed or partially marked offers still require approval, and
Leave open remains an offer.

Automatic card exchanges and marked-card swaps support native Undo/Redo. Undo
restores both hands without recreating consumed marks; later permission edits
invalidate Redo. Consecutive automatic trades support multiple Undo/Redo steps.
Explicit teammate acceptances remain final, and replay/privacy/clock safeguards
are preserved.

Empty Barbarian cities reinforce automatically before choices among occupied
cities when Infantry supply can cover all empty cities. Scarce supply retains the
city choice. An independent history boundary and per-event compatibility flag
preserve old replays and in-flight reinforcement prompts. No reinforcement hint
or extra explanatory UI text is added.

The floating Regions, Trade Routes, Pirate and Barbarian guides now include a
close X beside their existing collapse chevron. Closing also disables the
associated overlay, including when the guide is collapsed.

Publish the engine and matching viewer/bridge together, plus the updated Team
Variant guide. The version-only lockfile change refreshes achievement input
integrity without publishing artwork or achievement metadata. No live save repair
or replay is required.

Published and byte-verified on BGS `clash/1` from release source `eb84d998`:
- Viewer (`0.1.307`, SHA-256 `e86d530e97ed62103a64a89ecab71f7ca63aca407f40e0993e27388245153af5`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-aee07b132e45a9bf0e39/viewer.js`
- Viewer bridge SHA-256: `7b1baf2c2aa161765d3bf7fff79f38fd554ed3a861dc02e22c47e2b26d276c8c`.
- Engine (`0.4.219`, SHA-256 `1902e24f2f41504380a5005e4b4a6a0a926626967edf293c8a465f5ca62fc57e`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/1902e24f2f415043/boardgamers-clash-server-0.4.219.tgz`
- Public [Team Variant guide](https://boardgamers.space/page/clash/team-variant),
  verified against source: SHA-256 `2c2494d176e4dd154f4dc5cf8526aa1a80eb055d834fcf4d5572ebf6847dec9e`.

Validation passed: pinned Rust 1.94.1 full server suite (1,006 passed, 2 ignored),
formatting, Svelte checks, 14 Vitest tests, full `npm test`, locale and achievement
integrity checks, pinned bridge and production viewer builds, final-version
map-guide close tests at 1400/390/320px, and desktop/mobile team-trading tests.
The unpacked engine package matched the tested Node bridge byte for byte and
passed all 31 trade/Barbarian protocol tests. Unrelated game metadata was compared
against the pre-publication snapshot and verified unchanged. Matching source was
pushed without force to `origin/main` and `coyogit/main` before publication. No
live save was replayed or modified.

# Viewer 0.1.308 / engine 0.4.220 — stacked Chinese hit cancellation

Qin Shi Huang's Tactician and Fireworks now offer their existing payment decisions
when an ordinary cancellable hit remains, even if one cancellation alone does not
reduce the fighter-capped casualties. This allows five hits against four fighters
to become three casualties after both payments. Uncancellable extra hits, costs,
leader presence, first-round and once-per-battle restrictions remain unchanged.
No new UI text or controls are added.

The independent `china_cancellation_from` history boundary and serialized
`Combat.china_raw_hit_cancellation` flag preserve historical response sequences
and already-started battles, including replay branches, Undo/Redo, and viewer
prediction. See [China hit cancellation](../../docs/china-hit-cancellation.md).
Publish the engine and matching viewer/bridge together. The version-only lockfile
change refreshes achievement input integrity without publishing artwork or
achievement metadata. The finished reported game is not repaired or replayed on
BGS; the corrected result was verified only in a local counterfactual copy.

Published and byte-verified on BGS `clash/1` from release source `c070f6a5`:
- Viewer (`0.1.308`, SHA-256 `0b0867819fe4ccd93227038d9b96d00c696777986fb7c186ffeeb3da3b593e87`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-1a139d48a2c45d2597fa/viewer.js`
- Viewer bridge SHA-256: `001e92c06db9e97caa647f5f30447075394190b211156bda3460d90763ee7bec`.
- Engine (`0.4.220`, SHA-256 `16ef706072726af3fd67266dc77895f02db174f6c61b2f43ab87797420165220`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/16ef706072726af3/boardgamers-clash-server-0.4.220.tgz`

Validation passed: pinned Rust 1.94.1 full server suite (1,016 passed, 2 ignored),
formatting, Svelte checks, Vitest, full `npm test`, locale and achievement integrity
checks, pinned bridge and production viewer builds. Browser tests passed all four
combat-reaction scenarios (including both overkill payments) at 390/1400px, plus
desktop/mobile team-trading tests with 26 engine submissions each. The unpacked
engine package matched the tested Node bridge byte for byte, replayed the complete
reported game unchanged, and produced the expected defender win in an explicitly
opted-in local counterfactual with the original 28-vs-22 rolls. Unrelated game
metadata was compared with the pre-publication snapshot and verified unchanged.
Matching source was pushed without force to `origin/main` and `coyogit/main`
before publication. No live save or recorded game result was modified.

# Viewer 0.1.309 / engine 0.4.221 — skip empty Immortals payments

Persia's Immortals skips its payment prompt when the player has zero culture,
including when gold is available. Positive-culture choices retain the existing
optional culture-only payment, capped at four. No UI text or controls change.

The independent `immortals_payment_from` boundary and serialized per-battle
`Combat.skip_empty_immortals` flag preserve historical responses and already-started
battles, including pending payments, later combat rounds, replay branches,
Undo/Redo, and viewer prediction. See [Immortals payments](../../docs/immortals-payment.md).
Publish the engine with its matching viewer/bridge. The version-only lockfile
change refreshes achievement input integrity; no artwork, achievement metadata,
or live game repair is published.

Published and byte-verified on BGS `clash/1` from release source `491c99ca`:
- Viewer (`0.1.309`, SHA-256 `7e12838a41c316362f5969121b2f9f7f078559d53dc9fd00938237bf79aa19ad`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-0f225f45758ac76503c0/viewer.js`
- Viewer bridge SHA-256: `19e751646d75330267a847a8b79bea5c5c5f4fa6d3aacb9b2fc2703ebb25204e`.
- Engine (`0.4.221`, SHA-256 `c08648f1524b3c291d330fd925d8d56b157c5d168ddd5be7100eb8e2ff327833`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/c08648f1524b3c29/boardgamers-clash-server-0.4.221.tgz`

Validation passed: pinned Rust 1.94.1 full server suite (1,024 passed, 2 ignored),
formatting, Svelte checks, Vitest, full `npm test`, locale and achievement integrity
checks, pinned bridge and production viewer builds. The unpacked engine matched
the tested Node bridge byte for byte and passed all three Immortals WASM tests:
zero/omitted culture for both combat roles (with gold), bounded positive-culture
payments and declines, and resuming legacy zero-culture decisions. Unrelated game
metadata was compared with the pre-publication snapshot and verified unchanged.
Matching source was pushed without force to `origin/main` and `coyogit/main`
before publication. No live save or recorded game result was modified.

# Viewer 0.1.310 / engine 0.4.222 — Viking Tech Synergy eligibility

Tech Synergy now permits Vikings to research Fishing followed by Navigation with
only the first advance's resource cost. Fishing immediately unlocks Ship
Construction, making Navigation free. The availability check recognizes that
ordered pair instead of requiring both pre-Fishing prices upfront. Other pairs,
actual sequential payments, the one-action cost, and the unchanged Game Event
counter retain their existing behavior. Research shortcuts use the same check;
no new UI text or controls are added.

The independent `synergy_ship_construction_from` boundary and per-card
`ActionCardInfo.synergy_ship_construction` flag preserve historical choices and
already-started cards. New live plays and playable replay branches use the fix;
old recorded actions and in-flight cards retain their original response sequence.
See [Viking Tech Synergy](../../docs/synergy-ship-construction.md).
Publish the engine with its matching viewer/bridge. The version-only lockfile
change refreshes achievement input integrity without publishing artwork or
achievement metadata. The linked game and discussion post are not modified.

Published and byte-verified on BGS `clash/1` from release source `40ec00b3`:
- Viewer (`0.1.310`, SHA-256 `53ec6e2d55f5cff9e40b46b398ec9fe4d97db13eb81925a251d7d36fa9036e1d`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-503e3c352feb6c37b207/viewer.js`
- Viewer bridge SHA-256: `a11dcb115055d234d8dccf1bfb70de21fdcfdbfc9cd3bb6816b452d622be6298`.
- Engine (`0.4.222`, SHA-256 `72bf4f776424818e2a9b57f3597314fac53439d64994d0d0ee56951c22e9fb55`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/72bf4f776424818e/boardgamers-clash-server-0.4.222.tgz`

Validation passed: pinned Rust 1.94.1 full server suite (1,029 passed, 2 ignored),
formatting, Svelte checks, Vitest, full `npm test`, locale and achievement integrity
checks, pinned bridge and production viewer builds. Research-card browser tests
passed at desktop/mobile sizes, including the two-food Viking shortcut and both
engine submissions. The unpacked engine matched the tested Node bridge byte for
byte and passed all three Synergy WASM regressions. The complete reported game's
historical replay remained unchanged; a local playable branch completed Fishing
and Navigation for two food, one action, and no Game Event counter change.
Unrelated game metadata was compared with the pre-publication snapshot and
verified unchanged. Matching source was pushed without force to `origin/main`
and `coyogit/main` before publication. No live save, result, or discussion post
was modified.

# Viewer 0.1.311 — journal chronology and replay from an entry

Battle dice tables retain their chronological journal position once post-roll
casualty resolution begins, while later losses and results still aggregate into
the table's outcomes. Pre-roll prompts and subsequent rounds retain their ordering.

A small “Replay from here” icon on eligible journal entries selects a starting
point and reuses the existing playback controls. The selected row stays highlighted;
there is no new panel or explanatory copy. Selection maps active action coordinates
to the preceding retained board frame, including sparse history and Undo tails.
Entries without a playable recorded transition do not offer replay. Journal replay
does not change saved opponent-autoplay preferences, acknowledge unseen opponent
actions, submit moves, or take over the platform's full-replay controls. The existing
“Since my turn” seat-based anchor is unchanged. Mobile journal close/minimize
controls no longer overlap, and the existing last-turn shortcut label stays visible.

This is a viewer-only release; engine 0.4.222 and its rules/history remain unchanged.
The version-only lockfile change refreshes achievement input integrity, without
publishing artwork or achievement metadata. No live game or discussion is modified.

Published and byte-verified on BGS `clash/1` from release source `6d3c571b`:
- Viewer (`0.1.311`, SHA-256 `25dd88f6d9d0c0388a534925894ae71b91964f0a000ee550e3b5de76b625d205`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-a9cbe56f212e38b7f4f8/viewer.js`
- Viewer bridge SHA-256: `c49ff2e588b657d66e08763563e44ee33516f0ad3822449b0faf8fa63518a115`.
- Engine package and metadata remain unchanged at `0.4.222`; no engine was uploaded.

Final validation passed using Node 24.22.1 and the pinned Rust 1.94.1 bridge build:
Svelte checks (zero errors/warnings), Vitest, full `npm test`, locale and achievement
integrity checks, and production viewer build. Playback browser regressions passed
at 1400×850, 390×850, 320×640, and 844×390, including keyboard journal selection,
selected-action inclusion, local stepping/playback, unchanged preferences, mobile
close controls, native host replay, and analysis isolation. Hosted viewer and bridge
bytes matched the tested final artifacts. Engine and unrelated game metadata were
compared with the fresh pre-publication snapshot and verified unchanged. Matching source was pushed without force to `origin/main` and `coyogit/main` before publication.
No live save, result, or discussion post was modified.

# Viewer 0.1.312 / engine 0.4.223 — journal replay polish, decision info, move counter, and Spies improvements

Journal replay now allows selecting later combat/event outcome entries that belong
to a distinct recorded frame, and lets journal play icons seek within BGS full
replay (`range: 'all'`) while reporting the new cursor to the host transport.
On desktop hover-capable pointers, the journal play button stays hidden until the
row is hovered, focused, or selected so every row is no longer cluttered by a
permanent icon.

During active decisions, read-only map guides (Trade Routes, Sea Routes, Pirate
Spawns, Barbarian Guide) and tile/city inspection remain usable without submitting
moves, selected `SelectPositions` hexes preview their units inside `DecisionPanel`,
and the turn owner's remaining action pips remain visible on their player card on
desktop. While moving units, the turn banner and movement panel display remaining
moves out of 3 (or remaining bonus moves).

Spies objective choices now show both the chooser's progress and the spied
opponent's progress (`otherProgress`) side by side, and choosing or declining the
card swap in Spies is undoable back to the Spies swap dialog while Undo stays
locked at the earlier hand-reveal step. Publish the engine with its matching
viewer/bridge. The version-only lockfile change refreshes achievement input
integrity without publishing artwork or achievement metadata. No live save, result,
or discussion post is modified.

Published and byte-verified on BGS `clash/1` from release source `8a2ac653`:
- Viewer (`0.1.312`, SHA-256 `a3723ecf50e492ae45d932ab7d6648784fecd457ac275d6f1ab0a3f8038a0914`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-1c5ed99e62ad548e61af/viewer.js`
- Viewer bridge SHA-256: `51c1dd36fa2f9489339d047f2e910e01bea687b7cc6877069396250f014ef805`.
- Engine (`0.4.223`, SHA-256 `058ffef02d8d08bf024339937823385b9722aaf966551cf155369e27276a20f0`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/058ffef02d8d08bf/boardgamers-clash-server-0.4.223.tgz`

Validation passed: pinned Rust 1.94.1 formatting, full server test suite, Svelte
checks, Vitest, full `npm test`, locale (17 × 5,558) and achievement integrity
checks, pinned bridge and production viewer builds, and Playwright browser smokes
(`playback`, `action-markers`, `mobile-turn-actions`, `card-choices`,
`spy-target-counts`, `trade-routes`, `map-guide`, `raiders`, `header-replay`).
Matching source was pushed without force to `origin/main` and `coyogit/main`
before publication. No live save, result, or discussion post was modified.

# Viewer 0.1.313 / engine 0.4.224 — Pandemics contribution counting and skip UI

Pandemics now counts all eligible discardable cards (both non-public Action cards
and Objective cards) and excludes Captives (which `ResourceType::all()` cannot
spend) when computing unit/card/resource contribution ranges. An independent
`pandemics_contributions_from` history boundary preserves pre-fix replay behavior
on historical saves while applying the fix to all new games and live/playable
branches.

In the Pandemics decision panel, optional skip actions now clearly explain the
next contribution type (`Use cards or resources instead` on Step 1 and `Pay
resources or tokens instead` on Step 2), and remain visible beside `Confirm` even
after a unit or card is selected. Publish the engine with its matching
viewer/bridge. The version-only lockfile change refreshes achievement input
integrity without publishing artwork or achievement metadata. No live save, result,
or discussion post is modified.

Published and byte-verified on BGS `clash/1` from release source `554eebc0`:
- Viewer (`0.1.313`, SHA-256 `3b54f400ec1a3789530972bcde2086dd3e8f9bcb230025778ef78b74c12bb193`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-13749572163b0d019577/viewer.js`
- Viewer bridge SHA-256: `15122e9c8eec98e92be98b5d10db9b6ec4c8f6ef62c0e1d2eb5495907442112f`.
- Engine (`0.4.224`, SHA-256 `cbf9fd5770a2bddd9f21ab0b7e39955ac1b8f176d584fd46f5d66a8ca2f4bd36`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/cbf9fd5770a2bddd/boardgamers-clash-server-0.4.224.tgz`

Validation passed: pinned Rust 1.94.1 formatting, full server test suite, Svelte
checks, Vitest, full `npm test`, locale (17 × 5,560) and achievement integrity
checks, pinned bridge and production viewer builds, `city-mood-smoke.mjs`, and
end-to-end Chromium verification of the 3-step Pandemics flow. Matching source
was pushed without force to `origin/main` and `coyogit/main` before publication.
No live save, result, or discussion post was modified.

# Viewer 0.1.314 / engine 0.4.225 — allow influencing opponent buildings in teammate cities

Team Cultural Influence now checks the targeted building or structure's actual
owner (`target_owner`) rather than the host city's owner. Players may now exert
Cultural Influence against an opponent-owned building inside a teammate's city,
while teammate cities (`CityCenter`), teammate-owned buildings, and teammate
units (Zoroastrianism) remain blocked. Because this only allows a previously
rejected action, existing historical replays are unaffected. The Team Variant
guide (`docs/team-variant.md` / `clash:team-variant`) is updated to match.
Publish the engine with its matching viewer/bridge. The version-only lockfile
change refreshes achievement input integrity without publishing artwork or
achievement metadata. No live save, result, or discussion post is modified.

Published and byte-verified on BGS `clash/1` from release source `a49b2b4d`:
- Viewer (`0.1.314`, SHA-256 `1e748f15b23cd79d953db0ceaf4a5edd920c3d84631ccacd0cc2daf5573d35f2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-6bb4e26b8be875ad1115/viewer.js`
- Viewer bridge SHA-256: `ac2cbfdf6f92ab345ac74abdb05090d8278c4697df2d90837891762b3d6cfdb3`.
- Engine (`0.4.225`, SHA-256 `8878abf811a697b8577c2f3d359bbf0807fba2e55f74ad656c843ef808d7525f`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/8878abf811a697b8/boardgamers-clash-server-0.4.225.tgz`
- Team Variant guide (`clash:team-variant`, SHA-256 `bfbbbe1f57b5ce382faf6fb1d44be82bff2d919fcbab987bdbdbe59b00de37b3`): `https://boardgamers.space/page/clash/team-variant`

Validation passed: pinned Rust 1.94.1 formatting, `team_variant_tests`,
`cultural_takeover_tests`, `game_api_tests`, Svelte checks, Vitest, full
`npm test`, locale (17 × 5,560) and achievement integrity checks, and pinned
bridge and production viewer builds. Matching source was pushed without force to
`origin/main` and `coyogit/main` before publication. No live save, result, or
discussion post was modified.

# Viewer 0.1.315 / engine 0.4.226 — team trading Leave open on teammate turns and UI polish

`Leave open` teammate offers can now be accepted during either the recipient's
or the proposer teammate's active turn (`own_turn(game, offer.to) ||
own_turn(game, offer.from)`), while opponent turns remain blocked. Existing
historical replays stay compatible without a history boundary.

`TeamTradeDialog` now preserves draft selections when switching between
Resources, Tokens, and Cards tabs so players can combine categories in a single
offer, displays per-tab count pills and a `Clear` button, shows the turn trade
quota (`{completed}/{max} trades`), switches the primary button label to
`Swap now` when all requested cards are marked tradable, displays actionable
imbalance hints, and explains inline when an incoming `Accept` button is
disabled. The Team Variant guide (`docs/team-variant.md` / `clash:team-variant`)
is updated to match. Publish the engine with its matching viewer/bridge. The
version-only lockfile change refreshes achievement input integrity without
publishing artwork or achievement metadata. No live save, result, or discussion
post is modified.

Published and byte-verified on BGS `clash/1` from release source `fc71aea7`:
- Viewer (`0.1.315`, SHA-256 `976e25ede44804283c650da74f06a936b017cf8c598e9d5486ea7e178b60a476`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-5caf3505e1a096c78a91/viewer.js`
- Viewer bridge SHA-256: `f4f6828a47e16e5558e74e5d5d4fabe2b5f682e1e36d74719814569dd35a09bb`.
- Engine (`0.4.226`, SHA-256 `c0b576bbf361407db0394e8c6e79d89cb32864be2af105a38c4288433c3c243d`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/c0b576bbf361407d/boardgamers-clash-server-0.4.226.tgz`
- Team Variant guide (`clash:team-variant`, SHA-256 `c33e5ea3661a6c13886c48ec5bff0eb5fc987e6385497d985a1970a6c6a55a28`): `https://boardgamers.space/page/clash/team-variant`

Validation passed: pinned Rust 1.94.1 formatting, `team_trading_tests`,
`team_variant_tests`, Svelte checks, Vitest, full `npm test`, locale
(17 × 5,572) and achievement integrity checks, pinned bridge and production
viewer builds, and desktop/mobile Playwright `team-trading-smoke.mjs`. Matching
source was pushed without force to `origin/main` and `coyogit/main` before
publication. No live save, result, or discussion post was modified.

# Viewer 0.1.316 / engine 0.4.227 — allow async queue during Great Person pirate raids

Claiming a Great Person whose incident has the `PiratesSpawnAndRaid` icon
(`Great Architect`, `Great Athlete`, `Great Seer`) sets `consumed = true` and
`selected_player = Some(owner)` for the card offer while `incident.rs` still
runs the pirate raid base effect (`priority >= 100`) for later players.
`action_queue::offer` now recognizes that active base-effect state via
`pirate_raid_base_active` on both the pirate bribe (priority `102`) and pirate
mood-loss (priority `101`) arms, so the turn owner can queue remaining actions
or choose **Wait for choice** while later players resolve their pirate raid.
Private live planning does not affect rules or historical replay. Publish the
engine with its matching viewer/bridge. The version-only lockfile change
refreshes achievement input integrity without publishing artwork or achievement
metadata. No live save, result, or discussion post is modified.

Published and byte-verified on BGS `clash/1` from release source `90677cbb`:
- Viewer (`0.1.316`, SHA-256 `aaf6bea9e59ae4c95809ffa7bb3f803d5c7218b0b4be19ebe6f843677ce1f113`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-385cd2afabc0c61777d4/viewer.js`
- Viewer bridge SHA-256: `d703d68dc959bf45dddc0ff8624ce3c6fe80944457f6b8d420cb42a477884e4d`.
- Engine (`0.4.227`, SHA-256 `d17accb9dd7b836c9abc2b5135df033ae0345d5769be63d3601ed219a0a2baa9`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/d17accb9dd7b836c/boardgamers-clash-server-0.4.227.tgz`

Validation passed: pinned Rust 1.94.1 formatting, `action_queue_tests` (31/31),
Svelte checks, Vitest, full `npm test`, locale (17 × 5,572) and achievement
integrity checks, and pinned bridge and production viewer builds. Matching
source was pushed without force to `origin/main` and `coyogit/main` before
publication. No live save, result, or discussion post was modified.

# Viewer 0.1.317 / engine 0.4.228 — Legacy objective counts Obelisks in player color

Unlike the other building-lead objectives (which count owned cities containing
that building in any color), **Legacy** now counts Obelisks in the player's own
color on the board across all cities (so an Obelisk retained in a captured city
continues to count for its original builder, not the captor). Card text and
progress label are updated across all 17 locales, and the rule is gated behind
an independent `legacy_obelisk_color_from` action-history boundary so historical
replays of older saves remain unchanged. Publish the engine with its matching
viewer/bridge. The version-only lockfile change refreshes achievement input
integrity without publishing artwork or achievement metadata. No live save,
result, or discussion post is modified.

Published and byte-verified on BGS `clash/1` from release source `10ffcf93`:
- Viewer (`0.1.317`, SHA-256 `2aef2d2348577b76cb69cdbfc5bcc55cab20a110cc3ae71f83b26d335da8e8bd`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-d4db12dda43170fbb244/viewer.js`
- Viewer bridge SHA-256: `d096cca4e65b30c141b0d1b81666b4e9c3bdd6caaa7f79dd4bbac183c7559240`.
- Engine (`0.4.228`, SHA-256 `9cf7cfc87f066478b9edeee54f64d2955766eaf5058865456992ff0b6dd65f5e`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/9cf7cfc87f066478/boardgamers-clash-server-0.4.228.tgz`

Validation passed: pinned Rust 1.94.1 formatting, `city_objectives`,
`undo_snapshot_tests`, `objective_choice_progress_tests`, Svelte checks,
Vitest, full `npm test`, locale (17 × 5,574) and achievement integrity checks,
and pinned bridge and production viewer builds. Matching source was pushed
without force to `origin/main` and `coyogit/main` before publication. No live
save, result, or discussion post was modified.

# Viewer 0.1.318 / engine 0.4.229 — cultural influence target and supply validation

Cultural influence rejects missing buildings and invalid city/wonder targets.
The Celts' Druidic Influence supply exemption now applies only to placing a
culture marker, not to replacing a building or taking a city through Cultural
Takeover. The card's eligibility preview also requires a spare city center.
An independent `cultural_influence_validation_from` boundary preserves recorded
history and pending attempts while enforcing the corrected rules on all newly
declared live attempts. Viewer-predicted undo retains this boundary.
See `docs/cultural-influence-validation.md` for the rules and compatibility scope.
Publish the engine with its matching viewer/bridge. The version-only lockfile
change refreshes achievement input integrity without publishing artwork or
achievement metadata. No live save, result, or discussion post is modified.

Published and byte-verified on BGS `clash/1` from release source `dde12564`:
- Viewer (`0.1.318`, SHA-256 `c78290b9c4b73600be6555720a6d0218acb50148409fdcfd2c2ae3cb43be20c0`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-b3179a319dbc3020cffc/viewer.js`
- Viewer bridge SHA-256: `a2a348894e99df5e1c31e72ff95749f3356a4540f645fa7b4b65284ec1c8e473`.
- Engine (`0.4.229`, SHA-256 `5bf99434c1475e2d61622b139a96ca21d08da73ceeb01a3feee9db0e0782fd8e`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/5bf99434c1475e2d/boardgamers-clash-server-0.4.229.tgz`

Validation passed: pinned Rust 1.94.1 formatting and CI-configured Clippy,
1,041 native tests (2 skipped), Svelte checks, Vitest, full `npm test`, locale
(17 × 5,577) and achievement integrity checks, pinned bridge and production
viewer builds, and desktop/mobile Cultural Awe and influence-bubble browser
smokes. All four new WASM regressions pass against the extracted release
package; the three bug regressions fail against the byte-verified previous
0.4.228 package, while ordinary supply validation passes on both versions.
GitHub [Check](https://github.com/boardgamers/clash/actions/runs/50553059545) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/50553059593),
including all five browser-smoke jobs, passed for the release source before
publication. Both `origin/main` and `coyogit/main` received that source without
force. All 39 hosted viewer files and the engine tarball match the frozen local
release bytes; unrelated BGS metadata, including gallery, achievements, options,
preferences, settings, and tutorial, remained unchanged.

# Viewer 0.1.319 / engine 0.4.230 — 6-player mode

Adds a 6-player free-for-all option (`players: [2, 3, 4, 6]`, omitting 5) using
the fixed 121-hex fan board (6 clockwise inward-facing home regions, 24
unexplored regions dealt from two shuffled copies of the 16-tile region deck,
and 1 revealed center sea at `G7` exposed as region 31). Six-player games
enforce random civilizations (with `civilization` restricted to `[2, 3, 4]` on
BGS), extend Great Seer across all six seats while keeping priorities `4..=1`
for existing 2–4-player saves, add a second shuffled objective deck once the
first 38-card deck and its discards are exhausted without dealing per-player
duplicates, and expand fallback viewer/native colors and 3D camera/shadow bounds
for six seats. Two- through four-player setups, seeds, and rules are unchanged.
See `docs/six-player-map.md` and `docs/community-maps.md` (`clash:alternative-maps`).
Publish the engine with its matching viewer/bridge and updated `players`/options
metadata and `clash:alternative-maps` guide. The version-only lockfile change
refreshes achievement input integrity without publishing artwork or achievement
metadata. No live save, result, or discussion post is modified.

Published and byte-verified on BGS `clash/1` from release source `633f229b`:
- Viewer (`0.1.319`, SHA-256 `0bc0d0c537f43a48861961b3e32c9846a132c5bc5ef1f69d4b64d9904bfb645b`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-ac2dde2b287c2c9a5b82/viewer.js`
- Viewer bridge SHA-256: `732cda2b8f20771e439625a12dfdf67000abb6a8b8d0da52d32a5f2164c1ba58`.
- Engine (`0.4.230`, SHA-256 `8c094ba0d2d45fbe27a2ef35212614cd8f61d922e914168ee65e6c9d88197e0a`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/8c094ba0d2d45fbe/boardgamers-clash-server-0.4.230.tgz`
- BGS metadata updated: `players: [2, 3, 4, 6]` and `civilization.requiredPlayers: [2, 3, 4]`.
- BGS guide updated: `https://boardgamers.space/page/clash/alternative-maps` (`clash:alternative-maps/en`, SHA-256 `4822b2b3fbeaff8c9e1a68ed7346bbbf577f89cedd9ddfbb50e56fc2573731b9`).

Validation passed: Rust formatting, 1,049 native tests (2 skipped), Svelte checks,
Vitest, full `npm test`, locale (17 × 5,577), community-maps, and achievement
integrity checks, bridge and production viewer builds, packed-tarball WASM
verification, and Playwright desktop/mobile 3D & Strategy visual checks on the
6-player board. Both `origin/main` and `coyogit/main` received the release source
without force. Hosted viewer, engine tarball, metadata, and public map guide were
verified against local bytes.

# Viewer 0.1.320 / engine 0.4.231 — 6-player 2v2v2 Teams

Enables the **Teams** variant (**Opposite** and **Side by side**) for 6-player
games as three 2-player teams (**2v2v2**: `["A", "A", "B", "B", "C", "C"]`).
Turn order interleaves across teams (`[0, 2, 4, 1, 3, 5]`: A1 → B1 → C1 → A2 →
B2 → C2); Opposite placement seats teammates directly across the hexagonal board
(A–B–C–A–B–C), while Side by side seats teammates on adjacent homes. Shared
hands, 1:1 teammate trading, combined team scoring/tiebreakers, 3-team rankings,
drop handling, and compact 3-team scoreboard pills work across desktop and
mobile. Updates `bgs-teams-option.json` (`requiredPlayers: [4, 6]`),
`docs/team-variant.md` (`clash:team-variant`), and `docs/community-maps.md`
(`clash:alternative-maps`). Four-player teams and all non-team modes are
unchanged. The version-only lockfile change refreshes achievement input
integrity without publishing artwork or achievement metadata. No live save,
result, or discussion post is modified.

Published and byte-verified on BGS `clash/1` from release source `6fa04531`:
- Viewer (`0.1.320`, SHA-256 `a74b4e3ce68c2e3056f6df3c38f26fad2ead7801165e2db525fc2ce8d5ea7927`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-ea146d9352e5d0bd5394/viewer.js`
- Viewer bridge SHA-256: `2e1e4cae642ac899dae11b4ee9c302cc8592ff6b2c1d188c9b903092bc8d42ff`.
- Engine (`0.4.231`, SHA-256 `79853f46c04aafc8fb80f82a583f7475fc5866ec7bcf1f51da4e877df05cb7a4`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/79853f46c04aafc8/boardgamers-clash-server-0.4.231.tgz`
- BGS options updated: `teams.requiredPlayers: [4, 6]` with `"6": ["A", "A", "B", "B", "C", "C"]` for both `opposite` and `adjacent`.
- BGS pages published and verified:
  - `https://boardgamers.space/page/clash/rules` (`clash:rules/en`, SHA-256 `f2098c0d009394fa7ab52113b05de3e1a065792fe8f646e8394e4657b820055e`) — links to `alternative-maps`, `team-variant`, and their discussions.
  - `https://boardgamers.space/page/clash/alternative-maps` (`clash:alternative-maps/en`, SHA-256 `4c5d1f81b537927d8205bce3c23bb24ec12e68ca0c65e1c3915b25e2949979bd`).
  - `https://boardgamers.space/page/clash/team-variant` (`clash:team-variant/en`, SHA-256 `b2d70b503440ad40768c11a88d0517c725f3fe019257a3c4cb77cf5940466961`).

Validation passed: Rust formatting, 1,050 native tests (2 skipped), Svelte checks,
Vitest, full `npm test`, locale (17 × 5,577), community-maps, team-variant guide,
and achievement integrity checks, bridge and production viewer builds, packed
engine verification, and Playwright desktop/mobile 6-player 2v2v2 HUD checks.
Both `origin/main` and `coyogit/main` received the release source without force.

# Viewer 0.1.321 / engine 0.4.232 — automatic NPC tactics casualties

Archers and Martyr now resolve a non-delegated NPC's single casualty automatically,
using the normal combat casualty ordering (pirates first, then stable fighter order).
This prevents `currentPlayer` from returning a Barbarian/Pirate seat to BGS when a
mixed NPC force loses a unit before the combat roll. Human choices and
Viriatus/Loyalty-controlled Barbarian choices remain unchanged; automatic losses
use the existing logging and combat-removal callback and require no extra replay
response. No global current-player remapping or live-save repair is involved.

The reported end-of-age Archers failure was reproduced from a read-only saved
position and checked locally after the fix: the casualty resolves and control
returns to a real human's first-player choice. The separate combat estimate remains
unavailable when simulation reaches the unsupported Raze city decision. No live
move was submitted. Private production state is not included in the repository.

Both engine and viewer bridge must be updated together. The version-only lockfile
change refreshes achievement input integrity; no achievement artwork is published.

Published and publicly byte-verified on BGS `clash/1` from source `e544340c`:
- Viewer `0.1.321`: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-8cd3d6eea49a4fe3fd9d/viewer.js`
  - SHA-256: `dbbabe4e230cadced7eff5d1b35bc9c22e4882b6b09db365ff471d8b02a27d02`.
- Viewer bridge SHA-256: `14816dfe4a6538b08e0c2414af61994112b7e100ace2a1291c6dbe8d7e3104d8`.
- Engine `0.4.232`: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/c532cbe0ec4d817f/boardgamers-clash-server-0.4.232.tgz`
  - SHA-256: `c532cbe0ec4d817faa1c9b77536fb75aaace8894a2feef98108fce4009937c80`.

Validation: Rust 1.94.1 formatting/build/Clippy, 1,050 native tests (2 skipped),
Svelte checks, 14 Vitest tests, full `npm test`, production build, and eight packed
WASM status/combat regressions passed. The added cases cover hit/miss, stable NPC
casualty ordering, Martyr, human choice, real Loyalty delegation, and save/reload.
Full replay of these synthetic fixtures is not tested because they lack a setup
seed. GitHub [Check](https://github.com/boardgamers/clash/actions/runs/50782635209)
and [Web viewer](https://github.com/boardgamers/clash/actions/runs/50782635199),
including all five browser-smoke shards, succeeded before publication.

Source pushed without force to `origin/main` and `coyogit/main`. Public metadata
confirms engine 0.4.232; supported counts remain `[2,3,4,6]` and Teams remains
available at 4 and 6 players. No live game state, move, page, or result was changed.

# Viewer 0.1.322 / engine 0.4.233 — symmetric regions for new six-player games

Corrects the four-hex unexplored region partition to match the sixfold-symmetric
fan diagram linked from [the report](https://boardgamers.space/discussions/maps-for-6-players-awC_Mf9nYN_yeS45?p=29).
The 121-hex outline, six homes and inward capitals, central revealed G7 sea,
24 random regions, and both 2v2v2 team modes are unchanged. Terrain is still random;
only the region boundaries are symmetric.

New six-player setups persist `six_player_layout: "SymmetricV1"`. Missing markers
retain the first published partition, its ordered region IDs and hidden deals.
This setup version is copied through saves, filtered views, clones, analysis,
full/partial replay, and protected from native and predicted undo. Existing games
are not migrated. Two-to-four-player setups remain unchanged and omit the marker.
The replay player-count guard now also accepts six (but not five), enabling replay
coverage for both old and corrected six-player layouts.

Publish the engine with its matching viewer WASM bridge and updated map guide.
No live game is edited or replayed on the server. The version-only lockfile change
refreshes achievement input integrity without publishing artwork.

## Publication receipt

Published source: `5b3f560caab5f70ff0a7cd6e5c86965bdf6b86de`.

- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-c2640f9cd99f4186a329/viewer.js`
  — SHA-256 `a09d551622a97107036916838dbe74a4abaae6f7b73eaae20862f1a4466f8920`.
- Matching sibling `server_bg.wasm`: SHA-256
  `17c9ebc26bb57c886f7d356750a5674986e0c240b00bfb754d458b82f8c8ecb2`.
- Engine: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/0ddaaa9c9c31c226/boardgamers-clash-server-0.4.233.tgz`
  — SHA-256 `0ddaaa9c9c31c226fcadd91a5242bf15afcc4825d0cb5c8077f32ebc84a78191`.
- Public [map guide](https://boardgamers.space/page/clash/alternative-maps) content
  SHA-256 `200c9cdfb4dfb6d44761d39b49d45476dbbd0c9622a73d19055b21973d4d8f82`.

All three hosted artifacts were fetched and byte-compared with the local release;
the public guide was compared with the rendered source. Public metadata confirms
engine 0.4.233, player counts `[2,3,4,6]`, and both six-player team layouts.

Rust 1.94.1 formatting, build and Clippy completed; 1,057 native tests passed
(2 skipped). Svelte checks, 14 Vitest tests, full web tests and production build
passed. Eight synthetic baselines generated by the previously published engine
cover 2–4 and six-player FFA/teams: loading and full replay with the packaged new
engine preserve their exact maps and public region IDs. New-layout regression
coverage includes full/partial replay, continued branches, analysis, clone,
save/load, pending exploration, and native/predicted undo metadata preservation.
An engine-derived region schematic was also visually compared with the reference.

GitHub [Check](https://github.com/boardgamers/clash/actions/runs/50876633527) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/50876633378), including
all five browser-smoke shards, passed before publication. Source was pushed
without force to `origin/main` and `coyogit/main`. No live game state, move, or
server replay was changed; existing games retain the legacy partition.

# Viewer 0.1.323 / engine 0.4.234 — variable civilization draft sizes

Civilization setup offers Choose 1 of 2, 3 or 4 with non-overlapping private
choices. Two- and three-player games support all sizes; four players support two
or three, and six players support two. Existing `DraftThree` saves, seeded deals
and replay semantics are unchanged. Omitting the engine option still means
Random for backward compatibility; unsupported requested drafts safely normalize
to Random. The lobby default is `DraftThree`, falling back to the first available
item (`DraftTwo`) when six players are selected. Random remains an explicit choice.

**Deployment dependency:** publish this option metadata only after shared BGS
select-item `requiredPlayers` support is deployed to the website and API.

After publishing the matching engine/viewer, run
`node scripts/publish-civilization-presets.mjs --dry-run` then `--apply` to explicitly
pin the existing Clash Play live preset to `DraftThree`. Unlike the map guide's
offline dry run, this dry run authenticates and reads current site configuration,
but performs no writes. The apply path backs up the configuration, checks for
concurrent edits, preserves other games, timing and unrelated options, and verifies
the saved result. A six-player preset uses `DraftTwo` instead. It fails if no Clash
preset exists rather than silently claiming success.

League seasons are separate from Play live presets: active Clash Season 1 stores
`DraftThree` in both resolved options and overrides, and new seasons inherit the
previous resolved setup. A narrow read-only production check found no hidden draft
season. Do not edit active fixtures or reconfigure existing games to update defaults.

Tests cover all supported draft/player-count combinations, offer privacy,
reconnects, replay, six-player team layouts, and original three-choice seeded
deals. The new browser smoke verifies four choices on desktop/mobile and six-player
two-choice setup in both team layouts; it runs in the map-overlays CI shard.

## Publication receipt

Published source: `768fe76ac140cb66e94176fa646e873e41fc5cb4`.

- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-9aacaecd9a585e1c9555/viewer.js`
  — SHA-256 `ff8a075459be3d077bdbb1cf8f9ba8c1f8e2adc8a8a37c5607f1493dcd149bf8`.
- Matching sibling `server_bg.wasm`: SHA-256
  `c1649eca7b17549c71c52535960a9b112a104d198593426e9e42059a99fd19fa`.
- Engine: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/d4fd6779bbd76ea5/boardgamers-clash-server-0.4.234.tgz`
  — SHA-256 `d4fd6779bbd76ea5e793ffc1981702a89c8f284b67a71fd16da332c92e3e9a0f`.
- Updated public map guide SHA-256:
  `ddcffcdfbb5df89229b692413fb1c4a5110e1ab81936d3ae611054f6de96d509`.

Fetched and byte-compared all three public artifacts; public metadata matches the
source civilization dropdown, including item-level restrictions and DraftThree
default. The live new-game form was exercised without creating games: 2/3 players
show all draft sizes, 4 hides four-choice, 6 hides three/four-choice, and changing
counts resets stale selections to DraftThree or DraftTwo as appropriate.

Play live now explicitly stores `options.civilization: "DraftThree"` for the Clash
preset (2 live / 3 asynchronous players), with all other fields preserved. Both
admin and public responses were verified, and rerunning the publisher is a no-op.
Read-only inspection confirmed the sole stored Clash league season is active
Season 1 with DraftThree in both resolved options and overrides, and no hidden
draft seasons. No league/game state, moves, or fixtures were changed.

Rust 1.94.1 format/build/Clippy completed; 1,061 native tests passed (2 skipped).
Svelte checks, 14 Vitest tests, full web tests, preset publisher tests, production
build and new desktop/mobile draft smokes passed. The packed engine reproduces
previously published DraftThree initial states, partially locked continuation,
and replay map/decks/RNG for 2–4 players exactly. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/50891833670) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/50891833903) passed
before publication. Team-trading initially timed out opening a dialog; a local
desktop/mobile run and the failed-job rerun both passed without code changes.

Shared BGS support shipped at `e3801579d9f6de865bc56f090c07829c7c993f2b`, followed
by lint/format cleanup `ff37dc273e7726bacc6ad724667eaba70f2f5de7`. Independent review
approved the implementation, screenshots and cleanup. The final platform
[deployment](https://git.coyo.dev/boardgamers/boardgamers/actions/runs/546), format,
API and models CI passed; all seven deployments rolled out `ff37dc27`, also
confirmed by the public version endpoint. Its separate web documentation-link
expectation and game-server remote-bot retry timeout failures predate this change
and remain outside this release; do not describe all platform CI as green.

Matching Clash source was pushed without force to `origin/main` and `coyogit/main`.

## Elder Statesman / Great Mausoleum — viewer 0.1.324, engine 0.4.235

Pending Mausoleum action-card draws are now saved with the player and restored by
load, clone, Undo and Redo. Multiple draws resolve sequentially, with a separate
discard/deck choice for each card; when no discard remains, automatic draws drain
immediately rather than stranding the second Elder Statesman draw.

The independent `mausoleum_draws_from` boundary preserves retained historical
outcomes. Legacy replay uses attributed journal transfers to distinguish a real
second draw from a transient queue that older BGS saves lost. It does not infer a
Mausoleum draw from an unrelated Boolean response or a later card-drawing action.
Old uninterrupted native histories can retain recorded deferred automatic draws.
The viewer's predicted Undo preserves the same rule boundary.

Coverage includes all discard/deck combinations, government-advance selection,
serialized reloads before both choices, empty/last-discard handling, no-wonder
behavior, queue cloning, Undo/Redo, and legacy replay queue attribution. Rust
1.94.1 format/build/Clippy completed (Clippy retains repository warnings); 1,069
native tests passed with 2 skipped. The full web test suite, 14 Vitest tests,
Svelte checks and production build passed. Independent review approved the fix.

A read-only local copy of the reported game reproduced the loss. Full replay
preserved its recorded map, decks, RNG and hands; a local branch before Elder
Statesman drew twice and passed full/partial replay checks. No live moves or saved
game repairs were performed, and the private local copies were removed. Publishing
this fix does not retroactively restore the already-missing card.

### Publication receipt

Published source: `3cf45f6b7383ed226badb94303b5802e876d54ca`, pushed without force
to both `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/50914669141) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/50914669244) both
passed, including all browser smoke shards.

- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-78407b768b7380eea634/viewer.js`
  — SHA-256 `80fc341fa84a79c33cef969b9812e2ad9d7a7c2a75f9eee17e636371f7dfcf0f`.
- Matching sibling `server_bg.wasm`: SHA-256
  `5543185a98e13cbfab7809cc8fa81236f98425b8ea27de3ff883deaa11c5f74f`.
- Engine: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/5c0e54e5dd9436f0/boardgamers-clash-server-0.4.235.tgz`
  — SHA-256 `5c0e54e5dd9436f07c7c1c0ba36432346046e1e0d86ab8db18e0825c2fe32e60`.

All three public artifacts were fetched and byte-compared against the tested
local files. The engine archive was unpacked and its serialized Mausoleum
regressions passed. The focused Mausoleum/prediction/replay run passed 60 tests.
Public metadata confirms engine 0.4.235, supported player counts and civilization
choices unchanged, and the Play live preset still explicitly uses DraftThree.
No preset, league, guide, or live game-state changes were part of this release.

# Viewer 0.1.325 / engine unchanged (0.4.235) — coordinates on every tile hover

Terrain, water, unexplored and other non-city tile hovercards now display the same
coordinate badge as city hovercards, in both 3D and Strategy views. The desktop and
mobile tile-hover regression check covers the coordinate and existing tooltip behavior.
No rules engine, saved-game data, lobby options or preferences change.

### Publication receipt

Published source: `fcd58c410f30e1edac3d21c617531bcfcee176d4`, pushed without force
to both `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/51800308362) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/51800308177) both
passed, including all browser smoke shards. Local Svelte checks, 14 Vitest tests,
the full web suite, production build and desktop/mobile tile-hover smoke also passed.

- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-3ab93fa75b60f6095d3b/viewer.js`
  — SHA-256 `85ae1cb799f1989a5c85351fda391e90c4913b4cefaaf3f9b325a99e40b18519`.
- Matching sibling `server_bg.wasm`: SHA-256
  `5543185a98e13cbfab7809cc8fa81236f98425b8ea27de3ff883deaa11c5f74f`.
- Engine remains `0.4.235` at `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/5c0e54e5dd9436f0/boardgamers-clash-server-0.4.235.tgz`.

The public viewer and WASM were fetched and byte-compared with the tested local
files. Saved public metadata confirms the new viewer URL and unchanged engine and
supported player counts. No preset, league, guide, preference or live game-state
changes were part of this release.

# Viewer 0.1.326 / engine 0.4.236 — cancel saved choices during event responses

Players can now cancel an existing private queued choice while actively answering
another player's event, including a pirate raid caused by an earlier player's free
advance. Cancellation is metadata-only: it does not answer the event, grant the
advance, spend resources, change turns or create an undo boundary. New or edited
commitments remain off-turn only. After the event response, the ordinary choice
prompt remains manual, so the player can select a different advance.

The viewer exposes saved choices in a cancel-only form during non-advance event
responses. Actual advance prompts retain their normal Response actions, and
existing off-turn queue editing is unchanged. Coverage includes engine authorization,
privacy, unchanged players/log/events, the complete pirate-payment/free-advance
sequence, and desktop/mobile production-viewer browser checks.

### Publication receipt

Published source: `293ad1bb5d11e24d7ddd57987c97c75425aabe10`, pushed without force
to both `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/51809569677) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/51809569335) passed.
The team-trading smoke initially timed out opening its dialog; the identical local
desktop/mobile run and failed-job rerun passed without code changes.

Rust 1.94.1 build/format/Clippy completed; 1,070 native tests passed with 2 skipped.
Svelte checks, 14 Vitest tests, the full web suite, production build, and cancellation,
free-advance and pirate desktop/mobile smokes passed. The engine tarball was unpacked
and every declared file byte-compared with the tested bridge; its cancellation
regression passed.

- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-5ecc3d058f0e1ba3650b/viewer.js`
  — SHA-256 `11e75296ca61c597eaa53c11b91e3c4cea7403251aba6773ff74fa2e09854012`.
- Matching sibling `server_bg.wasm`: SHA-256
  `bdc0ab860eec190e4fbbfbe68408cb15dce375eaea41da3a847be04a3aba3ce7`.
- Engine: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/c020653a0bdcb423/boardgamers-clash-server-0.4.236.tgz`
  — SHA-256 `c020653a0bdcb4236bc890ac199e4e435b5e10592f199b0784cd9507f5583c9e`.

All three public artifacts were fetched and byte-compared with the tested local files.
The hosted engine passed the pirate cancellation/manual replacement regression, and
the live hosted viewer passed the desktop/mobile browser flow. Public metadata confirms
engine 0.4.236 and supported player counts 2, 3, 4 and 6. No preset, league, guide,
preference or live game-state changes were part of this release.

# Viewer 0.1.327 / engine 0.4.237 — earthquake journal eligibility

Permanent city-center destruction now records a structured CityCenter loss while
preserving the existing destruction messages and scoring. Journal eligibility uses
the city count when the event started, so a player who began Major Earthquake with
three cities and destroyed one is no longer incorrectly shown as below the 3-city
requirement. Older text-only logs retain their existing presentation.

Migration's existing queue behavior was reviewed and remains unchanged: the turn
owner can plan while the selected recipient places the settler; the owner's own
choices and the recipient's mandatory placement remain manual.

Coverage includes structured engine log assertions, updated incident goldens, a
three-city India journal regression, all 1,070 native tests, the full web suite,
and desktop/mobile piece-loss journal smokes.

### Publication receipt

Published source: `6ff1822c1c3ade746daefb90598a1da5e97e746d`, pushed without force
to both `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/51861901771) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/51861901908) passed,
including all browser smoke shards.

Rust 1.94.1 build/format/Clippy completed; 1,070 native tests passed with 2 skipped.
Svelte checks, 14 Vitest tests, the full web suite, production build, and desktop/mobile
piece-loss and cancellation smokes passed. The engine tarball was unpacked and every
declared file byte-compared with the tested bridge.

- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-bddcb9c2c71925b3ea08/viewer.js`
  — SHA-256 `4ebcd7447d9eea426cf0b4e8eab2832dc308a0e240c08d74958c10fb0b269382`.
- Matching sibling `server_bg.wasm`: SHA-256
  `eeef82a7c902f97ab05adb3e93e49004e7b1f9f19eb58f79e56395f8e66d60e4`.
- Engine: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/12d0a11bb0fde02a/boardgamers-clash-server-0.4.237.tgz`
  — SHA-256 `12d0a11bb0fde02ac849cbb7256efb685bef3c6c017148461142eb7f6f816c3e`.

All three public artifacts were fetched and byte-compared with the tested local files.
The hosted engine passed the three-city earthquake eligibility regression, and the live
hosted viewer passed desktop/mobile piece-loss smokes. Public metadata confirms engine
0.4.237 and supported player counts 2, 3, 4 and 6. No preset, league, guide, preference
or live game-state changes were part of this release.

# Viewer 0.2.20 — Surface leader modifier abilities (Tributes, Statesman) in Abilities & show single free variant pills

Added `leaderModifierAbilities` (`web-client/src/abilities.ts`) so active
leader action-modifier abilities (`Tributes` for Acamapichtli and `Statesman`
for Julius Caesar) appear directly inside the **Abilities** panel as one-click
shortcuts that open **Collect** or **Happiness** on the leader's city with the
modifier preselected. Also displays the active modifier pill in **Collect**
(`App.svelte`) and **Happiness** (`HappinessPanel.svelte`) even when a free
modifier is the only remaining variant at 0 actions left. Engine unchanged
(`2.0.16`).

### Publication receipt

Published source: `9678380d`, pushed without force to `origin/main` and
`coyogit/main` before publication.

- Viewer (`0.2.20`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-b94623814fcff64e1abe/viewer.js`
  — 1,998,313 bytes; SHA-256 `85beb8c768c31a386927e4cb4a912f1af6f5767adf75db9e348e7b597bd0a80b`.
- Engine unchanged (`2.0.16`).

# Viewer 0.2.19 — Fix stale CivilizationPicker confirm button on iOS Safari & mobile Chat overlap

Converted `.civilization-picker` (`CivilizationPicker.svelte`,
`civilization.css`, `style.css`) into a flex column with a real `<header>`,
scrollable `.civilization-body`, and static `<footer>` outside the scroll
container (removing `position: sticky` and its negative `bottom` offsets that
caused iOS Safari to keep painting a stale `Play as <previous civ>` compositing
tile over the updated button), keyed the confirm button by `civilization.name`,
and placed `Chat` inside `<header class="civilization-header">` so the mobile
minimize control sits inline beside it instead of overlapping it. Engine
unchanged (`2.0.14`).

### Publication receipt

Published source: `2d614e28`, pushed without force to `origin/main` and
`coyogit/main` before publication.

- Viewer (`0.2.19`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-76f6caa725410af56cf0/viewer.js`
  — 1,996,200 bytes; SHA-256 `040052453c83638893b5ba8252f9701f7451740744e139817980a709fedac114`.
- Engine unchanged (`2.0.14`).

# Viewer 0.2.18 — Framed chronological journal action blocks & compact notes

Replaced the flat journal action splitters with framed `.journal-action-block`
cards (`web-client/src/journal-groups.ts`):

- Rounds and actions stay newest-first, while steps *inside* each action read
  in natural top-to-bottom chronological order.
- The acting civilization's emblem, name, and action label (including clickable
  card rules) appear once in the block header; same-actor rows omit redundant
  emblems/names/titles, and cross-player reactions use a compact flush-left
  inline emblem next to the reacting civilization's name.
- Condenses verbose log patterns without dropping game facts (merged Cultural
  Influence roll + boost outcome, collapsed split main-action rows across
  passive bonuses, dropped redundant `can retreat` prompts, tightened Steel
  Weapons / Husbandry / Diplomatic Relations prose, inline compact sub-rows,
  and per-note localization across all 17 languages). Engine unchanged (`2.0.13`).

### Publication receipt

Published source: `04af1224`, pushed without force to `origin/main` and
`coyogit/main` before publication.

- Viewer (`0.2.18`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-0b5f6d915b58ad26bf48/viewer.js`
  — 1,995,335 bytes; SHA-256 `eb7a1f919e52f410ec3f1d039633fcb38ecb34f7c121c20390f640400f0711b5`.
- Engine unchanged (`2.0.13`).

# Viewer 0.2.17 — Journal action-tag polish

Refined the journal action splitters from `0.2.16`: recognize
`InfluenceCultureAttempt` as its own *Cultural influence* action group, backfill
deferred custom-ability group labels (*New Colonies*, *Absolute Power*,
*Legendary Explorer*, etc.) and action numbers from their first response, and
fix separator spacing inside `.journal-action-tag`. Engine unchanged (`2.0.13`).

### Publication receipt

Published source: `4cc09ddd`, pushed without force to `origin/main` and
`coyogit/main` before publication.

- Viewer (`0.2.17`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-a40dc00cb454e25237b5/viewer.js`
  — 1,988,839 bytes; SHA-256 `ad1e058e9a5d301c4ef426a3f6364fb8fe2cec2919b9b71d70f128d6b41a1e01`.
- Engine unchanged (`2.0.13`).

# Viewer 0.2.16 / engine 2.0.13 — Enforce diplomacy & Beloved fees on non-movement attacks

Fixed non-movement attack paths that previously bypassed diplomatic and city
protection rules:

- **Vikings `New Colonies`**: excludes **Negotiations** partners and
  unaffordable **Great Diplomat** / **Beloved** targets, charges the 2 culture
  tokens for breaking Great Diplomat (logged as `-2` culture under *Diplomatic
  Relations* before the defender's `+2`) and charges/removes Cleopatra's Beloved
  city protection, and displays the cost warning in `DecisionPanel` when
  selecting a protected destination. Replay-safe for already-recorded saves.
- **Port ship recruitment**: blocks recruiting ships into a **Negotiations**
  partner's fleet and adds the `+2` culture token fee to `recruit_cost` when
  recruiting into a **Great Diplomat** partner's fleet.
- **Persia `Zoroastrianism`**: blocks multi-unit conversions that would start a
  battle against a **Negotiations** partner and requires/charges 2 culture
  tokens when breaking **Great Diplomat**.

- **Vikings `Ship Construction` (Shipcraft)**: ships that already sailed
  across sea in the current Move action can no longer convert to land in that
  same Move action (conversion must start from a sea space already adjacent to
  land, matching the rulebook). Historical saves remain replay-safe.
- **Journal clarity**: added compact per-action splitters/tags (grouping
  multi-step Move actions and distinguishing consecutive moves/attacks and free
  actions), consolidated same-action *Diplomatic Relations* rows per player, and
  omitted redundant standalone *"End the movement action"* lines.

All 17 viewer locales are updated and validated.

### Publication receipt

Published source: `a8110077eb1180454f47b91c1bf62fa43f3ae6a1`, pushed without
force to `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/53172076011) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/53172076087)
triggered on `origin/main`.

Local verification passed: `cargo fmt --check`, 271 Rust library tests, 12
`civ_vikings_tests`, 38 `movement_tests`, 10 `diplomacy_chat_tests`,
`svelte-check` (0 errors, 0 warnings), 14 Vitest tests, and full `npm test`
(including `diplomatic-relations.test.ts`, `journal.test.ts`, 17-locale
validation, and achievement asset checks).

- Viewer (`0.2.16`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-31b6c49f068feb174bde/viewer.js`
  — 1,988,548 bytes; SHA-256 `72b1e4083e94a85b2c973a22d3804f10b4c42db0245e2976eddfa8aa95ba21b4`.
- Matching sibling `server_bg.wasm`: 10,549,580 bytes; SHA-256
  `9cd2c572b29541dd53e37471fd94f9a2ea68886d8252624de597afeac437fa9a`.
- Engine (`2.0.13`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/e73299761cb14e06/boardgamers-clash-server-2.0.13.tgz`
  — 2,506,176 bytes; SHA-256 `e73299761cb14e06de7a4e2c3d25d4faebd4f42cdf569d330fe7f78d62930270`.

All three hosted artifacts were downloaded anonymously and byte-compared with
the tested local builds. Live `clash/2` metadata confirms viewer
`assets-31b6c49f068feb174bde` and engine `2.0.13`; no `clash/1` metadata or
live game state was modified by publication.

# Viewer 0.2.15 — Remove bottom hand tray and show/hide toggle

Removed the bottom desktop hand tray (`DesktopHandTray`), its floating show/hide
chevron button (which collided with large bottom city rows), and the retired
`showHandTray` BGS preference. Cards remain accessible from the top menu
(`Cards`, `Wonders`, `Objectives`), and the expanded desktop Advances dialog is
preserved. Engine unchanged (`2.0.9`).

### Publication receipt

Published source: `d5c94bc8116acc28acacc1c13e1115e41a5b3b6b`, pushed without
force to `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/53134221447) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/53134221622)
triggered on `origin/main`.

Local verification passed: `svelte-check` (0 errors, 0 warnings), 14 Vitest
tests, full `npm test` (including `preferences.test.ts`, 17-locale validation,
and achievement asset checks), and `desktop-hand-smoke.mjs` (verifying no bottom
hand tray/toggle, top-menu card access, and expanded 2000×1338 Advances dialog).

- Viewer (`0.2.15`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-573af6936f964606ab0d/viewer.js`
  — 1,984,711 bytes; SHA-256 `39d946f1b5d640f87302f34b09168f5658d4f813d56cc6e42b2aa2bd685f9e36`.
- Matching sibling `server_bg.wasm`: 10,316,294 bytes; SHA-256
  `dee8b692a35b81e53f9b26a3d5c641142b430f25193622f17da729b6af9faf95`.
- Engine unchanged (`2.0.9`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/594cc7f4167a03b4/boardgamers-clash-server-2.0.9.tgz`.

Both hosted viewer artifacts were downloaded anonymously and byte-compared with
the tested local builds. Live public `clash/info/latest` confirms `showHandTray`
has been removed from preferences and engine remains `2.0.9`; no `clash/1`
metadata or live game state was modified.

# Viewer 0.2.14 — Default bottom hand tray preference off

The `showHandTray` (*Show hand cards at bottom*) BGS account preference now
defaults to `false`, so desktop games start with the bottom hand tray collapsed
to its compact **Show hand** toggle unless the player opts in. Engine unchanged
(`2.0.9`).

### Publication receipt

Published source: `12fbd8c239b5196ae431fc2de870b8bf9d732c5c`, pushed without
force to `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/53129394755) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/53129394667)
triggered on `origin/main`.

Local verification passed: `svelte-check` (0 errors, 0 warnings), 14 Vitest
tests, full `npm test` (including `preferences.test.ts`, 17-locale validation,
and achievement asset checks), and `desktop-hand-smoke.mjs` (including default
collapsed tray verification).

- Viewer (`0.2.14`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-0769227cc2474f905634/viewer.js`
  — 2,000,969 bytes; SHA-256 `7c28b2366ddab89a553210ec2f02c38e3daf8c81ea59738a3fc3d2bfe12b12e2`.
- Matching sibling `server_bg.wasm`: 10,316,294 bytes; SHA-256
  `dee8b692a35b81e53f9b26a3d5c641142b430f25193622f17da729b6af9faf95`.
- Engine unchanged (`2.0.9`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/594cc7f4167a03b4/boardgamers-clash-server-2.0.9.tgz`.

Both hosted viewer artifacts were downloaded anonymously and byte-compared with
the tested local builds. Live public `clash/info/latest` confirms
`showHandTray.default === false` and engine `2.0.9`; no `clash/1` metadata or
live game state was modified.

# Viewer 0.2.11 / engine 2.0.7 — Conditional Subterfuge action queuing

Players waiting on Japan's Subterfuge reaction can now queue follow-up moves
conditionally (`Subterfuge (if allowed)`). The planner simulates Japan allowing
the declared card for deterministic, non-hidden cards (such as Inspiration,
Assassination, Negotiations, Good Ideas, etc.) while excluding cards that reveal
hands, draw from decks, roll dice, explore hidden regions, or hand off to
another opponent prompt (Spy, Cultural Awe, New Plans/Goals, Great Seer,
Technology Trade). Queued plans remain strictly private (`strip_secret`), replay
automatically if Japan allows the card, and are discarded without running any
queued moves if Japan cancels the card. All 17 locales are updated and
validated.

### Publication receipt

Published source: `8bc39943e2210137d27f95a7e66ab0e3de473bd9`, pushed without
force to `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/52856309286) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/52856309177)
triggered on `origin/main`.

Local verification passed: `cargo fmt --check`, 271 Rust library tests, 33
`action_queue_tests`, 11 `calendar_preview_tests`, `svelte-check` (0 errors, 0
warnings), 14 Vitest tests, full `npm test` (including 17-locale validation and
achievement asset checks), `subterfuge-smoke.mjs`, and `cultural-awe-smoke.mjs`.

- Viewer (`0.2.11`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-081e55d554597eb5ae14/viewer.js`
  — 2,000,772 bytes; SHA-256 `b3958c0e2aa8cbd0227494a7ad89084715f2f6a8e838cca7559a1f1d01cf4253`.
- Matching sibling `server_bg.wasm`: 10,194,707 bytes; SHA-256
  `95ea8e820fdebbee529e408a46b746fa02e228da55163dabf45c28e52a608a0f`.
- Engine (`2.0.7`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/398e94fa091310cf/boardgamers-clash-server-2.0.7.tgz`
  — 2,139,327 bytes; SHA-256 `398e94fa091310cfe89c560ac386b8a706c98c476796d6bd0cbac6c912c110f9`.

All three hosted artifacts were downloaded anonymously and byte-compared with the
tested local builds. Live `clash/2` metadata confirms viewer
`assets-081e55d554597eb5ae14` and engine `2.0.7`; supported player counts, lobby
options, preferences, settings and tutorial are unchanged. No `clash/1` metadata
or live game state was modified.

# Viewer 0.2.10 — Turn progress dots on player cards

Player cards show the current turn's action budget instead of the redundant
“Turn in progress” label whenever the public budget is available. The dots are
visible at all viewport sizes and reuse the action bar's filled/hollow styling
(including the hollow spent-action slots). The text remains a fallback when no
budget is available. The dots also replace other turn copy to prevent clipping;
“Choosing” stays visible. The accessible card label still announces turn status
and remaining actions.

This is a viewer-only `clash/2` update. Engine 2.0.6, game rules, BGS
metadata, achievement artwork and dependencies are unchanged. Only the viewer
version, matching lockfile version and artwork integrity pin advance.

Local verification: Svelte check (0 errors/warnings), full `npm test` (after
regenerating the ignored artwork receipt for the new lockfile hash), production
build, and built-viewer mobile-turn-action browser smoke at 320, 390, 761 and
1400 pixels in light/dark themes. The smoke checks filled/hollow counts, card
accessibility and that the dots are not clipped by the player card.

# Viewer 0.2.9 — Desktop hand and expanded Advances dialog

The normal desktop viewer (1200px and wider) now includes the approved planning
layout. Mobile and tutorial layouts are unchanged.

- A centered, transparent hand combines private action, objective and wonder
  cards between the city/hex and map controls. Fixed-width cards overlap instead
  of shrinking; exceptionally large hands retain reachable edges and scrolling.
- Hover/focus previews appear directly above their card. Clicking pins a preview;
  only explicit Play submits a move. Action chips show culture/resource and action
  costs. Collapsing leaves just a small expand button, not a bottom bar.
- Wonders reuse the existing rules component without a nested tinted background;
  construction still goes through the normal Wonders dialog and payment flow.
- Advances uses nearly the whole desktop window while retaining the original
  research components, costs, bonuses, prerequisite links, filters and rules.
- New labels are present in all 17 locale catalogs. Private hands remain hidden
  from spectators, replay and public inspection. A built-viewer browser smoke is
  included in the cards-ships CI shard; the comparison host remains local-only.

This is a viewer-only `clash/2` release. Engine **2.0.6**, engine source, game rules,
BGS declarations and achievement artwork are unchanged. Local verification uses
browser bindings from the existing 0.2.8 build (WASM checked against its published
SHA-256) and exact files from the checksum-verified hosted 2.0.6 engine package;
no fresh local Rust/WASM compilation is claimed.

Local validation passed: Svelte check (0 errors/warnings), 14 Vitest tests, the
full `npm test` suite (including WASM regressions, achievement assets and all
17 locale catalogs), production build, and the desktop-hand, research-card,
Great Architect, header/replay, map-guide and influence-bubble browser smokes.
The desktop-hand smoke also covers 42 action cards and keyboard scrolling.

### Publication receipt

Published source: `ed76498d4719ed4df23168c4275aab48985872d8`, pushed without
force to both `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/52616015158) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/52616015320) passed,
including all five browser smoke shards. Initial browser CI caught hand overlap
with mandatory decision buttons; the released source fixes the stacking order
and passes the Horse Master, Explorer and Viking cargo regressions.

- Viewer (`0.2.9`, BGS `clash/2`):
  `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-130b441fb428341a9e40/viewer.js`
  — 2,000,452 bytes; SHA-256
  `b062124ee15ce9ee51f6392c19f9d72a6bd7e2ae84f5453d5af53a35a871cd89`.
- Matching sibling `server_bg.wasm`: 10,201,623 bytes; SHA-256
  `223baeabd04bf8759125eec03b59c3fdc02996b1f2b3cea6bda07d5c4d737b5c`.
- Engine **2.0.6** remains at
  `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/69ea03217b63b207/boardgamers-clash-server-2.0.6.tgz`.
  No engine upload was performed; its complete metadata object is unchanged.

The publisher anonymously fetched and byte-verified every uploaded viewer asset
before activation. The activated viewer script and sibling WASM were fetched
again and matched the tested local bundle exactly. The complete intended viewer
configuration was verified. Every non-viewer metadata field was compared with
the pre-publication snapshot and remained unchanged, except the automatic
`updatedAt` timestamp. No game state, lobby declaration, tutorial, preference,
achievement or artwork changes were published.

# Viewer 0.2.8 / engine 2.0.6 — Cap-aware smart payments and A/B-tuned bot parameters

Follow-up `clash/2` bot release adding cap-aware payment selection and multi-threaded
paired-mirror A/B-tuned parameters (`8W–1L–1D`, `+7.6 VP` average margin vs. `2.0.5`
across 10 fresh paired mirror games):

- **Cap-aware & need-aware `smart_payment` (`server/src/bot/candidates.rs`)**: replaces
  rigid `first_valid_payment` across Advance, Construct, Recruit, Move, and Payment
  responses — prefers spending narrow-purpose `Ideas` (`0.68×`) over multi-purpose `Food`
  on Advances, spends storage-capped resources (including `7/7` or `6/7` Gold during
  Recruit/Construct before incoming battle/trade Gold), protects scarce last units, and
  probes flexible alternative conversions.
- **A/B-tuned `BotParams::balanced()` (`server/src/bot/params.rs`)**: tightened proactive
  Gold substitution (`gold_spend_threshold: 6`), `ideas_spend_discount: 0.68`,
  `advance_base: 6.4`, `vp_weight: 4.2`, and `late_vp_multiplier: 2.6`, validated via
  the new multi-threaded paired-mirror benchmark harness (`server/examples/bot_ab.rs`).

### Publication receipt

Published on `main` (pushed without force to `origin/main` and `coyogit/main`). Local
verification passed: 1,014/1,014 Rust `cargo nextest run` tests, `cargo fmt --check`,
WASM bridge rebuild, `svelte-check` (0 errors/warnings), 14 Vitest tests, 17 × 5,589
locale checks, 21/21 achievement-asset checks, 52/52 WASM bot / bridge / combat-estimate
/ queue tests, and `vite build`.

- Viewer (`0.2.8`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-df6e418162f5ceb0bafb/viewer.js`
  — 1,982,585 bytes; SHA-256 `6f881ab07b68b51cee2e9194c57ba6bc28ae99b25c41b261aff4359c1dcf97d2`.
- Matching sibling `server_bg.wasm`: 10,201,623 bytes; SHA-256
  `223baeabd04bf8759125eec03b59c3fdc02996b1f2b3cea6bda07d5c4d737b5c`.
- Engine (`2.0.6`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/69ea03217b63b207/boardgamers-clash-server-2.0.6.tgz`
  — 2,143,171 bytes; SHA-256 `69ea03217b63b2076a1c331293d4faf602d25faac81ddf11c60a5cdda8c64371`.

All three hosted artifacts were downloaded anonymously and byte-compared with the tested
local builds. Live `clash/2` metadata confirms `public: true`, `engine: 2.0.6`,
`meta: { bots: true, botsPublic: true, replay: true, multiplayerUndo: true }`, and 48
achievements.

# Viewer 0.2.7 — Restore the previous card UI

At the user's request, revert the illustrated card presentation from viewer
0.2.6: remove the colored event-icon bands, framed titles, and new battle-use
styling from hands, teammate cards, queued offers, drawn cards, references, and
discards. These UI components and their supporting frontend types/helpers match
the pre-styling source. Remove the styling-only components and smoke test.

Engine **2.0.5 remains unchanged**, including the corrected Great Architect
discard-after-construction behavior and the Great Mausoleum bottom-discard rule.
Its regression tests remain in place. Publish the viewer only to `clash/2`;
no engine upload or live-game modification is required.

### Publication receipt

Published source: `b9e6e2d15ecab8a88506ceff630dfa4483828cd9`, pushed without
force to `origin/main` and `coyogit/main`. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/52574456112) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/52574456189)
passed, including all five browser smoke groups.

Svelte checks, Vitest, the full web suite, achievement asset validation, production
build, restored-card checks at desktop/mobile widths in both themes, and interactive
Architect construction passed. The restored viewer is byte-identical to the
pre-styling UI baseline built with the corrected engine.

- Viewer (`0.2.7`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-f32f26dfb3b96b390ad8/viewer.js`
  — 1,982,585 bytes; SHA-256 `673a09c027515d6e1112ea80555c33af9986376ab8a62fca87b83a071ee2c9be`.
- Matching sibling `server_bg.wasm`: 10,203,040 bytes; SHA-256
  `fcfcbe9fd1173a07f759e520878246bb01ed9ee6999230aca089927f1d71074f`.
- Engine remains `2.0.5`, with the same package URL and SHA-256
  `4425e9a8cebf604fc910c6fd927e813e2e6a94e24688408d096dd150686ecef7`.

The publisher verified every uploaded viewer asset. Anonymous downloads of the
viewer, WASM and unchanged engine package match the tested files. The hosted
engine still passes both Architect discard regressions, including Mausoleum
bottom order, normal top order, pending saves and Undo/Redo. Engine metadata,
player counts, lobby options, preferences, settings and tutorial are unchanged.
No `clash/1` metadata or live game state was modified.

# Viewer 0.2.6 / engine 2.0.5 — Great Architect timing and illustrated cards

Great Architect now discards after its wonder construction completes, as stated
on physical E55. A newly constructed Great Mausoleum therefore sends Architect
to the bottom of the Event discard pile. Pending construction retains the card
without allowing reuse; serialized saves, Undo/Redo, automatic selections, and
legacy pending saves that already discarded it are covered by regressions.
The reported Vast-ninja-2562-2 game replays through all 369 actions; final players
and map match the saved game. No live game or historical outcome is repaired.

Cards gain framed titles, separate battle-use styling, and labeled event icons
for pirates, Barbarian spawning/movement, exhausted land, and gold deposits.
Icons come from static engine metadata, not localized names or hidden hands.
Hand cards, teammate cards, queued offers, drawn cards, rules references, and
expanded event discards share the presentation. Compact decision prompts remain
unchanged.

Local validation passed 1,013 native tests (2 skipped), the full web suite,
Svelte/localization checks, 14 Vitest tests, the four desktop/mobile light/dark
card smokes, and interactive Architect construction on desktop/mobile.
The French mobile Calendar smoke's initial-visibility assertion also fails on
the unchanged UI baseline locally; its English variants and French desktop pass.

### Publication receipt

Published source: `4780a9d7efc5a489d8b3b1c3e23f7b711db084d9`, pushed without
force to `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/52569764531) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/52569764631)
passed, including all five browser smoke groups and the new card styling smoke.

The final release passed Svelte checks, Vitest, the full web suite, achievement
asset validation, engine release diagnostics, and packaging byte comparisons.
Clippy completed with the repository's existing warnings. The BGS dry run and
pre-publication metadata comparison passed before uploading to `clash/2`.

- Viewer (`0.2.6`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-9ee018168f47956e1a1c/viewer.js`
  — 1,987,464 bytes; SHA-256 `e88b03cefd099af5e8f331af9ea65e90dde50ef8b80b4d9ecb017ec7699acb7d`.
- Matching sibling `server_bg.wasm`: 10,203,040 bytes; SHA-256
  `fcfcbe9fd1173a07f759e520878246bb01ed9ee6999230aca089927f1d71074f`.
- Engine (`2.0.5`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/4425e9a8cebf604f/boardgamers-clash-server-2.0.5.tgz`
  — 2,136,302 bytes; SHA-256 `4425e9a8cebf604fc910c6fd927e813e2e6a94e24688408d096dd150686ecef7`.

The publisher verified every uploaded viewer asset. All three primary hosted
artifacts were independently downloaded anonymously and byte-compared with the
tested builds; every declared hosted engine file matches the tested Node bridge.
The hosted engine passed all four card-metadata and Architect-discard regressions,
including serialized pending saves, public pile order, and Undo/Redo. The reported
369-action Mausoleum history also replayed completely, with the corrected E55
bottom discard after construction and unchanged final players and map.
Live metadata confirms engine `2.0.5`; supported player counts, lobby options,
preferences, settings, and tutorial are unchanged. No `clash/1` metadata or live
game state was modified.

# Viewer 0.2.5 / engine 2.0.4 — Subterfuge UI clarity

Subterfuge prompts now frame the publicly declared incoming action card with a
player-colored accent, showing **Played by** (civilization emblem / colorblind
ownership symbol, civilization name, and player name), optional **Targeting**
(with a highlighted **You** badge when targeting the reacting player), and any
printed resource cost alongside the action cost. Redundant per-card owner bars
on the reacting player's own hand choices are replaced by a single discard
section heading, and the sticky footer uses explicit **Allow card** / **Cancel
card** actions with a selection confirmation banner. Other players see
`Decide whether to cancel the card` in the waiting status. All 17 locales are
updated and validated.

### Publication receipt

Published source: `41bb509a7295e65e2eff99fe25e93784a1b6bd51`, pushed without
force to `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/52548908074) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/52548907982)
triggered on `origin/main`.

Local verification passed: `cargo fmt --check`, 267 Rust library unit tests,
`svelte-check` (0 errors, 0 warnings), 14 Vitest tests, the full web suite
including 17-locale validation and achievement asset checks, 151 CJS WASM tests,
and the Subterfuge, mobile turn-actions, and Cultural Awe browser smokes.

- Viewer (`0.2.5`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-a7238d3484c926a9c043/viewer.js`
  — 1,982,585 bytes; SHA-256 `efcd4302a9393747b1535bcccd8816aab9691091f337c9afb988f4ed8b447d14`.
- Matching sibling `server_bg.wasm`: 10,182,550 bytes; SHA-256
  `480b87daf7884f282c82d5a4787bf0f12727c1498892dcc6b96d24ac8d5f3d4d`.
- Engine (`2.0.4`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/559ed545663795af/boardgamers-clash-server-2.0.4.tgz`
  — 2,131,609 bytes; SHA-256 `559ed545663795af83914bfc36c45a5ed8be081d02cffebf81e2d089f3efb262`.

All three hosted artifacts were downloaded anonymously and byte-compared with the
tested local builds. Live `clash/2` metadata confirms viewer `assets-a7238d3484c926a9c043`
and engine `2.0.4`; supported player counts, lobby options, preferences, settings
and tutorial are unchanged. No `clash/1` metadata or live game state was modified.

# Viewer 0.2.4 / engine 2.0.3 — Tribute Empire with Husbandry

Husbandry now merges its range-two terrain resource choices with existing choices
instead of replacing them. This preserves Tribute Empire's Barbarian captive
option; both the captive and the normal terrain resource remain available.
The defect was not terrain-specific: the reported plains collections happened
before Husbandry was acquired.

Six WASM regressions cover plains, mountains, and forests with Husbandry, both
with and without Roads, checking viewer choices and authoritative collection.
The reported Fleet-airship-5640 save was reproduced at cursor 264: collecting
from E3 now offers and successfully takes the Infantry captive at F4. Its full
recorded history still replays. Only local copies of the public save were used;
no live moves or historical outcomes were changed.

### Publication receipt

Published source: `238757f6e881aa0a8a21c9ede5b248234b3592d7`, pushed without
force to `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/52540621803) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/52540621820)
passed, including all five browser smoke shards.

Local verification passed: 1,009 native tests (2 skipped), Rust formatting,
Svelte checks, 14 Vitest tests, the full web suite, achievement asset validation,
production build and engine release diagnostics. The final bridge was rebuilt
with Rust 1.94.1 and the full web suite rerun against it. The package's declared
files were byte-compared with the tested Node bridge; the viewer WASM matches
the browser bridge. Clippy without warnings-as-errors completed with existing
warnings; the canonical GitHub Check passed.

- Viewer (`0.2.4`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-6efd0f4f34fc6aa66079/viewer.js`
  — 1,973,904 bytes; SHA-256 `08039f7dd77d9d4592aa717753586c64ee65952eec5925b292f8132b207bbd8b`.
- Matching sibling `server_bg.wasm`: 10,190,715 bytes; SHA-256
  `072dfaa4e5259289278688d18c03809982ef9a584e91c27e7fdca7b09dfd587c`.
- Engine (`2.0.3`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/86b0010b3d34b6e7/boardgamers-clash-server-2.0.3.tgz`
  — 2,134,822 bytes; SHA-256 `86b0010b3d34b6e79b62214fad1be92c6c254f23728cd97849985132df48931d`.

The supported publisher verified every uploaded viewer asset. All three primary
hosted artifacts were also downloaded anonymously and byte-compared with the
tested builds. The downloaded engine passed all seven focused Tribute Empire
tests plus the reported-save captive collection and full-history replay checks.
Live metadata confirms public `clash/2` engine 2.0.3; bot/replay flags, supported
player counts, lobby options, preferences, settings and tutorial are unchanged.
No `clash/1` metadata or live game state was modified.

# Viewer 0.2.3 / engine 2.0.2 — Bot military initiative, 3-unit recruits, Influence & card discipline

Follow-up `clash/2` bot update informed by analysis of the first 13 finished v2 BGS bot games:

- **Barbarian-city conquest & safe 1v1 offensive pressure**: stops trapping `2+`-unit
  armies inside nearby cities when marching out to conquer Barbarian cities (while
  still protecting cities under imminent human threat), adds player-count-aware offensive
  staging toward vulnerable opponent cities in zero-sum 1v1, and raises city-capture
  combat EV.
- **3-unit batch recruitment**: adds 3-unit recruit mixes (`3 Infantry`, `2 Inf + 1 Cav`,
  `1 Inf + 2 Cav`, `Settler + 2 Inf`, `Leader + 2 Inf`) for cities with capacity `>= 3`.
- **Cultural Influence valuation**: scores owned influenced foreign buildings inside
  other players' cities in `eval.rs` (`+5.8` in 1v1, `+4.4` in multiplayer) and boosts
  human-city Influence targets in Ages 3+ with spare Culture tokens.
- **Card tempo & Bartering restraint**: raises hand and play value of high-tempo civil
  Action Cards (`City Development`, `Production Focus`, `Mass Production`, `Synergies`,
  `Great Ideas`, `Ideas`, `New Ideas`, `Explorer`, `Inspiration`) and damps proactive
  `Bartering` unless hand size `>= 6`.

### Publication receipt

Published on `main` (pushed without force to `origin/main` and `coyogit/main`). Local
verification passed: 1,009/1,009 Rust `cargo nextest run` tests, `cargo fmt --check`,
WASM bridge rebuild, `svelte-check` (0 errors/warnings), 14 Vitest tests, 17 × 5,581
locale checks, 21/21 achievement-asset checks, 52/52 WASM bot / bridge / combat-estimate
/ queue tests, and `vite build`.

- Viewer (`0.2.3`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-06a2e22dcebfd2bbd759/viewer.js`
  — 1,973,904 bytes; SHA-256 `ab95f31021e53ceb98f69662e71998c4b2e03edbc975a7c3346eecd813c20ff2`.
- Matching sibling `server_bg.wasm`: 10,197,964 bytes; SHA-256
  `bf013d23ff36ab244ecf9c4b622f573b301655582cb292400987083a2e572671`.
- Engine (`2.0.2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/ab1d4abc1c789650/boardgamers-clash-server-2.0.2.tgz`
  — 2,136,250 bytes; SHA-256 `ab1d4abc1c7896509c03abd30e98595a60ea07ff7e0ca457e25f31d72039a063`.

All three hosted artifacts were downloaded anonymously and byte-compared with the tested
local builds. Live `clash/2` metadata confirms `public: true`, `engine: 2.0.2`,
`meta: { bots: true, botsPublic: true, replay: true, multiplayerUndo: true }`, and 48
achievements.

# Viewer 0.2.2 / engine 2.0.1 — Clash v2 bot structural upgrades

Follow-up `clash/2` release improving bot strategic & tactical play based on live v2 games
(including viewer `0.2.1`'s WASM loading resilience):

- **Writing & building-tree diversity over safe Fortress spam**: prioritizes `Writing`
  and opening distinct economic building trees (`Academy`, `Observatory`, `Market`,
  `Temple`, `Port`), raises weights for `Academy` (+`PublicEducation`), `Observatory`
  (+Action Card), `Market` (+1g Trade Routes & Cavalry/Elephants), and `Port` (water-civ
  synergy), softens the 1st safe Fortress while applying steep diminishing returns to 2nd+
  safe Fortresses.
- **Private Objective-card awareness**: evaluates the bot's own held Objective cards via
  authoritative `status_phase_check` and `progress` callbacks (never reading opponent
  hands), with quadratic completion pull and Round-3 urgency.
- **Full sea transport (Embark, Sail & Disembark)**: generates Embark moves onto adjacent
  friendly Ships with spare capacity and Disembark moves for carried units onto land and
  islands, with maritime civilization Port/Ship support.
- **Ambush avoidance, human-invasion defense, Bartering & mood discipline**: penalizes
  exposing armies (especially Leaders) on open hexes adjacent to stronger human stacks,
  escalates border defense against human invasions, protects Objective/Wonder cards from
  `Bartering` discards, raises Age 3+ Government priority, and preserves Happy cities
  against routine double-activations.

### Publication receipt

Published on `main` (pushed without force to `origin/main` and `coyogit/main`). Local
verification passed: 1,008/1,008 Rust `cargo nextest run` tests, `cargo fmt --check`,
WASM bridge rebuild, `svelte-check` (0 errors/warnings), 14 Vitest tests, 17 × 5,581
locale checks, 19/19 achievement-asset checks, `src/bridge.test.ts` (7/7), `src/bot.test.ts`,
`src/combat-estimate.test.ts`, `src/early-choices.test.ts`, `src/action-queue.test.ts`,
and `vite build`.

- Viewer (`0.2.2`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-daa7feb2cdf4ae3972bd/viewer.js`
  — 1,973,904 bytes; SHA-256 `5cb34ce95935f376d4da1f10be1f91f773ee48cd28aa634ceb4b253d787e6486`.
- Matching sibling `server_bg.wasm`: 10,162,055 bytes; SHA-256
  `009c414cedcfca792722a466f0153799563c522357170ac0605b68bdced5ce23`.
- Engine (`2.0.1`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/67b8e633fd0c74ab/boardgamers-clash-server-2.0.1.tgz`
  — 2,123,604 bytes; SHA-256 `67b8e633fd0c74ab406f90a2ab7140f7130329987b3459427610f59567e5d5c6`.

All three hosted artifacts were downloaded anonymously and byte-compared with the tested
local builds. Live `clash/2` metadata confirms `public: true`, `engine: 2.0.1`,
`meta: { bots: true, botsPublic: true, replay: true, multiplayerUndo: true }`, and 48
achievements.

# Viewer 0.2.1 / engine unchanged (2.0.0) — WASM loading resilience and pre-ready error reporting

Hardens WASM initialization and startup error reporting for `clash/2` so players
behind strict proxies or antivirus filters (notably Windows Chrome/Edge) do not
hang indefinitely on BGS's "Starting the board…" screen:

- **Host-assisted WASM streaming (`__bgsFetchAsset`)**: `web-client/src/bridge.ts`
  uses `globalThis.__bgsFetchAsset(wasm, { progress: true })` when exposed by BGS's
  `viewer-bootstrap`, inheriting chunked progress reporting, idle-stall detection,
  and `/viewer-assets/` proxy fallback before calling `initWasm({ module_or_path: bytes })`.
- **MIME & `arrayBuffer()` fallback**: when `__bgsFetchAsset` is absent (local dev,
  tests, or older hosts), checks `Content-Type` for `application/wasm`, attempts
  streaming instantiation on `response.clone()`, and falls back to `response.arrayBuffer()`
  if streaming fails or `Content-Type` was stripped.
- **Retryable bridge initialization**: `loadBridge()` clears its cached `ready`
  promise on rejection instead of permanently poisoning retries.
- **Pre-ready error reporting**: `web-client/src/viewer.ts` tracks `rendered`
  (set after the first successful `onState` + `tick()`) and logs + reports pre-ready
  `onError` failures via `window.__bgsReportViewerError` (or `viewerError`
  `postMessage` to `window.parent`).

Viewer-only release (`clash/2`); engine `2.0.0` and all non-viewer metadata are
unchanged. The version-only `package-lock.json` update refreshes the achievement
asset input checksum without changing or republishing artwork.

### Publication receipt

- Viewer (`0.2.1`, BGS `clash/2`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-0037b47953f792c971dd/viewer.js`
  — 1,973,904 bytes; SHA-256 `c37709c383517e31e6c6ccb4cc6e7138d7307412ffdad65cbe944cd7a9a0114e`.
- Matching sibling `server_bg.wasm`: 10,170,362 bytes; SHA-256
  `8965bec4c85f5f6cf0675987c4e6e61bbf92e7dfb667456daa2bf78dca9a4ded`.
- Engine unchanged (`2.0.0`): `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/e88618d6767be8e8/boardgamers-clash-server-2.0.0.tgz`.

Hosted `viewer.js` and `server_bg.wasm` were downloaded anonymously and verified
byte-for-byte against the tested local build. Validation passed: `svelte-check`
(0 errors/warnings), 14 Vitest tests, full `npm test` (including 7 new unit tests
in `src/bridge.test.ts`, community maps, achievement assets, all 17 locales, and
all 15 `../scripts/*.test.cjs` suites), and `vite build`.

# Viewer 0.2.0 / engine 2.0.0 — Clash of Cultures v2 public release

Major version 2 (`clash/2`) published as the default public version on Boardgamers Space
while leaving `clash/1` untouched and unarchived for ongoing v1 games:

- **Delta-encoded full-game `board_history`**: removes the 192-frame cap so journal
  *Replay from here* works back to turn 1, and populates `board_history` during
  `engine.replay` so BGS Undo / rewinds retain full visual playback.
- **Flattened `UnitData` (`carrier_id`) & v1 legacy removal**: removes nested
  `carried_units`, all historical `*_from` compatibility rule boundaries, legacy layouts,
  serde shims, prose log fallbacks, and the legacy Macroquad `client/` crate.
- **Unified combat retreats (`CombatResult::Retreat`)**: eliminates duplicate
  `combat_retreat` listeners and fixes Warmonger and Phoenicia retreat handling.
- **WASM heuristic bot (`moveAI`) & dropped-player takeover**: exports `moveAI` with
  tweakable `BotParams`, unified `GameContextIR`/`ActionIR`, civilization- and
  terrain-aware research, within-turn lookahead with fair exploration sampling, batch
  multi-unit recruitment, dice-advantage / Leader-capture risk evaluation, and automatic
  bot takeover for dropped players in Age II+ 3/4/6-player games. Exposed publicly via
  `meta.botsPublic: true`.
- **Generalized v2 queuing**: dry-run off-turn incident pre-choices with multi-step
  chaining & pruning (Epidemics, Black Death, Pandemics, Pirate Raid, Pestilence, Heavy
  Earthquake, etc.) and broadened safe turn-owner incident action queuing.
- **Exact analytical combat estimator**: absorbing Markov-chain solver for deterministic
  zero-dice captures, standard naval battles (including Pirates, WarShips, Biremes), and
  standard land/Fortress battles with instant UI resolution and fail-closed Monte Carlo
  fallback.
- **Floating advance badges**: displays researched advance names on board gain badges.

### Publication receipt

Published source commit: `04a85207` on `main` (pushed without force to `origin/main`
and `coyogit/main`). Local verification passed: 1,004/1,004 Rust `cargo nextest run`
tests, `cargo fmt --check`, `cargo clippy`, WASM bridge rebuild, `svelte-check` (0
errors/warnings), 14 Vitest tests, full `npm test` suite (including all `src/*.test.ts`,
`scripts/*.test.mjs`, community maps, achievement assets, 17 × 5,581 locale checks, and
all 15 `../scripts/*.test.cjs` suites), and `vite build`.

- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-35c6505fc4841d0c1553/viewer.js`
  — 1,973,221 bytes; SHA-256 `4530bf0589ebfe518624c6a758e9ecff6b108971192c7b001161d4af724d5490`.
- Matching sibling `server_bg.wasm`: 10,186,019 bytes; SHA-256
  `7e259861e957d28a441cd9d5ccee593cdee74447fb2a17447e6a564ad84851c3`.
- Engine: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/engine/e88618d6767be8e8/boardgamers-clash-server-2.0.0.tgz`
  — 2,130,515 bytes; SHA-256 `e88618d6767be8e810e435f7a2bb104101cf26f2553eb83ddc51d745ecf45bd8`.

All three hosted artifacts were downloaded anonymously and byte-compared with the tested
local builds. Live `clash/2` metadata confirms `public: true`, `engine: 2.0.0`,
`meta: { bots: true, botsPublic: true, replay: true, multiplayerUndo: true }`, and 48
achievements installed by the BGS game-server. `clash/1` remains untouched and
unarchived (`engine: 0.4.241`) for ongoing v1 games.

# Viewer 0.1.332 — Immortals culture-payment estimates

The Immortals payment window compares estimated battle win percentages for every
legal culture amount, including declining and up to four culture. The selected
amount also shows win/draw/loss percentages. Changing the amount previews the
outcome; a separate Confirm button submits the payment. Comparisons are visible
without expanding Details and display the actual culture payment, not the
simulator's separate Steel Weapons/Siegecraft cost accounting.

The existing engine simulates each legal payment on a disposable snapshot for
2,048 samples. Estimates apply the selected Immortals payment in this round only
and decline subsequent Immortals payments. This assumption and the no-spending
comparison notice are translated in all 17 locales. Engine 0.4.241 is unchanged;
the viewer bridge is rebuilt from the matching current release source.

Regression coverage exercises both combat roles, every affordable amount,
determinism, hidden-information filtering, wrong-seat rejection and unchanged
live resources. The desktop/mobile browser smoke verifies visible comparisons,
selection and explicit confirmation, and runs in the combat-payments CI shard.

### Publication receipt

Published source: `22589b2d6b69df64cd183c4153c3ab0c532564e4`, pushed without
force to `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/52003491298) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/52003491327) passed,
including all five browser smoke shards and the new Immortals smoke.

The Rust 1.94.1 bridge rebuild, Svelte checks, 14 Vitest tests, full web test
suite, localization/asset integrity checks, production build and desktop/mobile
Immortals smoke passed locally. The package-version bump also refreshes the
achievement asset input's lockfile digest; no artwork was changed or published.

- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-f98c497ee8c3a6901693/viewer.js`
  — 1,973,988 bytes; SHA-256 `da6608d263bb8ece01c44f6facedadb5278e906983751ef92fbad3a1259800be`.
- Matching sibling `server_bg.wasm`: 9,928,379 bytes; SHA-256
  `23601c680e3480bf298795c721a45902bdfd44b6e7b5161999d6135528ebbf31`.

The publisher downloaded and byte-verified all 39 assets before switching the
viewer. An independent post-publication download matched the viewer and sibling
WASM to the tested build. Live metadata confirms engine 0.4.241 is unchanged,
along with players, options, preferences, settings, tutorial, gallery and assets.
No live game states were modified.

# Viewer 0.1.331 / engine 0.4.241 — cancel setup drops and export flexible round labels

An explicit `dropPlayer` during civilization setup or Age I now cancels the game
immediately, including simultaneous drafts and sequential civilization selection.
Setup cancellation does not auto-select civilizations, grant setup pieces/cards or
advance map/setup RNG. Cancelled games finish without a withdrawal winner, earn no
achievements, reject analysis and ignore repeated drops. Replay preserves the exact
cancellation boundary, with a narrow seed-based reconstruction for cancelled empty
drafts; legacy unflagged saves retain their historical outcomes.

The BGS `round(data)` export now returns `"Setup"` during civilization selection,
`"{age}.{round}"` such as `"6.2"` during action rounds and finished games, and
`"{age}.S"` such as `"1.S"` during Status Phase. This replaces the former numeric
age/round encoding without changing game state or replay history.

### Publication receipt

Published source: implementations `4d035d95` and `e2a015c4`, release metadata
`5ba30abf`, pushed without force to `origin/main` and `coyogit/main`.
Main-branch Check [51989184834](https://github.com/boardgamers/clash/actions/runs/51989184834)
and Web viewer [51989184846](https://github.com/boardgamers/clash/actions/runs/51989184846)
both passed, including all five browser smoke shards.

Rust 1.94.1 / wasm-bindgen 0.2.105: 1,099 native tests passed (2 ignored).
The full web suite, Svelte checks, 14 Vitest tests, localization and achievement
asset checks, engine diagnostics and production build passed. The unpacked engine
package matched every tested bridge file and passed setup cancellation, replay,
idempotency, achievement/analysis and round-label checks. The hosted engine also
passed all 14 withdrawal protocol tests. Current desktop/mobile civilization,
draft-size and withdrawal browser smokes passed locally.

- Engine: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/5da9fefeddf96dc6/boardgamers-clash-server-0.4.241.tgz`
  — 2,008,026 bytes; SHA-256 `5da9fefeddf96dc67e019dab91ff0af5f23247dd38d79afc4dfe991fdace62dd`.
- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-23f46c09a3814d606046/viewer.js`
  — SHA-256 `cffc7ddb38b5c02c9b8894d694fe34adb22fdd5c64a45c7886b5c20e1e727e99`.
- Matching sibling `server_bg.wasm`: SHA-256
  `8c5ade61a2fadb491a6856c43d40a991b7ff8cdbabc1e88f050cb96816bdc042`.

The hosted engine archive and decompressed viewer/WASM bytes were independently
downloaded and matched exactly. Public metadata confirms engine 0.4.241, the new
viewer, supported player counts 2/3/4/6 and achievement manifest revision 10;
options, preferences, settings, tutorial, gallery and manifest were preserved.
The downloaded production engine passed setup/Age-I cancellation, terminal hooks,
replay, repeated-drop idempotency, achievement/analysis rejection and flexible
round-label smoke checks. No npm publish or GitHub tag was required by the current
direct-BGS release workflow. No live games or historical saves were modified.

# Viewer 0.1.330 / engine 0.4.240 — cancel games dropped during Age I

An explicit non-draft `dropPlayer` during Age I now cancels the game immediately,
even when multiple humans remain. The serialized `cancelled` flag and new WASM
`cancelled()` hook let BGS distinguish this outcome from a normal withdrawal win;
`ended()` remains true. Pending decisions and trades are cleared without converting
cities or units, repeated drops are idempotent, and cancelled games earn no engine
achievements or analysis branches. Draft/setup withdrawal and drops after Age I
retain their previous behavior. Full and partial replay preserve the cancellation
boundary, including cancelled legacy-shaped saves without withdrawal markers.

BGS claim-win, resignation and all-remaining-timed-out policies remain
platform-authoritative and can override or bypass the engine result. Existing
unflagged saves are not retroactively cancelled.

### Publication receipt

Published source: implementation `63602978` and release metadata `ab44aaa9`,
pushed without force to `origin/main` and `coyogit/main` before publication.
Main-branch Check [51966635820](https://github.com/boardgamers/clash/actions/runs/51966635820)
and Web viewer [51966635782](https://github.com/boardgamers/clash/actions/runs/51966635782)
both passed, including all five browser smoke shards.

Rust 1.94.1 formatting, workspace tests and Clippy completed. The full web suite,
achievement assets, locales, Svelte checks, Vitest, production build, protocol and
engine release checks passed. The packaged engine was unpacked and every declared
file byte-compared with the tested Node bridge. The exact archive also passed the
withdrawal/Provinces suites and all five local browser smoke shards.

- Engine: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/f78eed028920315c/boardgamers-clash-server-0.4.240.tgz`
  — 2,060,951 bytes; SHA-256 `f78eed028920315c54857f50ee0c7f4142917f489f2263667b2b6b7eadea8303`.
- Viewer unchanged: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-314d917277839cda22eb/viewer.js`.

The hosted archive was downloaded and hash-checked. Against that exact production
artifact, an Age-I drop returned `ended = true` and `cancelled = true`, preserved
pieces, produced no achievements and rejected analysis; replay retained the exact
boundary and an Age-II drop continued without cancellation. The hosted withdrawal
and Provinces suites passed 23/23. Public admin and anonymous metadata confirm
engine 0.4.240, achievement manifest revision 10 with 48 definitions, and supported
player counts 2, 3, 4 and 6. Viewer, options, preferences, settings, tutorial and
gallery were preserved. No live games or historical saves were modified.

# Viewer 0.1.329 / engine 0.4.239 — outcome-independent effects after retreat

General, Aggressor, Resistance (printed Defiance), Egypt Embalming, Vikings Rune
Stones, and Japan Jimmu’s Mythical now resolve their outcome-independent conditions
after a voluntary or forced retreat. Great Battle retains its existing boundary;
the new listeners share `retreat_objectives_from`, which preserves old recorded
response sequences while allowing corrected new branches. A dynamic `combat_retreat`
filter runs before each callback, so disabled listeners cannot advance event
cursors, grant rewards, or open prompts during old-history replay or combat estimates.
Legend keeps its historical behavior and is excluded from previews.

Retreat is not represented as a win, loss, or draw: no `CombatEnd`, capture,
winner reward, or replacement Settler is synthesized. Scavenger and Warmonger remain
unchanged because their lost-unit/history data needs a separate correction. The
Pirates battle reward remains for a separate audit.

Coverage includes real voluntary and forced retreats, listener combinations,
accept/decline behavior, save/reload, undo/redo, full and partial replay, mixed
Aggressor boundaries, complete legacy serialized-state comparisons, and forced-final-
retreat combat previews. The downloaded reported 4v4 save also passed full/partial
replay, objective offer, completion, and exactly-once replay without modifying the
live game. See `docs/retreat-objectives.md` for scope and compatibility details.

### Publication receipt

Published source: implementation `33695be5c2c7dea22e2787dc52cb1c6aade57f4c` and
release metadata `92469c6b3d1c2661a3a68ac8279a5f97fa2b73ac`, pushed without force
to both `origin/main` and `coyogit/main` before publication. PR
[#531](https://github.com/boardgamers/clash/pull/531) passed Check
[51881746587](https://github.com/boardgamers/clash/actions/runs/51881746587), Web
viewer [51881746577](https://github.com/boardgamers/clash/actions/runs/51881746577),
Test Release [51881746575](https://github.com/boardgamers/clash/actions/runs/51881746575),
and Performance Benchmark
[51881746611](https://github.com/boardgamers/clash/actions/runs/51881746611).
The same source then passed main-branch
[Check](https://github.com/boardgamers/clash/actions/runs/51882548234) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/51882548233),
including all five browser smoke shards.

Rust 1.94.1 formatting, nextest and Clippy completed; 1,093 native tests passed
with 2 skipped. Clippy retained the repository's existing 185 warnings. Svelte
checks, Vitest, the full web suite, achievement assets, locales, production build,
engine release checks and deterministic replay checks passed. All 15 achievement
badges built and verified. The BGS publisher dry run passed before the live upload.
The packaged engine was unpacked and every declared file byte-compared with the
preserved tested Node bridge.

- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-314d917277839cda22eb/viewer.js`
  — 1,972,383 bytes; SHA-256 `87db856cf2c77a9a9be4ccf0217b9ba790f54e2cfb8ba89137f8437ccd88ad57`.
- Matching sibling `server_bg.wasm`: 10,094,987 bytes; SHA-256
  `ff88dd639563a3ce16c1daafa9bb63b926350e15091c84b5d48b6698e6d554f3`.
- Engine: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/741f932e00c31236/boardgamers-clash-server-0.4.239.tgz`
  — 2,057,456 bytes; SHA-256 `741f932e00c312364f86868a82eeebb208122314b67258dea4634bb667209d21`.

All 39 public viewer assets, the sibling WASM and the engine tarball were fetched
and byte-compared with the tested local files. Every declared file in the hosted
engine also matched the preserved tested package. The hosted engine passed the
downloaded real-save regression: the 645-action legacy history replayed without
inventing Great Battle; a local branch offered card 19 at cursor 633; claiming
completed it at cursor 634; completed and partial replay succeeded with exactly
one award and `retreat_objectives_from` 633. This used only local branches of the
downloaded JSON and did not modify or retroactively award the objective in the
live game. Public metadata confirms engine 0.4.239 and supported player counts 2,
3, 4 and 6. No preset, league, guide, preference or live game-state changes were
part of this release.

# Viewer 0.1.328 / engine 0.4.238 — Great Battle after retreat

Great Battle now recognizes participation in a qualifying land battle even when the
attacker retreats. Previously, retreat bypassed `CombatEnd`, so an eligible objective
was never offered. The new post-retreat check reuses the existing land/six-Army
predicate and does not fire victory, capture, or replacement-Settler effects. Great
Battle and Legend use distinct retreat-listener priorities so holding both cards is
safe.

`great_battle_retreat_from` preserves recorded history. New games enable the corrected
behavior from action zero. Older saves without the field retain their recorded response
sequence; a playable branch clamps the boundary to its next action. This prevents a new
objective prompt from invalidating old histories.

Verification includes native combat/save-reload tests and public WASM JSON tests for
both Great Battle cards, attacker/defender handoff, completion, serialization, and
shared Great Battle/Legend ownership. A read-only download of the reported league save
was also verified without modifying the source game: its full old history replays, the
actual 4v4 retreat offers card 19 in a new branch, and claiming/replaying that objective
succeeds. The downloaded private save is not committed.

### Publication receipt

Published source: `93dce0c5ce2b00e34c189ce8c9e1849a888736af`, pushed without force
to both `origin/main` and `coyogit/main` before publication. GitHub
[Check](https://github.com/boardgamers/clash/actions/runs/51869078669) and
[Web viewer](https://github.com/boardgamers/clash/actions/runs/51869078695) both
passed, including the build/check/test job and all five browser smoke shards.

Rust 1.94.1 formatting and Clippy completed; 1,074 native tests passed with 2
skipped. The four focused native Great Battle tests and four public WASM tests
passed. Svelte checks, Vitest, the full web suite, production build, engine
release checks and deterministic replay checks passed. The packaged engine was
unpacked and every declared file byte-compared with the tested bridge.

- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/viewer/assets-835bb1d76a80bb292bff/viewer.js`
  — 1,972,357 bytes; SHA-256 `49daabb4414dc912d8f00d78909e624b836a5d8611d61dfda4acdb61dfafb571`.
- Matching sibling `server_bg.wasm`: 9,909,443 bytes; SHA-256
  `65ce3b5ad44b2f1d5087268f148f63225eb9da7e22333651eda6cd4da89c2f0e`.
- Engine: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/1/engine/97d7b5d18d0102ae/boardgamers-clash-server-0.4.238.tgz`
  — 2,020,855 bytes; SHA-256 `97d7b5d18d0102ae3cd8ca3d65ec023d9e8d7cdc1a4ef8f6ce2cdd406fd0f624`.

All three public artifacts were fetched and byte-compared with the tested local
files. The hosted engine passed the downloaded real-save regression: legacy
replay preserved the old response sequence without inventing Great Battle; the
actual 4v4 retreat offered card 19 at boundary 633; claiming completed the
objective; and the completed state replayed successfully. This verification used
only local branches of the downloaded JSON and did not modify or retroactively
award the objective in the live game. Public metadata confirms engine 0.4.238
and supported player counts 2, 3, 4 and 6. No preset, league, guide, preference
or live game-state changes were part of this release.
