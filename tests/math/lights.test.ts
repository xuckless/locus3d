// Differential tests for the lights and their shadows vs three@0.187.0: every prototype member and property, with lights
// detached, in a Group and in a Group in a Scene, under random transforms, targets, re-parenting and update calls.
import { describe, expect, it } from 'vitest';
import { differential, LOCUS, ownKeys, REAL, surface } from './diff-harness.ts';
import type { Lib } from './diff-harness.ts';
import './camera-light-fixtures.ts';
import { OBJECT3D_DESCRIPTOR_DEVIATIONS, OBJECT3D_METHODS } from './object3d-methods.ts';

const LIGHT_METHODS: Record<string, string> = {
  ...OBJECT3D_METHODS,
  toJSON: ' | meta', copy: 'lt.Light | lt.Light bool', '=color': 'c', '=intensity': 'n',
};
const POWER = { '?power': '', '=power': 'n' };
const TARGET_LIGHT = { '=target': 'o3c' };

describe('Light differential', () => {
  surface('Light', false);
  ownKeys('Light', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({ name: 'Light', covers: 'Light', init: 'lt.Light', methods: LIGHT_METHODS, iterations: 100, chains: 50 });

  it('registerNode stores the node class on the prototype of the class it is called on, as three does', () => {
    for (const lib of [REAL, LOCUS] as Lib[]) {
      const Point = lib.PointLight as unknown as { registerNode(c: unknown): void; prototype: Record<string, unknown> };
      const Spot = lib.SpotLight as unknown as { prototype: Record<string, unknown> };
      const node = class {};
      expect(Object.hasOwn(Point.prototype, '_lightNode')).toBe(false);
      Point.registerNode(node);
      expect(Point.prototype._lightNode).toBe(node);
      expect(Object.hasOwn(Spot.prototype, '_lightNode')).toBe(false);
      expect(Object.hasOwn((lib.Light as unknown as { prototype: object }).prototype, '_lightNode')).toBe(false);
      delete Point.prototype._lightNode;
    }
  });
});

describe('AmbientLight differential', () => {
  surface('AmbientLight', false);
  ownKeys('AmbientLight', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  ownKeys('AmbientLight', [0xaaaaaa, 0.5], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({ name: 'AmbientLight', covers: 'AmbientLight', init: 'lt.AmbientLight', methods: { ...LIGHT_METHODS, copy: 'lt.AmbientLight | lt.AmbientLight bool' }, iterations: 50, chains: 30 });
});

describe('DirectionalLight differential', () => {
  surface('DirectionalLight', false);
  ownKeys('DirectionalLight', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'DirectionalLight', covers: 'DirectionalLight', init: 'lt.DirectionalLight',
    methods: { ...LIGHT_METHODS, ...TARGET_LIGHT, copy: 'lt.DirectionalLight | lt.DirectionalLight bool', '=shadow': 'lt.DirectionalLightShadow' },
    iterations: 75, chains: 40,
  });
});

describe('HemisphereLight differential', () => {
  surface('HemisphereLight', false);
  ownKeys('HemisphereLight', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  ownKeys('HemisphereLight', [0xaaaaaa, 0x333333, 0.5], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'HemisphereLight', covers: 'HemisphereLight', init: 'lt.HemisphereLight',
    methods: { ...LIGHT_METHODS, copy: 'lt.HemisphereLight | lt.HemisphereLight bool', '=groundColor': 'c' },
    iterations: 50, chains: 30,
  });
});

describe('PointLight differential', () => {
  surface('PointLight', false);
  ownKeys('PointLight', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  ownKeys('PointLight', [0xaaaaaa, 0.5, 100, 2], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'PointLight', covers: 'PointLight', init: 'lt.PointLight',
    methods: { ...LIGHT_METHODS, ...POWER, copy: 'lt.PointLight | lt.PointLight bool', '=distance': 'n', '=decay': 'n', '=shadow': 'lt.PointLightShadow' },
    iterations: 75, chains: 40,
  });
});

describe('SpotLight differential', () => {
  surface('SpotLight', false);
  ownKeys('SpotLight', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  ownKeys('SpotLight', [0xaaaaaa, 0.5, 100, 0.5, 0.2, 2], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'SpotLight', covers: 'SpotLight', init: 'lt.SpotLight',
    methods: {
      ...LIGHT_METHODS, ...POWER, ...TARGET_LIGHT, copy: 'lt.SpotLight | lt.SpotLight bool',
      '=distance': 'n', '=angle': 'ang', '=penumbra': 'n', '=decay': 'n', '=map': 'tx.Texture | nul', '=shadow': 'lt.SpotLightShadow',
    },
    iterations: 75, chains: 40,
  });
});

describe('RectAreaLight differential', () => {
  surface('RectAreaLight', false);
  ownKeys('RectAreaLight', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  ownKeys('RectAreaLight', [0xaaaaaa, 0.5, 4, 2], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'RectAreaLight', covers: 'RectAreaLight', init: 'lt.RectAreaLight',
    methods: { ...LIGHT_METHODS, ...POWER, copy: 'lt.RectAreaLight | lt.RectAreaLight bool', '=width': 'n', '=height': 'n' },
    iterations: 50, chains: 30,
  });
});

describe('LightProbe differential', () => {
  surface('LightProbe', false);
  ownKeys('LightProbe', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'LightProbe', covers: 'LightProbe', init: 'lt.LightProbe',
    methods: { ...LIGHT_METHODS, copy: 'lt.LightProbe | lt.LightProbe bool', '=sh': 'sh3' },
    iterations: 50, chains: 30,
  });
});

const SHADOW_METHODS: Record<string, string> = {
  getViewportCount: '', getCamera: 'vpi | ', getFrustum: '', getViewport: 'vpi', getFrameExtents: '', clone: '', toJSON: '', dispose: '',
  updateMatrices: 'lt.DirectionalLight | lt.SpotLight | lt.PointLight | lt.AmbientLight',
  _updateMatrix: 'cm.PerspectiveCamera m4 fr vpo | cm.OrthographicCamera m4 fr vpo',
  '=intensity': 'n', '=bias': 'n', '=normalBias': 'n', '=radius': 'n', '=blurSamples': 'n', '=mapSize': 'v2', '=mapType': 'n',
  '=autoUpdate': 'bool', '=needsUpdate': 'bool', '=matrix': 'm4', '=biasNode': 'nulobj', '=map': 'tx.RenderTarget | nul', '=mapPass': 'tx.RenderTarget | nul',
};

describe('LightShadow differential', () => {
  surface('LightShadow', false);
  differential({
    name: 'LightShadow', covers: 'LightShadow', init: 'lt.LightShadow',
    methods: { ...SHADOW_METHODS, copy: 'lt.LightShadow', '=camera': 'cm.OrthographicCamera | cm.PerspectiveCamera' },
    iterations: 75, chains: 40,
  });
});

describe('DirectionalLightShadow differential', () => {
  surface('DirectionalLightShadow', false);
  ownKeys('DirectionalLightShadow');
  differential({
    name: 'DirectionalLightShadow', covers: 'DirectionalLightShadow', init: 'lt.DirectionalLightShadow',
    methods: { ...SHADOW_METHODS, copy: 'lt.DirectionalLightShadow' },
    iterations: 50, chains: 30,
  });
});

describe('SpotLightShadow differential', () => {
  surface('SpotLightShadow', false);
  ownKeys('SpotLightShadow');
  differential({
    name: 'SpotLightShadow', covers: 'SpotLightShadow', init: 'lt.SpotLightShadow',
    methods: { ...SHADOW_METHODS, copy: 'lt.SpotLightShadow', '=focus': 'n', '=aspect': 'aspect' },
    iterations: 75, chains: 40,
  });
});

describe('PointLightShadow differential', () => {
  surface('PointLightShadow', false);
  ownKeys('PointLightShadow');
  differential({
    name: 'PointLightShadow', covers: 'PointLightShadow', init: 'lt.PointLightShadow',
    methods: { ...SHADOW_METHODS, copy: 'lt.PointLightShadow' },
    iterations: 50, chains: 30,
  });
});
