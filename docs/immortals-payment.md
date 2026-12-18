# Immortals: no payment prompt at zero culture

Persia's Immortals now skips its optional payment request when its owner has no culture tokens, even if they have gold. At positive culture, the existing optional culture-only 0–4 payment and affordability rules are unchanged. This is a Persia-only eligibility change, not a change to generic optional payments or the UI.

`immortals_payment_from` is an independent action-history boundary. New games start at zero; an old live game with no field enables the rule when its next battle starts. Each battle serializes `Combat.skip_empty_immortals` (missing means false), so an already-started battle and a pending zero-culture payment retain their original response sequence across JSON reload. Full historical replay without the boundary keeps the old prompts; replay/undo branches clamp the switch to their next action, while an existing battle keeps its saved flag. No stored production game is changed.
