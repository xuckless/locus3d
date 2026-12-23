// Bobs and turns every enemy. Edit SPEED or HEIGHT while the engine runs.
import { query, readTransforms, writeTransforms } from "locus:script/ecs@0.1.0";
import { log } from "locus:script/logging@0.1.0";

const SPEED: number = 2;
const HEIGHT: number = 0.5;

let time = 0;

export function tick(dt: number): void {
  if (time === 0) log("info", "mover.ts started");
  time += dt;
  const enemies = query(["Enemy"]);
  const t = readTransforms(enemies);
  for (let i = 0; i < t.length; i += 10) {
    t[i + 1] = HEIGHT * Math.sin(time * SPEED + t[i]!);
    // A rotation about Y, as a quaternion.
    t[i + 4] = Math.sin(time * 0.5);
    t[i + 6] = Math.cos(time * 0.5);
  }
  writeTransforms(enemies, t);
}
