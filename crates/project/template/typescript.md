A script is a `.ts` file that imports from `"locus"`, which `locus.d.ts` describes, and from other files of the project by their way from it: `import { rules } from "./shared/rules.ts"`, `import pace from "../data/pace.json"`. Write the whole name, ending in `.ts`, `.js` or `.json`, and `import type` for what is only a type. A changed file takes over in every script that imports it, `locus package` takes them all along, and `scripts` says in `at` which file an error is in. Each script has its own copy of what it imports: what two share goes through components or signals. It runs for the entities whose `Script` component names it, 60 times a second, and a saved change takes over while the game runs. Every function once:

```ts
import {
  add, animate, ask, burst, cast, deleteGame, despawn, down, emit, get, loadGame, place, playSound, pointer, pressed, push,
  query, queryWithout, readTransforms, released, remove, rumble, saveGame, savedGames, set, setVelocity, setVolume, spawn,
  translate, useContext, useLanguage, value, velocity, writeTransforms, type Id,
} from "locus";

// Lives until Stop, or until the file changes.
let ticks = 0;

export function tick(mine: Id[], dt: number): void {
  ticks += 1;
  for (const id of mine) {
    const transform = get(id, "Transform"); // a copy, or undefined; it counts from the entity above
    if (!transform) continue;
    const [x, y, z] = place(id); // in the world
    const [right, up, back] = transform.translation;
    set(id, "Transform", { translation: [right, up + dt, back] }); // the other fields stay
    add(id, { PointLight: { intensity: 5000 } });
    remove(id, "PointLight");

    const ball = spawn({ Shape: { Sphere: { radius: 0.1 } }, Solid: "AsSeen", RigidBody: "Dynamic" }); // or spawn(…, parent)
    push(ball, [0, 1, 0]); // an impulse
    despawn(ball);

    if (get(id, "AnimationGraph")) animate(id, { speed: 1.5, strike: pressed("jump") }); // its parameters
    const plays = get(id, "AnimationState")?.layers[0].playing[0].state; // undefined for one without

    const { linear } = velocity(id); // of a body, metres a second
    setVelocity(id, { linear: [0, linear[1], 0] }); // angular stays
    const below = cast([x, y, z], [0, -1, 0], { reach: 2, ignore: [id] }); // the first Solid hit, or undefined
    if (below) console.log(plays, "on", get(below.entity, "Name"), below.point, below.normal, below.distance);
  }

  const [sideways, forward] = value("move"); // of an action of input.json; one number if it has one axis
  if (down("jump")) console.log("held"); // also a key by its place, "KeyW", or "MouseLeft"
  if (pressed("jump")) rumble(1, 0.5, 0.2); // went down since the last tick; strong and weak motor, seconds
  if (pressed("jump")) burst("effects/dust.effect.json", [0, 0, 0], [0, 1, 0]); // particles, once, along a direction
  if (pressed("jump")) playSound("sounds/jump.wav", [0, 0, 0], { volume: 0.5, chance: 0.1 }); // once; without a place it is everywhere
  if (released("jump")) setVolume("Music", 0.5); // or "Effects", "Voices", "All"
  if (released("jump")) useContext("walking", true); // turns a context of input.json on or off
  const moved = pointer(); // pixels right and down since the last tick

  if (pressed("F2")) useLanguage("de"); // the player's own from now on, by its file in locales/; useLanguage() is the system's
  if (pressed("F2")) console.log(translate("coins", { coins: 3 })); // a message of these files; a Label does it by its `key`

  if (pressed("F5")) saveGame("quick", { ticks }); // after this tick; the second is for a menu
  if (pressed("F9") && savedGames().some((game) => game.name === "quick")) loadGame("quick");
  if (pressed("Delete")) deleteGame("quick");

  const lights = query("DirectionalLight", "Transform"); // ids of those that have all of these
  const scenery = queryWithout(["Shape"], ["Script"]); // that have the first, not the second
  console.log(ticks, sideways, forward, moved, lights, scenery);

  const numbers = readTransforms(mine); // fast for thousands: 10 numbers each, translation, rotation, scale
  writeTransforms(mine, numbers);

  for (const id of query("Persona")) if (ticks === 1) ask(id, { text: "Who goes there?", by: "player" }); // its Dialogue has the answer, later
  for (const id of mine) emit(id, "ticked", { ticks }); // calls what its Connections say; the data is any JSON
}

// For a saved game: what no component holds, for each entity, and the same given back.
export function saving(self: Id): number {
  return ticks;
}
export function loading(self: Id, data: number): void {
  ticks = data;
}

// For a signal: the entity that hears it, the data, and the one that emitted it.
export function heard(self: Id, data: unknown, from: Id): void {
  console.log(self, data, from);
}

// For a `call` in a behaviour file: true or nothing is done, false failed.
export function strike(self: Id, data: { first: boolean; seconds: number; noticed: Id | null }): boolean | "running" {
  if (data.first) animate(self, { strike: 1 });
  return data.seconds > 0.6 ? true : "running";
}
```

There is no `fetch`, timer or npm, and no `enum`. `Date` and `Math.random` give the same in every run. A tick that takes more than 2 seconds is ended. The engine runs scripts without checking types: run `tsc` if you have it.