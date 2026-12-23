Title: Number-heavy loops over typed arrays and small classes take about 14 times as long as in Node

## Current limitation

I'm building a game engine that embeds a JavaScript engine. Its scripts do the same work every tick: read transforms from a `Float32Array`, run small vector and quaternion classes over them, and write them back. Lumen isn't the fastest engine for this work yet.

A standalone version of that step takes 715 ns per entity on Lumen's main branch, 50 ns on Node and 57 ns on Bun. Main and v0.1.12 perform the same. At 10,000 entities that is about 7 ms per tick, close to half of a 60 Hz frame.

Lumen does well elsewhere. It is faster than V8 without its JIT on the whole step, and its shell starts in 1.6 ms.

## Proposed improvement

Bring this kind of loop closer to the other JITs. The smaller cases below suggest where to look:

- Reading and writing `Float32Array` elements, and reading plain arrays of numbers, by a loop index
- Short method calls such as `v.set(x, y, z)` and `v.set(0, 0, 1).rotate(q)`
- Fields of objects held in top-level `const` bindings. The same loop is about 4 times faster when the objects are first copied to local variables

## Example or benchmark

Save the two files at the end, then run each one in each engine:

```sh
cargo build --release -p lumen --bin lumen
./target/release/lumen tick.js
node tick.js
node --jitless tick.js
bun tick.js
```

### Environment

- Intel Core i7-14700F, Linux 7.3, x86-64, Rust 1.100.1
- Lumen main at 5e1f6438 and v0.1.12 (a8d93a99), both the release build above
- Node 22.23.4 and Bun 1.3.14
- Load average between 2 and 4 on 28 threads, engines run in turn

Lumen, Node and Bun use their JITs. The last column is Node with `--jitless`.

### One step, and its parts

Nanoseconds per entity. Each number is the median of 5 process runs (3 for `--jitless`), with the lowest and highest where they differ. Each process reports the median of 7 rounds after a warm-up. The array cases touch 7 elements per entity. The timer's resolution is about 1.7 ns here, so the smallest values are rough and 0 means too fast to measure. Every engine computed the same results.

| Case | Lumen main | Lumen 0.1.12 | Node | Bun | Node, no JIT |
|---|---|---|---|---|---|
| whole step | 715 (710 to 716.7) | 701.7 (700 to 703.3) | 50 | 56.7 | 961.7 (960 to 965) |
| Float32Array read | 88.3 (86.7 to 90) | 90 (86.7 to 90) | 3.3 | 3.3 | 121.7 |
| Float32Array read, local variable | 90 (88.3 to 91.7) | 88.3 (86.7 to 88.3) | 3.3 | 3.3 | 113.3 |
| Float32Array write | 65 | 65 | 3.3 | 3.3 | 123.3 |
| Array read | 111.7 (110 to 111.7) | 111.7 (110 to 111.7) | 5 | 3.3 | 113.3 (113.3 to 115) |
| field read and write | 50 | 50 | 1.7 | 3.3 | 53.3 |
| field read and write, local variables | 11.7 | 11.7 | 1.7 | 3.3 | 45 (45 to 46.7) |
| method call: set | 28.3 (28.3 to 30) | 28.3 | 0 | 0 | 31.7 |
| method calls: set, rotate | 73.3 (71.7 to 73.3) | 70 (70 to 71.7) | 1.7 | 3.3 | 185 (183.3 to 185) |
| method calls: nlerp | 91.7 (90 to 91.7) | 88.3 | 13.3 (11.7 to 13.3) | 11.7 | 248.3 |
| Math.sin, cos, atan2 | 96.7 | 93.3 | 18.3 | 21.7 (20 to 21.7) | 60 |
| Math.sqrt | 8.3 | 8.3 (6.7 to 8.3) | 1.7 | 1.7 | 16.7 |
| table lookup by string, destructured | 45 (43.3 to 45) | 43.3 | 5 | 1.7 | 30 |
| Map.get | 36.7 (36.7 to 38.3) | 38.3 | 6.7 (6.7 to 8.3) | 3.3 (3.3 to 5) | 31.7 |

### Compiling and starting

`startup.js` evaluates 2,000 distinct functions (578,470 characters) and calls each once. Median of 5 runs:

| | Lumen main | Lumen 0.1.12 | Node | Bun |
|---|---|---|---|---|
| Compile and run once, ms | 50 | 49 | 28 | 25 |

An empty file takes 1.6 ms in the Lumen shell, 7.6 ms in Bun and 49.7 ms in Node (`hyperfine`, 40 runs). Node and Bun also start a whole runtime there, so that isn't a comparison of the engines alone.

### Where the time goes

`perf record` on Lumen main, one case at a time, pinned to one core:

- **Whole step:** 62% in JIT code, 33% in the Lumen binary, 4% in libm. The largest named functions are `jit::x64::direct::invoke` (11%), `name_path::jit::probe_outer` (3%), `GuardedPath::read` (3%) and `jit_call_hit` (3%).
- **Float32Array read:** 99% in JIT code, so the cost is in the generated loop.
- **set, rotate:** 72% in JIT code and 20% in `direct::invoke`.
- **Map.get:** 74% in the Lumen binary, led by `call_local_native` (22%) and `jit_call_hit` (18%).

I haven't looked further into the causes.

<details>
<summary>tick.js</summary>

```js
// One simulation step over 10,000 entities, as a game script does it: transforms arrive and leave
// in a Float32Array, small maths classes work on them. Then the parts of that step, one by one.

class Vec3 {
  constructor(x = 0, y = 0, z = 0) { this.x = x; this.y = y; this.z = z; }
  set(x, y, z) { this.x = x; this.y = y; this.z = z; return this; }
  subVectors(a, b) { this.x = a.x - b.x; this.y = a.y - b.y; this.z = a.z - b.z; return this; }
  addScaled(v, s) { this.x += v.x * s; this.y += v.y * s; this.z += v.z * s; return this; }
  length() { return Math.sqrt(this.x * this.x + this.y * this.y + this.z * this.z); }
  rotate(q) {
    const { x, y, z } = this;
    const tx = 2 * (q.y * z - q.z * y);
    const ty = 2 * (q.z * x - q.x * z);
    const tz = 2 * (q.x * y - q.y * x);
    this.x = x + q.w * tx + q.y * tz - q.z * ty;
    this.y = y + q.w * ty + q.z * tx - q.x * tz;
    this.z = z + q.w * tz + q.x * ty - q.y * tx;
    return this;
  }
}

class Quat {
  constructor(x = 0, y = 0, z = 0, w = 1) { this.x = x; this.y = y; this.z = z; this.w = w; }
  set(x, y, z, w) { this.x = x; this.y = y; this.z = z; this.w = w; return this; }
  yaw(angle) { return this.set(0, Math.sin(angle / 2), 0, Math.cos(angle / 2)); }
  nlerp(q, t) {
    const s = this.x * q.x + this.y * q.y + this.z * q.z + this.w * q.w < 0 ? -t : t;
    const k = 1 - t;
    this.set(this.x * k + q.x * s, this.y * k + q.y * s, this.z * k + q.z * s, this.w * k + q.w * s);
    const n = 1 / Math.sqrt(this.x * this.x + this.y * this.y + this.z * this.z + this.w * this.w);
    return this.set(this.x * n, this.y * n, this.z * n, this.w * n);
  }
}

const COUNT = 10000;
const STRIDE = 7;
const floats = new Float32Array(COUNT * STRIDE);
const numbers = new Array(COUNT * STRIDE).fill(0);
const position = new Vec3();
const forward = new Vec3();
const toTarget = new Vec3();
const target = new Vec3(20, 0, 5);
const rotation = new Quat();
const wanted = new Quat();
const STATES = { idle: { speed: 0, turn: 0.2 }, walk: { speed: 1.5, turn: 0.8 }, chase: { speed: 3.5, turn: 2.5 } };
const NAMES = Object.keys(STATES);
const states = Array.from({ length: COUNT }, (_, i) => NAMES[i % 3]);
const byId = new Map(states.map((state, i) => [i, { state, age: 0 }]));

const CASES = {
  "whole step": () => {
    for (let i = 0; i < COUNT; i++) {
      const o = i * STRIDE;
      const enemy = byId.get(i);
      const { speed, turn } = STATES[enemy.state];
      enemy.age += 0.016;
      position.set(floats[o], floats[o + 1], floats[o + 2]);
      rotation.set(floats[o + 3], floats[o + 4], floats[o + 5], floats[o + 6]);
      toTarget.subVectors(target, position);
      wanted.yaw(toTarget.length() < 12 ? Math.sin(enemy.age) : Math.atan2(toTarget.x, toTarget.z));
      rotation.nlerp(wanted, turn * 0.016);
      position.addScaled(forward.set(0, 0, 1).rotate(rotation), speed * 0.016);
      floats[o] = position.x;
      floats[o + 1] = position.y;
      floats[o + 2] = position.z;
      floats[o + 3] = rotation.x;
      floats[o + 4] = rotation.y;
      floats[o + 5] = rotation.z;
      floats[o + 6] = rotation.w;
    }
    return floats[STRIDE];
  },
  "Float32Array read": () => {
    let sum = 0;
    for (let i = 0; i < COUNT * STRIDE; i++) sum += floats[i];
    return sum;
  },
  "Float32Array read, local variable": () => {
    const all = floats;
    let sum = 0;
    for (let i = 0; i < COUNT * STRIDE; i++) sum += all[i];
    return sum;
  },
  "Float32Array write": () => {
    for (let i = 0; i < COUNT * STRIDE; i++) floats[i] = i * 0.5;
    return floats[9];
  },
  "Array read": () => {
    let sum = 0;
    for (let i = 0; i < COUNT * STRIDE; i++) sum += numbers[i];
    return sum;
  },
  "field read and write": () => {
    for (let i = 0; i < COUNT; i++) {
      position.x = position.x * 0.5 + target.x;
      position.y = position.y * 0.5 + target.y;
      position.z = position.z * 0.5 + target.z;
    }
    return position.x;
  },
  "field read and write, local variables": () => {
    const p = position, t = target;
    for (let i = 0; i < COUNT; i++) {
      p.x = p.x * 0.5 + t.x;
      p.y = p.y * 0.5 + t.y;
      p.z = p.z * 0.5 + t.z;
    }
    return p.x;
  },
  "method call: set": () => {
    for (let i = 0; i < COUNT; i++) position.set(i, 1, 2);
    return position.x;
  },
  "method calls: set, rotate": () => {
    for (let i = 0; i < COUNT; i++) forward.set(0, 0, 1).rotate(rotation);
    return forward.x;
  },
  "method calls: nlerp": () => {
    for (let i = 0; i < COUNT; i++) rotation.nlerp(wanted, 0.01);
    return rotation.w;
  },
  "Math.sin, cos, atan2": () => {
    let sum = 0;
    for (let i = 0; i < COUNT; i++) sum += Math.sin(i) + Math.cos(i) + Math.atan2(i, 3);
    return sum;
  },
  "Math.sqrt": () => {
    let sum = 0;
    for (let i = 0; i < COUNT; i++) sum += Math.sqrt(i);
    return sum;
  },
  "table lookup by string, destructured": () => {
    let sum = 0;
    for (let i = 0; i < COUNT; i++) {
      const { speed, turn } = STATES[states[i]];
      sum += speed + turn;
    }
    return sum;
  },
  "Map.get": () => {
    let sum = 0;
    for (let i = 0; i < COUNT; i++) sum += byId.get(i).age;
    return sum;
  },
};

const say = typeof console === "object" ? console.log : print;
const ROUNDS = 7;
const REPEATS = 60;
for (const name of Object.keys(CASES)) {
  const run = CASES[name];
  let result;
  for (let i = 0; i < 100; i++) result = run();
  const times = [];
  for (let round = 0; round < ROUNDS; round++) {
    const start = Date.now();
    for (let i = 0; i < REPEATS; i++) result = run();
    times.push(((Date.now() - start) * 1e6) / (REPEATS * COUNT));
  }
  times.sort((a, b) => a - b);
  say(name + "\t" + times[3].toFixed(1) + "\t" + result);
}
```

</details>

<details>
<summary>startup.js</summary>

```js
// How long until new source has run once: 2,000 distinct functions, each compiled and called once.

let source = "let total = 0;\n";
for (let i = 0; i < 2000; i++) {
  source += `function step${i}(p, dt) {
  const speed = p.kind === ${i % 7} ? ${i} * 0.5 : p.speed;
  for (let k = 0; k < 2; k++) { p.x += speed * dt; p.y = Math.max(p.y - dt, k); }
  return { x: p.x, y: p.y, next: p.x > ${i} ? "run" : "idle" };
}
total += step${i}({ kind: ${i % 5}, speed: 1, x: ${i}, y: 2 }, 0.5).x;
`;
}
source += "total";

const say = typeof console === "object" ? console.log : print;
const times = [];
let total;
for (let round = 0; round < 11; round++) {
  const start = Date.now();
  total = (0, eval)("(() => {" + source.replace(/total$/, "return total;") + "// " + round + "\n})()");
  times.push(Date.now() - start);
}
const first = times[0];
times.sort((a, b) => a - b);
say("compile and run once, " + source.length + " characters: first " + first + " ms, median " + times[5] + " ms, result " + total);
```

</details>
