// Walks, jumps and crouches by the actions of input.json. Forward is away from the camera.
import { down, get, pressed, query, set, value, type Id } from "locus";

export function tick(mine: Id[], _dt: number): void {
  const [camera] = query("Follow", "Orbit");
  const heading = get(camera, "Orbit")?.yaw;
  for (const id of mine) {
    set(id, "Steer", { go: value("move"), heading, jump: pressed("jump"), crouch: down("crouch") });
  }
}
