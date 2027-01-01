<script lang="ts">
  import { onMount } from 'svelte';
  import App from './App.svelte';
  import { Controller } from './controller';
  import { loadTutorialEngine } from './bridge';
  import { init } from '../.bridge/server.js';
  import { mountLocalization } from './localization';
  import './style.css';

  let prototype = $state(new URLSearchParams(location.search).get('layout') !== 'classic');
  let dark = $state(false);
  let ready = $state(false);
  let busy = $state(true);
  let error = $state('');
  let seat = $state<number | undefined>(1);
  let moves = $state(0);
  let activePlayer = $state(1);
  let controller = $state<Controller>();
  let engine: Awaited<ReturnType<typeof loadTutorialEngine>>;
  let game: any;
  let width = $state(0);

  async function refresh() {
    controller!.setPlayer(seat);
    await controller!.load(engine.stripSecret(JSON.stringify(game), seat));
    activePlayer = engine.currentPlayer(JSON.stringify(game));
  }
  async function move(raw: string) {
    try {
      game = JSON.parse(engine.tryMove(JSON.stringify(game), raw, seat!));
      moves++; error = ''; await refresh();
    } catch (reason) {
      error = String(reason);
      controller!.moveResult({ ok: false, error });
    }
  }
  async function reset() {
    busy = true; ready = false; error = ''; moves = 0;
    try {
      let raw = await init(2, [], { civilization: 'ChooseCivilization' }, 'desktop-planning-prototype', {});
      for (const civilization of ['Rome', 'Greece']) {
        raw = engine.tryMove(raw, JSON.stringify({ ChooseCivilization: civilization }), engine.currentPlayer(raw));
      }
      game = JSON.parse(raw);
      seat = engine.currentPlayer(raw);
      // A disposable starting snapshot with varied cards and affordable research.
      // Everything after setup is validated by the real engine; no BGS connection.
      const player = game.players[seat!];
      player.advances = ['Farming', 'Mining', 'Storage', 'Writing', 'Engineering', 'Tactics'];
      player.resources = { food: 7, wood: 7, ore: 7, ideas: 7, gold: 7, mood_tokens: 7, culture_tokens: 7 };
      player.resource_limit = { ...player.resources };
      player.action_cards = [1, 7, 9, 155];
      player.objective_cards = [1, 13, 19];
      player.wonder_cards = ['GreatMausoleum'];
      game.action_cards_left = game.action_cards_left.filter((id: number) => !player.action_cards.includes(id));
      game.objective_cards_left = game.objective_cards_left.filter((id: number) => !player.objective_cards.includes(id));
      game.wonders_left = game.wonders_left.filter((id: string) => id !== 'GreatMausoleum');
      game.incidents_left = game.incidents_left.filter((id: number) => id !== 55);
      for (const other of game.players.filter((p: any) => p.id !== seat)) {
        other.action_cards = other.action_cards?.filter((id: number) => !player.action_cards.includes(id));
        other.objective_cards = other.objective_cards?.filter((id: number) => !player.objective_cards.includes(id));
        other.wonder_cards = other.wonder_cards?.filter((id: string) => id !== 'GreatMausoleum');
      }
      createController();
      await refresh(); ready = true;
    } catch (reason) { error = String(reason); }
    finally { busy = false; }
  }
  async function switchSeat(value: string) {
    busy = true; ready = false;
    seat = value === 'spectator' ? undefined : Number(value);
    // A seat's filtered snapshot cannot be reinterpreted as another private seat.
    // Start a clean viewer, then load the newly filtered local state.
    try { createController(); error = ''; await refresh(); ready = true; }
    catch (reason) { error = String(reason); }
    finally { busy = false; }
  }
  function createController() {
    controller?.destroy();
    controller = new Controller({
      move(raw) { void move(raw); return true; },
      fetchState() { void refresh(); return true; },
      updatePreference(name, value) { controller!.setPreferences({ [name]: value }); return true; },
      openChat() { return false; }, undo() { return false; }, updateSetting() { return true; },
      openPlayer() { return true; }, hoverPlayer() { return true; }, leavePlayer() { return true; },
      openBoardgame() { return true; }, fetchLog() { return true; }, addLog() { return true; },
      replaceLog() { return true; }, setReplayInfo() { return true; },
    }, new URL('/', location.href), { predict: false });
    controller.setPreferences({ mapView: 'strategy', locale: 'en', sound: false, availableOnly: false, showHandTray: true });
    controller.patch({ dark });
  }
  onMount(() => {
    const localization = mountLocalization(document.body);
    let disposed = false;
    void (async () => {
      await localization.ready;
      engine = await loadTutorialEngine();
      if (!disposed) await reset();
    })().catch(reason => { error = String(reason); busy = false; });
    return () => { disposed = true; controller?.destroy(); localization.destroy(); };
  });
</script>

<svelte:window bind:innerWidth={width} />
<header class="prototype-tools" translate="no">
  <div class="prototype-title"><strong>Desktop planning lab</strong><span>Local only · no live game</span></div>
  <div class="prototype-controls">
    <div class="layout-toggle" role="group" aria-label="Preview layout">
      <button aria-pressed={!prototype} onclick={() => prototype = false}>Classic</button>
      <button aria-pressed={prototype} onclick={() => prototype = true}>Prototype</button>
    </div>
    <label>View as <select aria-label="View as" value={seat?.toString() ?? 'spectator'} disabled={busy} onchange={event => switchSeat(event.currentTarget.value)}>
      <option value="0">Rome{activePlayer === 0 ? ' · active' : ''}</option>
      <option value="1">Greece{activePlayer === 1 ? ' · active' : ''}</option>
      <option value="spectator">Spectator</option>
    </select></label>
    <button aria-pressed={dark} onclick={() => { dark = !dark; controller?.patch({ dark }); }}>{dark ? 'Light theme' : 'Dark theme'}</button>
    <button onclick={reset} disabled={busy}>Reset demo</button>
    <span class="move-count">Local moves: {moves}</span>
  </div>
</header>
<div class="prototype-note" translate="no">
  {#if prototype && width >= 1200}Original advance details, wider layout. Hover a card to preview it, click to pin, then use an explicit Play button.
  {:else if prototype}Compact viewport: the existing mobile/tablet UI is unchanged. Widen to 1200px for the desktop prototype.
  {:else}Classic layout for comparison. Switch back to Prototype without resetting the local game.{/if}
</div>
{#if error}<div class="prototype-error" role="alert">{error}<button onclick={() => error = ''}>Dismiss</button></div>{/if}
<div class="prototype-game">
  {#if ready && controller}<App {controller} desktopPlanning={prototype} />{:else}<p>Loading local game…</p>{/if}
</div>

<style>
  :global(html), :global(body), :global(#app) { margin: 0; width: 100%; height: 100%; overflow: hidden; }
  :global(#app) { display: flex; flex-direction: column; }
  .prototype-tools { color-scheme: dark; display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 8px 16px; background: #192e38; color: #eef4f7; font: 12px system-ui; flex: 0 0 auto; }
  .prototype-title { display: flex; gap: 12px; align-items: center; }.prototype-title span { color: #b7cbd4; font-size: 11px; }.prototype-controls { display: flex; align-items: center; gap: 12px; }
  .prototype-tools button, .prototype-tools select { color: inherit; background: #223f4c; border: 1px solid #6b8793; padding: 6px 9px; border-radius: 4px; font: inherit; cursor: pointer; }
  .prototype-tools button[aria-pressed='true'] { background: #e2edf0; color: #173a47; }.prototype-tools label { display: flex; align-items: center; gap: 5px; }.layout-toggle { display: flex; gap: 3px; }.move-count { font-size: 11px; font-variant-numeric: tabular-nums; color: #b7cbd4; }
  .prototype-note { padding: 5px 16px; background: #edf2f4; color: #425c68; font: 11px system-ui; border-bottom: 1px solid #cbd9df; flex: 0 0 auto; }
  .prototype-game { min-height: 0; flex: 1; position: relative; }.prototype-game :global(.game-shell) { height: 100%; min-height: 0; }
  .prototype-error { position: fixed; top: 85px; left: 16px; right: 16px; z-index: 10000; background: #732f25; color: white; padding: 12px; font: 13px system-ui; }.prototype-error button { margin-left: 12px; }
  @media (max-width: 900px) { .prototype-tools { flex-wrap: wrap; gap: 6px; padding: 6px 10px; }.prototype-title span, .move-count { display: none; }.prototype-controls { flex-wrap: wrap; gap: 6px; font-size: 11px; }.prototype-tools label { font-size: 0; }.prototype-tools select { font-size: 11px; }.prototype-note { font-size: 10px; padding: 4px 10px; } }
</style>
