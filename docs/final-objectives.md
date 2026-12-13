# Automatic final-status objectives — viewer 0.1.288 / engine 0.4.210

When a status phase will end the game, the engine completes each player's
highest-scoring legal combination of eligible status-phase objectives without
asking for card selections. This uses the same final-status condition as ending
the game: the configured last age, a variable ending trigger, or a player with no
cities. Earlier status phases and instant-objective choices remain manual.

The optimizer considers both halves of each held card, permits only one completion
per card and one of each objective name in this status phase, and respects
Standing Army/Military Might and Trade Power/Shipping Routes exclusions. Only the
selected half imposes an exclusion. Previously completed objectives do not block
the same name in a later age.

Every status objective currently awards two VP, and its only possible additional
completion effect is a payment of two of its own distinct resource. Therefore
maximizing completed cards maximizes final score; existing special objective VP
are unaffected. On equal scores, prefer fewer payments, then deterministic card-ID
and objective-name order. Free conditions resolve before payments, preserving
resource-based conditions such as Optimized Storage. Payments, card removal,
completed records and public completion logs use the ordinary engine path. Search
works on the eligible card/choice graph rather than cloning game histories and is
not subject to the manual flow's ten-offer limit.

`final_objectives_from` is an optional action-index boundary, preserved through
save/load, replay and undo. New games enable this from setup; old live games adopt
it on continuation. Historical reconstruction before the boundary retains manual
prompts and recorded responses, without changing past scores. Already-pending
legacy objective prompts are not rewritten on load.

Regression coverage exercises all five game lengths, variable/no-city endings,
all players finishing without prompts, earlier manual status, payments, duplicate
names, incompatible pairs, alternate card assignments, deterministic tie-breaking,
large hands, save/load and replay compatibility.
