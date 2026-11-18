// Randomized scene-graph scenario run side by side on real three and on locus3d: transforms, structure changes
// (add/remove/attach/clear, during frames), flags, explicit updates, direct matrix writes and renders. After every step
// a random subset of objects (all of them every 16 steps and at the end) is compared bit-for-bit (Object.is) on matrix,
// matrixWorld and matrixWorldNeedsUpdate. Leaving most objects unread between renders keeps deferred updates pending
// across later writes, which is what the comparison has to survive.

/* eslint-disable @typescript-eslint/no-explicit-any -- the scenario drives two libraries through the same untyped surface */

export interface Lib {
  Object3D: new () => any;
  Group: new () => any;
  Scene: new () => any;
  Vector3: new (x?: number, y?: number, z?: number) => any;
  Quaternion: new () => any;
  Euler: new (x?: number, y?: number, z?: number) => any;
  Matrix4: new () => any;
}

/** One render as the library's renderer does it (three: Renderer.render's matrix updates). */
export type RenderFn = (scene: any, camera: any) => void;

export interface Side {
  lib: Lib;
  render: RenderFn;
  /** Extra objects of this side's choosing (e.g. meshes); same order on both sides. */
  makeExtra?: () => any;
  /** The camera (object 2); a plain Object3D by default. */
  makeCamera?: () => any;
}

export const mulberry32 = (seed: number) => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

export interface Mismatch {
  step: number;
  op: string;
  object: number;
  what: string;
  expected: unknown;
  actual: unknown;
}

const isAncestorOrSelf = (a: any, b: any): boolean => {
  for (let x = b; x !== null; x = x.parent) if (x === a) return true;
  return false;
};

/** The two trees: index i is the same object on both sides. Objects 0 and 1 are scenes, 2 is the camera. */
export class Scenario {
  readonly a: any[] = [];
  readonly b: any[] = [];
  readonly log: string[] = [];
  readonly rand: () => number;
  step = 0;

  constructor(readonly three: Side, readonly ours: Side, seed: number, objects = 24) {
    this.rand = mulberry32(seed);
    this.push(new three.lib.Scene(), new ours.lib.Scene());
    this.push(new three.lib.Scene(), new ours.lib.Scene());
    this.push(three.makeCamera?.() ?? new three.lib.Object3D(), ours.makeCamera?.() ?? new ours.lib.Object3D());
    for (let i = 3; i < objects; i++) {
      const r = this.rand();
      if (r < 0.15 && three.makeExtra && ours.makeExtra) this.push(three.makeExtra(), ours.makeExtra());
      else if (r < 0.5) this.push(new three.lib.Group(), new ours.lib.Group());
      else this.push(new three.lib.Object3D(), new ours.lib.Object3D());
      this.both((o) => this.pickParent(i, o === this.a[i] ? this.a : this.b).add(o), i);
    }
  }

  private push(x: any, y: any): void {
    this.a.push(x);
    this.b.push(y);
  }

  private int(n: number): number {
    return Math.floor(this.rand() * n);
  }

  private num(): number {
    return Math.round((this.rand() * 4 - 2) * 1000) / 1000;
  }

  private pickParent(i: number, side: any[]): any {
    // Objects attach under scenes 0/1 or an earlier object; the camera root stays free.
    const choices = [0, 1, ...Array.from({ length: i - 3 }, (_, k) => k + 3)];
    return side[choices[Math.floor(choices.length * ((i * 7919) % 97) / 97)]!];
  }

  /** Runs `fn` on object `i` of both sides (same arguments). */
  private both(fn: (o: any, side: Lib) => void, i: number): void {
    fn(this.a[i], this.three.lib);
    fn(this.b[i], this.ours.lib);
  }

  /** One random operation. Returns its description. */
  run(): string {
    const i = this.int(this.a.length);
    const j = this.int(this.a.length);
    const r = this.rand();
    const x = this.num(), y = this.num(), z = this.num();
    const ops: [number, string, () => void][] = [
      [10, `position.set ${i}`, () => this.both((o) => o.position.set(x, y, z), i)],
      [4, `position.x ${i}`, () => this.both((o) => { o.position.x = x; }, i)],
      [5, `rotation.set ${i}`, () => this.both((o) => o.rotation.set(x, y, z), i)],
      [4, `quaternion.setFromAxisAngle ${i}`, () => this.both((o, L) => o.quaternion.setFromAxisAngle(new L.Vector3(0, 1, 0), x), i)],
      [4, `scale.set ${i}`, () => this.both((o) => o.scale.set(1 + x / 4, 1 + y / 4, 1 + z / 4), i)],
      [2, `translateX ${i}`, () => this.both((o) => o.translateX(x), i)],
      [2, `rotateY ${i}`, () => this.both((o) => o.rotateY(x), i)],
      [6, `add ${j}<-${i}`, () => {
        if (i <= 1 || isAncestorOrSelf(this.a[i], this.a[j])) return;
        this.a[j].add(this.a[i]);
        this.b[j].add(this.b[i]);
      }],
      [3, `remove ${i}`, () => this.both((o) => o.removeFromParent(), i)],
      [3, `attach ${j}<-${i}`, () => {
        if (i <= 1 || isAncestorOrSelf(this.a[i], this.a[j])) return;
        this.a[j].attach(this.a[i]);
        this.b[j].attach(this.b[i]);
      }],
      [1, `clear ${i}`, () => { if (this.a[i].children.length <= 3) this.both((o) => o.clear(), i); }],
      [3, `matrixAutoUpdate ${i}`, () => this.both((o) => { o.matrixAutoUpdate = r < 0.5; }, i)],
      [2, `matrixWorldAutoUpdate ${i}`, () => this.both((o) => { o.matrixWorldAutoUpdate = r < 0.7; }, i)],
      [2, `matrixWorldNeedsUpdate ${i}`, () => this.both((o) => { o.matrixWorldNeedsUpdate = true; }, i)],
      [1, `visible ${i}`, () => this.both((o) => { o.visible = !o.visible; }, i)],
      [2, `pivot ${i}`, () => this.both((o, L) => { o.pivot = r < 0.5 ? new L.Vector3(x, y, z) : null; }, i)],
      [3, `updateMatrix ${i}`, () => this.both((o) => o.updateMatrix(), i)],
      [3, `updateMatrixWorld ${i}`, () => this.both((o) => o.updateMatrixWorld(r < 0.3), i)],
      [3, `updateWorldMatrix ${i}`, () => this.both((o) => o.updateWorldMatrix(r < 0.5, r > 0.3), i)],
      [3, `getWorldPosition ${i}`, () => {
        const p = this.a[i].getWorldPosition(new this.three.lib.Vector3());
        const q = this.b[i].getWorldPosition(new this.ours.lib.Vector3());
        if (!Object.is(p.x, q.x) || !Object.is(p.y, q.y) || !Object.is(p.z, q.z)) throw new Error(`getWorldPosition ${i}: ${p.toArray()} vs ${q.toArray()}`);
      }],
      [2, `matrix.elements[12] ${i}`, () => this.both((o) => { const e = o.matrix.elements; e[12] = x; }, i)],
      [2, `matrixWorld.makeTranslation ${i}`, () => this.both((o) => o.matrixWorld.makeTranslation(x, y, z), i)],
      [1, `matrix.copy ${i}<-${j}`, () => { this.a[i].matrix.copy(this.a[j].matrixWorld); this.b[i].matrix.copy(this.b[j].matrixWorld); }],
      [2, `lookAt ${i}`, () => this.both((o) => o.lookAt(x, y, z), i)],
      [1, `applyMatrix4 ${i}<-${j}`, () => { this.a[i].applyMatrix4(this.a[j].matrix); this.b[i].applyMatrix4(this.b[j].matrix); }],
      [12, `render ${i % 2}`, () => {
        this.three.render(this.a[i % 2], this.a[2]);
        this.ours.render(this.b[i % 2], this.b[2]);
      }],
    ];
    const total = ops.reduce((s, [w]) => s + w, 0);
    let pick = this.rand() * total;
    for (const [w, name, fn] of ops) {
      pick -= w;
      if (pick > 0) continue;
      fn();
      return name;
    }
    return 'none';
  }

  /** Compares objects (all, or a random subset) bit-for-bit; returns the first mismatch or null. */
  compare(op: string, all: boolean): Mismatch | null {
    for (let i = 0; i < this.a.length; i++) {
      if (!all && this.rand() < 0.75) continue;
      const p = this.a[i], q = this.b[i];
      for (const key of ['matrix', 'matrixWorld'] as const) {
        const e = p[key].elements, f = q[key].elements;
        for (let k = 0; k < 16; k++) {
          if (!Object.is(e[k], f[k])) return { step: this.step, op, object: i, what: `${key}[${k}]`, expected: e[k], actual: f[k] };
        }
      }
      if (p.matrixWorldNeedsUpdate !== q.matrixWorldNeedsUpdate) return { step: this.step, op, object: i, what: 'matrixWorldNeedsUpdate', expected: p.matrixWorldNeedsUpdate, actual: q.matrixWorldNeedsUpdate };
      if ((p.parent === null) !== (q.parent === null) || (p.parent && this.a.indexOf(p.parent) !== this.b.indexOf(q.parent))) {
        return { step: this.step, op, object: i, what: 'parent', expected: this.a.indexOf(p.parent), actual: this.b.indexOf(q.parent) };
      }
    }
    return null;
  }

  /** Runs `steps` operations, comparing after each; returns the first mismatch or null. */
  play(steps: number, afterStep?: (op: string) => void): Mismatch | null {
    for (let s = 0; s < steps; s++) {
      this.step = s;
      const op = this.run();
      this.log.push(op);
      afterStep?.(op);
      const m = this.compare(op, s % 16 === 15 || s === steps - 1);
      if (m !== null) return m;
    }
    return null;
  }
}

/** three's Renderer.render matrix updates. */
export const threeRender: RenderFn = (scene, camera) => {
  if (scene.matrixWorldAutoUpdate === true) scene.updateMatrixWorld();
  if (camera.parent === null && camera.matrixWorldAutoUpdate === true) camera.updateMatrixWorld();
};
