# Recruitment replacements and army stacks

Recruitment removes the selected replacement pieces before placing new units.
Stack validation therefore counts surviving army units at the recruiting city
plus the new army units. A leader retired in that city does not occupy a second
slot alongside their replacement. Retiring a leader elsewhere does not create
room in the recruiting city.

The usual army stack limit remains four. Five are allowed only when Xerxes
survives in that city or is the incoming leader. Replacing Xerxes with another
leader removes his fifth-slot allowance. Settlers and Ships do not occupy land
army slots. City recruitment capacity, costs, supply restrictions, and Celtic
Rapid Recruitment deployment capacity are still validated separately.

Before replacement pieces are selected, availability previews account for local
pieces that must be discarded to satisfy supply shortages, including the current
leader. Final quotes and execution use the actual replacement IDs; an optimistic
preview cannot authorize a different, overstacking selection. Choosing a leader
continues to auto-select the current leader for retirement in the viewer.

This corrects validation and previews, not recruitment execution or serialized
actions. Previously legal recruitment remains legal: even when removing Xerxes
lowers the limit by one, his removal also frees one army slot. No new history
boundary or live-game repair is needed.

Coverage:

- `server/tests/recruit_replacement_stack_tests.rs`: final stacks, local/remote
  replacements, Xerxes, supply, capacity/payment validation, Undo/Redo.
- `web-client/src/recruit-replacement-stack.test.ts`: real WASM previews, quotes
  and execution.
- `web-client/scripts/recruit-replacement-stack-smoke.mjs`: actual recruitment
  controls and submitted leader replacement on desktop and touch mobile.
