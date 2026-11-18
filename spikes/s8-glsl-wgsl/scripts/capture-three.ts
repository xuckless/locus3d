// Captures the final GLSL strings three r187 passes to gl.shaderSource for each corpus material (ground truth).
import { chromium } from '@playwright/test';
import { createServer } from 'node:http';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { resolve, extname } from 'node:path';
import { CHROMIUM_PROFILES } from '../../../tests/visual/config.ts';

const root = resolve(import.meta.dirname, '../../..');
const out = resolve(import.meta.dirname, '../corpus/three');
mkdirSync(out, { recursive: true });

const html = `<!doctype html><script type="importmap">{"imports":{"three":"/three/build/three.module.js"}}</script>
<script>
window.__src = [];
const orig = WebGL2RenderingContext.prototype.shaderSource;
WebGL2RenderingContext.prototype.shaderSource = function (sh, src) {
  window.__src.push({ type: this.getShaderParameter(sh, 0x8B4F) === this.VERTEX_SHADER ? 'vert' : 'frag', src });
  return orig.call(this, sh, src);
};
</script><canvas id=c width=64 height=64></canvas>
<script type="module">
import * as THREE from 'three';
const r = new THREE.WebGLRenderer({ canvas: document.getElementById('c') });
r.shadowMap.enabled = true;
const scene = new THREE.Scene();
const cam = new THREE.PerspectiveCamera(50, 1, 0.1, 100); cam.position.z = 5;
const tex = new THREE.DataTexture(new Uint8Array([255,0,0,255]), 1, 1); tex.needsUpdate = true;
const geo = new THREE.BoxGeometry();
const light = new THREE.DirectionalLight(0xffffff, 2); light.castShadow = true; light.position.set(2,4,3);
scene.add(light, new THREE.AmbientLight(0x404040));
const mats = {
  standard_map_shadow: new THREE.MeshStandardMaterial({ map: tex }),
  basic: new THREE.MeshBasicMaterial({ color: 0x00ff00 }),
  shadermaterial: new THREE.ShaderMaterial({
    uniforms: { uTime: { value: 0 }, uMap: { value: tex }, uTint: { value: new THREE.Color(1,0.5,0.2) } },
    vertexShader: \`varying vec2 vUv; uniform float uTime;
void main(){ vUv = uv; vec3 p = position; p.y += sin(p.x*4.0+uTime)*0.1; gl_Position = projectionMatrix*modelViewMatrix*vec4(p,1.0); }\`,
    fragmentShader: \`varying vec2 vUv; uniform sampler2D uMap; uniform vec3 uTint; uniform float uTime;
void main(){ vec4 t = texture2D(uMap, vUv); gl_FragColor = vec4(t.rgb*uTint*(0.5+0.5*sin(uTime)), 1.0); }\`,
  }),
  rawshadermaterial: new THREE.RawShaderMaterial({
    glslVersion: THREE.GLSL3,
    uniforms: { uTime: { value: 0 }, uMap: { value: tex } },
    vertexShader: \`in vec3 position; in vec2 uv; uniform mat4 modelViewMatrix; uniform mat4 projectionMatrix; uniform float uTime; out vec2 vUv;
void main(){ vUv = uv; vec3 p = position; p.y += sin(p.x*4.0+uTime)*0.1; gl_Position = projectionMatrix*modelViewMatrix*vec4(p,1.0); }\`,
    fragmentShader: \`precision highp float; uniform sampler2D uMap; uniform float uTime; in vec2 vUv; out vec4 outColor;
void main(){ outColor = texture(uMap, vUv)*(0.5+0.5*sin(uTime)); }\`,
  }),
};
const patched = new THREE.MeshStandardMaterial({ map: tex });
patched.onBeforeCompile = (s) => {
  s.uniforms.uTime = { value: 0 };
  s.vertexShader = 'uniform float uTime;\\n' + s.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\\n transformed.y += sin(transformed.x*4.0 + uTime)*0.1;');
};
patched.customProgramCacheKey = () => 'patched';
mats.onbeforecompile_standard = patched;
window.__names = [];
for (const [name, m] of Object.entries(mats)) {
  const mesh = new THREE.Mesh(geo, m); mesh.castShadow = mesh.receiveShadow = true; scene.add(mesh);
  const before = window.__src.length;
  r.render(scene, cam);
  window.__names.push([name, before, window.__src.length]);
  scene.remove(mesh);
}
window.__done = true;
</script>`;

const server = createServer((req, res) => {
  const u = req.url!.split('?')[0];
  if (u === '/') { res.setHeader('content-type', 'text/html'); res.end(html); return; }
  if (u.startsWith('/three/')) {
    const p = resolve(root, 'node_modules/three', u.slice(7));
    if (!p.startsWith(resolve(root, 'node_modules/three'))) { res.statusCode = 403; res.end(); return; }
    // three.module.js imports ./three.core.js relative to /three/build/
    res.setHeader('content-type', extname(p) === '.js' ? 'text/javascript' : 'text/plain');
    try { res.end(readFileSync(p)); } catch { res.statusCode = 404; res.end(); }
    return;
  }
  res.statusCode = 404; res.end();
});
await new Promise<void>((r) => server.listen(0, r));
const port = (server.address() as any).port;
const browser = await chromium.launch({ args: [...CHROMIUM_PROFILES.swiftshader] });
const page = await browser.newPage();
page.on('console', (m) => console.log('[page]', m.text()));
page.on('pageerror', (e) => console.log('[pageerror]', e.message));
await page.goto(`http://localhost:${port}/`);
await page.waitForFunction('window.__done === true', null, { timeout: 60000 });
const { src, names } = await page.evaluate(() => ({ src: (window as any).__src, names: (window as any).__names }));
for (const [name, a, b] of names as [string, number, number][]) {
  const list = src.slice(a, b) as { type: string; src: string }[];
  // Programs are compiled in order; for lit materials the shadow-depth program(s) come before the main one.
  const nProg = list.length / 2;
  list.forEach((s, i) => {
    const prog = Math.floor(i / 2);
    const tag = nProg > 1 ? (prog === nProg - 1 ? '' : `_pass${prog}`) : '';
    const f = `${out}/${name}${tag}.${s.type}.glsl`;
    writeFileSync(f, s.src);
    console.log(f, s.src.length, 'bytes');
  });
}
await browser.close(); server.close();
