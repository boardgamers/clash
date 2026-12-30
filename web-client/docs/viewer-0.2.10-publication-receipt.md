# Viewer 0.2.10 publication receipt

Release source and tests: `17e5ba734a447395aa72c6ad9c5b1d5c5105db03`,
pushed without force to `origin/main` and `coyogit/main` after fast-forwarding
from the latest release branch. The version and lockfile advance to 0.2.10;
the artwork integrity manifest pins the new lockfile hash. No engine or game
metadata change was published.

GitHub [Check](https://github.com/boardgamers/clash/actions/runs/52854386987)
and [Web viewer](https://github.com/boardgamers/clash/actions/runs/52854386997)
passed for that commit. Local Svelte check, full web test suite, production
build and the mobile-turn-action browser smoke passed. The smoke covered light
and dark themes at 320, 390, 761 and 1400 pixels, including hollow spent dots,
card visibility, accessibility and clipping. The release was rebuilt from a
clean archive of the pushed commit with the verified live 2.0.6 WASM bridge,
then rechecked before publication; unrelated concurrent local work was excluded.

Published and byte-verified on BGS `clash/2`:

- Viewer: `https://s3.fr-par.scw.cloud/bgs-assets/games/clash/2/viewer/assets-3252dbdbdbbc182c4a7d/viewer.js`
  — 2,000,742 bytes; SHA-256
  `fd072d66c928dba1173bffba143ad17a0fa686fbe913f4e6215616238e9bdef5`.
- Matching sibling `server_bg.wasm`: 10,201,623 bytes; SHA-256
  `223baeabd04bf8759125eec03b59c3fdc02996b1f2b3cea6bda07d5c4d737b5c`.
- Engine 2.0.6 was retained unchanged. No engine package was uploaded.

The publisher anonymously fetched and compared every uploaded viewer asset
before activating the new viewer, and verified the saved BGS metadata after
activation. The activated viewer script and WASM were fetched once more and
byte-compared with the tested bundle. The pre-publication BGS metadata backup
is stored in the ignored `web-client/.engine/releases/` directory.
