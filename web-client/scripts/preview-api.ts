import { createRequire } from 'node:module';
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Plugin } from 'vite';
import { createPreviewScenario, previewScenarios } from './preview-scenarios';
const require = createRequire(import.meta.url);
export function previewApi(): Plugin {
  return {
    name: 'clash-local-preview',
    configureServer(server) {
      const engine = require(fileURLToPath(new URL('../.engine/server.js', import.meta.url)));
      const save =
        process.env.CLASH_PREVIEW_SAVE ??
        fileURLToPath(new URL('../.engine/preview-state.json', import.meta.url));
      let state: string;
      let revision = 0;
      let activeScenario: string | null = null;
      let lastBotMove = '';
      let messages: any[] = [];
      let readAt: Record<string, number> = {};
      const persist = () => writeFileSync(save, JSON.stringify({ state, revision, messages, readAt, activeScenario }));
      const reset = async () => {
        activeScenario = null;
        lastBotMove = '';
        state = await engine.init(2, [], { civilization: 'Random' }, 'clash-preview-20260927', {});
        for (let i = 0; i < 2; i++)
          state = engine.setPlayerMetaData(state, i, { name: ['Leif', 'Aurelia'][i] });
        revision++;
        messages = [];
        readAt = {};
        persist();
      };
      const ready = (async () => {
        if (existsSync(save)) {
          const saved = JSON.parse(readFileSync(save, 'utf8'));
          state = saved.state;
          activeScenario = saved.activeScenario ?? null;
          revision = saved.revision;
          messages = saved.messages;
          readAt = saved.readAt ?? {};
          engine.webView(state, engine.currentPlayer(state));
        } else await reset();
      })();
      server.middlewares.use(async (req, res, next) => {
        const url = new URL(req.url ?? '/', 'http://127.0.0.1:8643');
        if (url.pathname.startsWith('/bundle/')) {
          const asset = url.pathname.slice(8);
          if (
            !/^[a-zA-Z0-9_-]+\.(?:js|wasm|json|woff2)$/.test(asset) &&
            !['engine/server.js', 'engine/server_bg.wasm'].includes(asset)
          ) {
            res.statusCode = 404;
            res.end();
            return;
          }
          try {
            res.setHeader(
              'content-type',
              asset.endsWith('.wasm')
                ? 'application/wasm'
                : asset.endsWith('.json')
                  ? 'application/json'
                  : asset.endsWith('.woff2')
                    ? 'font/woff2'
                    : 'text/javascript',
            );
            res.end(readFileSync(fileURLToPath(new URL('../dist/' + asset, import.meta.url))));
          } catch {
            res.statusCode = 404;
            res.end('Build the viewer first');
          }
          return;
        }
        if (!url.pathname.startsWith('/api/')) return next();
        try {
          await ready;
          res.setHeader('content-type', 'application/json');
          res.setHeader('cache-control', 'no-store');
          let body: any = {};
          if (req.method === 'POST') {
            if (req.headers.origin && req.headers.origin !== `http://${req.headers.host}`) {
              res.writeHead(403).end('{}');
              return;
            }
            let text = '';
            for await (const chunk of req) {
              text += chunk;
              if (text.length > 100000) throw Error('Request too large');
            }
            body = JSON.parse(text || '{}');
          }
          if (url.pathname === '/api/scenarios') {
            if (req.method !== 'POST') { res.end(JSON.stringify(previewScenarios)); return; }
            const scenario = await createPreviewScenario(engine, body.id);
            state = scenario.state;
            activeScenario = body.id;
            revision++;
            messages = []; readAt = {};
            persist();
            res.end(JSON.stringify({ seat: scenario.seat })); return;
          }
          if (url.pathname === '/api/reset' && req.method === 'POST') await reset();
          if (url.pathname === '/api/settings' && req.method === 'POST') {
            if (body.seat !== 0 && body.seat !== 1) throw Error('Choose a player.');
            if (!['skipRazeCity', 'keepGovernment'].includes(body.name) || typeof body.value !== 'boolean')
              throw Error('Invalid setting.');
            state = engine.setPlayerSettings(state, body.seat, { [body.name]: body.value });
            persist();
            res.end(JSON.stringify({ settings: engine.playerSettings(state, body.seat) }));
            return;
          }
          if (url.pathname === '/api/move' && req.method === 'POST') {
            if (body.revision !== revision) throw Error('The game changed. Please choose your action again.');
            const move = typeof body.move === 'string' ? body.move : JSON.stringify(body.move);
            const current = engine.currentPlayer(state);
            const active = Array.isArray(current) ? current.includes(body.seat) : current === body.seat;
            if (!Number.isInteger(body.seat) || (!active && !engine.canMoveOutOfTurn(state, move, body.seat)))
              throw Error('It is not your turn.');
            state = engine.tryMove(
              state,
              typeof body.move === 'string' ? body.move : JSON.stringify(body.move),
              body.seat,
            );
            revision++;
            persist();
          }
          if (url.pathname === '/api/bot-move' && req.method === 'POST') {
            if (!engine.ended(state)) {
              const current = engine.currentPlayer(state);
              const activeSeats = Array.isArray(current) ? current : [current];
              const target =
                Number.isInteger(body.seat) && activeSeats.includes(body.seat)
                  ? body.seat
                  : activeSeats[0];
              if (Number.isInteger(target)) {
                const beforeLen = engine.logLength(state);
                state = engine.moveAI(state, target);
                const slice = engine.logSlice(state, { start: beforeLen });
                const parsed = JSON.parse(state);
                const civ = parsed.players?.[target]?.civilization ?? `P${target + 1}`;
                const summary = slice?.entries?.map((e: { text?: string }) => e.text).filter(Boolean).join(' · ') ?? '';
                lastBotMove = summary ? `${civ}: ${summary}` : '';
                revision++;
                persist();
              }
            }
          }
          if (url.pathname === '/api/chat' && req.method === 'POST') {
            if (body.seat !== 0 && body.seat !== 1)
              throw Error('Spectators cannot send messages in this preview.');
            if (typeof body.text !== 'string' || !body.text.trim() || body.text.length > 5000)
              throw Error('Enter a message under 5000 characters.');
            const createdAt = new Date().toISOString();
            messages.push({
              _id: crypto.randomUUID().replaceAll('-', '').slice(0, 24),
              text: body.text.trim(),
              author: ['Leif', 'Aurelia'][body.seat],
              authorId: `preview-${body.seat}`,
              playerIndex: body.seat,
              createdAt,
              type: 'text',
            });
            persist();
          }
          if (url.pathname === '/api/read' && req.method === 'POST') {
            if (body.seat !== 0 && body.seat !== 1) throw Error('Unknown player');
            const message = messages.find((m) => m._id === body.messageId);
            if (message) readAt[body.seat] = Math.max(readAt[body.seat] ?? 0, Date.parse(message.createdAt));
            persist();
          }
          const active = engine.currentPlayer(state);
          const requested = url.searchParams.get('seat');
          const seat =
            requested === 'spectator' ? undefined : requested === '0' ? 0 : requested === '1' ? 1 : active;
          res.end(
            JSON.stringify({
              state: engine.stripSecret(state, seat),
              settings: seat === undefined ? null : engine.playerSettings(state, seat),
              seat,
              active,
              ended: engine.ended(state),
              lastBotMove,
              revision,
              activeScenario,
              messages,
              lastReadAt: readAt[String(seat)] ?? 0,
            }),
          );
        } catch (error) {
          res.statusCode = 400;
          res.end(JSON.stringify({ error: String(error) }));
        }
      });
    },
  };
}
