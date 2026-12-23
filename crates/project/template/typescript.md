A script is one `.ts` file that imports only from `"locus"`; `locus.d.ts` describes it all. It runs for the entities whose `Script` component names it, 60 times a second, and a saved change takes over while the game runs. Every function once:

```ts
import {
  add, cast, despawn, down, get, pointer, pressed, push, query, queryWithout, readTransforms, released, remove, set,
  setVelocity, spawn, velocity, writeTransforms, type Id,
} from "locus";

// Lives until Stop, or until the file changes.
let ticks = 0;

export function tick(mine: Id[], dt: number): void {
  ticks += 1;
  for (const id of mine) {
    const place = get(id, "Transform"); // a copy, or undefined
    if (!place) continue;
    const [x, y, z] = place.translation;
    set(id, "Transform", { translation: [x, y + dt, z] }); // the other fields stay
    add(id, { PointLight: { intensity: 5000 } });
    remove(id, "PointLight");

    const ball = spawn({ Shape: { Sphere: { radius: 0.1 } }, Solid: "AsSeen", RigidBody: "Dynamic" }); // or spawn(…, parent)
    push(ball, [0, 1, 0]); // an impulse
    despawn(ball);

    const { linear } = velocity(id); // of a body, metres a second
    setVelocity(id, { linear: [0, linear[1], 0] }); // angular stays
    const below = cast([x, y, z], [0, -1, 0], { reach: 2, ignore: [id] }); // the first Solid hit, or undefined
    if (below) console.log("on", get(below.entity, "Name"), below.point, below.normal, below.distance);
  }

  if (down("KeyW")) console.log("held"); // named by place on the keyboard; also "MouseLeft"
  if (pressed("KeyW")) console.log("went down since the last tick");
  if (released("KeyW")) console.log("was let go since the last tick");
  const [right, downwards] = pointer(); // pixels since the last tick

  const lights = query("DirectionalLight", "Transform"); // ids of those that have all of these
  const scenery = queryWithout(["Shape"], ["Script"]); // that have the first, not the second
  console.log(ticks, right, downwards, lights, scenery);

  const numbers = readTransforms(mine); // fast for thousands: 10 numbers each, translation, rotation, scale
  writeTransforms(mine, numbers);
}
```

There is no `fetch`, timer or npm, and no `enum`. `Date` and `Math.random` give the same in every run. A tick that takes more than 2 seconds is ended. The engine runs scripts without checking types: run `tsc` if you have it.