<script lang="ts">
  import { printedCardName } from './card-names';
  import { showActionMarkers } from './action-markers';
  import { turnActions } from './turn-actions';
  import { formatPoints } from './score';
  import { currentLocale, translateText } from './localization';
  const translate = $derived((value: string) => translateText(value, $currentLocale));
  import UndoControl from './UndoControl.svelte';
  import CollectionBonusHints from './CollectionBonusHints.svelte';
  import BarbarianIcon from './BarbarianIcon.svelte';
  import OwnershipSymbol from './OwnershipSymbol.svelte';
  import MapGuide from './MapGuide.svelte';
  import UnitIcon from './UnitIcon.svelte';
  import CitySiteIcon from './CitySiteIcon.svelte';
  import PlaybackPanel from './PlaybackPanel.svelte';
  import CardReferenceDialog from './CardReferenceDialog.svelte';
  import { cardReferences, type CardReference, type CardRule } from './card-reference';
  import InfluenceFlow from './InfluenceFlow.svelte';
  import BattlePlayback from './BattlePlayback.svelte';
  import PublicEffects from './PublicEffects.svelte';
  import ActiveEffectsDialog from './ActiveEffectsDialog.svelte';
  import EventReveal from './EventReveal.svelte';
  import EventMarkers from './EventMarkers.svelte';
  import CivilizationPicker from './CivilizationPicker.svelte';
  import TilePanel from './TilePanel.svelte';
  import TileInspection from './TileInspection.svelte';
  import { onMount } from 'svelte';
  import {
    Skull,
    Map as MapIcon,
    Landmark,
    Compass,
    Wheat,
    Trees,
    Mountain,
    Lightbulb,
    Coins,
    Smile,
    Drama,
    Link,
    BookOpen,
    ScrollText,
    MessageCircle,
    ArrowRight,
    ArrowRightLeft,
    ArrowLeft,
    Check,
    Plus,
    Minus,
    Maximize,
    Minimize,
    Layers,
    Trophy,
    Flag,
    X,
    ChevronRight,
    Hourglass,
    GraduationCap,
    Target,
    MapPin,
    Hammer,
    Footprints,
    Users,
    Swords,
    Volume2,
    VolumeX,
    Eye,
    Shapes,
    RotateCw,
    Zap,
    Ship,
    Route,
    Frown,
    Meh,
    Crown,
    Sparkles,
    ShieldCheck,
    CircleSlash,
    TriangleAlert,
    Hexagon,
    History,
    Play,
    Info,
  } from 'lucide-svelte';
  import { mountChat } from '@boardgamers/protocol/chat/dom';
  import { chatPlayerColor, chatPlayerIndex } from './chat-presentation';
  import { World } from './board';
  import { militarySummary } from './strategy';
  import { positionStrategyKey } from './strategy-key';
  import ResearchTree from './ResearchTree.svelte';
  import { researchDecision, mapDecisionOptions } from './decision-controls';
  import CityPanel from './CityPanel.svelte';
  import HappinessPanel from './HappinessPanel.svelte';
  import SettlerPanel from './SettlerPanel.svelte';
  import ExplorationPanel from './ExplorationPanel.svelte';
  import ScoreDialog from './ScoreDialog.svelte';
  import WondersDialog from './WondersDialog.svelte';
  import WonderReferenceDialog from './WonderReferenceDialog.svelte';
  import HowToPlay from './HowToPlay.svelte';
  import CardReveal from './CardReveal.svelte';
  import ActivationStatus from './ActivationStatus.svelte';
  import ResourceAmount from './ResourceAmount.svelte';
  import ResourceText from './ResourceText.svelte';
  import ObjectiveCondition from './ObjectiveCondition.svelte';
  import CivilizationEmblem from './CivilizationEmblem.svelte';
  import { civilizationAccent } from './civilization-theme';
  import CityFacts from './CityFacts.svelte';
  import CollectionCapacity from './CollectionCapacity.svelte';
  import ContextualCards from './ContextualCards.svelte';
  import DecisionPanel from './DecisionPanel.svelte';
  import EarlyChoices from './EarlyChoices.svelte';
  import EarlyChoiceBadge from './EarlyChoiceBadge.svelte';
  import CombatJournal from './CombatJournal.svelte';
  import CombatEstimate from './CombatEstimate.svelte';
  import { combatJournal } from './combat-journal';
  import { isSameActionTitle, journalBlocks } from './journal-groups';
  import ActionCardsDialog from './ActionCardsDialog.svelte';
  import TeammateCards from './TeammateCards.svelte';
  import { activeCityAbility, leaderModifierAbilities } from './abilities';
  import { activeInfluence } from './influence';
  import { mobilePanels } from './mobile-panels';
  import AbilitiesPanel from './AbilitiesPanel.svelte';
  import type { Controller } from './controller';
  import type { Resource, JournalEntry, View, WonderCard } from './types';
  import { researchReferences, type ResearchReference } from './research-links';
  import { resources, resourceNames, playerColor, playerSymbol } from './types';
  import { journal, pileText } from './model';
  import {
    collectionYield,
    collectionBonusLabel,
    collectionBonusIndicators,
    collectionStorageWaste,
  } from './collection-yield';
  import CollectionIndicators from './CollectionIndicators.svelte';
  import { movementBonus } from './movement-bonus';
  import { sinceLastTurn, journalReplayStarts } from './playback';
  import { headerResources } from './header-resources';
  import AgeTrack from './AgeTrack.svelte';
  import { roundProgress, personalRoundLabel } from './round-progress';
  import { hasTeams, incomingCount } from './team-trade';
  import CardTradeControls from './CardTradeControls.svelte';
  import TeamTradeDialog from './TeamTradeDialog.svelte';

  let viewportWidth = $state(0);
  let { controller, desktopPlanning = false, concurrentPreview }: { controller: Controller; desktopPlanning?: boolean; concurrentPreview?: { pending: boolean; waiting: boolean; seat: number; other: string; label?: string; pendingPlayer?: number; queued: number; ended: boolean; onUndo: () => void; onWait: () => void } } = $props();
  const desktopPlanningEnabled = $derived(desktopPlanning && viewportWidth >= 1200);
  const session = $derived(controller.panelSession);
  const queueControls = $derived(concurrentPreview ?? ($session.planning ? {
    ...$session.planning,pending:true,seat:0,onUndo:()=>controller.undoQueuedAction(),onWait:()=>controller.waitForChoice(),
  } : undefined));
  const planningQueue = $derived(!!queueControls?.pending && queueControls.seat === 0);
  let earlyPanel = $state<'cities' | 'abilities' | 'first' | null>(null);
  const earlyOffers = $derived(!$session.playback ? $session.view?.earlyChoices ?? [] : []);
  const earlyAdvances = $derived(earlyOffers.filter(o => o.key.endsWith('/advance')));
  const earlyAdvance = $derived(earlyAdvances[0]);
  const earlyFirst = $derived(earlyOffers.filter(o => o.key.endsWith(':first')));
  const earlyCities = $derived(earlyOffers.filter(o => o.key.endsWith('/raze')));
  const earlyObjectives = $derived(earlyOffers.filter(o => o.key.includes(':objective:')));
  const earlyPeople = $derived(earlyOffers.filter(o => o.key.endsWith('/offer')));
  const earlyAbilities = $derived(earlyOffers.filter(o => !o.key.endsWith('/advance') && !o.key.endsWith('/raze') && !o.key.includes(':objective:') && !o.key.endsWith('/offer') && !o.key.endsWith('/government') && !o.key.endsWith(':first')));
  const panelOffers = $derived(earlyPanel === 'cities' ? earlyCities : earlyPanel === 'abilities' ? earlyAbilities : earlyPanel === 'first' ? earlyFirst : []);
  function openEarly(panel: 'cities' | 'abilities' | 'first') {
    earlyPanel = earlyPanel === panel ? null : panel;
    controller.closeActivity();
    const offer = earlyPanel === 'cities' ? earlyCities[0] : undefined;
    controller.patch({ mode: 'overview', tilePanel: false, abilitiesOpen: false, earlyRaze: offer ? {
      key: offer.key,
      positions: offer.options.flatMap(o => (o.response as {SelectPositions?: string[]}).SelectPositions ?? []),
      selected: (offer.selected as {SelectPositions?: string[]} | null)?.SelectPositions?.[0] ?? null,
    } : undefined });
  }

  // Preserve reference boundaries: opening panels or changing a selection does
  // not require parsing the whole journal or recalculating recap history.
  const game = $derived($session.game);
  const view = $derived($session.view);
  const seat = $derived($session.seat);
  const pending = $derived($session.pending);
  const playback = $derived($session.playback);
  const inspection = $derived($session.inspection);
  const replaying = $derived(!!playback);
  const lastTurn = $derived(game ? sinceLastTurn(game, seat) : null);
  let boardHost: HTMLDivElement;
  let world: World;
  let boardError = $state('');
  let effectsOpen = $state(false);
  let tradeOpen = $state(false);
  let immediateTradeSeen = $state<string | null>(null);
  $effect(() => {
    const offer = view?.teamTrading?.offers.find(o => o.to === seat && o.mode === 'AskNow');
    const key = offer ? `${seat}:${offer.id}` : null;
    if (!key) immediateTradeSeen = null;
    else if (!replaying && key !== immediateTradeSeen) {
      immediateTradeSeen = key;
      tradeOpen = true;
    }
  });

  let fullscreenEnabled = $state(false);
  let fullscreen = $state(false);
  let confirmEnd = $state(false);
  let cardReference = $state<CardRule | null>(null);
  let wonderReference = $state<WonderCard | null>(null);
  const journalCards = $derived(cardReferences(view));
  function showJournalCard(reference: CardReference) {
    cardReference = reference.card;
  }
  let researchReference = $state<{ target: ResearchReference; view: View } | null>(null);
  let seaTooltipDismissed = $state(false);
  let mapMinimized = $state(false);
  let mapModalMinimized = $state(false);
  const panelVisibilityKey = $derived(
    JSON.stringify([
      $session.seat,
      $session.game?.log_index,
      $session.mode,
      $session.view?.decision?.name,
      !!$session.view?.explorationDecision,
      $session.help,
      $session.cardsOpen,
      $session.wondersOpen,
      $session.objectivesOpen,
      $session.scorePlayer,
      $session.abilitiesOpen,
      $session.activityOpen,
      $session.tab,
    ]),
  );
  const icons = {
    food: Wheat,
    wood: Trees,
    ore: Mountain,
    ideas: Lightbulb,
    gold: Coins,
    mood_tokens: Smile,
    culture_tokens: Drama,
    captives: Link,
  };
  const journalTokenIcons = {
    ...icons,
    action: Zap,
    wonder: Landmark,
    objective: Target,
    card: Layers,
    research: GraduationCap,
    city: Landmark,
    unit: Users,
    happy: Smile,
    neutral: Meh,
    angry: Frown,
    event: Hourglass,
  };
  const journalIcons = {
    setup: Landmark,
    collect: Wheat,
    research: GraduationCap,
    objective: Target,
    'end-turn': Flag,
    move: Footprints,
    build: Hammer,
    recruit: Users,
    combat: Swords,
    card: Layers,
    event: ScrollText,
  };
  let current = $derived($session.game?.players.find((p) => p.id === ($session.inspection?.subject ?? $session.seat)));
  // Replay uses the displayed frame's public budget, never the live panel view.
  const resourcePlayer = $derived(headerResources({ game, view, seat, playback, inspection }));
  const visibleResources = $derived(
    resources.filter((r) => r !== 'captives' || !!resourcePlayer?.resources?.captives),
  );
  let city = $derived($session.view?.cities.find((c) => c.position === $session.city));
  const collectionVariant = $derived(
    ($session.view?.collectActions ?? []).find(
      (a) => JSON.stringify(a.value) === JSON.stringify($session.collectVariant),
    ),
  );

  const collectionFree = $derived(collectionVariant?.free ?? false);
  const collectionCost = $derived(collectionVariant?.payment ?? {});
  const collectionCostLabel = $derived(
    [
      Object.values(collectionCost).some(Boolean) ? `Pay ${pileText(collectionCost)}` : '',
      collectionFree ? '0 actions' : '1 action',
    ]
      .filter(Boolean)
      .join(' · '),
  );
  let identity = $derived($session.view?.players.find((p) => p.index === $session.seat));
  const teams = $derived($session.view?.teams ?? null);
  const myTeam = $derived(identity?.team ?? null);
  const incomingTrades = $derived(incomingCount(view?.teamTrading?.offers, seat));
  const pendingAskNow = $derived(view?.teamTrading?.offers.find(o => o.mode === 'AskNow') ?? null);
  const usesPlatformChat = $derived(Boolean($session.platformChat && teams?.length));
  const brandContext = $derived(
    [
      $session.game?.options?.variant === 'Builder' ? 'Builder' : '',
      teams?.length || hasTeams($session.game?.options) ? 'Teams' : '',
      !replaying && view?.civilizationDraft ? 'Civilization draft' : '',
    ]
      .filter(Boolean)
      .join(' · '),
  );
  // Public overview only: never borrow the active seat's webView or decisions.
  const spectatedPlayer = $derived(seat === undefined && !view?.civilizationDraft
    ? view?.players.find((p) => p.index === view.activePlayer)
    : undefined);
  const inspectToolbar = $derived(!view?.canPlay && !view?.stopMovement);
  const inspectionSubject = $derived(seat ?? spectatedPlayer?.index);
  const inspectionData = $derived(view?.publicInspection?.find(p => p.subject === inspectionSubject));
  function inspectPublic(section: import('./types').InspectionSection) {
    confirmEnd = false;
    earlyPanel = null;
    controller.inspect(section);
  }
  const playerTurns = $derived(
    roundProgress(
      $session.playback || $session.view?.civilizationDraft ? null : $session.game,
      $session.view?.players ?? [],
      $session.view?.turnOrder,
    ),
  );
  const roundHint = $derived(
    personalRoundLabel(
      $session.game?.round ?? 1,
      playerTurns.find((p) => p.player.index === $session.seat)?.status,
    ),
  );
  const activePlayers = $derived(
    $session.game?.state === 'Finished' || $session.playback
      ? []
      : queueControls?.pending ? (queueControls.waiting ? [queueControls.pendingPlayer ?? 1] : [$session.seat ?? 0, queueControls.pendingPlayer ?? 1]) : ($session.view?.activePlayers ?? ($session.view ? [$session.view.activePlayer] : [])),
  );
  const choosingPlayer = $derived(
    !!$session.view?.civilizationDraft || !!$session.game?.events?.length || ($session.game?.round ?? 0) > 3,
  );
  const waiting = $derived(
    !$session.playback && $session.view?.waitingFor?.player !== $session.seat
      ? $session.view?.waitingFor
      : null,
  );
  const readyObjectives = $derived(
    waiting && $session.seat !== undefined
      ? ($session.game?.players.find((p) => p.id === $session.seat)?.objective_opportunities ?? []).map(
          (name) => printedCardName(name, 'objective'),
        )
      : [],
  );
  const journalOpen = $derived($session.activityOpen && $session.tab === 'journal');
  let journalScroll = 0;
  function journalViewport(node: HTMLDivElement) {
    node.scrollTop = journalScroll;
  }
  let log = $derived(
    journalOpen && game ? journalBlocks(combatJournal(journal(game, view ?? undefined))) : [],
  );
  const journalStarts = $derived(journalOpen && game ? journalReplayStarts(game) : new Map<string, number>());
  const researchCatalog = $derived(
    view && (view.advances.length ? view : controller.researchReferenceView()),
  );
  function showJournalResearch(target: ResearchReference) {
    if (seat === undefined) {
      const player = target.player ?? spectatedPlayer?.index;
      if (player !== undefined) controller.patch({ scorePlayer: player, scoreTab: 'advances', scoreObjective: null });
      return;
    }
    const view = controller.researchReferenceView(target.player);
    if (view) researchReference = { target, view };
  }
  function showJournalObjective(target: { name: string; player: number }) {
    controller.patch({ scorePlayer: target.player, scoreTab: 'objectives', scoreObjective: target.name });
  }
  const coordinateInteraction = {
    onCoordinate: (position: string | null) => world?.highlightCoordinate(position),
    onLocate: (position: string) => {
      world?.locateCoordinate(position);
      controller.closeActivity();
    },
  };
  let mapPositions = $derived(new Set($session.game?.map.tiles.map(([position]) => position) ?? []));
  let totalActions = $derived($session.game?.actions_left ?? 0);
  const canEndTurn = $derived(!!$session.view?.canEndTurn && !(planningQueue && queueControls?.ended));
  let readyToEnd = $derived(canEndTurn && totalActions === 0);
  const tradeWarning = $derived($session.view?.endTurnTradeWarning);
  $effect(() => {
    if (!canEndTurn) confirmEnd = false;
  });
  let collectAvailable = $derived($session.view?.cities.some((c) => !c.reason && c.choices.length > 0));
  let researchAvailable = $derived($session.view?.advances.some((a) => !!a.action));
  let researchChoice = $derived(researchDecision($session.view));
  let mapDecision = $derived(mapDecisionOptions($session.view?.decision).length > 0);
  let cityActionsAvailable = $derived(
    $session.view?.cityActions.some(
      (c) =>
        c.buildings.some((b) => b.choices.length > 0) ||
        c.recruits.some((r) => !r.reason && r.available > 0) ||
        c.leaders?.some((l) => l.reason === null) ||
        c.happiness.some((h) => !!h.action),
    ),
  );
  let happinessAvailable = $derived(
    !replaying && !pending && !!view?.canPlay &&
      (view.happinessActions ?? []).some((variant) =>
        view!.cityActions.some((city) => city.happiness.some((target) => {
          try {
            return !!controller.query<{ action: unknown }>({
              kind: 'happiness', cities: [[city.position, target.steps]],
              variant: variant.value, lawgiver: !!target.lawgiver,
            }).action;
          } catch { return false; }
        })),
      ),
  );
  let recruitAvailable = $derived(
    !$session.inspection && !$session.playback &&
      $session.view?.cityActions.some(
        (c) =>
          c.recruits.some((r) => !r.reason && r.available > 0) || c.leaders?.some((l) => l.reason === null),
      ),
  );
  let settlersAvailable = $derived(
    !!$session.view?.stopMovement ||
      (!!$session.view?.canPlay &&
        totalActions > 0 &&
        (!!$session.view?.units?.length || !!$session.view?.nomadCities?.length)),
  );
  let abilitiesAvailable = $derived(
    !$session.inspection && !replaying &&
      !pending &&
      (!!view?.specialActions?.length ||
        leaderModifierAbilities($session).length > 0 ||
        !!(view && controller.shogunateDraftOffers().length)),
  );
  let objectiveDecision = $derived($session.playback ? null : $session.view?.objectiveDecision);
  let choiceDecision = $derived($session.playback ? null : $session.view?.choiceDecision);
  const hasDecision = $derived(
    !!($session.view?.decision || choiceDecision || objectiveDecision || $session.view?.explorationDecision),
  );
  const currentTurnActions = $derived(turnActions(game, view, !!playback));
  const movesLeft = $derived(
    $session.view?.movementLeft ??
      (typeof $session.game?.state === 'object' &&
      $session.game.state !== null &&
      'Movement' in $session.game.state
        ? ((
            $session.game.state as { Movement?: { movement_actions_left?: number } }
          ).Movement?.movement_actions_left ?? 0)
        : 0),
  );
  let activeMovementBonus = $derived(movementBonus($session.game));
  let actionTitle = $derived(
    $session.playback
      ? 'Replay · Browse game details'
      : $session.pending
        ? 'Confirming…'
        : $session.seat === undefined
          ? 'Spectating'
          : waiting
            ? `Waiting for ${$session.view?.players.find((p) => p.index === waiting.player)?.civilization ?? 'another player'}`
            : $session.game?.state === 'Finished'
              ? 'Game over'
              : $session.view?.decision
                ? $session.view.decision.endOfAge
                  ? 'End of age'
                  : printedCardName($session.view.decision.name)
                : $session.view?.explorationDecision
                  ? 'Place explored terrain'
                  : choiceDecision
                    ? 'Choose a bonus'
                    : objectiveDecision
                      ? 'Objective available'
                      : $session.view?.stopMovement
                        ? activeMovementBonus
                          ? `${activeMovementBonus.source} moves`
                          : 'Moving units'
                        : pendingAskNow?.to === seat
                          ? 'Trade offer'
                          : pendingAskNow?.from === seat
                            ? 'Waiting for trade answer'
                            : readyToEnd
                              ? 'Ready to end turn'
                              : $session.view?.canPlay
                                ? 'Your turn'
                                : `${$session.view?.players.find((p) => p.index === $session.view?.activePlayer)?.civilization ?? 'Opponent'}’s turn`,
  );
  onMount(() => {
    fullscreenEnabled = document.fullscreenEnabled;
    const updateFullscreen = () => {
      fullscreen = !!document.fullscreenElement;
    };
    updateFullscreen();
    document.addEventListener('fullscreenchange', updateFullscreen);
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || document.fullscreenElement || document.querySelector('dialog[open]'))
        return;
      if ($session.playback) {
        controller.endPlayback();
        return;
      }
      if ($session.seaRoutes) controller.showSeaRoutes(false);
      if ($session.tradeRoutes) controller.showTradeRoutes(false);
      if ($session.cardDraws.length) controller.patch({ cardDraws: [] });
      dismissMapDetails();
    };
    document.addEventListener('keydown', escape);
    let off: (() => void) | undefined;
    try {
      world = new World(
        boardHost,
        (p, pick) => {
          if (mapModalMinimized) return;
          if (
            !mapMinimized &&
            ($session.activityOpen ||
              ($session.abilitiesOpen && !activeCityAbility($session) && !activeInfluence($session)) ||
              confirmEnd)
          )
            dismissMapDetails();
          controller.selectTile(p, pick);
        },
        () => controller.audio.play('hover'),
        dismissMapDetails,
      );
      off = session.subscribe((s) => world.update(s));
    } catch (e) {
      boardError =
        'The 3D map could not start on this device. You can still select your city and collect resources with the controls.';
    }
    return () => {
      document.removeEventListener('keydown', escape);
      document.removeEventListener('fullscreenchange', updateFullscreen);
      off?.();
      world?.destroy();
    };
  });
  export function renderThumbnail(width: number, height: number) {
    return world?.thumbnail(width, height) ?? null;
  }
  async function toggleFullscreen() {
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await document.documentElement.requestFullscreen();
    } catch {
      controller.patch({ error: 'Fullscreen is unavailable in this browser.' });
    }
  }
  function chatPanel(node: HTMLElement) {
    const panel = mountChat(node, {
      chat: controller.chat,
      openPlayer: controller.commands.openPlayer,
      renderAuthor(message) {
        if (message.type === 'system') return node.ownerDocument.createDocumentFragment();
        const index = chatPlayerIndex(
          message,
          $session.game?.players ?? [],
          controller.chat.snapshot.mentions,
        );
        const author = node.ownerDocument.createElement(index === undefined ? 'strong' : 'button');
        author.className = 'chat-author';
        author.setAttribute('translate', 'no');
        if (index !== undefined) {
          author.style.color = chatPlayerColor(index, $session);
          if ($session.colorBlind) {
            const symbol = node.ownerDocument.createElement('span');
            symbol.className = 'chat-player-symbol';
            symbol.setAttribute('aria-hidden', 'true');
            symbol.textContent = playerSymbol(index, $session.playerSymbols);
            author.append(symbol);
          }
          author.setAttribute('type', 'button');
          author.addEventListener('click', () => controller.commands.openPlayer(index));
        }
        author.append(node.ownerDocument.createTextNode(message.author ?? 'Game'));
        return author;
      },
      labels: {
        title: 'Chat',
        empty: 'No messages yet.',
        placeholder: 'Message…',
      },
    });
    controller.chat.setOpen($session.activityOpen && $session.tab === 'chat');
    let identity = '';
    let chatVisible = false;
    let scrollFrame: number | undefined;
    const unsubscribe = controller.session.subscribe((state) => {
      const visible = state.activityOpen && state.tab === 'chat';
      if (visible !== chatVisible) {
        chatVisible = visible;
        if (scrollFrame !== undefined) cancelAnimationFrame(scrollFrame);
        scrollFrame = visible ? requestAnimationFrame(() => {
          scrollFrame = undefined;
          const messages = node.querySelector<HTMLElement>('.chat-messages');
          if (messages) messages.scrollTop = messages.scrollHeight;
        }) : undefined;
      }
      const next = JSON.stringify([
        state.dark,
        state.colorBlind,
        state.playerColors,
        state.playerSymbols,
        state.game?.players.map((player) => [player.id, player.name]),
      ]);
      if (identity === next) return;
      identity = next;
      panel.refresh();
    });
    return {
      destroy: () => {
        unsubscribe();
        if (scrollFrame !== undefined) cancelAnimationFrame(scrollFrame);
        panel.destroy();
      },
    };
  }
  function measureActionBar(node: HTMLElement) {
    const layout = node.parentElement!;
    const update = () => layout.style.setProperty('--action-bar-bottom', `${node.offsetTop + node.offsetHeight + 12}px`);
    const observer = new ResizeObserver(update);
    observer.observe(node);
    update();
    return { destroy: () => observer.disconnect() };
  }
  function showDialog(node: HTMLDialogElement) {
    node.showModal();
    return { destroy: () => node.close() };
  }
  function closeHelp() {
    controller.patch({ help: false });
  }
  function closeAction() {
    earlyPanel = null;
    confirmEnd = false;
    controller.patch({
      earlyRaze: undefined,
      mode: 'overview',
      tilePanel: false,
      collectionTile: null,
      moveTarget: null,
      moveDestination: null,
      selection: [],
      preview: null,
      error: '',
    });
  }
  function dismissMapDetails() {
    if ($session.pending || mapMinimized) return;
    world?.clearCoordinate();
    controller.closeActivity();
    controller.patch({ focus: $session.city, abilitiesOpen: false, seaRouteStart: null });
    closeAction();
  }
  function openResearch() {
    earlyPanel = null;
    controller.patch({earlyRaze: undefined});
    confirmEnd = false;
    controller.closeActivity();
    controller.patch({
      mode: 'research',
      tilePanel: false,
      selectedAdvance: (earlyAdvance?.selected as {SelectAdvance?: string} | null)?.SelectAdvance ?? null,
      error: '',
      abilitiesOpen: false,
    });
  }
  function toggleActivity(tab: 'journal' | 'chat') {
    confirmEnd = false;
    if (tab === 'chat' && usesPlatformChat) {
      controller.openChat();
      return;
    }
    if ($session.activityOpen && $session.tab === tab) controller.closeActivity();
    else controller.setTab(tab);
  }
  function closeObjectives() {
    controller.patch({ objectivesOpen: false });
  }
</script>

<svelte:window bind:innerWidth={viewportWidth} />

{#snippet journalRow(entry: JournalEntry, outcome = false, parentStart?: number, group?: JournalEntry['actionGroup'])}
  {@const startFrame = journalStarts.get(entry.id.split('-').slice(0, 4).join('-'))}
  {@const replayable = !$session.analysis && !$session.pending && startFrame !== undefined && (!outcome || startFrame !== parentStart)}
  {@const selected = $session.playback?.journalEntryId === entry.id}
  {@const EntryIcon = journalIcons[entry.kind]}
  {@const research = researchReferences(researchCatalog, entry.player)}
  {@const objectives =
    $session.view?.players
      .find((p) => p.index === entry.player)
      ?.completedObjectives?.map((o) => ({ name: o.name, player: entry.player! })) ?? []}
  {@const sameActor = !!group && entry.player !== undefined && entry.player === group.player}
  {@const redundantTitle = !!group && isSameActionTitle(entry, group)}
  {@const inBlock = !!group && !entry.event && !entry.combat}
  {@const inlineActor = inBlock && !sameActor && !!entry.civilization}
  {@const hideTitle = redundantTitle && !outcome}
  {@const hideHeading = sameActor && hideTitle}
  {@const inlineRow =
    inBlock &&
    !hideHeading &&
    ((entry.tokens.length > 0 && entry.notes.length === 0) ||
      (entry.tokens.length === 0 && entry.notes.length === 1 && entry.notes[0].length <= 48))}
  <article
    class:journal-event={!!entry.event}
    class:journal-outcome={outcome}
    class:journal-combat={!!entry.combat}
    class:journal-grouped-row={inBlock}
    class:journal-inline-row={inlineRow}
    class:journal-replayable={replayable}
    class:journal-selected={selected}
  >
    {#if replayable}<button
        class="journal-replay"
        title="Replay from here"
        aria-label="Replay from here"
        aria-pressed={selected}
        onclick={() => controller.startJournalPlayback(entry.id)}
      ><Play size={14} /></button>{/if}
    {#if !inBlock}
      <span
        class="journal-symbol"
        aria-hidden="true"
        style={`--player:${playerColor(entry.player ?? 0, $session.colorBlind, $session.playerColors)}`}
      >
        {#if entry.civilization}<CivilizationEmblem
            civilization={entry.civilization}
            size={23}
          />{:else}<EntryIcon size={17} />{/if}
      </span>
    {/if}
    {#if !hideHeading}
      <div class="journal-heading">
        {#if inlineActor}<span
            class="journal-inline-actor"
            style={`--player:${playerColor(entry.player ?? 0, $session.colorBlind, $session.playerColors)}`}
          ><span class="journal-inline-emblem" aria-hidden="true"><CivilizationEmblem
              civilization={entry.civilization!}
              size={15}
            /></span><strong>{entry.civilization}</strong></span>{:else if entry.civilization && !sameActor}<strong>{entry.civilization}</strong>{/if}
        {#if !outcome && !hideTitle}<span class:journal-event-title={!!entry.event}
            >{#if !entry.event}<EntryIcon size={13} aria-hidden="true" />{/if}{#if entry.card}<span>Action card · <button
              class="journal-research-link"
              title={`View ${printedCardName(entry.card.name)} rules`}
              onclick={() => showJournalCard({ name: entry.card!.name, card: entry.card! })}
              >{printedCardName(entry.card.name)}</button></span>{:else}<ResourceText
              text={entry.event || entry.kind === 'event' ? printedCardName(entry.title) : entry.title}
              {research}
              onResearch={showJournalResearch}
              cards={journalCards}
              onCard={showJournalCard}
              positions={mapPositions}
              {...coordinateInteraction}
            />{/if}</span
          >{/if}
      </div>
    {/if}
    {#if entry.combat}<CombatJournal
        combat={entry.combat}
        {researchCatalog}
        onResearch={showJournalResearch}
      />
      {#each entry.combat.outcomes as effect}{@render journalRow(effect, true, startFrame)}{/each}
    {/if}
    {#if entry.tokens.length}<div class="journal-deltas">
        {#each entry.tokens as token}{@const TokenIcon = journalTokenIcons[token.icon]}
          <span
            class="journal-delta"
            class:gain={token.tone === 'gain'}
            class:loss={token.tone === 'loss'}
            title={token.description}
            aria-label={token.description}
          >
            {#if token.value}<b aria-hidden="true">{token.value}</b>{/if}<TokenIcon
              size={14}
              aria-hidden="true"
            />
            <span class:sr-only={token.compact}
              ><ResourceText
                text={token.label}
                {research}
                onResearch={showJournalResearch}
                cards={journalCards}
                onCard={showJournalCard}
                positions={mapPositions}
                {...coordinateInteraction}
              /></span
            >
          </span>
        {/each}
      </div>{/if}
    {#if entry.notes.length}<div class="journal-notes">
        {#each entry.notes as note}
          <p>
            <ResourceText
              text={note}
              {objectives}
              onObjective={showJournalObjective}
              {research}
              onResearch={showJournalResearch}
              cards={journalCards}
              onCard={showJournalCard}
              positions={mapPositions}
              {...coordinateInteraction}
            />
          </p>
        {/each}
      </div>{/if}
    {#if entry.collection}
      {#each entry.collection.effects as effect}
        <div class="collection-included">
          <span
            ><GraduationCap size={13} aria-hidden="true" /><ResourceText
              text={effect.source}
              {research}
              onResearch={showJournalResearch}
              cards={journalCards}
              onCard={showJournalCard}
            /></span
          >
          {#each effect.tokens as token}{@const Icon = journalTokenIcons[token.icon]}
            <span title={token.description} aria-label={token.description}
              >{token.value}<Icon size={13} aria-hidden="true" /></span
            >
          {/each}<small>included</small>
        </div>
      {/each}
      <details class="collection-sources">
        <summary aria-label={`Collection sources for ${entry.title.split(' · ')[1]}`}>
          {#if entry.collection.city}<CollectionCapacity {...entry.collection.city} /><span aria-hidden="true"
              >·</span
            >{/if}
          <span
            ><Hexagon size={13} aria-hidden="true" />{entry.collection.tiles.reduce(
              (sum, tile) => sum + tile.times,
              0,
            )} collected</span
          ><ChevronRight size={13} />
        </summary>
        {#if entry.collection.city}<p class="collection-structures">
            {entry.collection.city.structures.join(' + ')}
          </p>{/if}
        {#each entry.collection.tiles as tile}
          <div class="collection-source">
            <ResourceText text={tile.position} positions={mapPositions} {...coordinateInteraction} />
            <ResourceAmount
              pile={Object.fromEntries(Object.entries(tile.pile).map(([r, n]) => [r, n! * tile.times]))}
            />
          </div>
        {/each}
      </details>
    {/if}

    {#if entry.event}
      {#each entry.event.outcomes as effect (effect.id)}
        {@render journalRow(effect, true, startFrame)}
      {/each}
      {#each entry.event.explanations as explanation}
        {@const faction = $session.game?.players.find((p) => p.id === explanation.player)?.civilization}
        <div class="event-explanation">
          {#if explanation.protected}<ShieldCheck size={15} aria-hidden="true" />{:else}<CircleSlash
              size={15}
              aria-hidden="true"
            />{/if}
          <div>
            {#if faction}<strong>{faction}</strong>{/if}<span
              ><ResourceText
                text={explanation.text}
                research={researchReferences(researchCatalog, explanation.player)}
                onResearch={showJournalResearch}
                cards={journalCards}
                onCard={showJournalCard}
              /></span
            >
          </div>
        </div>
      {/each}
      {#if entry.event.pending}<p class="event-pending">
          <Hourglass size={14} /><ResourceText
            text={entry.event.pending}
            {research}
            onResearch={showJournalResearch}
            cards={journalCards}
            onCard={showJournalCard}
          />
        </p>{/if}
      {#if entry.event.info}
        <details class="event-rules">
          <summary aria-label={`${entry.event ? printedCardName(entry.title) : entry.title} rules`}
            ><BookOpen size={13} /> Rules <ChevronRight size={13} /></summary
          >
          {#each entry.event.info.rules as rule}
            <p>
              <ResourceText
                text={rule}
                {research}
                onResearch={showJournalResearch}
                cards={journalCards}
                onCard={showJournalCard}
                positions={mapPositions}
                {...coordinateInteraction}
              />
            </p>
          {/each}
          {#if entry.event.info.baseEffect && entry.event.info.protectionAdvance}
            <p>Protection does not prevent the base effect.</p>
          {/if}
        </details>
      {/if}
    {/if}
  </article>
{/snippet}

<div
  use:mobilePanels={{
    key: panelVisibilityKey,
    onChange: (minimized, modal) => {
      mapMinimized = minimized;
      mapModalMinimized = modal;
    },
  }}
  class:dark={$session.dark}
  class:colorblind={$session.colorBlind}
  class:spectating={$session.seat === undefined}
  class:board-interacting={$session.mode === 'collect' ||
    $session.mode === 'happiness' ||
    $session.mode === 'settlers' ||
    $session.tilePanel ||
    !!activeCityAbility($session) ||
    !!activeInfluence($session) ||
    !!$session.view?.decision?.tacticsSelection ||
    !!$session.view?.explorationDecision ||
    mapMinimized ||
    mapDecision}
  class:map-decision={mapDecision}
  class:activity-open={$session.activityOpen}
  class="game-shell"
  class:playing-back={!!$session.playback}
  class:full-replay={$session.playback?.range === 'all'}
  class:civilization-setup={!!$session.view?.civilizationDraft}
  style:--civilization-accent={civilizationAccent(identity?.civilization)}
>
  <header class="masthead">
    <div class="brand-block">
      {#if $session.analysis}<span class="analysis-label">Analysis · Simulation</span>{/if}
      <button
        class="brand"
        onclick={() => controller.commands.openBoardgame()}
        aria-label="About Clash of Cultures"
        ><span class="brand-name" translate="no">Clash <i>of</i> Cultures</span>
        {#if brandContext}
          <span class="brand-context">{brandContext}</span>
        {/if}</button
      >
      <p class="game-credits">
        <span title="Game design: Christian Marcussen">Christian Marcussen</span>
        <span aria-hidden="true">·</span>
        <a
          href="https://wizkids.com/clash-of-cultures-monumental-edition/"
          target="_blank"
          rel="noopener noreferrer"
          aria-label="Publisher: WizKids"
          title="Published by WizKids">WizKids</a
        >
      </p>
    </div>
    <AgeTrack
      game={$session.game}
      age={$session.playback?.frame?.age ?? $session.game?.age ?? 1}
      round={$session.playback?.frame?.round ?? $session.game?.round ?? 1}
      {roundHint}
      turn={currentTurnActions}
    />
    <nav class="header-actions">
      {#if replaying}
        <span class="header-replay" title={translate('Replay · Browse game details')}>
          <History size={17} aria-hidden="true" /><span
            >Replay{#if resourcePlayer}<small>{resourcePlayer.civilization}</small>{/if}</span
          >
        </span>
      {:else}
      {#if $session.view?.activeEffects?.length}
        <button
          class="text-button effects-button"
          aria-label={`Active effects: ${$session.view.activeEffects.length}`}
          onclick={() => (effectsOpen = true)}
        >
          <Sparkles size={17} /><span>Effects</span><span class="card-count"
            >{$session.view.activeEffects.length}</span
          >
        </button>
      {/if}
        <button
          class="text-button cards-button"
          class:queue-available={earlyPeople.length > 0}
          class:queue-saved={earlyPeople.some(o => o.selected != null)}
          title={earlyPeople.length ? 'Great Person offer · Choose ahead' : 'Cards'}
          data-tutorial="cards"
          aria-label={`Action cards: ${$session.view?.actionCards?.length ?? 0}`}
          onclick={() => controller.patch({ cardsOpen: true })}
          ><Layers size={17} /><span>Cards</span><span class="card-count"
            >{$session.view?.actionCards?.length ?? 0}</span
          ></button
        >
      {#if $session.seat !== undefined}
        <button
          class="text-button wonders-button"
          aria-label={`Wonders: ${$session.view?.wonderCards?.length ?? 0} ${$session.view?.wonderCards?.length === 1 ? 'card' : 'cards'}`}
          onclick={() => controller.patch({ wondersOpen: true, cardDraws: [] })}
          ><Landmark size={17} /> Wonders
          <span class="card-count">{$session.view?.wonderCards?.length ?? 0}</span></button
        >
        <button
          class="text-button objectives-button"
          class:queue-available={earlyObjectives.length > 0}
          class:queue-saved={earlyObjectives.some(o => o.selected != null)}
          title={earlyObjectives.some(o => o.selected != null) ? 'Objective queued · Click to edit' : earlyObjectives.length ? 'Objective available to queue' : 'Objectives'}
          aria-label={`Objectives: ${$session.view?.objectiveCards?.length ?? 0} ${$session.view?.objectiveCards?.length === 1 ? 'card' : 'cards'}`}
          onclick={() => controller.patch({ objectivesOpen: true })}
          ><Target size={17} /> Objectives
          <span class="card-count">{$session.view?.objectiveCards?.length ?? 0}</span></button
        >
      {:else if spectatedPlayer?.handCounts}
        <!-- Count-only public summary. These are not controls for opening hands. -->
        <span class="text-button cards-button public-hand-count" role="img"
          aria-label={`Action cards: ${spectatedPlayer.handCounts.action}`}>
          <Layers size={17} /><span>Cards</span><span class="card-count">{spectatedPlayer.handCounts.action}</span>
        </span>
        <span class="text-button wonders-button public-hand-count" role="img"
          aria-label={`Wonders: ${spectatedPlayer.handCounts.wonder} ${spectatedPlayer.handCounts.wonder === 1 ? 'card' : 'cards'}`}>
          <Landmark size={17} /> Wonders <span class="card-count">{spectatedPlayer.handCounts.wonder}</span>
        </span>
        <span class="text-button objectives-button public-hand-count" role="img"
          aria-label={`Objectives: ${spectatedPlayer.handCounts.objective} ${spectatedPlayer.handCounts.objective === 1 ? 'card' : 'cards'}`}>
          <Target size={17} /> Objectives <span class="card-count">{spectatedPlayer.handCounts.objective}</span>
        </span>
      {/if}
      {/if}
      <button class="text-button" aria-label="How to play" onclick={() => controller.patch({ help: true })}
        ><BookOpen size={17} /> How to play</button
      >
    </nav>
    {#if resourcePlayer}
      <section
        class="resource-bar"
        aria-label={replaying || resourcePlayer.id !== seat ? translate(resourcePlayer.civilization) : 'Your resources'}
        data-player={resourcePlayer.id}
        data-replay-cursor={$session.playback?.frame?.cursor}
        style={`--resource-count:${visibleResources.length}`}
      >
        {#each visibleResources as resource}{@const Icon = icons[resource]}{@const limit = [
            'food',
            'wood',
            'ore',
            'ideas',
            'gold',
          ].includes(resource)
            ? resourcePlayer.resource_limit?.[resource]
            : undefined}
          <div
            class="resource"
            role="img"
            aria-label={`${translate(resourceNames[resource])}: ${resourcePlayer.resources ? resourcePlayer.resources[resource] ?? 0 : translate('Unavailable')}${limit !== undefined ? translate(`, storage limit ${limit}`) : ''}`}
            title={`${translate(resourceNames[resource])}${resourcePlayer.resources ? '' : ` · ${translate('Unavailable')}`}${limit !== undefined ? translate(` · Storage limit ${limit}`) : ''}`}
          >
            <span class="resource-icon {resource}"><Icon size={20} strokeWidth={1.8} /></span><span
              ><strong
                >{resourcePlayer.resources ? resourcePlayer.resources[resource] ?? 0 : '—'}{#if limit !== undefined}<em> / {limit}</em>{/if}</strong
              ></span
            >
          </div>{/each}
      </section>
    {/if}
  </header>
  <main class="play-layout">
    <section class="map-section" aria-label="The civilization map">
      <div class="map-world" bind:this={boardHost}></div>
      <div class="map-vignette"></div>
      <div class="player-list" aria-label="Civilizations in turn order">
        {#if teams?.length}
          <div class="team-scoreboard" aria-label="Team scores">
            {#each teams as team}
              <button
                type="button"
                class="team-pill"
                data-team={team.id}
                class:ally={team.id === myTeam}
                class:leading={team.rank === 1 && teams.some((other) => other.rank > 1)}
                title={`Team ${team.id}: ${formatPoints(team.score)} victory points`}
                aria-label={`Team ${team.id}: ${formatPoints(team.score)} victory points`}
                onclick={() => controller.patch({ scorePlayer: team.players[0] ?? 0, scoreTab: 'score' })}
              >
                <span class="team-pill-label"><span class="team-pill-label-full">Team{' '}</span>{team.id}</span>
                <strong class="team-pill-score">{formatPoints(team.score)}</strong>
              </button>
            {/each}
          </div>
        {/if}
        {#each playerTurns as { player, order, status }}
          {@const turnLabel = activePlayers.includes(player.index)
            ? (queueControls?.pending ? player.index === (queueControls.pendingPlayer ?? 1) : choosingPlayer)
              ? 'Choosing'
              : player.index === $session.seat
                ? 'Your turn'
                : 'Current turn'
            : null}
          {@const progressLabel =
            status === 'current' ? 'Turn in progress' : status === 'left' ? 'Left game' : null}
          <button
            class="player-card"
            class:active={!!turnLabel}
            class:ally={!!myTeam && player.team === myTeam}
            data-team={player.team ?? undefined}
            style={`--player:${playerColor(player.index, $session.colorBlind, $session.playerColors)}`}
            title={`Inspect ${player.civilization} (${player.index === $session.seat ? 'You' : player.name}): advances and victory points`}
            aria-label={[
              `${translate(player.civilization)}: ${formatPoints(player.score)} ${translate('victory points')}`,
              player.team ? `Team ${player.team}` : '',
              player.index === $session.seat ? translate('You') : player.name,
              order ? translate(`Turn order ${order}.`).replace(/\.$/u, '') : '',
              turnLabel ? translate(turnLabel) : '',
              progressLabel ? translate(progressLabel) : '',
              currentTurnActions && player.index === $session.game?.current_player_index
                ? translate(`${currentTurnActions.remaining} ${currentTurnActions.remaining === 1 ? 'action' : 'actions'} remaining`)
                : '',
            ]
              .filter(Boolean)
              .join('. ')}
            onclick={() => controller.patch({ scorePlayer: player.index })}
            onblur={() => controller.commands.leavePlayer()}
          >
            <span class="civilization-watermark" aria-hidden="true"
              ><CivilizationEmblem civilization={player.civilization} size={64} /></span
            >
            <span class="player-emblem"
              >{#if $session.colorBlind}{@const symbol = playerSymbol(player.index, $session.playerSymbols)}<span
                  class="ownership-symbol"
                  data-symbol={symbol}
                  aria-hidden="true"><OwnershipSymbol {symbol} size={18} /></span
                >{:else}<CivilizationEmblem
                  civilization={player.civilization}
                  size={24}
                />{/if}{#if order}<span class="player-order" title={`Turn order: ${order}`} aria-hidden="true"
                  >{order}</span
                >{/if}</span
            ><span class="player-info"
              ><strong class="player-civ-row"
                ><span class="player-civ-name">{player.civilization}</span>{#if player.team}<span
                    class="player-team-badge"
                    data-team={player.team}
                    class:ally={!!myTeam && player.team === myTeam}
                    title={`Team ${player.team}`}
                    aria-label={`Team ${player.team}`}>{player.team}</span
                  >{/if}</strong
              ><small
                ><span
                  class="player-identity"
                  role="group"
                  onmouseenter={(e) => {
                    const r = e.currentTarget.getBoundingClientRect();
                    controller.commands.hoverPlayer(player.index, {
                      x: r.x,
                      y: r.y,
                      width: r.width,
                      height: r.height,
                    });
                  }}
                  onmouseleave={() => controller.commands.leavePlayer()}
                  >{#if $session.avatars[player.index]}<img
                      class="player-avatar"
                      src={$session.avatars[player.index]}
                      alt=""
                    />{/if}<span class="player-name"
                    >{player.index === $session.seat ? 'You' : player.name}</span
                  >{#if $session.playerBadges?.[player.index]}<img
                      class="supporter-badge"
                      src={$session.playerBadges[player.index]!.url}
                      alt={$session.playerBadges[player.index]!.label}
                      title={$session.playerBadges[player.index]!.label}
                    />{/if}</span
                ></small
              ><span class="player-events"><EventMarkers remaining={player.eventTokens} /></span>
              {#if turnLabel || progressLabel || (currentTurnActions && player.index === $session.game?.current_player_index)}<span class="player-turn" class:round-inactive={!turnLabel}
                  class:compact-actions={!!currentTurnActions && player.index === $session.game?.current_player_index && turnLabel !== 'Choosing'}
                  >{#if turnLabel || status === 'current'}<ArrowRight
                      size={12}
                      aria-hidden="true"
                    />{/if}<span class="player-turn-label">{turnLabel ?? progressLabel}</span>{#if currentTurnActions && player.index === $session.game?.current_player_index}<span
                      class="player-turn-actions"
                      role="img"
                      aria-label={`${currentTurnActions.remaining} ${currentTurnActions.remaining === 1 ? 'action' : 'actions'} remaining`}
                      title={`${translate(`${currentTurnActions.civilization}’s turn`)} · ${translate(`${currentTurnActions.remaining} ${currentTurnActions.remaining === 1 ? 'action' : 'actions'} remaining`)}`}
                      ><span class="action-markers" aria-hidden="true"
                        >{#each Array.from({ length: Math.max(3, currentTurnActions.remaining) }) as _, index}<span
                            class="action-marker"
                            class:spent={index >= currentTurnActions.remaining}
                          ></span>{/each}</span
                      ></span
                    >{/if}</span
                >{/if}{#if $session.strategyMap}{@const forces = militarySummary(
                  ($session.playback?.frame?.players ?? $session.game?.players ?? []).find(
                    (p) => p.id === player.index,
                  ) ?? { id: player.index, civilization: player.civilization },
                )}<span
                  class="strategy-player-forces"
                  aria-label={`${forces.army} army units, ${forces.ships} ships${forces.aboard ? `, ${forces.aboard} army aboard` : ''}`}
                  title="Army includes leaders and embarked troops; settlers are separate"
                  ><Swords size={13} />{forces.army}<Ship size={13} />{forces.ships}</span
                >{/if}</span
            ><span class="player-score">{formatPoints(player.score)}<Trophy size={10} /></span>
          </button>
          {#if player.index === $session.seat && earlyFirst.length}
            <button class="queue-first-player" class:saved={earlyFirst[0].selected != null} onclick={() => openEarly('first')}>
              <EarlyChoiceBadge saved={earlyFirst[0].selected != null} inline />Choose first player
            </button>
          {/if}{/each}
      </div>
      {#if !$session.game}<div class="map-loading">
          <Compass size={30} />
          <h2>Loading game…</h2>
        </div>{/if}
      {#if boardError}<div class="map-warning" role="alert">{boardError}</div>{/if}
      {#if $session.tilePanel && ($session.playback || $session.seat == null || hasDecision)}
        <TileInspection {controller} />
      {:else if $session.tilePanel && !$session.seaRoutes && $session.mode === 'overview'}
        <TilePanel {controller} onHighlight={(p) => world?.highlightCoordinate(p)} />
      {/if}
      <div class="map-controls">
        <div class="map-control-help">
          <button title="Regions" aria-label="Show regions" aria-pressed={!!$session.showRegions}
            class:active={$session.showRegions} onclick={() => controller.patch({showRegions: !$session.showRegions})}><MapIcon size={18}/></button>
          {#if $session.showRegions}
            {@const regionPlayer = $session.regionPlayer ?? $session.seat ?? $session.view?.activePlayer ?? 0}
            {@const cities = ($session.playback?.frame?.players ?? $session.game?.players ?? []).find(p=>p.id===regionPlayer)?.cities ?? []}
            {@const regionCivilization = $session.view?.players.find(player => player.index === regionPlayer)?.civilization}
            {@const allOccupied = ($session.view?.regions ?? []).filter(r=>cities.some(c=>r.tiles.includes(c.position)))}
            {@const occupied = ($session.view?.regions ?? []).filter(r=>r.homePlayer !== regionPlayer && cities.some(c=>r.tiles.includes(c.position)))}
            <MapGuide title="Regions" onClose={() => controller.patch({ showRegions: false })}>
              <label>Civilization<select aria-label="Region player" value={regionPlayer} onchange={event=>controller.patch({regionPlayer:Number(event.currentTarget.value)})}>
                {#each $session.view?.players ?? [] as player}<option value={player.index}>{player.civilization}</option>{/each}
              </select></label>
              <p>Borders separate regions. Gold marks this civilization’s starting region.</p>
              {#if regionCivilization === 'Greece'}
                <p class="region-city-count">City regions outside starting region: <strong>{occupied.length}</strong></p>
                <p>Ruler of the World: +{occupied.length} combat value in a land battle with the leader.</p>
              {:else if regionCivilization === 'Persia'}
                <p class="region-city-count">Regions containing cities: <strong>{allOccupied.length}</strong></p>
                <p>King of Persia: As an action, activate Cyrus’ city. Gain 1 mood or culture token per region containing your cities, up to the size of Cyrus’ city. Includes the starting region.</p>
              {/if}
            </MapGuide>
          {/if}
        </div>
        <div class="sr-only" id="sea-route-help" aria-live="polite">
          {$session.seaRouteStart
            ? `Sea routes from ${$session.seaRouteStart}. Arrow keys choose another sea tile.`
            : 'Toggle all sea routes. Hover a sea tile to preview its routes. When enabled, select a sea tile or use arrow keys to focus its routes. Dashed shortcuts require Navigation.'}
        </div>
        <div class="map-control-help">
          <button
            class:active={$session.seaRoutes && $session.mode === 'overview'}
            aria-label="Show all sea routes"
            aria-pressed={$session.seaRoutes && $session.mode === 'overview'}
            aria-describedby="sea-route-tooltip sea-route-help"
            onpointerenter={() => (seaTooltipDismissed = false)}
            onfocus={() => (seaTooltipDismissed = false)}
            onkeydown={(event) => {
              if (event.key === 'Escape') seaTooltipDismissed = true;
              if ($session.seaRoutes && ['ArrowRight', 'ArrowLeft'].includes(event.key)) {
                event.preventDefault();
                controller.nextSeaRoute(event.key === 'ArrowRight' ? 1 : -1);
              }
            }}
            onclick={() => controller.showSeaRoutes(!($session.seaRoutes && $session.mode === 'overview'))}
            ><Ship size={18} /></button
          >
          <div
            id="sea-route-tooltip"
            role="tooltip"
            class="map-tooltip"
            class:dismissed={seaTooltipDismissed}
          >
            <strong>Sea-route guide</strong>
            <div><i class="route-line" aria-hidden="true"></i>Connected sea tiles</div>
            <div><i class="route-line dashed" aria-hidden="true"></i>Shortcut requiring Navigation</div>
            <p>Hover a sea tile to preview. Click here to show all routes.</p>
          </div>
        </div>
        <div class="map-control-help">
          <button title="Trade Routes" aria-label="Show trade routes"
            class:active={$session.tradeRoutes && $session.mode === 'overview'}
            aria-pressed={!!$session.tradeRoutes && $session.mode === 'overview'}
            disabled={!!$session.playback || !$session.view?.tradeRoutes}
            onclick={() => controller.showTradeRoutes(!($session.tradeRoutes && $session.mode === 'overview'))}
          ><Route size={18} /></button>
          {#if $session.tradeRoutes && $session.mode === 'overview' && !$session.playback}
            {@const guide = $session.view?.tradeRoutes?.find(p => p.player === ($session.tradeRoutePlayer ?? $session.seat ?? $session.view?.activePlayer))}
            <MapGuide title="Trade Routes" onClose={() => controller.showTradeRoutes(false)}>
              <label>Civilization
                <select aria-label="Trade route player" value={$session.tradeRoutePlayer ?? $session.seat ?? $session.view?.activePlayer}
                  onchange={(event) => controller.patch({ tradeRoutePlayer: Number(event.currentTarget.value) })}>
                  {#each $session.view?.players ?? [] as player}<option value={player.index}>{player.civilization}</option>{/each}
                </select>
              </label>
              {#if !guide?.enabled}<p>Requires Trade Routes.</p>
              {:else if !guide.routes.length}<p>No eligible trade routes.</p>
              {:else}
                {#each guide.routes as route}
                  <div><button class="coordinate-link" onclick={() => world?.locateCoordinate(route.from)}>{route.from}</button>
                    → <button class="coordinate-link" onclick={() => world?.locateCoordinate(route.to)}>{route.to}</button></div>
                {/each}
                <p>Routes are recalculated at the start of your turn.</p>
              {/if}
              {#if guide?.enabled && guide.raidedSettlers?.length}
                <p class="raided-settlers-guide"><UnitIcon type="Settler" size={16} />Settlers blocked by Huns’ Raiders</p>
              {/if}
            </MapGuide>
          {/if}
        </div>
        <div class="map-control-help">
          <button
            aria-label="Show pirate spawn positions"
            title="Pirate spawn positions"
            disabled={!!$session.playback || !$session.view?.pirateSpawns}
            class:active={$session.pirateSpawns &&
              $session.threatGuide !== 'barbarians' &&
              $session.mode === 'overview'}
            aria-pressed={$session.pirateSpawns &&
              $session.threatGuide !== 'barbarians' &&
              $session.mode === 'overview'}
            onclick={() =>
              controller.showPirateSpawns(!($session.pirateSpawns && $session.threatGuide !== 'barbarians'))}
            ><Skull size={18} /></button
          >
          <button
            title="Barbarian spawn and movement guide"
            aria-label="Show barbarian spawn and movement"
            class:active={$session.pirateSpawns &&
              $session.threatGuide === 'barbarians' &&
              $session.mode === 'overview'}
            aria-pressed={$session.pirateSpawns &&
              $session.threatGuide === 'barbarians' &&
              $session.mode === 'overview'}
            disabled={!!$session.playback}
            onclick={() =>
              controller.showPirateSpawns(
                !($session.pirateSpawns && $session.threatGuide === 'barbarians'),
                'barbarians',
              )}><BarbarianIcon /></button
          >
          {#if $session.pirateSpawns && $session.mode === 'overview' && !$session.abilitiesOpen && !$session.playback}
            <MapGuide title={$session.threatGuide === 'barbarians' ? 'Barbarians' : 'Pirate spawn positions'}
              onClose={() => controller.showPirateSpawns(false, $session.threatGuide === 'barbarians' ? 'barbarians' : 'pirates')}>
              <label
                >Incident player
                <select
                  aria-label={$session.threatGuide === 'barbarians'
                    ? 'Barbarian guide incident player'
                    : 'Pirate guide incident player'}
                  value={$session.pirateSpawnPlayer ?? $session.seat ?? $session.view?.activePlayer}
                  onchange={(event) => controller.setPirateSpawnPlayer(Number(event.currentTarget.value))}
                >
                  {#each $session.view?.players ?? [] as player}<option value={player.index}
                      >{player.civilization}</option
                    >{/each}
                </select>
              </label>
              {#if $session.threatGuide === 'barbarians'}
                <div><span class="barbarian-site-key"><CitySiteIcon /></span>New barbarian city</div>
                <div><i class="barbarian-move" aria-hidden="true"></i>Army movement →</div>
                <div><i class="barbarian-reinforce" aria-hidden="true"></i>Reinforcement city</div>
                <p>Moves toward the selected player's cities. If no army can move, a city may spawn instead.</p>
              {:else}
                <div><i class="pirate-first" aria-hidden="true"></i>First ship</div>
                <div>
                  <i class="pirate-second" aria-hidden="true"></i>Second ship can also use these tiles
                </div>
                <p>
                  The first ship must be adjacent to this civilization’s city if possible. Otherwise, any
                  eligible sea tile. Player units block placement; existing pirates do not.
                </p>
                {#if !$session.view?.pirateSpawns?.find((p) => p.player === ($session.pirateSpawnPlayer ?? $session.seat ?? $session.view?.activePlayer))?.second.length}<p
                  >
                    No eligible sea tiles right now.
                  </p>{/if}
              {/if}
              {#if $session.threatGuide !== 'barbarians'}<small>Shows current positions. They may change before the event.</small>{/if}
            </MapGuide>
          {/if}
        </div>
        <span></span>
        <button
          class="map-secondary-control"
          title="Zoom in"
          aria-label="Zoom in"
          onclick={() => world?.zoom(0.84)}><Plus size={18} /></button
        ><button
          class="map-secondary-control"
          title="Zoom out"
          aria-label="Zoom out"
          onclick={() => world?.zoom(1.18)}><Minus size={18} /></button
        ><span></span><button
          class="map-view-toggle"
          title={$session.strategyMap ? 'Show 3D map' : 'Show Strategy map'}
          aria-label="Strategy map"
          aria-pressed={$session.strategyMap}
          onclick={() => controller.toggleMapView()}><Layers size={17} /><span>Strategy</span></button
        >
        {#if $session.strategyMap}<details class="strategy-key" use:positionStrategyKey>
            <summary aria-label="Strategy map key" title="Strategy map key"><Info size={18} /></summary>
            <div class="strategy-key-content">
              <p>
                <Swords size={14} />Army (including leaders) · <Ship size={14} />Ships · <Footprints
                  size={14}
                />Settlers
              </p>
              <p>Colors show city and unit owners. Army aboard ships is shown separately on the map.</p>
              <p>
                <Mountain size={14} />Mountains: stop after entry.<br /><Trees size={14} />Forest: no later
                attack that turn.
              </p>
              <p>
                Roads and some abilities bypass these restrictions. Terrain adds no combat value; tap a hex
                for details.
              </p>
            </div>
          </details>{/if}
        {#if fullscreenEnabled}<button
            title={fullscreen ? 'Exit fullscreen' : 'Enter fullscreen'}
            aria-label={fullscreen ? 'Exit fullscreen' : 'Enter fullscreen'}
            onclick={toggleFullscreen}
            >{#if fullscreen}<Minimize size={17} />{:else}<Maximize size={17} />{/if}</button
          >{/if}
      </div>

      {#if $session.mode === 'collect'}<div class="map-instruction">
          <Wheat size={17} /><span
            >Choose up to <strong
              >{(city?.capacity ?? 0) + Number(!!$session.ballcourts && !!city?.ballcourts)}</strong
            > highlighted tiles</span
          ><span class="instruction-count"
            >{$session.selection.reduce((sum, choice) => sum + choice.times, 0)} / {(city?.capacity ?? 0) +
              Number(!!$session.ballcourts && !!city?.ballcourts)}</span
          >
        </div>{/if}
      <div class="city-dock">
        <div class="dock-intro"><Landmark size={19} /><span class="tiny-label">YOUR CITIES</span></div>
        {#each $session.view?.cities ?? [] as c}<button
            class:selected={c.position === $session.city}
            onclick={() => controller.inspectTile(c.position)}
            ><span class="city-thumb"><Landmark size={25} /></span><span
              ><strong
                >{translate(identity?.civilization ?? '')}
                {translate(c.capital ? 'Capital' : 'City')}{#if c.capital}<Crown
                    size={11}
                    aria-label="Original capital"
                  />{/if}</strong
              ><small>{c.position}<CityFacts size={c.size} mood={c.mood} /></small></span
            ><span
              class="city-activation-badge"
              class:used={c.activations > 0}
              class:blocked={!c.canActivate}
              title={`${c.activations} ${c.activations === 1 ? 'activation' : 'activations'} this turn${!c.canActivate ? ' · Cannot activate again' : c.activations ? ` · Next activation: ${c.activationMood}` : ' · First activation keeps mood'}`}
              aria-label={`${c.activations} ${c.activations === 1 ? 'activation' : 'activations'} this turn`}
              ><RotateCw size={12} aria-hidden="true" />{c.activations}</span
            ><ChevronRight size={16} /></button
          >{/each}
      </div>
    </section>
    <div class="board-toolbar" aria-label="Game controls" use:measureActionBar>
      <div
        class="turn-banner"
        class:movement-active={!!$session.view?.stopMovement && !$session.playback}
        class:waiting={!!waiting}
        class:confirming={$session.pending}
        role="status"
        aria-live="polite"
        aria-busy={$session.pending}
      >
        {#if waiting || $session.pending}<Hourglass size={15} aria-hidden="true" />{:else}<span
            class="turn-light"
          ></span>{/if}
        <div class="turn-copy">
          <strong><span>{queueControls?.pending && queueControls.seat === 0 && !queueControls.waiting ? 'Planning ahead' : actionTitle}</span>{#if spectatedPlayer}{' '}<span class="spectated-player">{translate(spectatedPlayer.civilization)}</span>{/if}</strong>
          {#if waiting}<span class="waiting-action"
              >{waiting.action}{waiting.source ? ` · ${printedCardName(waiting.source)}` : ''}</span
            >{#if readyObjectives.length}<span class="waiting-action waiting-objectives"
                ><span>Objective ready</span>: {#each readyObjectives as name, index}{#if index}, {/if}<span>{name}</span>{/each}</span
              >{/if}{:else if $session.view?.stopMovement && !$session.playback && !$session.pending}<span
              class="waiting-action movement-progress"
              >{!activeMovementBonus && movesLeft <= 3
                ? `${movesLeft}/3 moves left`
                : movesLeft === 1
                  ? '1 move left'
                  : `${movesLeft} moves left`}</span
            >{/if}
        </div>
        {#if showActionMarkers($session.game, $session.view, !!$session.playback)}<span
            class="action-markers"
            role="img"
            aria-label={`${totalActions} ${totalActions === 1 ? 'action' : 'actions'} remaining`}
            title={`${totalActions} ${totalActions === 1 ? 'action' : 'actions'} remaining`}
          >
            {#each Array.from({ length: Math.max(3, totalActions) }) as _, index}<span
                class="action-marker"
                class:spent={index >= totalActions}
                aria-hidden="true"
              ></span>{/each}
          </span>{/if}
        {#if $session.view?.stopMovement && !$session.playback}
          <button
            class="finish-movement"
            disabled={$session.pending ||
              !!$session.view?.decision ||
              !!$session.view?.choiceDecision ||
              !!$session.view?.explorationDecision ||
              !!$session.view?.objectiveDecision}
            onclick={() => controller.submit($session.view!.stopMovement!)}
            ><Check size={20} /><span>Finish Move</span></button
          >
        {:else if pendingAskNow && !$session.playback}
          {#if pendingAskNow.from === seat && pendingAskNow.cancelAction}
            <button
              class="finish-movement"
              disabled={$session.pending}
              onclick={() => pendingAskNow.cancelAction && controller.submit(pendingAskNow.cancelAction)}
              ><X size={16} /><span>Cancel trade</span></button
            >
          {:else if pendingAskNow.to === seat}
            <button
              class="finish-movement"
              disabled={$session.pending}
              onclick={() => (tradeOpen = true)}
              ><ArrowRightLeft size={16} /><span>View offer</span></button
            >
          {/if}
        {/if}
      </div>
      <!-- Public inspection opens the same panels without borrowing a player seat. -->
      {#if seat !== undefined || spectatedPlayer}
      <nav class="board-actions" class:spectator-actions={seat === undefined} aria-label="Actions">
        <button
          class:active={$session.mode === 'collect' || $session.inspection?.section === 'collect'}
          class:inspect-only={inspectToolbar}
          title={inspectToolbar ? 'Collect' : collectAvailable
            ? ($session.view?.collectActions?.find((offer) => offer.free)?.name ??
              'Collect resources · 1 action')
            : (city?.reason ?? 'No city can collect resources')}
          data-tutorial="collect"
          aria-label="Collect resources"
          disabled={inspectToolbar && seat === undefined ? !inspectionData : ($session.playback
            ? !city
            : !$session.view?.canPlay || !collectAvailable || $session.pending)}
          onclick={() => {
            confirmEnd = false;
            if (inspectToolbar && seat === undefined) { inspectPublic('collect'); return; }
            controller.beginCollect(undefined, true);
          }}><Wheat size={21} /><span>Collect</span>{#if inspectToolbar}<Eye class="action-inspect" size={10} aria-hidden="true"/>{/if}</button
        >
        <button
          class:active={$session.mode === 'research' || $session.inspection?.section === 'advances'}
          class:inspect-only={!researchAvailable}
          class:early-available={!!earlyAdvance}
          title={earlyAdvance ? earlyAdvances.map(o => `${o.title}: ${o.selected ? 'Saved · Click to edit' : 'Not queued'}`).join(' · ') : 'Advances'}
          data-tutorial="research"
          aria-label="Advances"
          disabled={seat === undefined && !spectatedPlayer}
          onclick={() => inspectToolbar && seat === undefined && !earlyAdvance ? inspectPublic('advances') : openResearch()}
          ><GraduationCap size={21} /><span>Advance</span>{#if earlyAdvance}<EarlyChoiceBadge saved={earlyAdvances.every(o => o.selected != null)} />{:else if !researchAvailable}<Eye
              class="action-inspect"
              size={10}
              aria-hidden="true"
            />{/if}</button
        >
        <button
          class:active={($session.mode === 'city' && $session.cityTab === 'build') || $session.inspection?.section === 'cities'}
          class:inspect-only={!cityActionsAvailable && !earlyCities.length}
          class:early-available={!!earlyCities.length}
          aria-label="Manage cities"
          title={seat === undefined ? 'Cities' : earlyCities.length ? 'Choose city razing ahead of your turn' : cityActionsAvailable
            ? 'Construct, recruit and improve happiness'
            : 'View cities · Browse buildings, units and costs'}
          disabled={seat === undefined ? !spectatedPlayer : !city && !earlyCities.length}
          onclick={() => {
            if (inspectToolbar && seat === undefined && !earlyCities.length) { inspectPublic('cities'); return; }
            if (earlyCities.length) { openEarly('cities'); return; }
            earlyPanel = null;
            confirmEnd = false;
            controller.openCities();
          }}
          ><Hammer size={21} /><span>Cities</span>{#if earlyCities.length}<EarlyChoiceBadge saved={earlyCities.every(o => o.selected != null)} />{:else if !cityActionsAvailable}<Eye
              class="action-inspect"
              size={10}
              aria-hidden="true"
            />{/if}</button
        >
        <button
          class="desktop-action"
          class:active={($session.mode === 'city' && $session.cityTab === 'recruit') || $session.inspection?.section === 'recruit'}
          class:inspect-only={!recruitAvailable}
          data-tutorial="recruit"
          aria-label="Recruit units"
          title={recruitAvailable
            ? 'Recruit units · 1 action'
            : 'View cities · Browse buildings, units and costs'}
          disabled={inspectToolbar ? !inspectionData : !city}
          onclick={() => {
            confirmEnd = false;
            if (inspectToolbar && seat === undefined) { inspectPublic('recruit'); return; }
            controller.openCities(undefined, 'recruit');
          }}
          ><Users size={21} /><span>Recruit</span>{#if !recruitAvailable}<Eye
              class="action-inspect"
              size={10}
              aria-hidden="true"
            />{/if}</button
        >
        <button
          class="desktop-action"
          class:active={$session.mode === 'happiness' || $session.inspection?.section === 'happiness'}
          class:inspect-only={!happinessAvailable}
          data-tutorial="happiness"
          aria-label="Increase happiness"
          title={inspectToolbar ? 'Happiness' : 'Increase happiness · Select cities on the map'}
          disabled={inspectToolbar ? !inspectionData : !city || $session.pending}
          onclick={() => {
            confirmEnd = false;
            if (inspectToolbar && seat === undefined) { inspectPublic('happiness'); return; }
            controller.beginHappiness(undefined, true);
          }}><Smile size={21} /><span>Happiness</span>{#if !happinessAvailable}<Eye
              class="action-inspect"
              size={10}
              aria-hidden="true"
            />{/if}</button
        >
        <button
          class:active={$session.mode === 'settlers' || !!$session.view?.stopMovement || $session.inspection?.section === 'move'}
          class:movement-in-progress={!!$session.view?.stopMovement}
          class:inspect-only={!settlersAvailable}
          data-tutorial="movement"
          aria-label="Move units and found cities"
          title={$session.view?.nomadCities?.length
            ? 'Move units or Nomad cities · Found cities'
            : 'Move armies, settlers and ships · Found cities'}
          disabled={inspectToolbar && !inspectionData}
          onclick={() => {
            confirmEnd = false;
            if (inspectToolbar && seat === undefined) { inspectPublic('move'); return; }
            controller.openSettlers();
          }}
          ><Footprints size={21} /><span>Move</span>{#if !settlersAvailable}<Eye
              class="action-inspect"
              size={10}
              aria-hidden="true"
            />{/if}</button
        >

        <button
          aria-label="Cultural influence"
          title={inspectToolbar ? 'Cultural influence' : 'Cultural influence · Choose a destination'}
          class:inspect-only={inspectToolbar}
          class:active={($session.abilitiesOpen && $session.influenceMode) || $session.inspection?.section === 'influence'}
          disabled={inspectToolbar ? !inspectionData : replaying || pending || !view?.canPlay || !view?.influence?.length}
          data-tutorial="influence"
          onclick={() => { confirmEnd = false; if (inspectToolbar) inspectPublic('influence'); else controller.chooseInfluence(); }}
        ><Drama size={21} /><span>Influence</span>{#if inspectToolbar}<Eye class="action-inspect" size={10} aria-hidden="true"/>{/if}</button>

        <button
          title={earlyAbilities.length ? 'Choose ahead · Events and objectives' : 'Abilities'}
          aria-label="Abilities"
          class:active={($session.abilitiesOpen && !$session.influenceMode) || $session.inspection?.section === 'abilities'}
          class:inspect-only={!abilitiesAvailable && !earlyAbilities.length}
          class:early-available={!!earlyAbilities.length}
          disabled={inspectToolbar ? !inspectionData : !$session.view}
          onclick={() => {
            if (earlyAbilities.length) { openEarly('abilities'); return; }
            if (inspectToolbar && seat === undefined) { inspectPublic('abilities'); return; }
            earlyPanel = null;
            controller.closeActivity();
            controller.patch({ mode: 'overview', tilePanel: false, abilitiesOpen: !$session.abilitiesOpen });
          }}
          ><Sparkles size={21} /><span>Abilities</span>{#if earlyAbilities.length}<EarlyChoiceBadge saved={earlyAbilities.every(o => o.selected != null)} />{:else if !abilitiesAvailable}<Eye
              class="action-inspect"
              size={10}
              aria-hidden="true"
            />{/if}</button
        >
        <UndoControl
          canUndo={planningQueue ? !!queueControls?.queued : !!$session.view?.canUndo || !!activeInfluence($session)}
          canRedo={seat !== undefined && !planningQueue && !!$session.view?.canRedo}
          platformUndo={!planningQueue && !$session.analysis && !$session.view?.canUndo && !activeInfluence($session) ? $session.platformUndo : undefined}
          blocked={seat === undefined || !!$session.inspection || !!$session.playback || $session.pending}
          submit={action => {
            if (planningQueue && action === 'Undo') queueControls!.onUndo();
            else controller.submit(action);
          }}
          onPlatformUndo={() => controller.requestPlatformUndo()}
        />
        <button
          class:active={confirmEnd}
          class:end-turn-ready={readyToEnd}
          title="End turn"
          data-tutorial="end"
          aria-label="End turn"
          disabled={seat === undefined || !!$session.inspection || !!$session.playback || !canEndTurn || $session.pending}
          onclick={() => {
            controller.closeActivity();
            controller.patch({ mode: 'overview', tilePanel: false });
            if (totalActions || tradeWarning) confirmEnd = !confirmEnd;
            else controller.submit({ Playing: 'EndTurn' });
          }}><Flag size={19} /><span>End turn</span></button
        >
      </nav>
      {/if}
      {#if queueControls?.pending && !queueControls.waiting && queueControls.seat === 0}
        <div class="concurrent-choice-row">
          <span class="concurrent-choice-copy"><span><strong>{queueControls.other}</strong> · <span>{printedCardName(queueControls.label ?? 'Placing a settler')}</span></span>{#if queueControls.queued}<strong>{queueControls.queued} queued{queueControls.ended ? ' · End turn queued' : ''}</strong>{/if}</span>
          <button disabled={$session.pending} onclick={queueControls.onWait}><Hourglass size={14} />Wait for choice</button>
        </div>
      {/if}
      {#if $session.failedPlan && !$session.playback}
        <div class="concurrent-choice-row"><span>Queue stopped · {$session.failedPlan.actions.length} remaining</span><button disabled={$session.pending} onclick={()=>controller.discardFailedQueue()}>Discard queue</button></div>
      {/if}
      {#if !$session.playback}<ContextualCards {controller} context="after-battle" />{/if}
    </div>
    <nav class="table-tools" aria-label="Table controls">
      {#if lastTurn && !$session.analysis && !$session.playback}<button
          class="last-turn-button"
          title="Replay all actions since your last turn"
          aria-label="Replay since your last turn"
          disabled={$session.pending}
          onclick={() => controller.replayLastTurn()}><History size={19} /><span>Since my turn</span></button
        >{/if}
      <button
        class:active={$session.activityOpen && $session.tab === 'journal'}
        title="Journal"
        aria-label="Open journal"
        aria-expanded={$session.activityOpen && $session.tab === 'journal'}
        onclick={() => toggleActivity('journal')}><ScrollText size={19} /><span>Journal</span></button
      >
      <button
        class:active={!usesPlatformChat && $session.activityOpen && $session.tab === 'chat'}
        title={usesPlatformChat ? 'Team and table chat' : 'Chat'}
        aria-label={usesPlatformChat ? 'Open team and table chat' : 'Open chat'}
        aria-expanded={usesPlatformChat ? undefined : $session.activityOpen && $session.tab === 'chat'}
        onclick={() => toggleActivity('chat')}
        ><MessageCircle size={19} /><span>Chat</span>{#if $session.unread}<span class="unread"
            >{$session.unread}</span
          >{/if}</button
      >
      {#if seat !== undefined && view?.teamTrading?.teammate != null && !replaying}
        <button class:active={tradeOpen} title="Trade" aria-label={incomingTrades ? `Trade · ${incomingTrades} incoming` : 'Trade'}
          aria-expanded={tradeOpen} onclick={() => tradeOpen = !tradeOpen}>
          <ArrowRightLeft size={18} /><span>Trade</span>
          {#if incomingTrades}<span class="trade-count" aria-hidden="true">{incomingTrades}</span>{/if}
        </button>
      {/if}
      <span class="tool-divider" aria-hidden="true"></span>
      <button
        class:active={$session.sound}
        title={`Sound ${$session.sound ? 'on' : 'off'} · All BGS games`}
        aria-label="Sound"
        aria-pressed={$session.sound}
        onclick={() => controller.setGlobalPreference('sound', !$session.sound)}
        >{#if $session.sound}<Volume2 size={19} />{:else}<VolumeX size={19} />{/if}</button
      >
      <button
        class:active={$session.colorBlind}
        title={`Color-blind mode ${$session.colorBlind ? 'on' : 'off'} · All BGS games`}
        aria-label="Color-blind mode"
        aria-pressed={$session.colorBlind}
        onclick={() => controller.setGlobalPreference('colorBlind', !$session.colorBlind)}
        ><Shapes size={19} /></button
      >
    </nav>
    {#if $session.mode === 'port' && $session.portPlacement}
      <section class="action-panel floating-panel" aria-label="Choose port location">
        <button class="icon-button close-action" aria-label="Cancel port placement"
          onclick={() => controller.patch({mode:'city'})}><X size={18} /></button>
        <h2>Construct Port · {$session.portPlacement.city}</h2>
        <p>Choose a highlighted sea space on the map.</p>
        <ResourceAmount pile={$session.portPlacement.payment} />
      </section>
    {/if}
    {#if panelOffers.length && $session.mode === 'overview' && !$session.abilitiesOpen}
      <EarlyChoices {controller} offers={panelOffers} onclose={() => { earlyPanel = null; controller.patch({earlyRaze: undefined}); }} />
    {/if}
    {#if choiceDecision || objectiveDecision || (!$session.playback && $session.game && !$session.view?.supportedPhase && $session.seat === $session.view?.activePlayer) || $session.mode === 'collect' || confirmEnd || ($session.error && $session.mode === 'overview')}
      <section
        class="action-panel floating-panel"
        class:board-collection={$session.mode === 'collect'}
        aria-label="Current action"
        data-tutorial={choiceDecision || objectiveDecision
          ? 'decision'
          : $session.mode === 'collect'
            ? 'collect'
            : undefined}
      >
        {#if !choiceDecision && !objectiveDecision && ($session.playback || $session.view?.supportedPhase)}<button
            class="icon-button close-action"
            data-panel-close aria-label="Close action"
            onclick={closeAction}><X size={18} /></button
          >{/if}
        {#if choiceDecision}
          {#if $session.view?.influenceContext}<InfluenceFlow
              context={$session.view.influenceContext}
            />{:else}<h2>{printedCardName(choiceDecision.name)}</h2>{/if}
          {#if choiceDecision.preview}
            <section class="decision-card-preview" aria-label="Card rules">
              {#if choiceDecision.preview.wonder}<button
                  class="text-button"
                  onclick={() => (wonderReference = choiceDecision.preview!.wonder!)}
                  ><Landmark size={17} />{printedCardName(choiceDecision.preview.wonder.name)}<BookOpen
                    size={15}
                  /></button
                >{:else}
                <h3>{printedCardName(choiceDecision.preview.name)}</h3>
                {#if choiceDecision.preview.affected}<small>Affects: {choiceDecision.preview.affected}</small
                  >{/if}
                {#each choiceDecision.preview.rules as rule}<p><ResourceText text={rule} /></p>{/each}
              {/if}
            </section>
          {/if}
          {#if choiceDecision.name === 'Do you want to retreat?'}
            {@const continueAction = choiceDecision.choices.find((choice) => choice.name === 'Continue battle')?.action}
            {#if continueAction}
              <p><strong>Continue battle</strong> · <span>Battle estimate</span></p>
              <CombatEstimate {controller} action={continueAction} />
            {/if}
          {/if}
          <div
            class="collection-choices"
            class:binary-choices={choiceDecision.binary}
            class:compact-choices={choiceDecision.choices.length === 2 &&
              choiceDecision.choices.every(
                (choice) => !choice.description && (choice.name === 'Yes' || choice.name === 'No'),
              )}
          >
            {#each choiceDecision.choices as choice, index}<button
                class="secondary wide"
                aria-label={choice.pile ? pileText(choice.pile) : choice.name}
                aria-describedby={choice.description ? `choice-consequence-${index}` : undefined}
                disabled={$session.pending}
                onclick={() => controller.submit(choice.action)}
                >{#if choice.pile}<ResourceAmount pile={choice.pile} />{:else}<span class="choice-outcome"
                    ><strong><ResourceText text={choice.name} namedResources compactResources /></strong
                    >{#if choice.description}<small id={`choice-consequence-${index}`}
                        ><ResourceText text={choice.description} namedResources /></small
                      >{/if}</span
                  >{/if}<ArrowRight size={17} /></button
              >{/each}
          </div>
        {:else if objectiveDecision}
          <h2>{printedCardName(objectiveDecision.name, 'objective')}</h2>
          <p><ResourceText text={objectiveDecision.description} /></p>
          {#each objectiveDecision.cards as card (card.id)}
            <div class="objective-claim">
              <small
                >Card: {card.name
                  .split('/')
                  .map((name) => printedCardName(name, 'objective'))
                  .join(' / ')}</small
              >
              <button
                class="primary wide"
                disabled={$session.pending}
                onclick={() => controller.submit(card.action)}
              >
                Claim {formatPoints(objectiveDecision.points)} points <Check size={17} />
              </button>
            </div>
          {/each}
          <p class="claim-note">Claiming discards the card, including its other objective.</p>
          {#if objectiveDecision.skip}
            <button
              class="secondary wide"
              disabled={$session.pending}
              onclick={() => objectiveDecision?.skip && controller.submit(objectiveDecision.skip)}
              >Keep card</button
            >
          {/if}
        {:else if !$session.view?.supportedPhase && $session.game}
          <h2>Decision not available yet</h2>
          <p>The controls for this phase are still being built.</p>
        {:else if $session.mode === 'collect'}
          <header class="collection-heading">
            <h2>
              Collect{#if ($session.view?.cities.length ?? 0) <= 1}<span class="movement-origin"
                  >{$session.city}</span
                >{/if}
            </h2>
            {#if ($session.view?.cities.length ?? 0) > 1}
              <nav class="collection-city-picker" aria-label="Collect from city">
                {#each $session.view?.cities ?? [] as c}
                  <button
                    class:active={c.position === $session.city}
                    aria-pressed={c.position === $session.city}
                    aria-label={`Collect from ${c.position}, ${c.mood}, capacity ${c.capacity}`}
                    title={`${c.position} · ${c.mood} · Capacity ${c.capacity}${c.activations ? ` · Activated ${c.activations} times` : ''}`}
                    disabled={$session.pending}
                    onmouseenter={() => world?.highlightCoordinate(c.position)}
                    onmouseleave={() => world?.highlightCoordinate(null)}
                    onfocus={() => world?.highlightCoordinate(c.position)}
                    onblur={() => world?.highlightCoordinate(null)}
                    onclick={() => controller.switchCollectionCity(c.position)}
                    >{c.position}<CityFacts size={c.size} mood={c.mood} />{#if c.activations}<span
                        class="city-activation-count"><RotateCw size={12} />{c.activations}</span
                      >{/if}</button
                  >
                {/each}
              </nav>
            {/if}
          </header>
          {#if ($session.view?.collectActions?.length ?? 0) > 1 || $session.view?.collectActions?.[0]?.free}<div class="variant-picker">
              {#each $session.view?.collectActions ?? [] as variant}<button
                  class:selected={JSON.stringify($session.collectVariant) === JSON.stringify(variant.value)}
                  aria-pressed={JSON.stringify($session.collectVariant) === JSON.stringify(variant.value)}
                  disabled={$session.pending}
                  onclick={() => controller.switchCollectVariant(variant.value)}
                  >{variant.name}{#if Object.values(variant.payment ?? {}).some(Boolean)}<ResourceAmount
                      pile={variant.payment!}
                    />{/if}{#if !variant.free}<Zap size={12} />1{/if}</button
                >{/each}
            </div>{/if}
          {#if $session.failedPlan && !$session.playback}
        <div class="concurrent-choice-row"><span>Queue stopped · {$session.failedPlan.actions.length} remaining</span><button disabled={$session.pending} onclick={()=>controller.discardFailedQueue()}>Discard queue</button></div>
      {/if}
      {#if !$session.playback}<ContextualCards {controller} context="collect" />{/if}
          {#if city && !city.reason}<CollectionBonusHints {city} selection={$session.selection} />{/if}
          {#if city?.ballcourts}<label class="ballcourts-toggle"
              ><input
                type="checkbox"
                checked={$session.ballcourts ?? false}
                onchange={(e) => controller.setBallcourts(e.currentTarget.checked)}
              />
              Ballcourts · +1 tile <ResourceAmount pile={{ mood_tokens: 1 }} /></label
            >{/if}
          {#if city && city.activations > 0}
            {@const Before = city.mood === 'Happy' ? Smile : city.mood === 'Angry' ? Frown : Meh}
            {@const After =
              city.activationMood === 'Happy' ? Smile : city.activationMood === 'Angry' ? Frown : Meh}
            <details class="collection-activation">
              <summary>
                <TriangleAlert size={16} /><span
                  >{city.canActivate ? 'Activate again' : 'City exhausted'}</span
                >
                {#if city.canActivate && city.mood !== city.activationMood}<span
                    class="collection-mood-change"
                    aria-label={`${city.mood} becomes ${city.activationMood}`}
                    ><span class="city-mood" data-mood={city.mood.toLowerCase()}><Before size={16} /></span
                    ><ArrowRight size={13} /><span
                      class="city-mood"
                      data-mood={city.activationMood.toLowerCase()}><After size={16} /></span
                    ></span
                  >{/if}
                <ChevronRight size={14} />
              </summary>
              <ActivationStatus {city} warning />
            </details>
          {/if}
          {#if $session.collectionTile}<div
              class="collection-tile-options"
              role="group"
              aria-label={`Resource at ${$session.collectionTile}`}
            >
              <strong>{$session.collectionTile}</strong>
              {#each city?.choices.filter((c) => c.position === $session.collectionTile) ?? [] as choice}{@const waste =
                  collectionStorageWaste(
                    choice,
                    $session.selection,
                    city!,
                    current?.resources,
                    current?.resource_limit,
                    Number(!!$session.ballcourts && !!city?.ballcourts),
                  )}<button
                  class:storage-overflow={Object.values(waste).some(Boolean)}
                  class="secondary"
                  onclick={() => {
                    controller.toggleChoice(choice);
                    controller.patch({ collectionTile: null });
                  }}
                  ><ResourceAmount pile={choice.pile} /><CollectionIndicators
                    {waste}
                    bonuses={collectionBonusIndicators(
                      choice,
                      $session.selection,
                      city!,
                      Number(!!$session.ballcourts && !!city?.ballcourts),
                    )}
                  /></button
                >{/each}
            </div>{/if}
          <details class="collection-tile-list" open={!!boardError}>
            <summary
              title={`Choose from this city's tile or adjacent tiles.${city?.maxRange2 ? ` Husbandry allows up to ${city.maxRange2} land tiles two spaces away.` : ''}`}
            >
              <span
                >Tiles <b
                  >{$session.selection.reduce((sum, c) => sum + c.times, 0)} / {(city?.capacity ?? 0) +
                    Number(!!$session.ballcourts && !!city?.ballcourts)}</b
                ></span
              >
              {#if city}<CollectionCapacity size={city.size} mood={city.mood} />{/if}
              <span class="collection-list-label">List <ChevronRight size={14} /></span>
            </summary>
            <div class="collection-choices">
              {#each city?.choices ?? [] as choice}{@const resource = Object.keys(
                  choice.pile,
                )[0] as Resource}{@const Icon = icons[resource] ?? Wheat}{@const selected =
                  $session.selection.some(
                    (c) =>
                      c.position === choice.position &&
                      JSON.stringify(c.pile) === JSON.stringify(choice.pile),
                  )}{@const waste = collectionStorageWaste(
                  choice,
                  $session.selection,
                  city!,
                  current?.resources,
                  current?.resource_limit,
                  Number(!!$session.ballcourts && !!city?.ballcourts),
                )}<button
                  class:selected
                  class:storage-overflow={Object.values(waste).some(Boolean)}
                  aria-label={`${choice.position}: ${pileText(collectionYield(choice, $session.selection))}${choice.bonuses?.length ? ` · ${collectionBonusLabel(choice)}` : ''}${Object.values(waste).some(Boolean) ? ` · ${pileText(waste)} will be lost to the storage limit` : ''}`}
                  onmouseenter={() => world?.highlightCoordinate(choice.position)}
                  onmouseleave={() => world?.highlightCoordinate(null)}
                  onfocus={() => world?.highlightCoordinate(choice.position)}
                  onblur={() => world?.highlightCoordinate(null)}
                  onclick={() => controller.toggleChoice(choice)}
                  disabled={$session.pending}
                  aria-pressed={selected}
                  ><span class="choice-icon {resource}"><Icon size={21} /></span><span
                    ><strong
                      >{pileText(collectionYield(choice, $session.selection))}<CollectionIndicators
                        {waste}
                        bonuses={collectionBonusIndicators(
                          choice,
                          $session.selection,
                          city!,
                          Number(!!$session.ballcourts && !!city?.ballcourts),
                        )}
                      /></strong
                    ><small>Tile {choice.position}</small>{#if choice.bonuses?.length}<small
                        class="collection-bonus"
                        title={collectionBonusLabel(choice)}>{collectionBonusLabel(choice)}</small
                      >{/if}</span
                  ><span class="choice-check"
                    >{#if selected && city && city.maxPerTile > 1}{$session.selection.find(
                        (c) =>
                          c.position === choice.position &&
                          JSON.stringify(c.pile) === JSON.stringify(choice.pile),
                      )?.times}{:else if selected}<Check size={14} />{:else}<Plus size={13} />{/if}</span
                  ></button
                >{/each}
            </div>
          </details>
          <div class="collection-confirm">
            {#if $session.preview}<div class="collection-summary">
                {#if Object.values($session.preview.waste).some((n) => n)}<div
                    class="collection-storage-warning warning"
                    id="collection-storage-warning"
                    role="status"
                  >
                    <TriangleAlert size={16} aria-hidden="true" /><span
                      >Storage limit: <ResourceAmount pile={$session.preview.waste} compact={false} /> will be lost.</span
                    >
                  </div>{/if}
                {#each $session.preview.effects ?? [] as effect}
                  {#if /^(Added|Gain|Convert) \d/.test(effect.description)}
                    <div class="collection-included">
                      <span>{effect.source}</span><ResourceText text={effect.description} /><small
                        >included</small
                      >
                    </div>
                  {/if}
                {/each}
                {#if city && city.activationMood !== city.mood}<span class="activation-inline"
                    ><strong>{city.mood} → {city.activationMood}</strong> after activation</span
                  >{/if}
              </div>{/if}
            <button
              class="primary wide collect-submit"
              disabled={!!$session.inspection || !!$session.playback || !$session.preview || $session.pending}
              title={`${collectionCostLabel} · Activates this city`}
              aria-label={`Collect resources${$session.preview ? `: ${pileText($session.preview.total)}` : ''} · ${collectionCostLabel}`}
              aria-describedby={Object.values($session.preview?.waste ?? {}).some(Boolean)
                ? 'collection-storage-warning'
                : undefined}
              onclick={() => controller.collect()}
            >
              <span>{$session.pending ? 'Confirming…' : 'Collect'}</span>
              {#if $session.preview}<ResourceAmount pile={$session.preview.total} />{/if}
              <span class="collection-action-cost"
                >{#if Object.values(collectionCost).some(Boolean)}Pay <ResourceAmount
                    pile={collectionCost}
                  /><span>·</span>{/if}<Zap size={14} />{collectionFree ? 0 : 1}</span
              >
              <ArrowRight size={17} />
            </button>
          </div>
        {:else if confirmEnd}
          <h2>End turn?</h2>
          {#if totalActions}<p>
              You have {totalActions} unused {totalActions === 1 ? 'action' : 'actions'}.
            </p>{/if}
          {#if tradeWarning}
            <div class="end-trade-warning" role="status">
              <strong>Trade Routes next turn</strong>
              <p><ResourceAmount pile={tradeWarning.waste} /> may be wasted at your current storage.</p>
              <small>Based on current routes. Other players’ moves may change this.</small>
            </div>
          {/if}
          <div class="end-confirm">
            <button class="secondary" onclick={() => (confirmEnd = false)}>Keep playing</button><button
              class="primary"
              disabled={$session.pending || !canEndTurn}
              onclick={() => {
                confirmEnd = false;
                controller.submit({ Playing: 'EndTurn' });
              }}>End turn <ArrowRight size={16} /></button
            >
          </div>
        {/if}
        {#if $session.error}<p class="inline-error" role="alert">{$session.error}</p>{/if}
      </section>
    {/if}
    {#if $session.mode === 'happiness' && ($session.playback || (!$session.view?.explorationDecision && !$session.view?.decision)) && !choiceDecision && !objectiveDecision}<HappinessPanel
        {controller}
        onHighlight={(position) => world?.highlightCoordinate(position)}
      />{/if}
    {#if $session.mode === 'settlers' && ($session.playback || (!$session.view?.explorationDecision && !$session.view?.decision)) && !choiceDecision && !objectiveDecision}<SettlerPanel
        {controller}
        onHighlight={(position) => world?.highlightCoordinate(position)}
      />{/if}
    {#if $session.view?.explorationDecision}<ExplorationPanel
        {controller}
        onLocate={() => world?.locateExploration()}
      />{/if}
    {#if researchChoice && $session.mode !== 'research'}<section
        class="action-panel floating-panel decision-panel"
        data-tutorial="decision"
        aria-label="Choose an advance"
      >
        <h2><GraduationCap size={21} />{$session.view?.decision?.name ?? 'Choose an advance'}</h2>
        <button class="primary wide" onclick={openResearch}>Choose an advance<ArrowRight size={16} /></button>
      </section>
    {:else if $session.view?.decision && !researchChoice && !$session.automaticPayment}{#key `${$session.seat}:${$session.game?.log_index}:${JSON.stringify($session.view.decision)}`}<DecisionPanel
          {controller}
          decision={$session.view.decision}
          onHighlight={(position) => world?.highlightCoordinate(position)}
        />{/key}{/if}
    {#if $session.abilitiesOpen && $session.mode === 'overview' && !$session.view?.decision && !choiceDecision && !objectiveDecision}<AbilitiesPanel
        {controller}
        onHighlight={(position) => world?.highlightCoordinate(position)}
      />{/if}
    {#if !$session.playback && ($session.view?.civilizations?.length || $session.view?.civilizationDraft)}<CivilizationPicker
        {controller}
      />{/if}
    <section
      class="activity floating-panel"
      hidden={!$session.activityOpen}
      aria-label="Table activity panel"
    >
      <div class="activity-tabs" role="tablist" aria-label="Table activity">
        <button
          role="tab"
          aria-selected={$session.tab === 'journal'}
          class:active={$session.tab === 'journal'}
          onclick={() => controller.setTab('journal')}><ScrollText size={16} /> Journal</button
        ><button
          role={usesPlatformChat ? undefined : 'tab'}
          aria-selected={usesPlatformChat ? undefined : $session.tab === 'chat'}
          class:active={!usesPlatformChat && $session.tab === 'chat'}
          title={usesPlatformChat ? 'Team and table chat' : undefined}
          onclick={() => controller.openChat()}
          ><MessageCircle size={16} /> Chat {#if $session.unread}<span class="unread">{$session.unread}</span
            >{/if}</button
        ><button
          class="icon-button close-activity"
          data-panel-close aria-label="Close table activity"
          onclick={() => controller.closeActivity()}><X size={17} /></button
        >
      </div>
      {#if journalOpen}<div class="journal" role="tabpanel" aria-label="Journal" use:journalViewport
        onscroll={(event) => { journalScroll = event.currentTarget.scrollTop; }}>
        {#each log as block, index (block.id)}
          {@const newRound = index === 0 || block.age !== log[index - 1].age || block.round !== log[index - 1].round}
          {#if newRound}
            <h3 class="journal-round">
              {block.age === 0 ? 'Setup' : `Age ${block.age} · Round ${block.round}`}
            </h3>
          {/if}
          {#if block.group}
            {@const blockCard = block.entries.find((e) => e.card)?.card}
            <section
              class="journal-action-block"
              style={block.group.player !== undefined
                ? `--player:${playerColor(block.group.player, $session.colorBlind, $session.playerColors)}`
                : undefined}
            >
              <header class="journal-action-header">
                {#if block.group.civilization}
                  <span class="journal-action-emblem" aria-hidden="true">
                    <CivilizationEmblem civilization={block.group.civilization} size={18} />
                  </span>
                  <strong>{block.group.civilization}</strong>
                  <span class="journal-action-sep" aria-hidden="true">·</span>
                {/if}
                <span class="journal-action-meta">
                  {block.group.number ? `Action ${block.group.number}` : 'Free action'}
                </span>
                {#if block.group.label}
                  <span class="journal-action-sep" aria-hidden="true">·</span>
                  {#if blockCard}
                    <button
                      class="journal-research-link journal-action-label"
                      title={`View ${printedCardName(blockCard.name)} rules`}
                      onclick={() => showJournalCard({ name: blockCard.name, card: blockCard })}
                    >{printedCardName(blockCard.name)}</button>
                  {:else}
                    <span class="journal-action-label">{printedCardName(block.group.label)}</span>
                  {/if}
                {/if}
              </header>
              <div class="journal-action-entries">
                {#each block.entries as entry (entry.id)}
                  {@render journalRow(entry, false, undefined, block.group)}
                {/each}
              </div>
            </section>
          {:else}
            {#each block.entries as entry (entry.id)}
              {@render journalRow(entry)}
            {/each}
          {/if}
        {/each}{#if log.length === 0}<p>No actions yet.</p>{/if}
      </div>{/if}
      <div
        class="chat-panel"
        hidden={usesPlatformChat || $session.tab !== 'chat'}
        role="tabpanel"
        aria-label="Chat"
        use:chatPanel
      ></div>
    </section>
    {#if (!$session.playback || $session.playback.range === 'all') && $session.battles?.length}<div
        class="live-battle floating-panel"
      >
        <BattlePlayback {controller} />
      </div>{/if}
    {#if $session.playback && $session.playback.range !== 'all'}<PlaybackPanel {controller} />{/if}

  </main>
  {#if wonderReference}<WonderReferenceDialog
      card={wonderReference}
      onClose={() => (wonderReference = null)}
    />{/if}
  {#if cardReference}<CardReferenceDialog
      card={cardReference}
      onDismiss={() => (cardReference = null)}
    />{/if}
  {#if researchReference}<ResearchTree
      {controller}
      desktopOverview={desktopPlanningEnabled}
      reference={researchReference}
      onDismiss={() => (researchReference = null)}
    />
  {:else if $session.mode === 'research'}<ResearchTree {controller} desktopOverview={desktopPlanningEnabled} />{/if}
  {#if $session.mode === 'city'}<CityPanel {controller} />{/if}
  {#if $session.scorePlayer !== null}<ScoreDialog
      {controller}
      onLocate={(position) => world?.locateCoordinate(position)}
    />{/if}
  {#if $session.wondersOpen && $session.seat !== undefined}<WondersDialog {controller} />{/if}
  {#if $session.cardsOpen}<ActionCardsDialog {controller} />{/if}
  {#if tradeOpen && seat !== undefined}<TeamTradeDialog {controller} onClose={() => tradeOpen = false} />{/if}
  {#if !$session.playback && !$session.eventNotices?.length}<CardReveal {controller} />{/if}
  {#if $session.mode !== 'research'}<EventReveal {controller}/>{/if}
  {#if $session.playback?.range === 'all'}<PlaybackPanel {controller} />{/if}
  <PublicEffects {controller} />
  {#if effectsOpen}<ActiveEffectsDialog
      effects={$session.view?.activeEffects ?? []}
      players={$session.view?.players ?? []}
      events={$session.view?.eventCatalog ?? []}
      cards={$session.view?.cardCatalog ?? []}
      onClose={() => (effectsOpen = false)}
    />{/if}
  {#if $session.liveAction && !$session.playback && !$session.toast}
    <div class="toast live-action" role="status"><ResourceText text={$session.liveAction} /></div>
  {/if}
  {#if $session.toast}<div class="toast" role="status"><Check size={16} />{$session.toast}</div>{/if}
  {#if $session.objectivesOpen && $session.seat !== undefined}
    <dialog
      class="field-guide objectives-dialog"
      aria-labelledby="objectives-title"
      use:showDialog
      onclose={closeObjectives}
      onclick={(e) => {
        if (e.target === e.currentTarget) closeObjectives();
      }}
      onkeydown={(e) => {
        if (e.key === 'Escape') closeObjectives();
      }}
    >
      <button class="close-guide icon-button" data-panel-close aria-label="Close objectives" onclick={closeObjectives}
        ><X size={20} /></button
      >
      <h2 id="objectives-title">Objectives</h2>
      <p class="guide-intro">{identity?.civilization} · Your hand</p>
      {#each $session.view?.objectiveCards ?? [] as card (card.id)}
        <article
          class="objective-card"
          aria-label={`Objective card: ${card.objectives.map((o) => printedCardName(o.name, 'objective')).join(' / ')}`}
        >
          <CardTradeControls {controller} kind="objective" id={card.id} owner={$session.seat} />
          {#each card.objectives as objective, index}
            {#if index > 0}<div class="objective-divider">or</div>{/if}
            <ObjectiveCondition {objective} />
            {@const offer = earlyObjectives.find(o => o.title === objective.name)}
            {@const response = { SelectHandCards: [{ ObjectiveCard: card.id }] }}
            {@const canQueue = offer?.options.some(o => JSON.stringify(o.response) === JSON.stringify(response))}
            {@const queued = offer && JSON.stringify(offer.selected) === JSON.stringify(response)}
            {#if canQueue && offer}
              <div class="objective-queue-action">
                <button class={queued ? 'secondary' : 'primary'} disabled={$session.pending}
                  onclick={() => controller.submit({QueueChoice:{key:offer.key,response:queued ? null : response}})}>
                  {#if queued}<Check size={15} />Cancel queued choice{:else}Queue choice{/if}
                </button>
              </div>
            {/if}
          {/each}
        </article>
      {:else}
        <p class="objectives-empty">No objective cards in your hand.</p>
      {/each}
      {#if $session.view?.objectiveCards?.length}
        <p class="objectives-note">Complete one objective per card for 2 points.</p>
      {/if}
      <TeammateCards {controller} teammates={$session.view?.teammateCards} kind="objective" />
    </dialog>
  {/if}
  {#if $session.help}<HowToPlay game={$session.game} onClose={closeHelp} />{/if}
</div>
