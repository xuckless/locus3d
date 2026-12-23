// Moves every enemy along Z: one call each way for all transforms.
import { query, readTransforms, writeTransforms } from "locus:script/ecs@0.1.0";

export function tick(dt: number): void {
  const enemies = query(["Enemy"]);
  const t = readTransforms(enemies);
  for (let i = 2; i < t.length; i += 10) t[i] = t[i]! + dt;
  writeTransforms(enemies, t);
}
