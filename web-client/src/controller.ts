import { ActionQueue } from './action-queue';
import { liveActionMessages } from './live-actions';
import { eventNotices, liveEventNotices } from './event-notices';
import { publicActions } from './replay-actions';
import {
  boardingCarrier,
  boardingPlan,
  expandShipSelectionWithCargo,
  seaTransportState,
} from './boarding';
import { activeInfluence, influenceOffers, influenceKey, influenceDestinationKey, influenceDestinations, influenceMapPick, influencePaymentMatches } from './influence';
import { defaultCity, type CollectionPotential } from './default-city';
import { nextCollectionSelection } from './collection-yield';
import { derived, get, writable } from 'svelte/store';
import { inspectionSession } from './inspection';
import { ChatController } from '@boardgamers/protocol/chat';
import type { ViewerCommands } from '@boardgamers/protocol/viewer';
import type { Bridge, Choice, Game, Move, RecruitSelection, Session, View, MapPick, Pile } from './types';
import { journal } from './model';
import { loadBridge } from './bridge';
import { readPreferences } from './preferences';
import { GameAudio, moveSound } from './audio';
import { CardDrawTracker } from './card-draws';
import { canMoveOnMap, moveOrigins, passengerLandings } from './map-actions';
import { movementBonus } from './movement-bonus';
import { activeCityAbility, groupAbilities } from './abilities';
import { recapStart, sinceLastTurn, journalReplayStart, frameAt, seekFrame, frameEffects } from './playback';
import { groupPlaybackFrames, playbackSteps } from './replay-actions';
import { battleCues, battleCursor, BATTLE_DURATION, type BattleCue } from './battle-playback';
import { contextualCards, type CardContext } from './contextual-cards';
import { culturalTakeoverKey } from './cultural-takeover';
import { recruitDiscardSelection, requiredRecruitDiscards } from './recruit-discards';
import { happinessTargets } from './happiness';
import { UndoPreview } from './undo-preview';
import { EMPTY_PLATFORM_UNDO, isPlatformUndoActive, mergePlatformUndo } from './platform-undo';
import { fingerprint, isTrap, predictMove, predictUndo } from './prediction';
import {
  calendarDecision,
  defaultDecisionSelection,
  researchDecision,
  mapDecisionOptions,
  mapDecisionIndex,
  toggleDecisionSelection,
} from './decision-controls';
const WAITING = 'Waiting for the game to confirm your action…';
export class Controller {
  readonly session = writable<Session>({
    platformUndo: EMPTY_PLATFORM_UNDO,
    decisionSelection: [],
    replacements: [],
    collectVariant: 'Collect',
    tilePanel: false,
    cityTab: 'build',
    collectionTile: null,
    moveTarget: null,
    selectedUnits: [],
    moveDestinations: [],
    moveDestination: null,
    cardsOpen: false,
    abilitiesOpen: false,
    seaRoutes: false,
    pirateSpawns: false,
    seaRouteStart: null,
    game: null,
    view: null,
    city: null,
    focus: null,
    mode: 'overview',
    selectedSettler: null,
    destination: null,
    explorationRotation: null,
    explorationPreview: null,
    recruits: {},
    recruitPreview: null,
    selection: [],
    preview: null,
    error: '',
    pending: false,
    tab: 'journal',
    activityOpen: false,
    help: false,
    objectivesOpen: false,
    wondersOpen: false,
    scorePlayer: null,
    cardDraws: [],
    dark: false,
    unread: 0,
    avatars: [],
    reducedMotion: false,
    colorBlind: false,
    sound: false,
    locale: 'en',
    selectedAdvance: null,
    toast: '',
    homeAtBottom: false,
    topDown: false,
    strategyMap: false,
    unitBadges: false,
    replayAutoplay: true,
    availableOnly: false,
    skipRazeCity: false,
    keepGovernment: false,
    platformChat: false,
  });
  readonly chat = new ChatController();
  readonly audio = new GameAudio();
  readonly panelSession = derived(this.session, inspectionSession);
  private cardDraws = new CardDrawTracker();
  private submittedMove: Move | null = null;
  private quotedActionPayment: Pile | null = null;
  private quotedInfluenceRangePayment: Pile | null = null;
  private influenceAttemptPending = false;
  private cardContinuation:
    | (Pick<
        Session,
        | 'mode'
        | 'city'
        | 'cityTab'
        | 'selection'
        | 'collectVariant'
        | 'ballcourts'
        | 'selectedAdvance'
        | 'happinessSteps'
        | 'happinessVariant'
        | 'happinessCity'
        | 'happinessLawgiver'
      > & { id: number })
    | null = null;
  /** The state currently shown and queried: the server's, or a local prediction on top of it. */
  private raw = '';
  /** The latest state received from the host. */
  private confirmedRaw = '';
  private localCalendar: { base: string; turn: number; incident: number } | null = null;
  private planningInfo: {key: string; base: string; projected: string; actions: Move[]; waiting: boolean; other: string; label: string; pendingPlayer: number} | null = null;
  private planningQueue: ActionQueue | null = null;
  // A local reminder, never a queued response: hidden terrain must only be
  // explored on the authoritative turn, after the other player's choice.
  private deferredExplorer: { seat: number; card: number; position: string; round: number; gameId: string; planKey: string; actions: string } | null = null;
  private confirmedPrint: string | null = null;
  /**
   * Moves awaiting the server, oldest first. Only the head has been sent; the
   * rest wait for its confirmation so the host always receives moves in order.
   * `print` is the predicted state's fingerprint, or null when the result
   * depends on information this seat does not have.
   */
  private outbox: {
    move: Move;
    print: string | null;
    announced: boolean;
    continuation?: { actionPayment?: Pile; influenceRangePayment?: Pile };
    responseDecision?: string;
  }[] = [];
  // Confirmed continuations only; closing the selector or receiving another
  // refresh must not reopen it. Predictions never populate this set.
  private resumedCulturalTakeovers = new Set<string>();
  private predictions: boolean;
  private moveAnnounced = false;
  private undoPreview = new UndoPreview();
  private playerSettings: Record<string, unknown> | null = null;
  private legacySkipRaze = false;
  private migratedSkipRaze = false;
  private keepCitiesRequest: { seat: number; raw: string } | null = null;
  private movePreviewSelection: string | null = null;
  private moveCache = new Map<string, Session['moveDestinations']>();
  private engine: Bridge | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private refreshTimer: ReturnType<typeof setTimeout> | undefined;
  private destroyed = false;
  private playbackTimer: ReturnType<typeof setTimeout> | undefined;
  private effectTimer: ReturnType<typeof setTimeout> | undefined;
  private liveActionQueue: string[] = [];
  private liveActionTimer: ReturnType<typeof setTimeout> | undefined;
  private battleSoundTimers: ReturnType<typeof setTimeout>[] = [];
  private battleTimer: ReturnType<typeof setTimeout> | undefined;
  private chatOff: () => void;
  private hostUnread: number | undefined;
  constructor(
    readonly commands: ViewerCommands<string> & { clearReplayInfo?: () => void },
    readonly assetBase: URL,
    options: { predict?: boolean } = {},
  ) {
    this.predictions = options.predict ?? true;
    // BGS supplies the authoritative total across All + Team channels. Protocol
    // 0.11 omits it from snapshots; an older host may omit it altogether.
    const setChatState = this.chat.setState.bind(this.chat);
    this.chat.setState = (state) => {
      this.hostUnread = (state as typeof state & { unread?: number }).unread;
      setChatState(state);
    };
    this.chat.setOpen(false);
    this.chatOff = this.chat.subscribe((snapshot) =>
      this.patch({
        unread: (snapshot as typeof snapshot & { unread?: number }).unread
          ?? this.hostUnread ?? snapshot.unreadIds.length,
      }),
    );
  }
  patch(patch: Partial<Session>) {
    this.session.update((s) => {
      const next = { ...s, ...patch };
      if (next.mode !== 'port') next.portPlacement = undefined;
      if (next.inspection && (next.inspection.subject !== (next.seat ?? next.view?.activePlayer)
        || next.view?.civilizationDraft || next.view?.canPlay
        || next.cardsOpen || next.scorePlayer !== null
        || (next.mode === 'overview' && !next.abilitiesOpen)
        || !next.view?.publicInspection?.some(p => p.subject === next.inspection!.subject))) {
        next.inspection = null;
      }
      if ('scorePlayer' in patch && patch.scorePlayer !== s.scorePlayer) {
        next.scoreTab = patch.scoreTab ?? 'score';
        next.scoreObjective = patch.scoreObjective ?? null;
      }
      if (!next.abilitiesOpen || next.mode !== 'overview') {
        next.abilityChoice = null;
        next.abilityCity = null;
        next.influenceMode = false;
      }
      if (!next.influenceMode) {
        next.influencePosition = null;
        next.influenceTarget = null;
        next.influenceOrigin = null;
      }
      return next;
    });
  }
  setPlatformUndo(available: boolean, expiresAt?: number | null) {
    const current = get(this.session).platformUndo;
    this.patch({ platformUndo: mergePlatformUndo(current, available, expiresAt) });
  }
  requestPlatformUndo() {
    const s = get(this.session);
    if (
      s.seat === undefined ||
      s.inspection ||
      s.playback ||
      s.pending ||
      s.analysis ||
      this.planningInfo ||
      s.view?.canUndo ||
      !isPlatformUndoActive(s.platformUndo)
    )
      return;
    this.patch({ pending: true, error: '' });
    this.submittedMove = 'Undo';
    if (!this.commands.undo()) {
      this.submittedMove = null;
      this.patch({ pending: false, error: 'The action could not be sent. Please try again.' });
      return;
    }
    clearTimeout(this.refreshTimer);
    this.refreshTimer = setTimeout(() => {
      this.commands.fetchState();
      if (get(this.session).pending) this.patch({ error: WAITING });
    }, 8000);
  }
  setPreferences(preferences: Record<string, unknown>) {
    const old = get(this.session);
    this.legacySkipRaze = preferences.skipRazeCity === true;
    const next = readPreferences(preferences);
    this.audio.setEnabled(next.sound);
    this.patch(next);
    if (next.analysis) this.endPlayback();
    else if (!next.replayAutoplay && old.playback?.range === 'catch-up' && old.playback.playing) {
      const playback = get(this.session).playback!;
      clearTimeout(this.playbackTimer);
      this.patch({
        playback: { ...playback, playing: false },
      });
    }
    this.migrateRazeSetting();
  }
  setSettings(settings: Record<string, unknown> | null) {
    this.playerSettings = settings;
    this.patch({ skipRazeCity: settings?.skipRazeCity === true, keepGovernment: settings?.keepGovernment === true });
    const request = this.keepCitiesRequest;
    this.keepCitiesRequest = null;
    const s = get(this.session);
    // Only the explicit "Keep all cities" checkbox also answers a current
    // decision. Receiving saved settings must never submit a background move.
    if (
      settings?.skipRazeCity === true &&
      request &&
      request.seat === s.seat &&
      request.raw === this.raw &&
      !s.analysis &&
      !s.playback &&
      !s.pending &&
      s.view?.activePlayer === s.seat &&
      s.view.decision?.name === 'Raze city' &&
      s.view.decision.endOfAge &&
      s.view.decision.min === 0
    ) {
      try {
        const { action } = this.query<{ action: Move }>({ kind: 'decision', values: [], payments: [] });
        this.submit(action);
      } catch {
        /* The regular Skip button remains available. */
      }
    }
    this.migrateRazeSetting();
  }
  private migrateRazeSetting() {
    const s = get(this.session);
    if (
      !this.legacySkipRaze ||
      this.migratedSkipRaze ||
      !this.playerSettings ||
      this.playerSettings.skipRazeCity !== undefined ||
      s.game?.players.find((p) => p.id === s.seat)?.settings?.skipRazeCity !== undefined ||
      s.analysis ||
      s.seat === undefined ||
      !s.game ||
      !s.view
    )
      return;
    // One-time migration from the old account preference, once this player's
    // saved game settings arrive. An explicit false always wins.
    this.migratedSkipRaze = true;
    this.commands.updateSetting('skipRazeCity', true);
  }
  setKeepGovernment(enabled: boolean) {
    const s = get(this.session);
    if (s.analysis || s.playback || s.pending || s.seat === undefined) return;
    if (!this.commands.updateSetting('keepGovernment', enabled)) this.patch({error: 'Could not save the government setting. Please try again.'});
  }
  setSkipRazeCity(enabled: boolean) {
    const s = get(this.session);
    if (s.analysis || s.playback || s.pending || s.seat === undefined) return;
    this.keepCitiesRequest = enabled ? { seat: s.seat, raw: this.raw } : null;
    if (!this.commands.updateSetting('skipRazeCity', enabled)) {
      this.keepCitiesRequest = null;
      this.patch({ error: 'Could not save the city setting. Please try again.' });
    }
  }
  setReplayAutoplay(enabled: boolean) {
    this.patch({ replayAutoplay: enabled });
    const playback = get(this.session).playback;
    if (!enabled && playback?.range === 'catch-up') {
      clearTimeout(this.playbackTimer);
      this.patch({ playback: { ...playback, playing: false } });
    }
    this.commands.updatePreference('replayAutoplay', enabled);
  }
  setAvailableOnly(enabled: boolean) {
    this.patch({ availableOnly: enabled });
    this.commands.updatePreference('availableOnly', enabled);
  }
  toggleMapView() {
    const strategyMap = !get(this.session).strategyMap;
    this.patch({ topDown: strategyMap, strategyMap });
    this.commands.updatePreference('mapView', strategyMap ? 'strategy' : '3d');
  }
  setGlobalPreference(name: 'sound' | 'colorBlind', enabled: boolean) {
    if (!this.commands.updatePreference(name, enabled)) return;
    if (name === 'sound') this.audio.setEnabled(enabled);
    this.patch({ [name]: enabled });
  }
  handleError(error: unknown) {
    clearTimeout(this.refreshTimer);
    // A rejected move invalidates its prediction and every move queued behind it.
    this.outbox = [];
    this.showConfirmed();
    this.keepCitiesRequest = null;
    this.cardContinuation = null;
    this.submittedMove = null;
    this.quotedActionPayment = null;
    this.quotedInfluenceRangePayment = null;
    this.influenceAttemptPending = false;
    this.audio.play('error');
    this.patch({ error: String(error), pending: false, automaticPayment: false });
  }
  /** The host's verdict on a sent move. A rejection withdraws its prediction at once. */
  moveResult({ move, ok, error }: { move?: unknown; ok: boolean; error?: string }) {
    const head = this.outbox[0];
    if (ok || !head || (typeof move === 'string' && move !== JSON.stringify(head.move))) return;
    this.handleError(error || 'The action could not be sent. Please try again.');
  }
  async load(raw: unknown) {
    if (typeof raw !== 'string') throw new Error('Clash expects a serialized game state.');
    if (!this.engine) {
      this.engine = await loadBridge();
    }
    if (this.destroyed) return;
    const old = get(this.session);
    // The platform can resend an unchanged snapshot after seat metadata or a reconnect.
    // It is not an acknowledgement of a pending move and must preserve local selections.
    if (raw === this.confirmedRaw && old.view) return;
    if (this.outbox.length && this.reconcile(raw)) {
      this.resumeCulturalTakeover();
      return;
    }
    clearTimeout(this.refreshTimer);
    this.confirmedRaw = raw;
    this.confirmedPrint = null;
    this.apply(raw);
    this.resumeCulturalTakeover();
  }
  /** Open the existing picker, never execute, pay for, or roll an influence. */
  private resumeCulturalTakeover() {
    const s = get(this.session);
    if (this.outbox.length || this.raw !== this.confirmedRaw || s.pending || s.analysis ||
      s.playback || s.inspection || !s.view?.canPlay || s.seat !== s.view.activePlayer ||
      s.game?.events?.length || s.view.decision || s.view.choiceDecision ||
      s.view.objectiveDecision || s.view.explorationDecision || !s.view.influence?.length) return;
    const key = culturalTakeoverKey(s.game, s.seat);
    if (!key || this.resumedCulturalTakeovers.has(key)) return;
    this.resumedCulturalTakeovers.add(key);
    this.chooseInfluence();
  }
  private confirmedFingerprint() {
    return (this.confirmedPrint ??= fingerprint(this.confirmedRaw));
  }
  /** Matches a host state against the predicted moves. Returns true when it was handled. */
  private reconcile(raw: string) {
    const print = fingerprint(raw);
    // A resend of the state before the move (hidden piles are reshuffled per send).
    if (print === this.confirmedFingerprint()) return true;
    const head = this.outbox[0],
      base = this.confirmedRaw;
    this.confirmedRaw = raw;
    this.confirmedPrint = print;
    clearTimeout(this.refreshTimer);
    if (head.print === print) {
      // Exactly as predicted: nothing visible changes, nothing replays.
      this.outbox.shift();
      if (this.outbox.length) this.sendHead();
      else {
        // A predicted capture can already be showing the planning board while
        // the confirmed game still waits for the defender's replacement settler.
        // Keep queries on that same projection after acknowledging the capture.
        if (this.localCalendar) {
          // A private local prompt is not in the outbox. Confirm its underlying
          // move without replacing the displayed prompt or its query state.
          this.localCalendar.base = raw;
        } else {
          this.raw = this.planningInfo && !this.planningInfo.waiting
            ? this.planningInfo.projected
            : raw;
        }
        this.markSeen();
        if (get(this.session).error === WAITING) this.patch({ error: '' });
      }
      return true;
    }
    if (head.print === null) {
      // The awaited result of a move that could not be predicted.
      this.outbox = [];
      this.submittedMove = head.move;
      this.moveAnnounced = head.announced;
      this.restoreContinuation(head.continuation);
      this.apply(raw, { continuing: !!head.continuation });
      return true;
    }
    // The server disagrees with the prediction (or another player moved first).
    // Rewind to the last confirmed position quietly, then show the server's state
    // as a regular update so new draws, battles and recap effects are reported.
    const tail = this.outbox.slice(1);
    this.outbox = [];
    if (this.raw !== base) this.apply(base, { quiet: true });
    this.restoreContinuation(head.continuation);
    this.apply(raw, { continuing: !!head.continuation });
    // If the user already answered a pending prompt (e.g. Metallurgy) while an
    // earlier move was in flight and the authoritative state still presents the
    // exact same prompt for the same player, re-submit their Response cleanly
    // instead of dropping it and reopening the popup.
    const recovered =
      this.outbox.length === 1 &&
      tail[0] &&
      JSON.stringify(tail[0].move) === JSON.stringify(this.outbox[0].move)
        ? tail[1]
        : this.outbox.length === 0
          ? tail[0]
          : undefined;
    const after = get(this.session);
    if (
      recovered?.responseDecision &&
      !after.error &&
      recovered.responseDecision === this.pendingDecisionKey(after.view, after.seat) &&
      this.canSubmitRecoveredResponse(recovered.move, after)
    ) {
      this.submit(recovered.move);
    }
    if (!get(this.session).automaticPayment && !this.outbox.length) this.notify('Game updated.');
    return true;
  }
  private pendingDecisionKey(view: View | null | undefined, seat: number | undefined): string | undefined {
    if (seat === undefined || !view || !(view.activePlayers ?? [view.activePlayer]).includes(seat))
      return undefined;
    if (view.choiceDecision) {
      return JSON.stringify({
        kind: 'choice',
        seat,
        name: view.choiceDecision.name,
        binary: !!view.choiceDecision.binary,
        choices: view.choiceDecision.choices.map((c) => ({ name: c.name, action: c.action })),
      });
    }
    if (view.decision) {
      return JSON.stringify({
        kind: 'decision',
        seat,
        name: view.decision.name,
        origin: view.decision.origin ?? null,
        reward: !!view.decision.reward,
        min: view.decision.min ?? null,
        max: view.decision.max ?? null,
        options: view.decision.options.map((o) => ({ value: o.value, name: o.name })),
        fields: view.decision.fields.map((f) => ({
          name: f.name,
          optional: !!f.optional,
          choices: f.choices ?? null,
        })),
      });
    }
    if (view.objectiveDecision) {
      return JSON.stringify({
        kind: 'objective',
        seat,
        name: view.objectiveDecision.name,
        cards: view.objectiveDecision.cards.map((c) => c.id),
        skip: view.objectiveDecision.skip,
      });
    }
    if (view.explorationDecision) {
      return JSON.stringify({
        kind: 'exploration',
        seat,
        start: view.explorationDecision.start,
        destination: view.explorationDecision.destination,
        choices: view.explorationDecision.choices.map((c) => ({ rotation: c.rotation, action: c.action })),
      });
    }
    return undefined;
  }
  private canSubmitRecoveredResponse(move: Move, s: Session): boolean {
    if (s.pending || s.playback || s.analysis || s.seat === undefined) return false;
    if (!this.engine?.tryMove || !this.raw) return true;
    try {
      this.engine.tryMove(this.raw, JSON.stringify(move), s.seat);
      return true;
    } catch {
      return false;
    }
  }
  private restoreContinuation(continuation?: {
    actionPayment?: Pile;
    influenceRangePayment?: Pile;
  }) {
    if (!continuation) return;
    this.quotedActionPayment = continuation.actionPayment ? { ...continuation.actionPayment } : null;
    this.quotedInfluenceRangePayment = continuation.influenceRangePayment
      ? { ...continuation.influenceRangePayment }
      : null;
  }
  private apply(
    raw: string,
    { predicted = false, quiet = false, local = false, continuing = false } = {},
  ) {
    if (!this.engine) return;
    this.localCalendar = null;
    if (quiet) {
      // Withdrawn moves must not continue with their quoted payments or card flows.
      this.quotedActionPayment = null;
      this.quotedInfluenceRangePayment = null;
      this.cardContinuation = null;
    }
    const old = get(this.session);
    const failedPlan=(JSON.parse(raw) as {action_plan?: {key: string; actions: Move[]; error: string}}).action_plan;
    const queuedFailure=failedPlan?.error;
    this.patch({failedPlan:queuedFailure ? failedPlan : undefined});
    this.planningInfo = old.seat !== undefined && !old.playback && this.engine.webPlanning
      ? JSON.parse(this.engine.webPlanning(raw, old.seat)) : null;
    this.planningQueue = null;
    if (this.planningInfo && old.seat !== undefined && this.engine.tryMove && this.engine.stripSecret && this.engine.currentPlayer) {
      const info=this.planningInfo;
      const queue=new ActionQueue({tryMove:this.engine.tryMove,stripSecret:this.engine.stripSecret,currentPlayer:this.engine.currentPlayer},old.seat,info.base);
      for(const action of info.actions) { const added=queue.append(action); if(!added.ok) break; }
      this.planningQueue=queue;
      this.patch({planning:{queued:queue.count,ended:queue.ended,waiting:info.waiting,other:info.other,label:info.label,pendingPlayer:info.pendingPlayer}});
      if(!info.waiting) raw=info.projected;
    } else this.patch({planning:undefined});
    const game = JSON.parse(raw) as Game;
    if (game.board_history) game.board_history = { id: game.board_history.id, frames: groupPlaybackFrames(game) };
    const changed = raw !== this.raw;
    this.raw = raw;
    this.moveCache.clear();
    const view = JSON.parse(this.engine.webView(raw, old.seat)) as View;
    if (!local) this.undoPreview.remember(raw, game, view, old.seat);
    if (view.influenceContext) this.influenceAttemptPending = true;
    const awaitContinuation = old.pending || continuing;
    const quotedPayment = this.quotedActionPayment;
    this.quotedActionPayment = null;
    let automaticPayment: Move | null = null;
    const decision = view.decision;
    const field = decision?.fields[0];
    // Continue only the exact fee already accepted on the initiating button.
    // Optional purchases, different prices and alternative payments stay visible.
    if (
      awaitContinuation &&
      changed &&
      quotedPayment &&
      old.seat === view.activePlayer &&
      decision?.name === 'Pay for action' &&
      !decision.reward &&
      !decision.options.length &&
      decision.fields.length === 1 &&
      !field!.optional &&
      field!.choices?.length === 1
    ) {
      const payment = field!.choices[0];
      const resources = new Set([...Object.keys(payment), ...Object.keys(quotedPayment)]);
      if (
        [...resources].every((r) => (payment[r as keyof Pile] ?? 0) === (quotedPayment[r as keyof Pile] ?? 0))
      ) {
        try {
          automaticPayment = this.query<{ action: Move }>({
            kind: 'decision',
            values: [],
            payments: [payment],
          }).action;
        } catch {
          /* Keep the payment controls if the engine rejects the continuation. */
        }
      }
    }
    if (
      awaitContinuation &&
      changed &&
      old.seat === view.activePlayer &&
      influencePaymentMatches(view, this.quotedInfluenceRangePayment)
    ) {
      try {
        automaticPayment = this.query<{ action: Move }>({
          kind: 'decision',
          values: [],
          payments: [this.quotedInfluenceRangePayment],
        }).action;
      } catch {
        /* Keep the range controls when a quote is rejected. */
      }
      this.quotedInfluenceRangePayment = null;
    } else if (old.seat !== view.activePlayer || view.influenceContext?.stage !== 'payment') {
      this.quotedInfluenceRangePayment = null;
    }

    const researchChoice = researchDecision(view);
    const newDecision = changed || JSON.stringify(view.decision) !== JSON.stringify(old.view?.decision);
    // Marking/swapping cards is a server-acknowledged trade, not playing a card.
    // Keep its hand dialog open so the new mark or received card is immediately visible.
    const tradeSubmitted = typeof this.submittedMove === 'object' && this.submittedMove !== null && 'Trade' in this.submittedMove;
    const intent = this.deferredExplorer;
    let deferredIndex = -1;
    let explorerNotice = '';
    if (intent) {
      const sameGame = old.seat === intent.seat && game.board_history?.id === intent.gameId && game.round === intent.round;
      const samePlan = this.planningInfo?.key === intent.planKey &&
        JSON.stringify(this.planningInfo.actions) === intent.actions;
      if (!sameGame || (this.planningInfo && !samePlan)) {
        this.deferredExplorer = null;
      } else if (!this.planningInfo && view.activePlayer === intent.seat &&
        (!game.events?.length || game.events[0].player === intent.seat)) {
        // An off-turn snapshot between the plan and this card's authoritative
        // prompt is harmless. Once our seat has a prompt, only this pending
        // ActionCard event can consume the reminder (not a later same-round card).
        const eventType = game.events?.[0]?.event_type;
        const pendingCard = eventType && typeof eventType === 'object' &&
          (eventType.ActionCard as { id?: number } | undefined)?.id === intent.card;
        const exactPrompt = pendingCard && view.decision?.name === 'Explorer' &&
          view.decision.description === 'Choose a region to explore' &&
          view.decision.origin?.CivilCard === intent.card;
        if (exactPrompt) {
          deferredIndex = view.decision!.options.findIndex((o) => o.position === intent.position);
          if (deferredIndex < 0) explorerNotice = 'Your saved Explorer region is no longer available. Review the current choice before continuing.';
        } else if (pendingCard && view.decision?.origin?.CivilCard === intent.card) {
          explorerNotice = 'Your saved Explorer region is no longer available. Review the current choice before continuing.';
        }
        this.deferredExplorer = null;
      }
    }
    const drawn = this.cardDraws.update(old.seat, game, view);
    const notices = quiet ? [] : liveEventNotices(old.game, game, view);
    const sameGame =
      !!old.game &&
      (!old.game.board_history?.id || old.game.board_history?.id === game.board_history?.id);
    const rewound = sameGame && battleCursor(game) < battleCursor(old.game!);
    const bonus = movementBonus(game);
    const bonusGranted =
      !!old.game &&
      old.seat === view.activePlayer &&
      this.submittedMove !== 'Undo' &&
      !rewound &&
      bonus &&
      bonus.key !== movementBonus(old.game)?.key;
    const city = view.cities.some((c) => c.position === old.city)
      ? old.city
      : (view.cities[0]?.position ?? null);
    const movementEnded = !!old.view?.stopMovement && !view.stopMovement;
    const turnChanged =
      !!old.game &&
      (old.game.current_player_index !== game.current_player_index ||
        old.game.round !== game.round ||
        old.game.age !== game.age);
    const resetMovement = movementEnded || turnChanged || (!view.canPlay && !view.stopMovement);
    // Keep the dialog open only when another free-advance slot can be edited.
    // Saving the single slot in regular games should dismiss it like other choices.
    const keepEarlyResearch = old.mode === 'research' && !turnChanged &&
      typeof this.submittedMove === 'object' && this.submittedMove !== null &&
      'QueueChoice' in this.submittedMove &&
      (view.earlyChoices?.filter((offer) => offer.key.endsWith('/advance')).length ?? 0) > 1;
    const ability = groupAbilities(view.specialActions).find((group) => group.key === old.abilityChoice);
    const influenceTarget = view.influence?.find((offer) => influenceKey(offer) === old.influenceTarget);
    this.patch({
      influenceTarget: influenceTarget ? old.influenceTarget : null,
      influencePosition: view.influence?.some((offer) => offer.position === old.influencePosition)
        ? old.influencePosition
        : null,
      influenceOrigin: influenceTarget?.origins?.some((o) => o.position === old.influenceOrigin)
        ? old.influenceOrigin
        : null,
      abilityChoice: ability?.key ?? null,
      abilityCity: ability?.offers.some((offer) => offer.position === old.abilityCity)
        ? old.abilityCity
        : null,
      game,
      view,
      decisionSelection:
        deferredIndex >= 0
          ? [deferredIndex]
          : newDecision
            ? defaultDecisionSelection(view.decision)
            : old.decisionSelection,
      decisionPosition: deferredIndex >= 0 ? intent!.position : newDecision ? null : old.decisionPosition,
      selectedAdvance: newDecision && researchChoice ? null : old.selectedAdvance,
      tilePanel: old.pending || changed ? false : old.tilePanel,
      collectionTile: null,
      disembarkCarriers: undefined,
      landingTargets: [],
      unitPosition: resetMovement ? null : old.unitPosition,
      movingCity: resetMovement ? null : old.movingCity,
      seaRouteStart: game.map.tiles.some(([p, t]) => p === old.seaRouteStart && t === 'Water')
        ? old.seaRouteStart
        : null,
      city,
      focus: old.focus ?? city,
      pending: false,
      automaticPayment: !!automaticPayment,
      error: queuedFailure ? `Queued actions stopped: ${queuedFailure}` : explorerNotice,
      selection: [],
      preview: null,
      recruits: {},
      ballcourts: false,
      draftCard: false,
      attackPirates: false,
      recruitPreview: null,
      replacements: [],
      happinessSteps: {},
      happinessCity: null,
      happinessVariant: 0,
      happinessLawgiver: null,
      collectVariant: view.collectActions?.[0]?.value ?? 'Collect',
      destination: null,
      explorationRotation: view.explorationDecision?.choices[0]?.rotation ?? null,
      explorationPreview: null,
      selectedSettler: view.settlers.some((u) => u.id === old.selectedSettler)
        ? old.selectedSettler
        : (view.settlers[0]?.id ?? null),
      mode: keepEarlyResearch ? 'research' : researchChoice
        ? newDecision || !researchDecision(old.view)
          ? 'research'
          : old.mode
        : view.stopMovement
          ? 'settlers'
          : old.pending ||
              movementEnded ||
              turnChanged ||
              (old.mode === 'settlers' && resetMovement) ||
              (old.mode === 'port' && changed) ||
              view.decision ||
              view.objectiveDecision ||
              view.choiceDecision ||
              view.explorationDecision
            ? 'overview'
            : old.mode,
      objectivesOpen:
        view.decision || view.objectiveDecision || view.choiceDecision || view.explorationDecision
          ? false
          : old.objectivesOpen,
      cardsOpen: (old.pending && !tradeSubmitted) || view.decision ? false : old.cardsOpen,
      wondersOpen: (old.pending && !tradeSubmitted) || view.decision ? false : old.wondersOpen,
      abilitiesOpen:
        old.pending ||
        view.decision ||
        (!view.specialActions?.length && !view.unavailableSpecialActions?.length && !view.influence?.length)
          ? false
          : old.abilitiesOpen,
      eventNotices: quiet ? [] : [...(old.eventNotices ?? []).filter(n => n.cursor <= publicActions(game).length), ...notices],
      cardDraws: [...old.cardDraws, ...drawn].filter((draw) =>
        draw.kind === 'wonder'
          ? view.wonderCards.some((card) => card.id === draw.card.id)
          : draw.kind === 'action'
            ? view.actionCards?.some((card) => card.id === draw.card.id)
            : view.objectiveCards.some((card) => card.id === draw.card.id),
      ),
    });
    const continuation = this.cardContinuation;
    if (continuation && !view.actionCards?.some((card) => card.id === continuation.id)) {
      this.cardContinuation = null;
      if (
        old.pending &&
        view.canPlay &&
        old.seat === view.activePlayer &&
        !view.decision &&
        !view.choiceDecision &&
        !view.objectiveDecision &&
        !view.explorationDecision
      ) {
        const { id: _, ...resume } = continuation;
        this.patch({ ...resume, city, cardsOpen: false });
        if (resume.mode === 'collect') {
          const variant =
            view.collectActions?.find(
              (offer) => JSON.stringify(offer.value) === JSON.stringify(resume.collectVariant),
            )?.value ?? view.collectActions?.[0]?.value;
          if (variant) this.switchCollectVariant(variant);
        }
      }
    }
    if (!local) this.commands.replaceLog(journal(game, view).map((entry) => entry.text));
    if (view.decision || view.objectiveDecision || view.choiceDecision || view.explorationDecision)
      this.closeActivity();
    const recruitedMover = bonusGranted
      ? view.units?.find(
          (u) =>
            !old.view?.units?.some((previous) => previous.id === u.id) &&
            this.movementDestinations([u.id]).length,
        )
      : undefined;
    this.selectUnits(
      recruitedMover
        ? [recruitedMover.id]
        : resetMovement
          ? []
          : old.selectedUnits.filter((id) => view.units?.some((u) => u.id === id)),
    );
    if (view.stopMovement && !get(this.session).moveDestinations.length) {
      const currentPos = get(this.session).unitPosition;
      const movable = (unit: NonNullable<View['units']>[number]) =>
        this.movementDestinations([unit.id]).length > 0;
      const next =
        view.units?.find((u) => u.position === currentPos && u.carrier === null && movable(u)) ??
        view.units?.find((u) => u.position === currentPos && movable(u)) ??
        view.units?.find((u) => u.carrier === null && movable(u)) ??
        view.units?.find(movable);
      if (next) this.focusUnitPosition(next.position, next.id);
    }
    if (quiet) {
      // Effects of a withdrawn prediction must not linger on the board.
      this.dismissEffects(true);
      this.showBattles([]);
    }
    const announced = this.moveAnnounced;
    this.moveAnnounced = false;
    if (quiet) {
      /* Rewinding a prediction: the confirmed state was already announced. */
    } else if (bonusGranted) {
      this.audio.play('research');
      this.notify(`${bonus.source} · ${bonus.label}`);
    } else if (drawn.length) {
      this.audio.play('draw');
    } else if (old.pending && changed && !automaticPayment && !announced) {
      this.audio.play(moveSound(this.submittedMove));
      if (!this.influenceAttemptPending) this.notify('Game updated.');
    }
    if (!quiet && this.influenceAttemptPending && changed && !automaticPayment && !game.events?.length) {
      this.notify(
        game.successful_cultural_influence ? 'Cultural influence succeeded' : 'Cultural influence failed',
      );
      this.influenceAttemptPending = false;
    }
    this.submittedMove = null;
    if (!local) {
      this.afterPlaybackLoad(old, game, !predicted);
      this.migrateRazeSetting();
    }
    if (automaticPayment) this.submit(automaticPayment);
  }
  private seenKey() {
    const s = get(this.session);
    return s.game?.board_history && s.seat !== undefined
      ? `clash:board-seen:${s.game.board_history.id}:${s.seat}`
      : null;
  }
  private markSeen(cursor?: number, clamp = false) {
    const s = get(this.session),
      key = this.seenKey();
    if (!key || s.analysis) return;
    const target =
      cursor ?? s.game?.board_history?.frames.at(-1)?.cursor ?? (s.game ? battleCursor(s.game) : 0);
    try {
      const previous = Number(localStorage.getItem(key)) || 0;
      if (clamp) {
        if (previous > target) localStorage.setItem(key, String(target));
      } else {
        localStorage.setItem(key, String(Math.max(previous, target)));
      }
    } catch {}
  }
  private afterPlaybackLoad(old: Session, game: Game, confirmed = true) {
    const s = get(this.session),
      frames = game.board_history?.frames ?? [];
    if (game.state === 'Finished' && s.playback?.automatic) {
      this.endPlayback();
      if (confirmed) this.markSeen();
      return;
    }
    if (s.analysis) return;
    const sameGame =
      !!old.game &&
      (!old.game.board_history?.id || old.game.board_history?.id === game.board_history?.id);
    const before = old.game ? battleCursor(old.game) : null;
    const after = battleCursor(game);
    const rewound = sameGame && before !== null && after < before;
    if (rewound) {
      this.dismissEffects(true);
      this.showBattles([]);
      if (s.playback) this.endPlayback(false);
      clearTimeout(this.liveActionTimer);
      this.liveActionTimer = undefined;
      this.liveActionQueue = [];
      this.patch({ liveAction: undefined });
      if (confirmed) this.markSeen(after, true);
      return;
    }
    if (!frames.length) {
      if (s.playback) this.endPlayback(false);
      if (confirmed) this.markSeen(after, true);
      return;
    }
    if (s.playback) {
      if (old.game?.board_history?.id !== game.board_history?.id) this.endPlayback();
      else {
        const index = frameAt(frames, s.playback.frame?.cursor ?? 0);
        if (frames[index]?.cursor !== s.playback.frame?.cursor) this.showBattles([]);
        const previous = old.game?.board_history?.frames ?? [];
        const start = frameAt(frames, previous[s.playback.start]?.cursor ?? frames[0].cursor);
        const end =
          s.playback.range === 'all' || s.playback.range === 'journal'
            ? frames.length - 1
            : frameAt(frames, previous[s.playback.end]?.cursor ?? frames.at(-1)!.cursor);
        const steps =
          s.playback.range === 'all' || s.playback.range === 'journal'
            ? Array.from({ length: end - start + 1 }, (_, i) => start + i)
            : playbackSteps(game, start, end);
        const visibleIndex = steps.filter((step) => step <= index).at(-1) ?? start;
        this.patch({
          playback: {
            ...s.playback,
            steps,
            index: visibleIndex,
            start,
            end: steps.at(-1)!,
            frame: frames[visibleIndex],
            total: frames.length,
          },
        });
      }
      return;
    }
    if (!old.game) {
      let seen = 0;
      try {
        seen = Number(localStorage.getItem(this.seenKey() ?? '')) || 0;
      } catch {}
      if (seen > after) {
        seen = after;
        if (confirmed) this.markSeen(after, true);
      }
      const start = recapStart(game, s.seat, seen);
      if (start !== null) {
        this.startPlayback(true, start);
        return;
      }
    } else if (sameGame) {
      this.liveActionQueue.push(...liveActionMessages(old.game, game, s.seat, s.view));
      this.showNextLiveAction();
      const battles = battleCues(game, before!, after, s.view);
      if (battles.length) this.showBattles([...(s.battles ?? []), ...battles]);
      const effects = frameEffects(game, old.game.board_history?.frames.at(-1)?.cursor ?? 0).filter(
        (e) => e.kind === 'completed' || e.kind === 'action' || e.player !== s.seat,
      );
      if (effects.length) {
        this.patch({ publicEffects: [...(s.publicEffects ?? []), ...effects] });
        this.scheduleEffect();
      }
    } else this.showBattles([]);
    // Predicted positions are marked seen once the server confirms them.
    if (confirmed) this.markSeen();
  }
  private showNextLiveAction() {
    if (this.liveActionTimer || !this.liveActionQueue.length) return;
    this.patch({ liveAction: this.liveActionQueue.shift() });
    this.liveActionTimer = setTimeout(() => {
      this.liveActionTimer = undefined;
      this.patch({ liveAction: undefined });
      this.showNextLiveAction();
    }, 4500);
  }
  replayLastTurn() {
    const s = get(this.session);
    if (!s.game || s.pending) return;
    const turn = sinceLastTurn(s.game, s.seat);
    if (turn) this.startPlayback(false, turn.start, turn.end, 'last-turn');
  }
  startJournalPlayback(entryId: string) {
    const s = get(this.session);
    if (s.analysis || s.pending || !s.game) return;
    const start = journalReplayStart(s.game, entryId);
    if (start === null) return;
    if (s.playback?.range === 'all') {
      this.patch({ playback: { ...s.playback, journalEntryId: entryId } });
      this.showPlaybackFrame(start, false);
      return;
    }
    this.startPlayback(false, start, undefined, 'journal', entryId);
  }
  startPlayback(
    automatic = false,
    index = 0,
    end?: number,
    range: 'all' | 'last-turn' | 'catch-up' | 'journal' = automatic ? 'catch-up' : 'all',
    journalEntryId?: string,
  ) {
    const s = get(this.session);
    if (s.analysis || !s.game) return;
    this.deferredExplorer = null;
    clearTimeout(this.liveActionTimer);
    this.liveActionTimer = undefined;
    this.liveActionQueue = [];
    this.patch({ liveAction: undefined });
    clearTimeout(this.playbackTimer);
    const frames = s.game.board_history?.frames ?? [];
    const last = end ?? Math.max(0, frames.length - 1);
    // Turn recaps skip quiet frames; journal and BGS replay keep every recorded step.
    const steps =
      range === 'all' || range === 'journal'
        ? Array.from({ length: last - index + 1 }, (_, i) => index + i)
        : playbackSteps(s.game, index, last);
    this.dismissEffects(true);
    this.showBattles([]);
    this.patch({
      playback: {
        steps,
        ...(range === 'journal' ? { journalEntryId } : {}),
        frame: frames[index] ?? null,
        index,
        total: frames.length,
        start: index,
        end: steps.at(-1) ?? index,
        range,
        automatic,
        playing: automatic && s.replayAutoplay,
        animate: false,
      },
      tilePanel: false,
      activityOpen: range === 'journal' ? s.activityOpen : false,
      mode: 'overview',
      cardsOpen: false,
      objectivesOpen: false,
      wondersOpen: false,
      abilitiesOpen: false,
      help: false,
      scorePlayer: null,
      seaRoutes: false,
      tradeRoutes: false,
      pirateSpawns: false,
      cardDraws: [],
      eventNotices: [],
    });
    this.reportPlayback();
    if (automatic && s.replayAutoplay) this.schedulePlayback();
  }
  private reportPlayback() {
    const s = get(this.session),
      frames = s.game?.board_history?.frames ?? [],
      p = s.playback;
    if (p && p.range === 'all' && frames.length)
      this.commands.setReplayInfo({
        start: frames[0].cursor,
        current: p.frame?.cursor ?? frames[0].cursor,
        end: frames[p.end].cursor,
      });
  }
  seekPlayback(cursor: number) {
    const s = get(this.session),
      frames = s.game?.board_history?.frames ?? [];
    const index = seekFrame(frames, cursor, s.playback?.index);
    if (s.playback?.range !== 'all') this.startPlayback();
    else if (s.playback.journalEntryId)
      this.patch({ playback: { ...s.playback, journalEntryId: undefined } });
    this.showPlaybackFrame(index, false);
  }
  stepPlayback(direction: number) {
    const p = get(this.session).playback;
    if (p) {
      if (p.range !== 'all' && p.range !== 'journal') this.setReplayAutoplay(false);
      const steps = p.steps ?? Array.from({ length: p.end - p.start + 1 }, (_, i) => p.start + i);
      this.showPlaybackFrame(
        steps[Math.max(0, Math.min(steps.length - 1, steps.indexOf(p.index) + direction))],
        false,
      );
    }
  }
  restartPlayback() {
    const p = get(this.session).playback;
    if (p) this.showPlaybackFrame(p.start, p.range !== 'journal' && get(this.session).replayAutoplay);
  }
  private showPlaybackFrame(index: number, playing: boolean) {
    clearTimeout(this.playbackTimer);
    const s = get(this.session),
      frames = s.game?.board_history?.frames ?? [],
      p = s.playback;
    if (!p || !frames.length) return;
    index = Math.max(p.start, Math.min(index, p.end));
    index = p.steps?.filter((step) => step <= index).at(-1) ?? index;
    const previous = p.steps?.[Math.max(0, p.steps.indexOf(index) - 1)] ?? index - 1;
    this.dismissEffects(true);
    const battles =
      index > p.start ? battleCues(s.game!, frames[previous].cursor, frames[index].cursor, s.view) : [];
    this.showBattles(battles, previous === p.index);
    const events = index > p.start ? eventNotices(s.game!, s.view ?? {}, frames[previous].cursor, frames[index].cursor) : [];
    if (events.length && index !== p.index) playing = false;
    this.patch({
      playback: {
        ...p,
        frame: frames[index],
        events,
        index,
        total: frames.length,
        playing: playing && index < p.end,
        animate: index !== p.index && !s.reducedMotion,
      },
      // Full-game replay is controlled by the BGS toolbar, without recap notifications.
      publicEffects: (p.range === 'all' || index === p.start ? [] : (frames[index].effects ?? [])).map(
        (e, i) => ({
          ...e,
          key: `replay:${frames[index].cursor}:${i}`,
        }),
      ),
    });
    this.reportPlayback();
    this.scheduleEffect();
    if (playing && index < p.end) this.schedulePlayback();
  }
  togglePlayback() {
    const s = get(this.session),
      p = s.playback;
    if (!p) return;
    if (p.range !== 'all' && p.range !== 'journal') this.setReplayAutoplay(!p.playing);
    if (p.playing) {
      clearTimeout(this.playbackTimer);
      this.patch({ playback: { ...p, playing: false } });
    } else if (p.index >= p.end) {
      this.showPlaybackFrame(p.start, true);
    } else {
      this.patch({ playback: { ...p, playing: true } });
      this.schedulePlayback();
    }
  }
  private schedulePlayback() {
    clearTimeout(this.playbackTimer);
    const s = get(this.session),
      p = s.playback;
    if (!p?.playing || p.index >= p.end) return;
    const duration = Math.max(
      2500,
      (p.frame?.effects?.length ?? 0) * 1800,
      (s.battles?.length ?? 0) * BATTLE_DURATION + 500,
    );
    this.playbackTimer = setTimeout(() => {
      const p = get(this.session).playback;
      if (p?.playing) this.showPlaybackFrame(p.steps?.[p.steps.indexOf(p.index) + 1] ?? p.index + 1, true);
    }, duration);
  }
  endPlayback(mark = true) {
    clearTimeout(this.playbackTimer);
    const s = get(this.session),
      p = s.playback;
    if (p) {
      this.dismissEffects(true);
      this.showBattles([]);
      this.patch({ playback: null });
      if (p.range === 'all') this.commands.clearReplayInfo?.();
      if (mark && p.range !== 'journal') this.markSeen(s.game?.board_history?.frames[p.end]?.cursor);
    }
  }
  private scheduleEffect() {
    if (this.effectTimer || !get(this.session).publicEffects?.length) return;
    this.effectTimer = setTimeout(() => {
      this.effectTimer = undefined;
      this.dismissEffects();
    }, 1400);
  }
  private showBattles(battles: BattleCue[], animate = true) {
    clearTimeout(this.battleTimer);
    const previous = get(this.session).battles?.[0];
    if (!battles.length) this.clearBattleSounds();
    else if (battles[0].key !== previous?.key) this.playBattleSounds(battles[0]);
    this.patch({ battles, battleAnimate: animate && !get(this.session).reducedMotion });
    this.scheduleBattle();
  }
  private clearBattleSounds() {
    for (const timer of this.battleSoundTimers) clearTimeout(timer);
    this.battleSoundTimers = [];
  }
  private playBattleSounds(battle: BattleCue) {
    this.clearBattleSounds();
    const cues: ('battle' | 'casualty' | 'sink')[] = [];
    if (battle.roll) cues.push('battle');
    if (battle.losses.some((loss) => !/ships?/i.test(loss.label))) cues.push('casualty');
    if (battle.losses.some((loss) => /ships?/i.test(loss.label))) cues.push('sink');
    cues.forEach((cue, index) => {
      if (index === 0) this.audio.play(cue);
      else this.battleSoundTimers.push(setTimeout(() => this.audio.play(cue), index * 450));
    });
  }
  private scheduleBattle() {
    if (!get(this.session).battles?.length) return;
    this.battleTimer = setTimeout(() => {
      const s = get(this.session);
      if (s.playback && s.battles?.length === 1) return; // Keep the result readable when stepping manually.
      this.patch({ battles: s.battles?.slice(1) ?? [] });
      if (s.battles?.[1]) this.playBattleSounds(s.battles[1]);
      this.scheduleBattle();
    }, BATTLE_DURATION);
  }
  dismissBattles() {
    this.showBattles([]);
  }
  dismissEffects(all = false) {
    clearTimeout(this.effectTimer);
    this.effectTimer = undefined;
    this.patch({ publicEffects: all ? [] : (get(this.session).publicEffects ?? []).slice(1) });
    if (!all) this.scheduleEffect();
  }
  setPlayer(index?: number) {
    if (get(this.session).seat === index) return;
    this.deferredExplorer = null;
    this.settleToConfirmed();
    if (this.outbox[0]) this.outbox[0] = { ...this.outbox[0], continuation: undefined };
    this.undoPreview.clear();
    if (get(this.session).seat !== undefined) this.playerSettings = null;
    this.migratedSkipRaze = false;
    this.keepCitiesRequest = null;
    this.patch({ skipRazeCity: this.playerSettings?.skipRazeCity === true, keepGovernment: this.playerSettings?.keepGovernment === true });
    this.cardContinuation = null;
    this.endPlayback();
    this.dismissEffects(true);
    this.quotedActionPayment = null;
    this.quotedInfluenceRangePayment = null;
    this.influenceAttemptPending = false;
    this.moveCache.clear();
    this.cardDraws.reset();
    this.patch({
      seat: index,
      automaticPayment: false,
      cardDraws: [],
      eventNotices: [],
      wondersOpen: false,
      scorePlayer: null,
      decisionSelection: [],
      decisionPosition: null,
      unitPosition: null,
      tilePanel: false,
      collectionTile: null,
      moveTarget: null,
      mode: 'overview',
      selection: [],
      preview: null,
      selectedAdvance: null,
      objectivesOpen: false,
      recruits: {},
      ballcourts: false,
      draftCard: false,
      attackPirates: false,
      recruitPreview: null,
      selectedSettler: null,
      happinessSteps: {},
      happinessCity: null,
      happinessLawgiver: null,
      happinessVariant: 0,
      selectedUnits: [],
      landingTargets: [],
      disembarkCarriers: undefined,
      moveDestinations: [],
      moveDestination: null,
      cardsOpen: false,
      abilitiesOpen: false,
      destination: null,
      explorationRotation: null,
      explorationPreview: null,
    });
    if (this.engine && this.raw) {
      const view = JSON.parse(this.engine.webView(this.raw, index)) as View;
      this.patch({
        view,
        decisionSelection: defaultDecisionSelection(view.decision),
        mode: researchDecision(view) ? 'research' : view.stopMovement ? 'settlers' : 'overview',
        city: view.cities[0]?.position ?? null,
        focus: view.cities[0]?.position ?? null,
      });
      if (view.stopMovement) {
        const next = view.units?.find((unit) => this.movementDestinations([unit.id]).length);
        if (next) this.focusUnitPosition(next.position, next.id);
      }
      const loaded = get(this.session);
      if (index !== undefined && loaded.game) this.afterPlaybackLoad({ ...loaded, game: null }, loaded.game);
      this.migrateRazeSetting();
    }
  }
  selectCity(position: string) {
    this.patch({
      city: position,
      focus: position,
      ballcourts: false,
      draftCard: false,
      attackPirates: false,
      selection: [],
      preview: null,
      error: '',
      mode: 'overview',
      recruits: {},
      recruitPreview: null,
    });
  }
  choosePortOnMap(payment: Pile) {
    const s = get(this.session);
    if (s.pending || s.playback || !s.city) return;
    const port = s.view?.cityActions.find(c => c.position === s.city)?.buildings.find(b => b.name === 'Port');
    const choices = port?.choices.flatMap(c => {
      if (!c.position) return [];
      const action = structuredClone(c.action) as {Playing: {Construct: {payment: Pile}}};
      action.Playing.Construct.payment = {...payment};
      return [{position:c.position, action}];
    }) ?? [];
    if (choices.length < 2) return;
    this.closeActivity();
    this.patch({mode:'port',portPlacement:{city:s.city,payment:{...payment},choices},tilePanel:false,seaRoutes:false,tradeRoutes:false,pirateSpawns:false,error:''});
  }
  selectTile(position: string, pick: MapPick = { kind: 'tile' }) {
    const s = get(this.session);
    if (s.inspection) {
      const display = inspectionSession(s);
      const influence = activeInfluence(display);
      if (influence) {
        const offer = influenceMapPick(influence.offers, position, influence.position === position ? pick : { kind: 'tile' });
        if (influence.targets.includes(position)) {
          if (offer) this.selectInfluenceTarget(influenceKey(offer));
          else this.patch({ influencePosition: position, influenceTarget: null, influenceOrigin: null });
        } else if (influence.origins.includes(position)) this.selectInfluenceOrigin(position);
      } else if (s.mode === 'collect') {
        if (display.view?.cities.some(c => c.position === position)) this.switchCollectionCity(position);
        else this.selectCollectionTile(position);
      } else if (s.mode === 'happiness') this.toggleHappinessCity(position);
      else if (s.mode === 'settlers') {
        this.patch({ unitPosition: position, selectedUnits: display.view?.units?.filter(u => u.position === position).map(u => u.id) ?? [] });
      }
      return;
    }
    if (s.playback || s.seat == null) {
      this.inspectTile(position);
      return;
    }
    if (s.earlyRaze && s.mode === 'overview' && s.view?.earlyChoices?.some(o => o.key === s.earlyRaze!.key)) {
      if (!s.pending && s.earlyRaze.positions.includes(position))
        this.patch({earlyRaze: {...s.earlyRaze, selected: s.earlyRaze.selected === position ? null : position}});
      return;
    }
    if (s.mode === 'port') {
      if (s.pending) return;
      const choice = s.portPlacement?.choices.find(c => c.position === position);
      if (choice) this.submit(choice.action);
      return;
    }
    if (mapDecisionOptions(s.view?.decision).length) {
      const index = mapDecisionIndex(s.view!.decision!, position, pick);
      // Pieces: open the clicked hex, and choose the clicked unit/building (or a lone candidate).
      if (s.view!.decision!.options.some((o) => o.mapTarget)) this.focusDecisionPosition(position);
      if (index >= 0) this.selectDecisionOption(index);
      else if (!s.pending && !s.view!.decision!.options.some((o) => o.position === position)) {
        if (s.seaRoutes && s.mode === 'overview') {
          if (s.game?.map.tiles.some(([p, terrain]) => p === position && terrain === 'Water'))
            this.patch({ seaRouteStart: position });
        } else {
          this.inspectTile(position);
        }
      }
      return;
    }
    if (s.pending) return;
    if (
      s.view?.decision ||
      s.view?.explorationDecision ||
      s.view?.choiceDecision ||
      s.view?.objectiveDecision
    ) {
      if (s.seaRoutes && s.mode === 'overview') {
        if (s.game?.map.tiles.some(([p, terrain]) => p === position && terrain === 'Water'))
          this.patch({ seaRouteStart: position });
      } else {
        this.inspectTile(position);
      }
      return;
    }
    this.audio.play('select');
    const influence = activeInfluence(s);
    if (influence) {
      const offer = influenceMapPick(influence.offers, position, influence.position === position ? pick : { kind: 'tile' });
      if (influence.targets.includes(position)) {
        if (offer) this.selectInfluenceTarget(influenceKey(offer));
        else if (influence.target?.position !== position) {
          // Open a new ambiguous hex, but do not discard an already selected
          // building/source just because its own hex was clicked again.
          this.patch({ influencePosition: position, influenceTarget: null, influenceOrigin: null, error: '' });
        }
      } else if (influence.origins.includes(position)) this.patch({ influenceOrigin: position, error: '' });
      return;
    }
    const ability = activeCityAbility(s);
    if (ability) {
      if (ability.offers.some((offer) => offer.position === position))
        this.patch({ abilityCity: position, error: '' });
      return;
    }
    if (s.seaRoutes && s.mode === 'overview') {
      if (s.game?.map.tiles.some(([p, terrain]) => p === position && terrain === 'Water'))
        this.patch({ seaRouteStart: position });
      return;
    }
    if (s.mode === 'collect') {
      if (position !== s.city && s.view?.cities.some((city) => city.position === position))
        this.switchCollectionCity(position);
      else this.selectCollectionTile(position);
      return;
    }
    if (s.mode === 'happiness') {
      this.toggleHappinessCity(position);
      return;
    }
    if (s.mode === 'settlers' && s.landingTargets?.includes(position) &&
      !s.moveDestinations.some((d) => d.position === position)) {
      const ships = s.selectedUnits.filter((id) => s.view?.units?.find((u) => u.id === id)?.type === 'Ship');
      const cargo = s.selectedUnits.filter((id) => s.view?.units?.find((u) => u.id === id)?.carrier !== null);
      const landing = passengerLandings(
        s.view,
        ships,
        (ids) => this.movementDestinations(ids),
        cargo,
      ).find((d) => d.position === position);
      if (landing) {
        const carriers = [
          ...new Set([
            ...ships,
            ...landing.units
              .map((id) => s.view?.units?.find((u) => u.id === id)?.carrier)
              .filter((c): c is number => c != null),
          ]),
        ];
        this.patch({ disembarkCarriers: carriers });
        this.selectUnits(landing.units);
        this.chooseMoveDestination(position);
        return;
      }
    }
    // A destination takes priority over pieces on it (boarding or attacking).
    if (s.mode === 'settlers' && s.moveDestinations.some((d) => d.position === position)) {
      this.chooseMoveDestination(position);
      return;
    }
    if (
      s.mode === 'settlers' &&
      pick.kind !== 'unit' &&
      pick.kind !== 'units' &&
      s.view?.nomadCities?.includes(position)
    ) {
      this.openNomadCity(position);
      return;
    }
    if (s.mode === 'settlers' && s.view?.units?.some((u) => u.position === position)) {
      this.focusUnitPosition(position, pick.kind === 'unit' ? pick.unit : undefined);
      return;
    }
    this.inspectTile(position);
  }
  inspectTile(position: string) {
    const s = get(this.session);
    if (s.pending && !s.playback) return;
    const hasDecision = !!(
      s.view?.decision ||
      s.view?.explorationDecision ||
      s.view?.choiceDecision ||
      s.view?.objectiveDecision
    );
    if (s.playback || s.seat == null || hasDecision) {
      this.patch({ focus: position, tilePanel: true, mode: 'overview' });
      return;
    }
    if (s.view?.cities.some((c) => c.position === position)) this.selectCity(position);
    this.closeActivity();
    this.patch({ focus: position, tilePanel: true, mode: 'overview', abilitiesOpen: false, error: '' });
  }
  chooseAbility(key: string) {
    const s = get(this.session);
    const group = groupAbilities(s.view?.specialActions).find((group) => group.key === key);
    if (s.pending || !s.view?.canPlay || !group?.offers.every((offer) => offer.position)) return;
    this.closeActivity();
    this.patch({
      abilitiesOpen: true,
      abilityChoice: key,
      abilityCity: null,
      mode: 'overview',
      tilePanel: false,
      seaRoutes: false,
      tradeRoutes: false,
      pirateSpawns: false,
      error: '',
    });
  }
  /** Open the normal panels using a public, action-free display context. */
  inspect(section: import('./types').InspectionSection) {
    const s = get(this.session);
    const subject = s.seat ?? s.view?.activePlayer;
    if (subject === undefined || s.view?.canPlay || s.view?.civilizationDraft
      || !s.view?.publicInspection?.some(p => p.subject === subject)) return;
    this.closeActivity();
    const city = s.view.players.find(p => p.index === subject)?.cities[0]?.position ?? null;
    const mode = section === 'cities' || section === 'recruit' ? 'city'
      : section === 'advances' ? 'research' : section === 'move' ? 'settlers'
      : section === 'influence' || section === 'abilities' ? 'overview' : section;
    this.patch({ inspection: { subject, section }, mode, city, focus: city ?? s.focus,
      cityTab: section === 'recruit' ? 'recruit' : 'build', tilePanel: false,
      abilitiesOpen: section === 'influence' || section === 'abilities',
      influenceMode: section === 'influence', influencePaymentStep: false,
      influencePosition: null, influenceTarget: null, influenceOrigin: null,
      cardsOpen: false, scorePlayer: null, wondersOpen: false, objectivesOpen: false,
      selectedUnits: [], unitPosition: null, moveDestinations: [], moveDestination: null,
      recruits: {}, recruitPreview: null, selection: [], preview: null,
      happinessSteps: {}, happinessCity: null, error: '' });
  }
  chooseInfluence() {
    const s = get(this.session);
    if (!s.view?.canPlay) { this.inspect('influence'); return; }
    if (s.pending || !s.view.influence?.length) return;
    this.closeActivity();
    this.patch({
      abilitiesOpen: true,
      abilityChoice: null,
      abilityCity: null,
      influenceMode: true,
      influencePaymentStep: false,
      influencePosition: null,
      influenceTarget: null,
      influenceOrigin: null,
      mode: 'overview',
      tilePanel: false,
      seaRoutes: false,
      tradeRoutes: false,
      pirateSpawns: false,
      error: '',
    });
  }
  backInfluence() {
    const s = get(this.session);
    const influence = activeInfluence(s);
    if (!influence) return false;
    if (s.influencePaymentStep) this.patch({ influencePaymentStep: false });
    else if (influence.target) {
      const multiple = influenceDestinations(influence.offers.filter(o => o.position === influence.position)).length > 1;
      this.patch({ influenceTarget: null, influenceOrigin: null, influencePosition: multiple ? influence.position : null });
    } else if (influence.position) this.patch({ influencePosition: null });
    else this.patch({ influenceMode: false, abilitiesOpen: false });
    return true;
  }
  selectInfluenceTarget(key: string | null) {
    const s = get(this.session);
    const offer = influenceOffers(s).find((o) => influenceKey(o) === key);
    const previous = influenceOffers(s).find((o) => influenceKey(o) === s.influenceTarget);
    const keepSource = offer && previous &&
      influenceDestinationKey(offer) === influenceDestinationKey(previous) &&
      offer.origins?.some((o) => o.position === s.influenceOrigin);
    this.patch({
      influenceTarget: offer ? key : null,
      influencePosition: offer?.position ?? s.influencePosition ?? null,
      influenceOrigin: keepSource ? s.influenceOrigin : null,
      error: '',
    });
  }
  selectInfluenceOrigin(position: string) {
    this.patch({ influenceOrigin: position, error: '' });
  }
  selectDecisionOption(index: number) {
    const s = get(this.session);
    const decision = s.view?.decision;
    if (s.pending || !decision || s.seat !== s.view?.activePlayer) return;
    this.audio.play('select');
    this.patch({
      decisionSelection: toggleDecisionSelection(decision, s.decisionSelection, index),
      error: '',
    });
  }
  focusDecisionPosition(position: string) {
    const s = get(this.session);
    if (
      s.pending ||
      !!s.playback ||
      s.seat !== s.view?.activePlayer ||
      !mapDecisionOptions(s.view?.decision).some((o) => o.position === position)
    )
      return;
    this.patch({ decisionPosition: position, error: '' });
  }
  defaultMovementGroup(position: string, preferredUnit?: number) {
    const units = get(this.session).view?.units?.filter((u) => u.position === position) ?? [];
    const preferred = units.find((u) => u.id === preferredUnit);
    const ships = units.filter((u) => u.type === 'Ship').map((u) => u.id);
    const land = units.filter((u) => u.type !== 'Ship').map((u) => u.id);
    const ids = preferred ? (preferred.type === 'Ship' ? ships : land) : ships.length ? ships : land;
    // Keep groups together when an escort or leader makes movement possible.
    let picked = ids;
    if (!this.movementDestinations(ids).length) {
      const movable = ids.filter((id) => this.movementDestinations([id]).length);
      if (movable.length) picked = movable;
    }
    return expandShipSelectionWithCargo(picked, units);
  }
  focusUnitPosition(position: string, preferredUnit?: number) {
    const s = inspectionSession(get(this.session));
    if (s.inspection) {
      const units = s.view?.units?.filter(u => u.position === position) ?? [];
      if (units.length) this.patch({ unitPosition: position, selectedUnits: preferredUnit === undefined ? units.map(u => u.id) : [preferredUnit] });
      return;
    }
    if (s.pending || s.playback || !s.view?.units?.some((u) => u.position === position)) return;
    this.patch({ unitPosition: position, movingCity: null, disembarkCarriers: undefined });
    this.selectUnits(this.defaultMovementGroup(position, preferredUnit));
  }
  chooseMoveDestination(position: string) {
    const s = get(this.session);
    if (s.pending || s.playback) return;
    const indices = s.moveDestinations.flatMap((d, i) => (d.position === position ? [i] : []));
    const index =
      indices.length === 1
        ? indices[0]
        : s.moveTarget === position && indices.includes(s.moveDestination!)
          ? s.moveDestination
          : null;
    this.patch({ moveTarget: position, moveDestination: index });
    if (index != null) this.chooseMoveRoute(index);
    else this.movePreviewSelection = null;
  }
  chooseMoveRoute(index: number) {
    const s = get(this.session);
    if (s.pending || s.playback) return;
    const destination = s.moveDestinations[index];
    if (!destination) return;
    if (destination.boarding) {
      this.patch({ moveTarget: destination.position, moveDestination: index });
      this.boardSelectedUnits();
      return;
    }
    const selection = this.raw + JSON.stringify(destination.action);
    const confirmed = s.moveTarget === destination.position && this.movePreviewSelection === selection;
    this.patch({ moveTarget: destination.position, moveDestination: index });
    if ((destination.terrain === 'Unexplored' || destination.attack) && !confirmed) {
      this.movePreviewSelection = selection;
      return;
    }
    this.movePreviewSelection = null;
    this.submit(destination.action);
  }
  private rawMovementDestinations(
    ids: number[],
    city: string | null = null,
    transportUnits?: number[],
  ) {
    const s = get(this.session);
    if ((!ids.length && !city) || !canMoveOnMap(s.view, s.game)) return [];
    const key =
      (city ?? '') +
      [...ids].sort((a, b) => a - b).join(',') +
      (transportUnits !== undefined
        ? ':t:' + [...transportUnits].sort((a, b) => a - b).join(',')
        : '');
    let destinations = this.moveCache.get(key);
    if (!destinations) {
      try {
        destinations = this.query<{ destinations: Session['moveDestinations'] }>({
          kind: 'movement',
          city,
          units: ids,
          ...(transportUnits !== undefined ? { transport_units: transportUnits } : {}),
        }).destinations;
      } catch {
        destinations = [];
      }
      this.moveCache.set(key, destinations);
    }
    return destinations;
  }
  movementDestinations(ids: number[], city: string | null = null, explicitSeaCargo = false) {
    const s = get(this.session);
    const units = s.view?.units ?? [];
    if (!city && ids.length) {
      const hasShip = ids.some((id) => units.find((u) => u.id === id)?.type === 'Ship');
      const hasCargo = ids.some((id) => {
        const u = units.find((u) => u.id === id);
        return u != null && u.carrier !== null;
      });
      if (hasShip && (explicitSeaCargo || hasCargo)) {
        const sea = seaTransportState(ids, units, s.view?.shipCapacity ?? 2);
        if (!sea || !sea.valid) return [];
        return this.rawMovementDestinations(sea.shipIds, null, sea.transportUnits);
      }
    }
    const destinations = this.rawMovementDestinations(ids, city);
    if (city || !ids.length || ids.some(id => { const u = units.find(u => u.id === id); return !u || u.type === 'Ship' || u.carrier != null; })) return destinations;
    const positions = new Set(this.rawMovementDestinations([ids[0]]).filter(d => boardingCarrier(d) != null).map(d => d.position));
    const extra: Session['moveDestinations'] = [];
    for (const position of positions) {
      const ships = this.rawMovementDestinations([ids[0]]).filter(d => d.position === position && boardingCarrier(d) != null);
      if (ships.length < 2) continue;
      const boarding = boardingPlan(ids, position, units => this.rawMovementDestinations(units));
      const offer = this.rawMovementDestinations([ids[0]]).find(d => d.position === position && boardingCarrier(d) != null);
      if (boarding && offer) extra.push({ ...offer, boarding, carrier: null });
    }
    return [...destinations.filter(d => !(boardingCarrier(d) != null && extra.some(e => e.position === d.position))), ...extra];
  }
  boardSelectedUnits() {
    const s = get(this.session), destination = s.moveDestination == null ? null : s.moveDestinations[s.moveDestination];
    if (s.pending || s.playback || !destination?.boarding) return;
    const boarding = destination.boarding.map(g => ({units: g.units, destination: destination.position,
      ...(g.carrier < 0 ? {embark_pirate: -g.carrier - 1} : {embark_carrier_id: g.carrier})}));
    this.submit({Movement: {Move: {units: boarding.flatMap(g => g.units), destination: destination.position, boarding}}});
  }
  moveOrigins(position: string) {
    const s = get(this.session);
    return moveOrigins(s.view, s.game, position, (ids) => this.movementDestinations(ids));
  }
  openUnits(ids: number[], target: string | null = null) {
    const s = get(this.session);
    if (s.pending) return;
    this.closeActivity();
    this.patch({
      movingCity: null,
      disembarkCarriers: undefined,
      mode: 'settlers',
      tilePanel: false,
      seaRoutes: false,
      tradeRoutes: false,
      pirateSpawns: false,
      abilitiesOpen: false,
      error: '',
    });
    this.selectUnits(expandShipSelectionWithCargo(ids, s.view?.units ?? []));
    if (target) this.chooseMoveDestination(target);
  }
  selectCollectionTile(position: string) {
    const s = inspectionSession(get(this.session));
    if (s.pending) return;
    const city = s.view?.cities.find((c) => c.position === s.city);
    const choices = city?.choices.filter((c) => c.position === position) ?? [];
    const selected = s.selection.find((c) => c.position === position);
    this.patch({ collectionTile: null });
    // Map clicks toggle the current yield, just like single-choice tiles. The
    // resource list still allows replacing it with another yield on this tile.
    if (selected) this.toggleChoice(selected);
    else if (choices.length === 1) this.toggleChoice(choices[0]);
    else if (city && choices.length > 1) {
      const extraCapacity = Number(!!s.ballcourts && !!city.ballcourts);
      if (choices.some((choice) => nextCollectionSelection(choice, s.selection, city, extraCapacity)))
        this.patch({ collectionTile: position });
      else this.toggleChoice(choices[0]); // Report the same capacity warning as the list.
    }
  }
  collectFromTile(city: string, tile: string) {
    this.beginCollect(city);
    if (!get(this.session).selection.some(choice => choice.position === tile)) this.selectCollectionTile(tile);
  }
  showTradeRoutes(show = true) {
    this.closeActivity();
    const s = get(this.session);
    // Inspection civilization is independent of the viewer seat and turn owner.
    // Keep an explicit selection when reopening the guide (including spectators).
    const tradeRoutePlayer = s.view?.players.some(p => p.index === s.tradeRoutePlayer)
      ? s.tradeRoutePlayer : s.seat ?? s.view?.activePlayer;
    this.patch({ tradeRoutes: show, tradeRoutePlayer,
      seaRoutes: false, pirateSpawns: false, tilePanel: false, mode: 'overview',
      abilitiesOpen: false, selection: [], preview: null, focus: null, error: '' });
  }
  showSeaRoutes(show = true) {
    this.closeActivity();
    this.patch({
      seaRoutes: show,
      tradeRoutes: false,
      pirateSpawns: false,
      tilePanel: false,
      seaRouteStart: null,
      mode: 'overview',
      error: '',
      selection: [],
      preview: null,
    });
  }
  showPirateSpawns(show = true, guide: 'pirates' | 'barbarians' = 'pirates') {
    this.closeActivity();
    const s = get(this.session);
    this.patch({
      pirateSpawns: show,
      threatGuide: guide,
      pirateSpawnPlayer: s.seat ?? s.view?.activePlayer,
      seaRoutes: false,
      tradeRoutes: false,
      seaRouteStart: null,
      tilePanel: false,
      mode: 'overview',
      focus: null,
      city: null,
      abilitiesOpen: false,
      abilityChoice: null,
      abilityCity: null,
      cardsOpen: false,
      error: '',
      selection: [],
      preview: null,
    });
  }
  setPirateSpawnPlayer(player: number) {
    if (get(this.session).view?.pirateSpawns?.some((p) => p.player === player))
      this.patch({ pirateSpawnPlayer: player });
  }
  nextSeaRoute(direction: number) {
    const s = get(this.session);
    const water = (s.game?.map.tiles ?? [])
      .filter(([, terrain]) => terrain === 'Water')
      .map(([p]) => p)
      .sort();
    if (!water.length) return;
    const index = water.indexOf(s.seaRouteStart ?? '');
    const next =
      index < 0 ? (direction > 0 ? 0 : water.length - 1) : (index + direction + water.length) % water.length;
    this.patch({ seaRouteStart: water[next] });
  }
  beginCollect(position?: string, preferFree = true, explicitVariant?: Move) {
    const s = get(this.session);
    if (s.pending) return;
    const offers = s.view?.collectActions ?? [];
    const variant =
      explicitVariant ??
      (preferFree ? offers.find((offer) => offer.free &&
        this.query<CollectionPotential[]>({ kind: 'collectionPotential', variant: offer.value })
          .some((city) => (!position || city.position === position) && city.amount > 0)) : undefined)?.value ?? offers[0]?.value ?? 'Collect';
    const city =
      position ??
      defaultCity(
        s.view,
        'collect',
        s.city,
        s.view?.canPlay ? this.query<CollectionPotential[]>({ kind: 'collectionPotential', variant }) : [],
      );
    if (city) this.selectCity(city);
    this.closeActivity();
    this.patch({
      mode: 'collect',
      tilePanel: false,
      collectionTile: null,
      seaRoutes: false,
      tradeRoutes: false,
      pirateSpawns: false,
      selection: [],
      preview: null,
      error: '',
      selectedAdvance: null,
      collectVariant: variant,
      ballcourts: false,
      draftCard: false,
      attackPirates: false,
      abilitiesOpen: false,
    });
    this.preselectCollectionTiles();
  }
  private preselectCollectionTiles() {
    const s = get(this.session);
    const city = s.view?.cities.find(city => city.position === s.city);
    if (!s.view?.canPlay || s.playback || !city || city.reason || !city.capacity) return;
    const tiles = new Map<string, Choice[]>();
    for (const choice of city.choices) {
      const options = tiles.get(choice.position) ?? [];
      options.push(choice);
      tiles.set(choice.position, options);
    }
    if (tiles.size !== city.capacity) return;
    const selection = [...tiles.values()]
      .filter(options => options.length === 1)
      .map(([choice]) => ({ ...choice, times: 1 }));
    if (!selection.length) return;
    try {
      const preview = this.query<NonNullable<Session['preview']>>({
        kind: 'collect', city: s.city, selections: selection, variant: s.collectVariant, ballcourts: false,
      });
      if (preview.action) this.patch({ selection, preview });
    } catch {
      // Range limits or special effects can make collecting every tile illegal.
    }
  }
  switchCollectVariant(variant: Move) {
    const s = get(this.session);
    if (
      s.pending ||
      s.mode !== 'collect' ||
      !s.city ||
      !s.view?.canPlay ||
      !s.view.collectActions?.some((offer) => JSON.stringify(offer.value) === JSON.stringify(variant))
    )
      return;
    // Requote the same tiles and resources; a failed quote must not leave the old
    // action available or discard the player's choices.
    this.patch({ collectVariant: variant, preview: null, error: '' });
    if (!s.selection.length) return;
    try {
      this.patch({
        preview: this.query<NonNullable<Session['preview']>>({
          kind: 'collect',
          city: s.city,
          selections: s.selection,
          variant,
          ballcourts: !!s.ballcourts,
        }),
      });
    } catch (error) {
      this.patch({ error: String(error) });
    }
  }
  switchCollectionCity(position: string) {
    const s = inspectionSession(get(this.session));
    if (s.pending || s.city === position || !s.view?.cities.some((c) => c.position === position)) return;
    this.patch({
      city: position,
      focus: position,
      ballcourts: false,
      draftCard: false,
      attackPirates: false,
      selection: [],
      preview: null,
      collectionTile: null,
      error: '',
    });
    this.preselectCollectionTiles();
  }
  openCities(position?: string, cityTab: Session['cityTab'] = 'build') {
    if (get(this.session).inspection) {
      this.inspect(cityTab === 'happiness' ? 'happiness' : cityTab === 'recruit' ? 'recruit' : 'cities');
      if (position) this.patch({ city: position, focus: position });
      return;
    }
    if (cityTab === 'happiness') {
      this.beginHappiness(position);
      return;
    }
    const s = get(this.session);
    const city = position ?? defaultCity(s.view, cityTab, s.city);
    this.closeActivity();
    this.patch({
      mode: 'city',
      cityTab,
      tilePanel: false,
      abilitiesOpen: false,
      city,
      focus: city ?? s.focus,
      recruits: {},
      ballcourts: false,
      draftCard: false,
      attackPirates: false,
      replacements: [],
      recruitPreview: null,
      error: '',
    });
  }
  beginHappiness(position?: string, preferFree = true, explicitVariantIndex?: number) {
    if (get(this.session).inspection) {
      this.inspect('happiness');
      if (position) this.toggleHappinessCity(position);
      return;
    }
    const s = get(this.session);
    if (s.pending || s.seat === undefined) return;
    this.closeActivity();
    this.patch({
      mode: 'happiness',
      cityTab: 'happiness',
      tilePanel: false,
      seaRoutes: false,
      tradeRoutes: false,
      pirateSpawns: false,
      abilitiesOpen: false,
      happinessSteps: {},
      happinessCity: null,
      happinessVariant:
        explicitVariantIndex !== undefined
          ? explicitVariantIndex
          : preferFree
            ? Math.max(0, s.view?.happinessActions?.findIndex((offer, index) => offer.free &&
                (position ? [position] : s.view?.cities.map((city) => city.position) ?? []).some((city) =>
                  happinessTargets({ ...s, happinessVariant: index, happinessSteps: {}, happinessLawgiver: null },
                    (input) => this.query(input), city).some((target) => target.action))) ?? -1)
            : 0,
      happinessLawgiver: null,
      error: '',
    });
    if (position) this.toggleHappinessCity(position);
  }
  toggleHappinessCity(position: string) {
    const s = inspectionSession(get(this.session));
    if (
      s.pending ||
      s.playback ||
      s.mode !== 'happiness' ||
      !s.view?.cities.some((city) => city.position === position && city.mood !== 'Happy')
    )
      return;
    this.patch({ happinessCity: position, focus: position });
    if (s.happinessSteps?.[position]) this.setHappinessCity(position, 0);
    else {
      const target = happinessTargets(s, (input) => this.query(input), position).find((t) => s.inspection || t.action);
      if (target) this.setHappinessCity(position, target.steps, target.lawgiver);
    }
  }
  setHappinessCity(position: string, steps: number, lawgiver = false) {
    const s = inspectionSession(get(this.session));
    if (s.pending || s.playback || s.mode !== 'happiness') return;
    if (
      steps &&
      !happinessTargets(s, (input) => this.query(input), position).some(
        (t) => t.steps === steps && !!t.lawgiver === lawgiver && (s.inspection || t.action),
      )
    )
      return;
    const selected = { ...s.happinessSteps };
    if (steps) selected[position] = steps;
    else delete selected[position];
    this.patch({
      happinessSteps: selected,
      happinessCity: position,
      happinessLawgiver:
        steps && lawgiver ? position : s.happinessLawgiver === position ? null : s.happinessLawgiver,
      error: '',
    });
  }
  switchHappinessVariant(index: number) {
    const s = get(this.session);
    if (s.pending || s.playback || s.mode !== 'happiness' || !s.view?.happinessActions?.[index]) return;
    this.patch({ happinessVariant: index, error: '' });
  }
  openSettlers() {
    const s = get(this.session);
    const cities = s.view?.nomadCities ?? [];
    const positions = [...new Set(s.view?.units?.map((u) => u.position) ?? [])];
    const movable = positions.filter((p) => this.movementDestinations(this.defaultMovementGroup(p)).length);
    if (
      (s.focus && cities.includes(s.focus) && !movable.includes(s.focus)) ||
      (!movable.length && cities.length)
    ) {
      this.openNomadCity(s.focus && cities.includes(s.focus) ? s.focus : cities[0]);
      return;
    }
    const position = movable.find((p) => p === s.focus) ?? movable[0] ?? positions[0];
    this.openUnits(
      s.selectedUnits.length ? s.selectedUnits : position ? this.defaultMovementGroup(position) : [],
    );
  }
  combatEstimateSnapshot() {
    const s = get(this.session);
    if (!this.engine?.stripSecret || s.seat === undefined) return null;
    return { raw: this.engine.stripSecret(this.raw, s.seat), seat: s.seat };
  }
  query<T>(input: unknown): T {
    const s = get(this.session);
    if (!this.engine || s.seat === undefined || s.inspection) throw new Error('Choose a player');
    return JSON.parse(this.engine.webQuery(this.raw, s.seat, JSON.stringify(input))) as T;
  }
  openNomadCity(position: string) {
    const s = get(this.session);
    if (s.pending || s.playback || !s.view?.nomadCities?.includes(position) || !canMoveOnMap(s.view, s.game))
      return;
    this.openUnits([]);
    this.patch({ movingCity: position, focus: position });
    this.selectUnits([]);
  }
  toggleNomadCity(position: string) {
    const s = get(this.session);
    if (s.pending || s.playback || !canMoveOnMap(s.view, s.game)) return;
    if (s.movingCity !== position) {
      this.openNomadCity(position);
      return;
    }
    this.patch({ movingCity: null });
    this.selectUnits(s.selectedUnits, s.moveTarget);
  }
  selectUnits(selectedUnits: number[], target: string | null = null) {
    this.movePreviewSelection = null;
    const s = inspectionSession(get(this.session));
    if (s.inspection) {
      this.patch({ selectedUnits, unitPosition: s.view?.units?.find(u => selectedUnits.includes(u.id))?.position ?? s.unitPosition });
      return;
    }
    const city =
      s.movingCity &&
      s.view?.nomadCities?.includes(s.movingCity) &&
      selectedUnits.every((id) => s.view?.units?.find((u) => u.id === id)?.position === s.movingCity)
        ? s.movingCity
        : null;
    const ships = selectedUnits.filter((id) => s.view?.units?.find((u) => u.id === id)?.type === 'Ship');
    const cargo = selectedUnits.filter((id) => s.view?.units?.find((u) => u.id === id)?.carrier !== null);
    this.patch({
      landingTargets: passengerLandings(
        s.view,
        ships,
        (ids) => this.movementDestinations(ids),
        cargo,
      ).map((d) => d.position),
      disembarkCarriers: ships.length ? undefined : s.disembarkCarriers,
      movingCity: city,
      selectedUnits,
      unitPosition:
        city ?? s.view?.units?.find((u) => selectedUnits.includes(u.id))?.position ?? s.unitPosition,
      moveDestinations: this.movementDestinations(selectedUnits, city, true),
      moveDestination: null,
      moveTarget: null,
    });
    if (target) {
      const destinations = get(this.session).moveDestinations;
      const indices = destinations.flatMap((d, i) => (d.position === target ? [i] : []));
      this.patch({ moveTarget: target, moveDestination: indices.length === 1 ? indices[0] : null });
    }
  }
  setBallcourts(enabled: boolean) {
    const s = get(this.session);
    if (s.pending || s.playback) return;
    this.patch({ ballcourts: enabled, preview: null, error: '' });
    if (s.mode === 'collect') this.switchCollectVariant(s.collectVariant);
    if (s.mode === 'city') this.setRecruits(s.recruits);
  }
  shogunateDraftOffers() {
    const s = get(this.session);
    if (!s.view?.canPlay || s.pending || s.playback) return [];
    return s.view.cities
      .filter((c) => c.shogunateDraft)
      .flatMap((c) => {
        try {
          const preview = this.query<NonNullable<Session['recruitPreview']>>({
            kind: 'recruit',
            city: c.position,
            units: {},
            replaced: [],
            draftCard: true,
          });
          return [{ position: c.position, payment: preview.payment }];
        } catch {
          return [];
        }
      });
  }
  beginShogunateDraft(position: string) {
    if (!this.shogunateDraftOffers().some((c) => c.position === position)) return;
    this.openCities(position, 'recruit');
    this.setDraftCard(true);
  }
  setDraftCard(enabled: boolean) {
    this.patch({ draftCard: enabled });
    this.setRecruits(get(this.session).recruits);
  }
  setRecruits(recruits: RecruitSelection, payment?: Pile) {
    const s = inspectionSession(get(this.session));
    if (s.inspection) {
      const options = s.view?.cityActions.find(c => c.position === s.city);
      const total: Pile = {};
      for (const [key, count] of Object.entries(recruits)) {
        const pile = key === 'leader' ? options?.leaders?.find(l => l.id === count)?.payment
          : options?.recruits.find(u => ({ Settler: 'settlers', Infantry: 'infantry', Cavalry: 'cavalry', Elephant: 'elephants', Ship: 'ships' })[u.type] === key)?.payment;
        for (const [resource, value] of Object.entries(pile ?? {})) {
          const r = resource as keyof Pile;
          total[r] = (total[r] ?? 0) + (value ?? 0) * (typeof count === 'number' ? count : 1);
        }
      }
      this.patch({ recruits, recruitPreview: { payment: total, action: null, moodWillDecrease: false } });
      return;
    }
    if (s.pending || s.seat === undefined || !s.city || !this.engine) return;
    const replacements = recruitDiscardSelection(s.view, s.city, recruits, s.replacements);
    this.patch({ recruits, replacements, recruitPreview: null, error: '' });
    if (!Object.values(recruits).some(Boolean) && !s.draftCard) return;
    if (
      requiredRecruitDiscards(s.view, s.city, recruits).some(
        (group) => group.units.filter((u) => replacements.includes(u.id)).length < group.count,
      )
    )
      return;
    try {
      this.patch({
        recruitPreview: this.query({
          kind: 'recruit',
          attackPirates: !!s.attackPirates,
          payment,
          draftCard: !!s.draftCard,
          city: s.city,
          units: recruits,
          replaced: replacements,
          ballcourts: !!s.ballcourts,
        }),
      });
    } catch (error) {
      this.patch({ error: String(error) });
    }
  }
  toggleRecruitDiscard(id: number) {
    const s = get(this.session);
    if (s.pending || s.playback) return;
    const group = requiredRecruitDiscards(s.view, s.city, s.recruits).find((g) =>
      g.units.some((u) => u.id === id),
    );
    if (!group) return;
    const selected = s.replacements.includes(id);
    if (!selected && group.units.filter((u) => s.replacements.includes(u.id)).length >= group.count) return;
    this.patch({
      replacements: selected ? s.replacements.filter((unit) => unit !== id) : [...s.replacements, id],
    });
    this.setRecruits(s.recruits);
  }
  toggleChoice(choice: Choice) {
    const s = inspectionSession(get(this.session));
    if (s.inspection) {
      const city = s.view?.cities.find(c => c.position === s.city);
      if (!city || !city.choices.some(c => c.position === choice.position && JSON.stringify(c.pile) === JSON.stringify(choice.pile))) return;
      const selection = nextCollectionSelection(choice, s.selection, city, 0);
      if (!selection) return;
      const total: Pile = {};
      for (const chosen of selection) for (const [resource, value] of Object.entries(chosen.pile)) {
        const r = resource as keyof Pile;
        total[r] = (total[r] ?? 0) + (value ?? 0) * chosen.times;
      }
      this.patch({ selection, preview: { action: null, total, waste: {}, effects: [], after: {}, moodWillDecrease: false } });
      return;
    }
    if (s.pending || !s.view?.canPlay || s.seat === undefined || !s.city || !this.engine) return;
    const city = s.view.cities.find((c) => c.position === s.city)!;
    const extraCapacity = Number(!!s.ballcourts && !!city.ballcourts);
    const capacity = city.capacity + extraCapacity;
    const selection = nextCollectionSelection(choice, s.selection, city, extraCapacity);
    if (!selection) {
      this.patch({
        error: `Choose up to ${capacity} ${capacity === 1 ? 'tile' : 'tiles'} total. Remove a selection first.`,
      });
      return;
    }
    try {
      const preview = selection.length
        ? this.query<NonNullable<Session['preview']>>({
            kind: 'collect',
            city: s.city,
            selections: selection,
            variant: s.collectVariant,
            ballcourts: !!s.ballcourts,
          })
        : null;
      this.patch({ selection, preview, error: '' });
    } catch (error) {
      this.patch({ selection, preview: null, error: String(error) });
    }
  }
  startInfluence(move: Move, actionPayment: Pile, rangePayment: Pile) {
    const s = get(this.session);
    if (s.pending || s.playback || s.inspection || s.seat === undefined || !s.view?.canPlay) return;
    this.influenceAttemptPending = true;
    this.quotedInfluenceRangePayment = { ...rangePayment };
    this.submit(move, actionPayment);
  }
  researchPlan(action: Move | null): { eligible: boolean; affordable: boolean; combined?: boolean } {
    if (!action) return { eligible: false, affordable: false };
    try {
      return this.query({ kind: 'researchPlan', action });
    } catch {
      return { eligible: false, affordable: false };
    }
  }

  submit(move: Move | null, quotedPayment?: Pile) {
    // Spectators remain read-only, including local undo and queued-plan paths.
    if (!move || get(this.session).seat === undefined || get(this.session).inspection) return;
    if (move === 'Undo' && this.backInfluence()) return;
    const s = get(this.session);
    if (this.deferredExplorer && typeof move === 'object' && move !== null && 'Response' in move &&
      typeof move.Response === 'object' && move.Response !== null && 'SelectPositions' in move.Response &&
      Array.isArray(move.Response.SelectPositions) && !move.Response.SelectPositions.length)
      this.deferredExplorer = null;
    // Trades are cross-seat, server-authoritative metadata, not planned turn actions.
    const trade = typeof move === 'object' && move !== null && 'Trade' in move
      ? move.Trade as Record<string, unknown> : null;
    const trading = s.view?.teamTrading;
    const offturnTrade = !!trade && trading?.teammate != null && (
      ('Post' in trade && (trade.Post as { mode?: string })?.mode === 'LeaveOpen' && (trading.canLeaveOpen ?? trading.canPost)) ||
      ('Cancel' in trade && trading.offers.some(o => o.cancelAction && JSON.stringify(o.cancelAction) === JSON.stringify(move))) ||
      ('Respond' in trade && trading.offers.some(o => (o.acceptAction && JSON.stringify(o.acceptAction) === JSON.stringify(move)) ||
        (o.declineAction && JSON.stringify(o.declineAction) === JSON.stringify(move)))) ||
      'Mark' in trade
    );
    if(this.planningInfo && this.planningQueue && !s.playback && !trade) {
      if(s.pending) return;
      if(move==='Undo') {this.undoQueuedAction();return;}
      if(this.planningInfo.waiting) return;
      try {
        const result=this.planningQueue.append(move);
        if(!result.ok) {this.patch({error:result.reason});return;}
        this.quotedActionPayment=quotedPayment ?? null;
        this.sendPlan(false);
      } catch(error) {this.patch({error:String(error)});}
      return;
    }
    if (
      s.pending ||
      s.playback ||
      s.seat === undefined ||
      (!(s.view?.activePlayers ?? [s.view?.activePlayer]).includes(s.seat) &&
        !offturnTrade &&
        !(
          typeof move === 'object' && 'QueueChoice' in move &&
          s.view?.earlyChoices?.some((c) => c.key === (move.QueueChoice as { key?: string })?.key)
        ) &&
        !(
          s.view?.civilizationDraft &&
          typeof move === 'object' &&
          'ChooseCivilization' in move &&
          s.view.civilizations?.some((c) => c.name === move.ChooseCivilization)
        ))
    )
      return;
    if ((move === 'Undo' && !s.view?.canUndo) || (move === 'Redo' && !s.view?.canRedo)) return;
    // A known card is a private local view, not a move or a prediction/outbox entry.
    if (this.localCalendar) {
      const local = this.localCalendar;
      const payments = typeof move === 'object' && move !== null
        ? (move as { Response?: { Payment?: Pile[] } }).Response?.Payment : undefined;
      if (move !== 'Undo' && !payments) return;
      this.localCalendar = null;
      this.apply(local.base, { quiet: true, local: true });
      if (move === 'Undo' || !payments?.some(p => Object.values(p).some(Boolean))) return;
      this.submit({ CalendarBury: { turn: local.turn, incident: local.incident, payment: payments[0] } });
      return;
    }
    const known = s.game?.calendar_knowledge;
    if (known?.player === s.seat && known.incident != null &&
        typeof move === 'object' && move !== null &&
        (move as { Playing?: { Custom?: { action?: string } } }).Playing?.Custom?.action === 'Calendar' &&
        this.engine?.tryMove && s.view?.canPlay) {
      try {
        const base = this.raw;
        const opened = this.engine.tryMove(base, JSON.stringify(move), s.seat);
        this.apply(opened, { quiet: true, local: true });
        this.localCalendar = { base, turn: known.turn, incident: known.incident };
      } catch (error) { this.patch({ error: String(error) }); }
      return;
    }
    this.patch({ pending: true, error: '' });
    this.submittedMove = move;
    this.quotedActionPayment =
      quotedPayment && Object.values(quotedPayment).some(Boolean) ? { ...quotedPayment } : null;
    const continuation =
      this.quotedActionPayment || this.quotedInfluenceRangePayment
        ? {
            ...(this.quotedActionPayment ? { actionPayment: { ...this.quotedActionPayment } } : {}),
            ...(this.quotedInfluenceRangePayment
              ? { influenceRangePayment: { ...this.quotedInfluenceRangePayment } }
              : {}),
          }
        : undefined;
    const responseDecision =
      typeof move === 'object' && move !== null && 'Response' in move
        ? this.pendingDecisionKey(s.view, s.seat)
        : undefined;
    const predicted = this.predict(move, s);
    this.outbox.push({
      move,
      print: predicted?.print ?? null,
      announced: !!predicted,
      continuation,
      responseDecision,
    });
    if (this.outbox.length === 1 && !this.sendHead()) return;
    // Show the result immediately. Queries and follow-up moves use the predicted
    // state; the host still validates every move and its state stays authoritative.
    if (predicted) this.apply(predicted.raw, { predicted: true });
  }
  discardFailedQueue() {
    const s=get(this.session);
    if(!s.failedPlan || s.pending) return;
    const move={QueueMoves:{key:s.failedPlan.key,actions:[],waiting:false}};
    this.patch({pending:true,error:''});this.outbox.push({move,print:null,announced:false});
    if(this.outbox.length===1) this.sendHead();
  }
  waitForChoice() { this.deferredExplorer = null; this.sendPlan(true); }
  deferExplorer(position: string, card: number) {
    const s = get(this.session);
    if (!this.planningInfo || this.planningInfo.waiting || s.pending || s.seat === undefined ||
      s.view?.decision?.name !== 'Explorer' ||
      s.view.decision.description !== 'Choose a region to explore' ||
      s.view.decision.origin?.CivilCard !== card ||
      ![21, 22].includes(card) ||
      !s.view.decision.options.some((o) => o.position === position) || !s.game?.board_history?.id) return;
    this.deferredExplorer = {
      seat: s.seat, card, position, round: s.game.round,
      gameId: s.game.board_history.id, planKey: this.planningInfo.key,
      actions: JSON.stringify(this.planningInfo.actions),
    };
    this.sendPlan(true);
  }
  undoQueuedAction() {
    if(!this.planningQueue || get(this.session).pending) return;
    this.planningQueue.undo();this.sendPlan(this.planningInfo?.waiting ?? false);
  }
  private sendPlan(waiting: boolean) {
    if(!this.planningInfo || !this.planningQueue || get(this.session).pending) return;
    const move={QueueMoves:{key:this.planningInfo.key,actions:this.planningQueue.entries.map(e=>e.move),waiting}};
    this.patch({pending:true,error:''});
    this.outbox.push({move,print:null,announced:false});
    if(this.outbox.length===1) this.sendHead();
  }
  /** The visible result of `move`, when it does not depend on hidden information. */
  private predict(move: Move, s: Session): { raw: string; print: string } | null {
    const engine = this.engine;
    if (
      !this.predictions ||
      !engine?.tryMove ||
      !engine.stripSecret ||
      s.analysis ||
      s.seat === undefined ||
      !s.game ||
      !s.view ||
      this.outbox.some((entry) => entry.print === null)
    )
      return null;
    try {
      if (move === 'Undo') {
        // Closing Calendar does not rewind the committed log. An older local
        // snapshot could otherwise incorrectly undo the action before the peek.
        if (calendarDecision(s.game)) return null;
        // Undo patches are stripped from the browser's state: restore the
        // position this seat was shown one step earlier on the same branch.
        const previous = this.undoPreview.previous(s.game, s.view);
        const undone = previous && predictUndo(previous, this.raw);
        if (!undone) return null;
        const raw = engine.stripSecret(undone, s.seat);
        return { raw, print: fingerprint(raw) };
      }
      const prediction = predictMove(
        { tryMove: engine.tryMove, stripSecret: engine.stripSecret },
        this.raw,
        move,
        s.seat,
      );
      return 'raw' in prediction ? prediction : null;
    } catch (error) {
      // A trapped engine must not be exercised for optional work again.
      if (isTrap(error)) this.predictions = false;
      return null;
    }
  }
  private sendHead() {
    const head = this.outbox[0];
    if (!this.commands.move(JSON.stringify(head.move))) {
      this.handleError('The action could not be sent. Please try again.');
      return false;
    }
    clearTimeout(this.refreshTimer);
    this.refreshTimer = setTimeout(() => {
      // A slow acknowledgement does not invalidate deterministic local moves.
      // Keep them (and Undo) usable while refreshing the authoritative state.
      this.commands.fetchState();
      if (get(this.session).pending) this.patch({ error: WAITING });
    }, 8000);
    return true;
  }
  /**
   * Withdraws every prediction: unsent moves are dropped, and the sent move is
   * still awaited, but any new server state now counts as its result.
   */
  private settleToConfirmed() {
    clearTimeout(this.refreshTimer);
    const head = this.outbox[0];
    this.outbox = head ? [{ ...head, print: null }] : [];
    if (this.outbox.length > 0 || this.raw !== this.confirmedRaw) {
      this.showConfirmed();
      if (head) this.patch({ pending: true });
    }
  }
  /** Rewinds the display to the last state received from the host, without effects. */
  private showConfirmed() {
    if (!this.confirmedRaw || this.raw === this.confirmedRaw) return;
    this.apply(this.confirmedRaw, { quiet: true });
    // The withdrawn move's "Game updated." no longer applies.
    clearTimeout(this.timer);
    this.patch({ toast: '' });
  }
  playContextualCard(id: number, context: CardContext) {
    const s = get(this.session);
    if (s.pending || s.playback) return;
    const card = contextualCards(s.view, context).find((offer) => offer.card.id === id)?.card;
    if (!card?.action) return;
    this.cardContinuation = {
      id,
      mode: s.mode,
      city: s.city,
      cityTab: s.cityTab,
      selection: structuredClone(s.selection),
      collectVariant: s.collectVariant,
      ballcourts: s.ballcourts,
      selectedAdvance: s.selectedAdvance,
      happinessSteps: { ...s.happinessSteps },
      happinessVariant: s.happinessVariant,
      happinessCity: s.happinessCity,
      happinessLawgiver: s.happinessLawgiver,
    };
    this.submit(card.action, card.cost);
  }
  collect() {
    const s = get(this.session);
    const variant = s.view?.collectActions?.find(
      (a) => JSON.stringify(a.value) === JSON.stringify(s.collectVariant),
    );
    if (s.preview) this.submit(s.preview.action, variant?.payment);
  }
  usesPlatformChat(s: Session = get(this.session)): boolean {
    return Boolean(s.platformChat && s.view?.teams?.length);
  }
  openChat() {
    if (this.usesPlatformChat()) {
      this.chat.setOpen(false);
      this.commands.openChat();
      return;
    }
    this.setTab('chat');
  }
  setTab(tab: 'journal' | 'chat') {
    if (tab === 'chat' && this.usesPlatformChat()) {
      this.chat.setOpen(false);
      this.commands.openChat();
      return;
    }
    this.chat.setOpen(tab === 'chat');
    this.patch({ tab, activityOpen: true, mode: 'overview', tilePanel: false, abilitiesOpen: false });
  }
  closeActivity() {
    this.chat.setOpen(false);
    this.patch({ activityOpen: false, inspection: null });
  }
  researchReferenceView(player?: number): View | null {
    if (!this.engine || !this.raw) return null;
    // The browser only has the server-filtered state. Inspecting public research
    // must not change the viewer's seat, decision, selection, or available filter.
    const s = get(this.session);
    // Public advances already live in the spectator's player overview. Never
    // manufacture another seat's action offers, even from a filtered snapshot.
    if (s.seat === undefined) return s.view;
    return JSON.parse(
      this.engine.webView(this.raw, player ?? s.seat),
    ) as View;
  }
  notify(toast: string) {
    clearTimeout(this.timer);
    this.patch({ toast });
    this.timer = setTimeout(() => this.patch({ toast: '' }), 4000);
  }
  destroy() {
    this.undoPreview.clear();
    this.outbox = [];
    clearTimeout(this.battleTimer);
    this.destroyed = true;
    clearTimeout(this.playbackTimer);
    clearTimeout(this.effectTimer);
    clearTimeout(this.timer);
    clearTimeout(this.refreshTimer);
    this.chatOff();
    this.clearBattleSounds();
    clearTimeout(this.liveActionTimer);
    this.audio.destroy();
  }
}
