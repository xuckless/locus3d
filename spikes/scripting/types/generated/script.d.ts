/// <reference path="./interfaces/locus-script-ecs.d.ts" />
/// <reference path="./interfaces/locus-script-logging.d.ts" />
declare module 'locus:script/script@0.1.0' {
  export type * as LocusScriptEcs010 from 'locus:script/ecs@0.1.0'; // import locus:script/ecs@0.1.0
  export type * as LocusScriptLogging010 from 'locus:script/logging@0.1.0'; // import locus:script/logging@0.1.0
  /**
  * Runs once per fixed simulation tick. `dt` is the tick length in seconds.
  */
  export function tick(dt: number): void;
}
