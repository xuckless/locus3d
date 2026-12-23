// A coin turns, and is gone when the player touches it.
import { despawn, get, set, type Id } from "locus";

let angle = 0;

export function tick(mine: Id[], dt: number): void {
  angle += dt;
  for (const id of mine) {
    set(id, "Transform", { rotation: [0, Math.sin(angle / 2), 0, Math.cos(angle / 2)] });
  }
}

/** For the signal "touched", as the coin's Connections say. */
export function take(self: Id, other: Id): void {
  if (get(other, "Name") !== "Player") return;
  console.log("took a coin");
  despawn(self);
}
