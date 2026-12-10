# Publishing the Clash community-map guide

The guide is the **Clash-scoped** English BGS page `clash:alternative-maps`, at:

https://boardgamers.space/page/clash/alternative-maps

`bgs-map-option.json` links its `Map layout` **label** to that URL (the discussion is linked from the guide page). BGS has no setup-option `description` field. The default remains `Standard`; the only alternative is `CommunityV1`, available to 2–4 players. The canonical `scripts/publish.mjs` retains its existing source-owned civilization, length, and variant declarations and obsolete undo-option cleanup. It then applies `replaceMapOption`, which replaces only `map` in that result. Unknown/admin-unowned options remain preserved as before; the map helper does not change their order, labels, defaults, or other metadata.

## Sources and previews

- Public prose/template: `../docs/community-maps.md`.
- Canonical geometry: `../docs/community-map-layouts.json`, exported by the engine's tests. Do not edit positions in a second frontend copy.
- Generator: `scripts/build-community-map-previews.mjs`.
- Generated original SVG/PNG previews and manifests: `dist/community-maps/` (ignored).

The six diagrams cover Standard and Community at 2, 3, and 4 players. They draw exactly the canonical hexes, standard home terrain, seat labels, and region boundaries. Unexplored hexes remain question marks, never seeded terrain. No photographs, tile scans, or game artwork are embedded. The four-player alternative has 13 unexplored regions versus Standard's 14 and is not fourfold symmetric or claimed balanced.

From `web-client`, after the engine changes have landed:

```sh
npm run build:map-previews
npm run test:community-maps
npm run publish:map-previews   # OFFLINE dry run
npm run publish:map-guide     # OFFLINE dry run; lists unresolved image slots
```

The generator uses the existing Playwright Chromium dependency to rasterize SVGs. If necessary, install that browser with `npx playwright install chromium`. Both publishers default to **offline dry run**, without reading credentials or touching the network. The preview publisher also checks that the canonical source hash still matches its build manifest. For coordinated pre-merge testing only, the generator and preview publisher accept `--layouts=/absolute/path/to/the/engine/worktree/docs/community-map-layouts.json`; the canonical-data test accepts `CLASH_MAP_LAYOUTS` with the same path. Do not commit copied engine data here.

The new-engine serialization test is enabled explicitly with:

```sh
CLASH_MAP_TEST_ENGINE=/absolute/path/to/new/.engine/server.js npm run test:community-maps
```

Without that variable, that test is visibly skipped, not run against an older bridge that silently ignores the option.

## Viewer smoke and interactive preview

After building the **merged** engine bridge and viewer, run:

```sh
npm run build:bridge
npm run build
npm run test:community-map-smoke
```

This focused Playwright smoke uses the existing BGS viewer callbacks and host-preference fixture. It initializes `CommunityV1` for 2/3/4 players, renders both 3D and strategy views at 1400×900 and 390×844, checks all starting-home markers fit within the viewport, and checks for page errors. It refuses to pass against an older engine that ignores `map`. The 12 screenshots are saved to ignored `.engine/community-map-smoke/community-{2,3,4}p-{desktop,mobile}-{3d,strategy}.png` for camera/footprint inspection. No server or network is required.

For an interactive dev-harness inspection, the existing `/api/reset` deliberately stays unchanged (it resets to its normal two-player Standard fixture). Instead, seed an isolated preview save from `web-client`:

```sh
MAP_PLAYERS=3 node --input-type=module <<'JS'
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
const engine = createRequire(import.meta.url)('./.engine/server.js');
const count = Number(process.env.MAP_PLAYERS);
const state = await engine.init(count, [], { map: 'CommunityV1', civilization: 'Random' }, 'community-preview', {});
if (JSON.parse(state).options?.map !== 'CommunityV1') throw Error('Rebuild the merged engine');
writeFileSync(`.engine/community-preview-${count}p.json`, JSON.stringify({ state, revision: 0, messages: [], readAt: {}, activeScenario: null }));
JS
CLASH_PREVIEW_SAVE=.engine/community-preview-3p.json npm run dev
```

Open `http://127.0.0.1:8643/` (or `http://127.0.0.1:8643/?built` for the release bundle). Repeat with `MAP_PLAYERS=2` and `4`, changing the save filename accordingly. Use browser responsive mode for 390×844; verify both map views and the “How to play” layout disclosure. Stop/restart the dev server to switch saves. This leaves the normal persisted preview game untouched.

## Coordinated delivery only

**These commands publish immediately. Do not run them before the release coordinator approves the guide and source.** Publishing must be accompanied by the repository's required committed-source release-branch push and mirror delivery; merely creating the BGS page is not complete delivery.

```sh
# 1. Upload only the six named, content-hash-derived Clash preview assets.
npm run publish:map-previews -- --apply

# 2. Optionally inspect the final guide plan, now with actual verified image URLs.
npm run publish:map-guide -- --images=dist/community-maps/published-images.json

# 3. Publish the scoped guide, using the verified immutable image URLs.
npm run publish:map-guide -- --apply --images=dist/community-maps/published-images.json

# 4. Coordinator publishes the matching engine/viewer/setup through the normal
#    release flow (including its checks, version bump, commit, and release push).
```

The prose source intentionally retains `PENDING_LOCAL_PREVIEW_*` slots until rendering. They are **never** sent to BGS: guide publication refuses if any slot is unresolved. Real URLs are read from `published-images.json`, written only after every hosted image has passed verification. Keep that generated file through the guide step; a subsequent viewer build may clear `dist`. Build the viewer before generating previews if both share the same release directory.

## Safety and verification

- Authentication uses `BGS_ADMIN_TOKEN`, or `~/.bgs`, like the canonical publisher. Credentials, headers, and API error bodies are never logged. Redirects are rejected. No credential lookup occurs during dry run.
- Guide writes are hard-coded to `/api/admin/page/clash%3Aalternative-maps/en`, with only `{content, private: false}`. The title is derived from the first H1. No platform-wide page, other language, or discussion message is changed.
- The current page must be absent (404), or have the exact expected identity, heading, and `clash-community-map-guide:v1` marker. Unrecognized or private content is refused without an override. Existing content is re-read before the PUT to detect concurrent edits; the API does not provide an atomic compare-and-swap.
- Backups are created before writes, with restrictive permissions, under ignored `.engine/releases/community-map-guide/`. Nothing credentials-related is committed.
- Repeating the same guide publication is a no-op. Saved admin content and public status are checked after writing. The release coordinator must also check the public URL and image rendering after publication.
- Preview uploads use the confirmed boardgame asset API: `PUT /api/admin/gameinfo/clash/assets/<key>?name=...`, with raw PNG. They never replace a recognized existing key; unknown existing keys are refused. Other assets and metadata are untouched.
- These Playwright screenshots of original canonical-map SVG boards are board-overview schematics. They use BGS's documented public screenshot-image namespace, with immutable `screenshot-map-<standard|community>-<players>p-<PNG hash>` keys. Local SVG/PNG filenames and canonical geometry stay unchanged. Generic `map-*` assets are not public; do not reuse that private namespace, relabel as achievements, or change bucket policy/ACLs.
- Uploading a screenshot asset does not append it to Clash's explicit gallery. This publisher never calls the gallery endpoint; preserve the existing gallery and verify public metadata before/after publication.
- BGS transforms screenshot PNGs to WebP at quality 88 with 2400-pixel bounds; the generator remains below 1200 pixels and therefore needs no resize. Verification compares hosted type, dimensions, stored byte size, and the transformed-content hash in the returned immutable URL—not byte equality with the source PNG or a locally assumed codec output. Reused assets are verified again. No expiring community-image attachments are used. A failed public download (including HTTP 403) stops publication immediately; never bypass it.
- If a partial upload fails, rerunning safely reuses already verified matching assets. Unused older assets are not deleted by these tools.
