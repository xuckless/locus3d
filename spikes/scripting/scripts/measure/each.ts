// Moves every enemy along Z: two calls per entity.
import { getTransform, query, setTransform } from "locus:script/ecs@0.1.0";

export function tick(dt: number): void {
  for (const enemy of query(["Enemy"])) {
    const t = getTransform(enemy);
    t.translation.z += dt;
    setTransform(enemy, t);
  }
}
