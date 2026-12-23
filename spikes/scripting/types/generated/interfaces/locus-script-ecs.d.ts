declare module 'locus:script/ecs@0.1.0' {
  /**
   * Entities that have every named component. Names are Rust type names, short ("Enemy") or full.
   *
   * @throws {Error & { payload: EcsError }} The error of the result, as the `payload` of the thrown error.
   */
  export function query(components: Array<string>): BigUint64Array;
  /**
   * @throws {Error & { payload: EcsError }} The error of the result, as the `payload` of the thrown error.
   */
  export function getTransform(entity: Entity): Transform;
  /**
   * @throws {Error & { payload: EcsError }} The error of the result, as the `payload` of the thrown error.
   */
  export function setTransform(entity: Entity, value: Transform): void;
  /**
   * Many transforms in one call: 10 floats per entity, in entity order
   * (translation xyz, rotation xyzw, scale xyz).
   *
   * @throws {Error & { payload: EcsError }} The error of the result, as the `payload` of the thrown error.
   */
  export function readTransforms(entities: BigUint64Array): Float32Array;
  /**
   * @throws {Error & { payload: EcsError }} The error of the result, as the `payload` of the thrown error.
   */
  export function writeTransforms(entities: BigUint64Array, values: Float32Array): void;
  /**
   * A new entity with a transform and the named components at their default values.
   *
   * @throws {Error & { payload: EcsError }} The error of the result, as the `payload` of the thrown error.
   */
  export function spawn(components: Array<string>, at: Transform): Entity;
  /**
   * @throws {Error & { payload: EcsError }} The error of the result, as the `payload` of the thrown error.
   */
  export function despawn(entity: Entity): void;
  /**
   * Bevy's entity bits. Opaque to scripts.
   */
  export type Entity = bigint;
  export interface Vec3 {
    x: number,
    y: number,
    z: number,
  }
  export interface Quat {
    x: number,
    y: number,
    z: number,
    w: number,
  }
  export interface Transform {
    translation: Vec3,
    rotation: Quat,
    scale: Vec3,
  }
  /**
   * # Variants
   * 
   * ## `"no-such-entity"`
   * 
   * ## `"no-transform"`
   * 
   * ## `"unknown-component"`
   * 
   * ## `"wrong-length"`
   */
  export type EcsError = "no-such-entity" | "no-transform" | "unknown-component" | "wrong-length";
}
