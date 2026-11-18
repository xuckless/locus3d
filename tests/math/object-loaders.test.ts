// Differential tests for BufferGeometryLoader, MaterialLoader and ObjectLoader vs three@0.187.0: randomized scenes (every object type of the
// port, lights, cameras, skeletons, instancing, batching, LOD, textures with data images, fog, background) are serialized with real three and
// with locus3d, each JSON is parsed by both loaders (four combinations), and the resulting trees (types, names, transforms, geometry
// arrays, material properties, texture settings, animations) and warnings are compared with Object.is. Also loads through a fake network.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { afterEach, describe, expect, it, vi } from 'vitest';
import { KINDS, LOCUS, REAL, Rng, build, coverage, firstDiff, snap, surface, withSeededRandom } from './diff-harness.ts';
import type { Lib, Spec } from './diff-harness.ts';
import './camera-light-fixtures.ts';
import './object-fixtures.ts';
import { FakeNet, installFakeDom, installFakeNet, runOnFakeClock, turn, uninstallFakeDom } from './fake-dom.ts';
import { BufferGeometryLoader } from '../../js/src/loaders/BufferGeometryLoader.ts';
import { MaterialLoader } from '../../js/src/loaders/MaterialLoader.ts';
import { ObjectLoader } from '../../js/src/loaders/ObjectLoader.ts';

Object.assign(LOCUS, { BufferGeometryLoader, MaterialLoader, ObjectLoader });

/** Runs `fn` collecting what it logs with console.warn / console.error; an exception becomes part of the result. */
const observe = (fn: () => unknown): { value: unknown; warns: unknown[]; error?: string } => {
  const warns: unknown[] = [];
  const { warn, error } = console;
  console.warn = (...a: unknown[]) => { warns.push(['warn', ...a.map((x) => snap(x))]); };
  console.error = (...a: unknown[]) => { warns.push(['error', ...a.map((x) => snap(x))]); };
  try { return { value: snap(fn()), warns }; } catch (e) { return { value: undefined, warns, error: e instanceof Error ? `${e.name}: ${e.message}` : String(e) }; } finally { console.warn = warn; console.error = error; }
};

const LIGHTS = ['DirectionalLight', 'SpotLight', 'PointLight', 'HemisphereLight', 'AmbientLight', 'RectAreaLight', 'LightProbe'];
const MATERIALS = ['MeshBasicMaterial', 'MeshLambertMaterial', 'MeshPhongMaterial', 'MeshStandardMaterial', 'MeshPhysicalMaterial', 'MeshToonMaterial', 'MeshNormalMaterial', 'MeshMatcapMaterial', 'MeshDepthMaterial', 'MeshDistanceMaterial', 'PointsMaterial', 'SpriteMaterial', 'ShadowMaterial', 'ShaderMaterial', 'RawShaderMaterial', 'LineBasicMaterial', 'LineDashedMaterial'];

/** What a scene is made of: the specs of its parts plus a few plain-number choices. */
interface SceneSpec { parts: Spec[]; materialSpec: Spec; geometry: Spec; texture: number[]; scene: number[] }

const sceneSpec = (r: Rng): SceneSpec => {
  const parts: Spec[] = [KINDS['ob.Scene']!(r), KINDS[`lt.${r.pick(LIGHTS)}`]!(r), KINDS[`lt.${r.pick(LIGHTS)}`]!(r), KINDS[r.pick(['cm.PerspectiveCamera', 'cm.OrthographicCamera'])]!(r)];
  for (const k of ['ob.SkinnedMesh', 'ob.InstancedMesh', 'ob.BatchedMesh', 'ob.LOD', 'ob.Sprite', 'ob.Points', 'ob.LineLoop']) if (r.chance(0.6)) parts.push(KINDS[k]!(r));
  return {
    parts, materialSpec: KINDS[`mat.${r.pick(MATERIALS)}`]!(r), geometry: KINDS.geo!(r),
    // [texture kind (0 none, 1 data texture, 2 cube of data textures), wrapS, wrapT, mag, min, mapping, scene extras (fog kind, background kind), numbers...]
    texture: [r.pick([0, 1, 1, 2]), r.pick([1000, 1001, 1002]), r.pick([1000, 1001, 1002]), r.pick([1003, 1006]), r.pick([1003, 1004, 1005, 1006, 1007, 1008]), r.pick([300, 301, 302, 303, 304]), r.int(1, 8), r.int(1, 4)],
    scene: [r.int(0, 2), r.int(0, 3), r.next(), r.next() * 2, r.next() * 3, r.int(0, 0xffffff)],
  };
};

const dataTexture = (L: any, w: number, h: number, seed: number, t: number[]): any => {
  const data = new Uint8Array(w * h * 4).map((_, i) => (i * 37 + seed * 11) & 255);
  const tex = new L.DataTexture(data, w, h);
  tex.wrapS = t[1]; tex.wrapT = t[2]; tex.magFilter = t[3]; tex.minFilter = t[4]; tex.mapping = t[5];
  tex.offset.set(0.25, 0.5); tex.repeat.set(2, 3); tex.rotation = 0.5; tex.anisotropy = 4; tex.name = 'tex';
  return tex;
};

/** The scene of `spec` built by `lib`, with unique object uuids (the fixtures reuse a few) so lookups by uuid are well defined. */
const buildScene = (lib: Lib, spec: SceneSpec): any => {
  const L = lib as any;
  const scene = new L.Scene();
  for (const part of spec.parts) scene.add(build(lib, part) as any);
  const mesh = new L.Mesh(build(lib, spec.geometry), build(lib, spec.materialSpec));
  const t = spec.texture;
  if (t[0] === 1) mesh.material.map = dataTexture(L, t[6]!, t[7]!, 1, t);
  if (t[0] === 2) {
    const cube = new L.CubeTexture(Array.from({ length: 6 }, (_, i) => dataTexture(L, 2, 2, i, t)));
    cube.needsUpdate = true;
    mesh.material.envMap = cube;
    if (spec.scene[1] === 3) scene.background = cube;
  }
  scene.add(mesh);
  const [fog, bg] = spec.scene;
  if (fog === 1) scene.fog = new L.Fog(spec.scene[5], 1, 20);
  if (fog === 2) { scene.fog = new L.FogExp2(spec.scene[5], 0.05); scene.fog.name = 'fog'; }
  if (bg === 1) scene.background = new L.Color(spec.scene[5]);
  if (bg === 2) { scene.background = dataTexture(L, 2, 2, 5, t); scene.environment = scene.background; }
  scene.backgroundBlurriness = spec.scene[2]; scene.backgroundIntensity = spec.scene[3]; scene.environmentIntensity = spec.scene[4];
  scene.backgroundRotation.set(0.1, 0.2, 0.3);
  let i = 0;
  const seed = spec.scene[5]!;
  scene.traverse((o: any) => {
    o.uuid = `o${i++}`;
    // every serialized Object3D property off its default, by a rule of the index (equal in both libraries)
    const k = (i * 7 + seed) % 11;
    if (k % 2 === 0) o.renderOrder = k;
    if (k % 3 === 0) { o.castShadow = true; o.receiveShadow = k % 2 === 1; }
    if (k % 4 === 1) { o.visible = false; o.frustumCulled = false; }
    if (k % 5 === 2) { o.userData = { k, nested: [k, 'x'] }; o.name = `n${k}`; o.layers.mask = k + 1; }
    if (k === 6) o.static = true;
    if (o.isBatchedMesh) { o.perObjectFrustumCulled = k % 2 === 0; o.sortObjects = k % 3 === 0; }
  });
  return scene;
};

describe('ObjectLoader round trips (four loader/serializer combinations)', () => {
  it('toJSON -> parse equals three for randomized scenes, in every combination', () => {
    let objects = 0, textures = 0, parsed = 0;
    for (let seed = 1; seed <= 45; seed++) {
      const spec = sceneSpec(new Rng(seed));
      const json = {} as Record<string, any>;
      for (const [name, lib] of [['real', REAL], ['mine', LOCUS]] as const) {
        const scene = withSeededRandom(seed, () => buildScene(lib, spec));
        json[name] = withSeededRandom(seed, () => scene.toJSON());
      }
      const jsonDiff = firstDiff(snap(json.mine), snap(json.real));
      expect(jsonDiff, `seed ${seed} toJSON`).toBeUndefined();
      objects += json.real.object.children?.length ?? 0;
      textures += json.real.textures?.length ?? 0;
      const results: Record<string, ReturnType<typeof observe>> = {};
      for (const [loaderName, lib] of [['real', REAL], ['mine', LOCUS]] as const) {
        for (const source of ['real', 'mine']) {
          results[`${loaderName}<-${source}`] = withSeededRandom(seed, () => observe(() => new (lib as any).ObjectLoader().parse(structuredClone(json[source]))));
        }
      }
      const base = results['real<-real']!;
      if (base.error === undefined) parsed++;
      // warnOnce remembers messages per library: only the first parse of a library can be compared by its warnings
      const strip = (r: ReturnType<typeof observe>, warns: boolean) => (warns ? r : { ...r, warns: [] });
      for (const [name, result] of Object.entries(results)) {
        const first = name === 'real<-real' || name === 'mine<-real';
        const firstOfLib = name.startsWith('real') ? 'real<-real' : 'mine<-real';
        expect(firstDiff(strip(result, first), strip(name.startsWith('real') ? base : results['mine<-real']!, first)), `seed ${seed} ${name}`).toBeUndefined();
        expect(firstDiff(result.value, base.value), `seed ${seed} ${name} value`).toBeUndefined();
        expect(result.error, `seed ${seed} ${name} ${firstOfLib}`).toBe(base.error);
      }
    }
    expect(parsed).toBeGreaterThan(30); // most random scenes must parse in three itself, or the comparison says nothing
    expect(objects).toBeGreaterThan(100);
    expect(textures).toBeGreaterThan(20);
  });
});

describe('BufferGeometryLoader and MaterialLoader', () => {
  const both = <T>(fn: (lib: Lib) => T) => [withSeededRandom(1, () => observe(() => fn(REAL))), withSeededRandom(1, () => observe(() => fn(LOCUS)))] as const;

  it('BufferGeometryLoader.parse restores random (also interleaved, instanced, morphed, grouped) geometries like three', () => {
    for (let seed = 1; seed <= 60; seed++) {
      const spec = KINDS[seed % 5 === 0 ? 'igeo' : 'geo']!(new Rng(seed));
      const json = withSeededRandom(seed, () => (build(REAL, spec) as any).toJSON());
      const [a, b] = both((lib) => new (lib as any).BufferGeometryLoader().parse(structuredClone(json)));
      expect(firstDiff(b, a), `seed ${seed}`).toBeUndefined();
      expect(a.error, `seed ${seed}`).toBeUndefined();
    }
  });

  it('MaterialLoader.parse and createMaterialFromType restore every material class and property like three', () => {
    let types = 0;
    for (let seed = 1; seed <= 80; seed++) {
      const cls = MATERIALS[seed % MATERIALS.length]!;
      const spec = KINDS[`mat.${cls}`]!(new Rng(seed));
      const json = withSeededRandom(seed, () => (build(REAL, spec) as any).toJSON());
      const [a, b] = both((lib) => new (lib as any).MaterialLoader().parse(structuredClone(json)));
      expect(firstDiff(b, a), `seed ${seed} ${cls}`).toBeUndefined();
      const [c, d] = both((lib) => (lib as any).MaterialLoader.createMaterialFromType(['toString', 'Nope', cls, 'Material'][seed % 4]!));
      expect(firstDiff(d, c), `seed ${seed} createMaterialFromType`).toBeUndefined();
      types += c.error === undefined ? 1 : 0;
    }
    expect(types).toBeGreaterThan(40);
  });

  it('registerMaterial / registerGeometry / setTextures / unknown types behave like three', () => {
    const run = (lib: Lib) => {
      const L = lib as any;
      class Custom extends L.MeshBasicMaterial { constructor() { super(); this.type = 'Custom'; } }
      L.MaterialLoader.registerMaterial('Custom', Custom);
      class Geo extends L.BufferGeometry { static fromJSON(data: any) { const g = new Geo(); g.name = `from ${data.type}`; return g; } }
      L.ObjectLoader.registerGeometry('Geo', Geo);
      const loader = new L.MaterialLoader();
      const out: unknown[] = [loader.setTextures({ a: 1 }) === loader, loader.textures, loader.parse({ type: 'Custom', uuid: 'u1', name: 'n' })];
      const object = new L.ObjectLoader().parse({ metadata: { version: 4.7, type: 'Object' }, geometries: [{ type: 'Geo', uuid: 'g1' }], materials: [{ type: 'Custom', uuid: 'm1' }, { type: 'Mystery', uuid: 'm2' }], object: { type: 'Mesh', uuid: 'o', geometry: 'g1', material: ['m1', 'm2', 'zz'] } });
      out.push(object, new L.ObjectLoader().parseGeometries([{ type: 'Geo', uuid: 'x' }]), new L.ObjectLoader().parseObject({ type: 'Mesh', uuid: 'p', geometry: 'none', material: 'none' }, {}, {}, {}, {}));
      return out;
    };
    const [a, b] = both(run);
    expect(firstDiff(b, a)).toBeUndefined();
    expect(a.error).toBeUndefined();
    expect(JSON.stringify(a.warns)).toContain('Unknown material type');
  });
});

describe('ObjectLoader members: load, loadAsync, parseAsync, shapes, skeletons, light targets, images', () => {
  afterEach(() => vi.unstubAllGlobals());

  const sceneJson = (seed: number) => withSeededRandom(seed, () => buildScene(REAL, sceneSpec(new Rng(seed))).toJSON());

  it('load and loadAsync (valid scene, bad JSON, geometry-typed metadata, missing metadata, network error) match three', async () => {
    const files: Record<string, string> = { 'good.json': JSON.stringify(sceneJson(3)), 'bad.json': '{nope', 'geom.json': JSON.stringify({ metadata: { type: 'Geometry' } }), 'nometa.json': '{}' };
    const play = async (lib: Lib) => {
      const net = new FakeNet(Object.fromEntries(Object.entries(files).map(([k, v]) => [`/m/${k}`, { chunks: [v] }])));
      installFakeNet(net);
      installFakeDom();
      const log: unknown[] = [];
      const { warn, error } = console;
      console.warn = (...a: unknown[]) => { log.push(['warn', ...a.map((x) => snap(x))]); };
      console.error = (...a: unknown[]) => { log.push(['error', ...a.map((x) => snap(x))]); };
      vi.useFakeTimers();
      try {
        await runOnFakeClock((async () => {
        const L = lib as any;
        for (const name of [...Object.keys(files), 'missing.json']) {
          const loader = new L.ObjectLoader();
          loader.setPath('/m/');
          withSeededRandom(5, () => loader.load(name, (o: unknown) => log.push([name, 'load', snap(o)]), undefined, (e: unknown) => log.push([name, 'onError', snap(e)])));
          await turn(24); // virtual time: lets the callback-style load finish
          const asyncLoader = new L.ObjectLoader();
          asyncLoader.setPath('/m/');
          try { log.push([name, 'async', withSeededRandom(5, () => snap(null)), snap(await withSeededRandom(5, () => asyncLoader.loadAsync(name)))]); } catch (e) { log.push([name, 'asyncError', String(e)]); }
          log.push([name, 'resourcePath', loader.resourcePath, asyncLoader.resourcePath]);
        }
        // the parse entry points
        const json = sceneJson(7);
        log.push(['parseAsync', snap(await withSeededRandom(9, () => new L.ObjectLoader().parseAsync(structuredClone(json))))]);
        const calls: unknown[] = [];
        const sync = withSeededRandom(9, () => new L.ObjectLoader().parse(structuredClone(json), (o: unknown) => calls.push(o)));
        log.push(['parse onLoad', calls.length, calls[0] === sync]);
        })(), (e) => { log.push(['uncaught', snap(e)]); });
      } finally { vi.useRealTimers(); console.warn = warn; console.error = error; uninstallFakeDom(); }
      return log;
    };
    const a = await play(REAL);
    const b = await play(LOCUS);
    expect(firstDiff(snap(b), snap(a))).toBeUndefined();
    const text = JSON.stringify(a);
    for (const m of ['"good.json","load"', '"bad.json","onError"', 'geom.json', 'missing.json', 'parseAsync']) expect(text).toContain(m);
  });

  it('images given as data and as URLs, cube texture image arrays and onLoad ordering match three', async () => {
    const dataImage = { uuid: 'i1', url: { type: 'Uint8Array', data: [1, 2, 3, 4, 5, 6, 7, 8], width: 2, height: 1 } };
    const base = (images: unknown[], textures: unknown[]) => ({ metadata: { version: 4.7, type: 'Object' }, images, textures, object: { type: 'Object3D', uuid: 'r' } });
    const cases = [
      base([{ uuid: 'i1', url: { type: 'Uint8Array', data: [1, 2, 3, 4, 5, 6, 7, 8], width: 2, height: 1 } }], [{ uuid: 't1', image: 'i1', mapping: 301, wrap: [1000, 1001], minFilter: 1007, magFilter: 1006, format: 1023, type: 1009, colorSpace: 'srgb', anisotropy: 2, flipY: true, userData: { a: 1 } }]),
      base([{ uuid: 'i2', url: Array.from({ length: 6 }, () => ({ type: 'Uint8Array', data: [9, 8, 7, 6], width: 1, height: 1 })) }, { uuid: 'i3', url: Array.from({ length: 3 }, () => ({ type: 'Uint8Array', data: [9, 8, 7, 6], width: 1, height: 1 })) }], [{ uuid: 't2', image: 'i2', mapping: 301 }, { uuid: 't3', image: 'i3' }]),
      base([{ uuid: 'i4', url: { width: 2 } }], [{ uuid: 't4', image: 'i4', mapping: 'UVMapping', wrap: ['RepeatWrapping', 'ClampToEdgeWrapping'], minFilter: 'LinearFilter', magFilter: 'NearestFilter' }, { uuid: 't5' }, { uuid: 't6', image: 'missing' }]),
      dataImage && base([], []),
    ];
    for (const [n, json] of cases.entries()) {
      const run = async (lib: Lib) => {
        const L = lib as any;
        const log: unknown[] = [];
        const o = observe(() => new L.ObjectLoader().parse(structuredClone(json), () => log.push('onLoad')));
        const async = await (async () => { try { return snap(await new L.ObjectLoader().parseAsync(structuredClone(json))); } catch (e) { return String(e); } })();
        const loader = new L.ObjectLoader();
        const textures = observe(() => loader.parseTextures(structuredClone(json.textures), loader.parseImages(structuredClone(json.images))));
        return { o, log, async, textures };
      };
      const a = await run(REAL);
      const b = await run(LOCUS);
      expect(firstDiff(b, a), `case ${n}`).toBeUndefined();
    }
  });

  it('bindSkeletons, bindLightTargets, LOD levels, shapes and old-format geometries match three', () => {
    const run = (lib: Lib) => {
      const L = lib as any;
      const loader = new L.ObjectLoader();
      const out: unknown[] = [];
      for (let seed = 1; seed <= 20; seed++) {
        const spec = sceneSpec(new Rng(seed * 31));
        const scene = withSeededRandom(seed, () => buildScene(lib, spec));
        const json = withSeededRandom(seed, () => scene.toJSON());
        // drop the skeletons / a target at random so the "not found" branches run
        if (seed % 4 === 0) delete json.skeletons;
        const parsed = withSeededRandom(seed, () => observe(() => loader.parse(json)));
        out.push(parsed);
      }
      const json = withSeededRandom(2, () => {
        const shape = new L.Shape([new L.Vector2(0, 0), new L.Vector2(2, 0), new L.Vector2(1, 2)]);
        return { shapes: [shape.toJSON()], geometries: [new L.ShapeGeometry(shape).toJSON()] };
      });
      out.push(observe(() => { const l = new L.ObjectLoader(); return l.parseGeometries(json.geometries, l.parseShapes(json.shapes)); }));
      out.push(observe(() => new L.BufferGeometryLoader().parse({ data: { attributes: { position: { itemSize: 3, type: 'Float32Array', array: [0, 1, 2, 3, 4, 5, 6, 7, 8] } }, drawcalls: [{ start: 0, count: 3, materialIndex: 1 }] }, name: 'old', userData: { a: 1 } })));
      return out;
    };
    const a = run(REAL);
    const b = run(LOCUS);
    expect(firstDiff(snap(b), snap(a))).toBeUndefined();
    expect(JSON.stringify(a)).toContain('LOD');
  });
});

describe('loader member coverage and surfaces', () => {
  for (const name of ['BufferGeometryLoader', 'MaterialLoader', 'ObjectLoader']) {
    surface(name, false);
    it(`${name} fresh instance own keys equal three's`, () => {
      expect(Object.keys(new (LOCUS as any)[name]())).toEqual(Object.keys(new (REAL as any)[name]()));
    });
  }
  it('the differential tests above call every prototype and static member of the three loaders', () => {
    coverage('BufferGeometryLoader', ['load', 'parse']);
    coverage('MaterialLoader', ['load', 'parse', 'setTextures', 'createMaterialFromType']);
    coverage('ObjectLoader', ['load', 'loadAsync', 'parse', 'parseAsync', 'parseShapes', 'parseSkeletons', 'parseGeometries', 'parseMaterials', 'parseAnimations', 'parseImages', 'parseImagesAsync', 'parseTextures', 'parseObject', 'bindSkeletons', 'bindLightTargets']);
    expect(Object.getOwnPropertyNames((REAL as any).MaterialLoader).filter((k) => typeof ((REAL as any).MaterialLoader as any)[k] === 'function')).toEqual(['createMaterialFromType', 'registerMaterial']);
    expect(Object.getOwnPropertyNames((REAL as any).ObjectLoader).filter((k) => typeof ((REAL as any).ObjectLoader as any)[k] === 'function')).toEqual(['registerGeometry']);
  });
});
