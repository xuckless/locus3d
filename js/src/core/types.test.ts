// Type-level test (checked by `pnpm typecheck`): the core classes and @types/three's declarations are mutually assignable.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { EventDispatcher } from './EventDispatcher.ts';
import type { BaseEvent, Event, EventListener } from './EventDispatcher.ts';
import { Layers } from './Layers.ts';
import { Clock } from './Clock.ts';
import { Timer } from './Timer.ts';
import { Uniform } from './Uniform.ts';
import { UniformsGroup } from './UniformsGroup.ts';
import { RenderTarget } from './RenderTarget.ts';
import type { RenderTargetOptions } from './RenderTarget.ts';
import { RenderTarget3D } from './RenderTarget3D.ts';
import type { Texture } from '../textures/Texture.ts';
import { DepthTexture } from '../textures/DepthTexture.ts';

it('EventDispatcher <-> THREE.EventDispatcher', () => {
  const a: THREE.EventDispatcher = new EventDispatcher();
  const b: EventDispatcher = new THREE.EventDispatcher();
  interface Map { ping: { value: number } }
  const c: THREE.EventDispatcher<Map> = new EventDispatcher<Map>();
  const d: EventDispatcher<Map> = new THREE.EventDispatcher<Map>();
  const listener: EventListener<{ value: number }, 'ping', EventDispatcher<Map>> = (e) => { const n: number = e.value; const ev: Event<'ping', EventDispatcher<Map>> = e; return void [n, ev]; };
  d.addEventListener('ping', listener);
  d.dispatchEvent({ type: 'ping', value: 1 } satisfies BaseEvent<'ping'> & { value: number });
  expect([a, b, c, d]).toHaveLength(4);
});

it('Layers <-> THREE.Layers', () => {
  const a: THREE.Layers = new Layers();
  const b: Layers = new THREE.Layers();
  expect([a, b]).toHaveLength(2);
});

it('Clock <-> THREE.Clock', () => {
  const a: THREE.Clock = new Clock();
  const b: Clock = new THREE.Clock();
  expect([a, b]).toHaveLength(2);
});

it('Timer <-> THREE.Timer', () => {
  const a: THREE.Timer = new Timer();
  // @types/three declares none of Timer's underscore fields (_previousTime, _currentTime, _startTime, _delta, _elapsed, _timescale, _document, _pageVisibilityHandler), which exist at runtime.
  // @ts-expect-error the reverse direction cannot hold for those members
  const b: Timer = new THREE.Timer();
  const connect: (document: Document) => void = new Timer().connect; // a real Document satisfies TimerDocumentLike
  expect([a, b, connect]).toHaveLength(3);
});

it('Uniform <-> THREE.Uniform', () => {
  const a: THREE.Uniform<number> = new Uniform(1);
  const b: Uniform<number> = new THREE.Uniform(1);
  const c: THREE.Uniform = new Uniform<string>('x').clone();
  expect([a, b, c]).toHaveLength(3);
});

it('UniformsGroup <-> THREE.UniformsGroup', () => {
  const a: THREE.UniformsGroup = new UniformsGroup();
  // @types/three's UniformsGroup omits `name` (present in three's JS), so the reverse direction cannot hold for that member.
  // @ts-expect-error `name` is missing from @types/three's UniformsGroup
  const b: UniformsGroup = new THREE.UniformsGroup();
  const c: THREE.UniformsGroup = new UniformsGroup().add(new THREE.Uniform(1)).add([new Uniform(2)]);
  expect([a, b, c]).toHaveLength(3);
});

// The reverse direction of the render target classes is a pinned gap: their `scissor` / `viewport` are Vector4, and @types/three's Vector4
// is not assignable to ours (ours has `clampLength`, which @types/three omits; see math/types.test.ts).
it('RenderTarget <-> THREE.RenderTarget', () => {
  // (an explicit type argument: inferring it from the @types/three annotation would need THREE.Texture to be assignable to ours)
  const a: THREE.RenderTarget = new RenderTarget<Texture>();
  // @ts-expect-error reverse direction: see the note above
  const b: RenderTarget = new THREE.RenderTarget();
  const options: RenderTargetOptions = { count: 2, depthTexture: new DepthTexture() };
  const theirs: THREE.RenderTargetOptions = options;
  expect([a, b, theirs]).toHaveLength(3);
});

it('RenderTarget3D <-> THREE.RenderTarget3D', () => {
  const a: THREE.RenderTarget3D = new RenderTarget3D();
  // @ts-expect-error reverse direction: see the note above
  const b: RenderTarget3D = new THREE.RenderTarget3D();
  expect([a, b]).toHaveLength(2);
});
