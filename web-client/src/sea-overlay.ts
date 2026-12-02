import * as THREE from 'three';
import { positionXY } from './model.ts';
import { isSeaEdgeTile, seaArea, seaConnections, seaEdgePoint, seaExplorationConnections } from './sea-routes.ts';
import type { Terrain } from './types';

/** Read-only geography overlay. It never creates or submits game actions. */
export class SeaOverlay {
  readonly group = new THREE.Group();
  private signature = '';
  private water = new Set<string>();
  private connections: [string, string][] = [];
  private focus: string | null = null;
  private showAll = false;
  private shortcuts: [string, string][] = [];
  private visuals: {
    positions: string[];
    material: THREE.MeshBasicMaterial;
    base: number;
    navigation: boolean;
  }[] = [];

  hasWater(position: string | null): position is string {
    return !!position && this.water.has(position);
  }
  update(tiles: [string, Terrain][], paths: string[][]) {
    const signature = JSON.stringify([tiles, paths]);
    if (signature === this.signature) return;
    this.dispose();
    this.signature = signature;
    this.water = new Set(tiles.filter(([, terrain]) => terrain === 'Water').map(([p]) => p));
    this.connections = seaConnections(tiles);
    const point = (position: string) => {
      const [x, z] = positionXY(position);
      return new THREE.Vector3(x, 0.52, z);
    };
    for (const position of this.water) {
      const material = this.material([position], '#e5faf2', 0.85);
      const ring = new THREE.Mesh(new THREE.TorusGeometry(0.93, 0.026, 5, 6), material);
      ring.rotation.x = -Math.PI / 2;
      ring.position.copy(point(position));
      this.group.add(ring);
    }
    for (const [from, to] of this.connections) {
      const curve = new THREE.LineCurve3(point(from), point(to));
      const material = this.material([from, to], '#e5faf2', 0.8);
      this.group.add(new THREE.Mesh(new THREE.TubeGeometry(curve, 1, 0.032, 5, false), material));
    }

    for (const [from, to] of seaExplorationConnections(tiles)) {
      const start = point(from), end = point(to);
      const direction = end.clone().sub(start).normalize();
      const material = this.material([from], '#725226', 0.9);
      const tip = end.clone().addScaledVector(direction, -0.3);
      const base = tip.clone().addScaledVector(direction, -0.32);
      const side = new THREE.Vector3(-direction.z, 0, direction.x).multiplyScalar(0.18);
      for (const [a, b] of [
        [start.clone().addScaledVector(direction, 0.65), tip],
        [base.clone().add(side), tip],
        [base.clone().sub(side), tip],
      ]) {
        this.group.add(new THREE.Mesh(
          new THREE.TubeGeometry(new THREE.LineCurve3(a, b), 1, 0.033, 5, false), material,
        ));
      }
    }
    const addDashedCurve = (curve: THREE.Curve<THREE.Vector3>, material: THREE.MeshBasicMaterial, minSteps = 6) => {
      const steps = Math.max(minSteps, Math.ceil(curve.getLength() / 0.22));
      for (let i = 0; i < steps; i += 2) {
        const segment = new THREE.LineCurve3(
          curve.getPointAt(i / steps),
          curve.getPointAt(Math.min(1, (i + 1) / steps)),
        );
        this.group.add(new THREE.Mesh(new THREE.TubeGeometry(segment, 1, 0.033, 5, false), material));
      }
    };
    const outerPoint = (position: string) => {
      const [x, z] = seaEdgePoint(position, tiles);
      return new THREE.Vector3(x, 0.52, z);
    };
    const seen = new Set<string>();
    const coastalPairs = new Set<string>();
    const edgeWater = new Set<string>();
    for (const path of paths) {
      const from = path[0],
        to = path[path.length - 1];
      if (!from || !to) continue;
      if (this.water.has(from) && isSeaEdgeTile(from, tiles)) edgeWater.add(from);
      if (this.water.has(to) && isSeaEdgeTile(to, tiles)) edgeWater.add(to);
      if (path.length === 2 && this.water.has(from) && this.water.has(to)) {
        const pairKey = [from, to].sort().join('/');
        if (!coastalPairs.has(pairKey)) {
          coastalPairs.add(pairKey);
          const material = this.material([from, to], '#725226', 0.82, false);
          addDashedCurve(new THREE.LineCurve3(outerPoint(from), outerPoint(to)), material, 4);
        }
        continue;
      }
      if (path.length < 3 || point(from).distanceTo(point(to)) < 1.74) continue;
      const key = [path.join('/'), [...path].reverse().join('/')].sort()[0];
      if (seen.has(key)) continue;
      seen.add(key);
      this.shortcuts.push([from, to]);
      const outer = path.map(outerPoint);
      const curvePoints = this.water.has(to) ? outer : [...outer, point(to)];
      const curve = new THREE.CatmullRomCurve3(curvePoints, false, 'centripetal');
      const material = this.material([from, to], '#725226', 0.82, true);
      addDashedCurve(curve, material, 12);
      if (!this.water.has(to)) {
        const ring = new THREE.Mesh(new THREE.TorusGeometry(0.75, 0.035, 5, 6), material);
        ring.rotation.x = -Math.PI / 2;
        ring.position.copy(point(to));
        this.group.add(ring);
      }
    }
    // Every map-edge sea tile connects directly to the outer deep-sea Navigation lane.
    for (const position of edgeWater) {
      const material = this.material([position], '#725226', 0.82, false);
      addDashedCurve(new THREE.LineCurve3(point(position), outerPoint(position)), material, 4);
    }
    this.group.traverse((o) => {
      o.renderOrder = 3;
    });
    this.setFocus(this.focus, this.showAll);
  }
  private material(positions: string[], color: string, base: number, navigation = false) {
    const material = new THREE.MeshBasicMaterial({
      color,
      transparent: true,
      opacity: base,
      depthTest: false,
      depthWrite: false,
      toneMapped: false,
    });
    this.visuals.push({ positions, material, base, navigation });
    return material;
  }
  setFocus(position: string | null, showAll = false) {
    this.focus = position;
    this.showAll = showAll;
    this.group.visible = showAll || this.hasWater(position);
    const area = seaArea(position, this.connections);
    const reachable = new Set(area);
    for (const [from, to] of this.shortcuts) {
      const next = area.has(from) ? to : area.has(to) ? from : null;
      if (next && this.water.has(next)) for (const p of seaArea(next, this.connections)) reachable.add(p);
    }
    for (const { positions, material, base, navigation } of this.visuals) {
      const relevant = navigation ? area : reachable;
      material.opacity = !position || positions.some((p) => relevant.has(p)) ? base : showAll ? 0.12 : 0;
    }
  }
  dispose() {
    this.group.traverse((o) => {
      if (o instanceof THREE.Mesh) o.geometry.dispose();
    });
    this.visuals.forEach((v) => v.material.dispose());
    this.visuals = [];
    this.shortcuts = [];
    this.group.clear();
    this.signature = '';
  }
}
