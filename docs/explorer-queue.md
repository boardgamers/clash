# Off-turn Explorer choice — viewer 0.1.248 / engine 0.4.179

In `League-clash-s1-d1-g1-f1`, Explorer card A22 (actions 272–275) was
recorded with `Response.SelectPositions: []`: the chosen hidden region was
skipped. This release does **not** edit that game, replay its actions, restore
terrain, or authorize any production save repair.

An off-turn queue may play Explorer 21/22 and pay its culture, but it must not
queue a selected hidden region. Revealing terrain creates a pending
`ExploreResolution` with the drawn block still in the hidden-block pool. A
projection of that intermediate board is unsafe to expose or replay; the
server rejects such projections and refuses to persist the plan. Explicitly
skipping exploration (`[]`) remains a valid choice and may be followed by the
card's free-settler placement.

When a player selects a region in the projected Explorer choice, Confirm is
blocked; no response (including `[]`) is sent. **Explore after choice** sends
only the preceding safe plan with `waiting: true` and retains a browser-only
region reminder. Once the authoritative event reaches that seat, the matching
card and region are preselected for **manual confirmation**, never
submitted automatically. **Wait for choice** retains no reminder. The reminder
is discarded on a different game, seat, round, plan, playback, explicit skip,
missing region, or unrelated authoritative prompt. If the card's actual
choice changes, the player is warned to review it. Refreshing the browser
loses this deliberately nonpersistent reminder; it never becomes a queued
hidden-terrain response.

Native and Node-WASM tests cover both cards, rejection/non-persistence of
hidden resolution, explicit skip and settler replay, deferred selection,
missing/changed prompts, and stale-session invalidation. Desktop and mobile
Chromium browser smokes exercise the rendered selection, disabled Confirm,
manual reselection and explicit skip; Web viewer CI runs the smoke. No other
rules, achievement catalog/artwork (8/46, revision 4), 60 hosted assets,
existing BGS options, preferences, settings, or tutorial are changed.
