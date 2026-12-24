// A platform goes to and fro. What stands on it goes along.
import { setVelocity, type Id } from "locus";

/** Metres a second. */
const SPEED = 1.5;
/** For one way. */
const TICKS = 120;

let ticks = 0;

export function tick(mine: Id[], _dt: number): void {
  const way = Math.floor(ticks / TICKS) % 2 === 0 ? 1 : -1;
  ticks += 1;
  for (const id of mine) setVelocity(id, { linear: [0, 0, way * SPEED] });
}
