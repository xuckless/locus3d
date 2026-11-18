// Differential tests for Uniform, UniformsGroup, UniformsUtils, RenderTarget and its WebGL subclasses, Fog and FogExp2 vs three@0.187.0.
import { afterAll, describe, expect, it } from 'vitest';
import * as REAL_FNS from 'three/src/renderers/shaders/UniformsUtils.js';
import * as LOCUS_FNS from '../../js/src/renderers/shaders/UniformsUtils.ts';
import { differential, LISTENER_METHODS, surface } from './diff-harness.ts';
import { installFakeDom, uninstallFakeDom } from './fake-dom.ts';

installFakeDom(); // render targets hold textures, whose images are DOM fakes in some fixtures
afterAll(uninstallFakeDom);


describe('Uniform differential', () => {
  surface('Uniform', false);
  differential({ name: 'Uniform', covers: 'Uniform', init: 'uni', methods: { clone: '', '=value': 'uval' } });
});

describe('UniformsGroup differential', () => {
  surface('UniformsGroup', false);
  differential({
    name: 'UniformsGroup', covers: 'UniformsGroup', init: 'ugrp', ids: true,
    // `unip` / `unipa` are persisted per run, so a later `remove` finds what an earlier `add` stored
    methods: { add: 'unip | unipa', remove: 'unip | unipa', setName: 'sstr', setUsage: 'usage', dispose: '', copy: 'ugrp', clone: '', ...LISTENER_METHODS },
  });
});

describe('UniformsUtils differential', () => {
  it('exports the same names as three\'s module', () => {
    expect(Object.keys(LOCUS_FNS).sort()).toEqual(Object.keys(REAL_FNS).sort());
  });
  // three's build exports only the legacy `UniformsUtils` object; the individual functions come from its source module (see the harness).
  differential({ name: 'UniformsUtils (legacy object)', init: null, ids: true, owner: (lib) => lib.UniformsUtils, methods: { clone: 'unifs', merge: 'unifslist' } });
  differential({
    name: 'UniformsUtils functions', init: null, ids: true, owner: (lib) => lib.UniformsFns,
    methods: { cloneUniforms: 'unifs', mergeUniforms: 'unifslist', cloneUniformsGroups: 'ugroups', getUnlitUniformColorSpace: 'rend' },
  });
});

const targetMethods = (self: string) => ({
  setSize: 'rtsize rtsize rtsize | rtsize rtsize', clone: '', copy: `${self} | tx.RenderTarget`, dispose: '',
  '=texture': 'txany', '=depthTexture': 'depthtex', _setTextureOptions: 'rtopts', '=scissorTest': 'bool',
  ...LISTENER_METHODS,
});
const targetCovered = { texture: 'accessor over textures[0], set through `=texture` and snapshotted via `textures`', depthTexture: 'accessor over _depthTexture, set through `=depthTexture` and snapshotted via `_depthTexture`' };

describe('render targets differential', () => {
  for (const name of ['RenderTarget', 'WebGLRenderTarget', 'RenderTarget3D', 'WebGL3DRenderTarget', 'WebGLArrayRenderTarget']) {
    describe(`${name} differential`, () => {
      surface(name, false); // instance JSON is circular (textures point back at their render target)
      differential({
        name, covers: 'RenderTarget', covered: targetCovered, init: `tx.${name}`, methods: targetMethods(`tx.${name}`),
        iterations: 120, chains: 50, ids: true,
      });
    });
  }
});

describe('Fog differential', () => {
  surface('Fog');
  differential({ name: 'Fog', covers: 'Fog', init: 'tx.Fog', methods: { clone: '', toJSON: '', '=near': 'fogn', '=far': 'fogn', '=name': 'sstr', '=color': 'c' } });
});

describe('FogExp2 differential', () => {
  surface('FogExp2');
  differential({ name: 'FogExp2', covers: 'FogExp2', init: 'tx.FogExp2', methods: { clone: '', toJSON: '', '=density': 'fogn', '=name': 'sstr', '=color': 'c' } });
});
