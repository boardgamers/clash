<script lang="ts">
  import { Play, Pause, ChevronLeft, ChevronRight, History, RotateCcw, X } from 'lucide-svelte';
  import type { Controller } from './controller';
  import { frameDetails } from './playback';
  import ResourceText from './ResourceText.svelte';
  import EventExplanation from './EventExplanation.svelte';
  import BattlePlayback from './BattlePlayback.svelte';
  let { controller }: { controller: Controller } = $props();
  const session = $derived(controller.session);
  const playback = $derived($session.playback);
  const frame = $derived(playback?.frame);
  const details = $derived(
    frameDetails(
      $session.game?.board_history?.frames[
        playback?.steps
          ? playback.steps[playback.steps.indexOf(playback.index) - 1]
          : (playback?.index ?? 0) - 1
      ],
      frame ?? null,
      $session.game,
      $session.view?.advances,
      $session.view?.cardCatalog,
    ),
  );
  const progress = $derived(
    playback?.steps
      ? playback.steps.indexOf(playback.index)
      : (playback?.index ?? 0) - (playback?.start ?? 0),
  );
  const count = $derived(
    playback?.steps ? playback.steps.length - 1 : (playback?.end ?? 0) - (playback?.start ?? 0),
  );
  const atStart = $derived(!!playback && playback.index === playback.start);
  const atEnd = $derived(!!playback && playback.index >= playback.end);
  const recap = $derived(playback?.range !== 'all');
</script>

{#if playback && recap}
  <section class="playback-bar floating-panel" aria-label="Board replay">
    {#key playback.index}
      <div class="playback-content">
        <div class="playback-description" aria-live="polite">
          <strong
            ><History size={16} />{playback.range === 'journal' ? 'Replay' : 'Since your last turn'}
            {#if playback.end > playback.start}<span class="playback-progress"
                >{atStart ? 'Start' : `Action ${progress} of ${count}`}</span
              >{/if}
          </strong>
          <small
            >{#if atStart}Use Next to step through, or Play to watch.{:else}<ResourceText
                text={details.caption}
                compactResources
              />{/if}</small
          >
        </div>
        {#if $session.battles?.length}<BattlePlayback {controller} />{/if}
        {#if playback.events?.length}<div class="replay-event-explanations" aria-label="Event explanation">
            {#each playback.events as notice}<EventExplanation {notice} />{/each}
          </div>{/if}
      </div>
    {/key}
    <div class="playback-controls">
      {#if playback.end > playback.start}<div class="playback-transport">
          <button aria-label="Previous action" disabled={atStart} onclick={() => controller.stepPlayback(-1)}
            ><ChevronLeft size={16} />Back</button
          >
          <button
            class="playback-next"
            aria-label="Next action"
            disabled={atEnd}
            onclick={() => controller.stepPlayback(1)}>Next<ChevronRight size={16} /></button
          >
          {#if atEnd}
            <button aria-label="Replay these actions" onclick={() => controller.restartPlayback()}
              ><RotateCcw size={16} />Replay</button
            >
          {:else}
            <button
              aria-label={playback.playing ? 'Pause replay' : 'Play replay'}
              onclick={() => controller.togglePlayback()}
              >{#if playback.playing}<Pause size={16} />Pause{:else}<Play size={16} />Play{/if}</button
            >
          {/if}
        </div>{/if}
      {#if playback.range !== 'journal'}<label class="playback-preference" title="Remember this preference for future opponent recaps">
        <input
          type="checkbox"
          checked={$session.replayAutoplay}
          onchange={(event) => controller.setReplayAutoplay(event.currentTarget.checked)}
        />Autoplay on return
      </label>{/if}
      <button class="playback-exit" onclick={() => controller.endPlayback()}>
        {atEnd ? 'Back to game' : 'Skip'}<X size={15} />
      </button>
    </div>
  </section>
{/if}

{#if playback && !recap && playback.events?.length}
  <aside class="card-reveal" aria-label="Replay event explanation">
    {#each playback.events as notice}<EventExplanation {notice} />{/each}
  </aside>
{/if}

<style>
  .replay-event-explanations {
    min-width: 0;
    border-top: 1px solid var(--line);
    padding-top: 10px;
  }
</style>
