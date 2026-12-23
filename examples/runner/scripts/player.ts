// Runs with W, A, S and D, and jumps with Space when there is ground under the feet.
import { cast, down, get, pressed, set, setVelocity, velocity, type Id } from "locus";

/** Metres a second. */
const SPEED = 5;
const JUMP = 6;
/** From the middle of the body to just under its feet, in metres. */
const REACH = 1;

export function tick(mine: Id[], _dt: number): void {
  for (const id of mine) {
    const place = get(id, "Transform");
    if (!place) continue;
    const x = Number(down("KeyD")) - Number(down("KeyA"));
    const z = Number(down("KeyS")) - Number(down("KeyW"));
    const pace = SPEED / Math.max(Math.hypot(x, z), 1);
    let [, up] = velocity(id).linear;
    if (pressed("Space") && cast(place.translation, [0, -1, 0], { reach: REACH, ignore: [id] })) {
      up = JUMP;
      console.log("jump");
    }
    // What it bumps into must not tip it over.
    set(id, "Transform", { rotation: [0, 0, 0, 1] });
    setVelocity(id, { linear: [x * pace, up, z * pace], angular: [0, 0, 0] });
  }
}
