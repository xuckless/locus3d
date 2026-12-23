// Runs and jumps by the actions of input.json. A jump needs ground under the feet.
import { cast, get, pressed, set, setVelocity, value, velocity, type Id } from "locus";

/** Metres a second. */
const SPEED = 5;
const JUMP = 6;
/** From the middle of the body to just under its feet, in metres. */
const REACH = 1;

export function tick(mine: Id[], _dt: number): void {
  const [right, forward] = value("move");
  for (const id of mine) {
    const place = get(id, "Transform");
    if (!place) continue;
    let [, up] = velocity(id).linear;
    if (pressed("jump") && cast(place.translation, [0, -1, 0], { reach: REACH, ignore: [id] })) {
      up = JUMP;
      console.log("jump");
    }
    // What it bumps into must not tip it over.
    set(id, "Transform", { rotation: [0, 0, 0, 1] });
    setVelocity(id, { linear: [right * SPEED, up, -forward * SPEED], angular: [0, 0, 0] });
  }
}
