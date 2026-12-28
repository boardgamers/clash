import * as THREE from 'three';
import { mount, unmount } from 'svelte';
import ResourceGainBadge from './ResourceGainBadge.svelte';
import { positionXY } from './model';
import { playerColor, type Session } from './types';
import {
  resourceMarkerPosition,
  type AdvanceGainMarker,
  type ResourceMarker,
} from './resource-playback';
import { translateText } from './localization';
const readable = (id: string) => id.replace(/([a-z])([A-Z])/g, '$1 $2');

export class ResourceOverlay {
  private nodes: { node: HTMLDivElement; at: THREE.Vector3 | null; component: ReturnType<typeof mount> }[] = [];
  private timer: ReturnType<typeof setTimeout> | undefined;
  private host: HTMLDivElement;
  constructor(parent: HTMLElement) {
    this.host = document.createElement('div');
    Object.assign(this.host.style, {
      position: 'absolute',
      inset: '0',
      pointerEvents: 'none',
      overflow: 'hidden',
      zIndex: '3',
    });
    this.host.className = 'resource-gains';
    parent.append(this.host);
  }
  show(
    markers: ResourceMarker[],
    s: Session,
    animate: boolean,
    advanceMarkers: AdvanceGainMarker[] = [],
  ) {
    this.clear();
    const players = s.playback?.frame?.players ?? s.game?.players ?? [];
    const advanceCatalog = s.view?.advances ?? [];
    const advanceLabel = (id: string) =>
      translateText(advanceCatalog.find((a) => a.id === id)?.name ?? readable(id));
    const groups = new Map<string, { player: number; position?: string; markers: ResourceMarker[]; advances: string[] }>();
    for (const marker of markers) {
      const key = `${marker.player}:${marker.position}`;
      const existing = groups.get(key) ?? {
        player: marker.player,
        position: marker.position,
        markers: [],
        advances: [],
      };
      existing.markers.push(marker);
      groups.set(key, existing);
    }
    for (const item of advanceMarkers) {
      const key = `${item.player}:undefined`;
      const existing = groups.get(key) ?? {
        player: item.player,
        position: undefined,
        markers: [],
        advances: [],
      };
      for (const adv of item.advances) {
        const label = advanceLabel(adv);
        if (!existing.advances.includes(label)) existing.advances.push(label);
      }
      groups.set(key, existing);
    }
    for (const group of groups.values()) {
      const { player } = group;
      const position = group.markers[0]
        ? resourceMarkerPosition(group.markers[0], players)
        : players.find((p) => p.id === player)?.cities?.[0]?.position;
      const node = document.createElement('div');
      if (position) node.dataset.position = position;
      Object.assign(node.style, { position: 'absolute', left: '0', top: '0', visibility: 'hidden' });
      node.style.setProperty('--gain-player', playerColor(player, s.colorBlind, s.playerColors));
      this.host.append(node);
      const component = mount(ResourceGainBadge, {
        target: node,
        props: {
          markers: group.markers,
          advances: group.advances,
          animate,
          transient: !s.playback,
          civilization: players.find((p) => p.id === player)?.civilization ?? 'Player',
        },
      });
      const [x, z] = position ? positionXY(position) : [0, 0];
      this.nodes.push({ node, component, at: position ? new THREE.Vector3(x, 1.3, z) : null });
    }
    if (!s.playback && groups.size) this.timer = setTimeout(() => this.clear(), 2500);
  }
  project(camera: THREE.Camera, width: number, height: number) {
    let screenRow = 0;
    for (const { node, at } of this.nodes) {
      if (!at) {
        node.style.transform = `translate(${width / 2}px,${Math.min(height * 0.45, 240) + screenRow++ * 55}px)`;
        node.style.visibility = 'visible';
        continue;
      }
      const p = at.clone().project(camera);
      node.style.transform = `translate(${((p.x + 1) * width) / 2}px,${((1 - p.y) * height) / 2}px)`;
      node.style.visibility = p.z < -1 || p.z > 1 ? 'hidden' : 'visible';
    }
  }
  clear() {
    clearTimeout(this.timer);
    for (const { node, component } of this.nodes) {
      void unmount(component);
      node.remove();
    }
    this.nodes = [];
  }
  dispose() {
    this.clear();
    this.host.remove();
  }
}
