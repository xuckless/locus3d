// S5: what memory growth does to typed-array views (shared and non-shared), and what a large maximum costs.
import { boot, createMainInstance } from './harness.js';

const PAGE = 65536;

const sharedGrowth = async (variant, log) => {
  const booted = await boot(variant);
  const { abi, memory, call } = booted;
  const main = await createMainInstance(booted, 'own');
  const oldBuffer = memory.buffer;
  const oldLength = oldBuffer.byteLength;
  const oldView = new Uint32Array(oldBuffer, abi.s2_in, 4);
  const oldTrackingView = new Uint32Array(oldBuffer);
  const growth = await call('grow', { delta: 64 });
  const newAddr = oldLength + 1024;
  await call('poke', { addr: abi.s2_in, value: 0xAAAA });
  await call('poke', { addr: newAddr, value: 0xBBBB });
  const result = {
    growth,
    oldBufferLengthAfterGrow: oldBuffer.byteLength,
    currentBufferLength: memory.buffer.byteLength,
    sameBufferObject: memory.buffer === oldBuffer,
    oldViewSeesWorkerWriteInOldRange: oldView[0] === 0xAAAA,
    oldUnboundedViewLength: oldTrackingView.length,
    newViewSeesWorkerWriteInNewRange: new Uint32Array(memory.buffer, newAddr, 1)[0] === 0xBBBB,
    mainInstanceReadsNewRange: main.exports.peek_u32(newAddr) === 0xBBBB,
  };
  log.check('S5 shared: views made before a worker-side grow stay valid and coherent (never detached)', result.oldBufferLengthAfterGrow === oldLength && result.oldViewSeesWorkerWriteInOldRange, result);
  log.check('S5 shared: the grown range is reachable from main only through a fresh memory.buffer (or the main instance)', !result.sameBufferObject && result.currentBufferLength === oldLength + 64 * PAGE && result.newViewSeesWorkerWriteInNewRange && result.mainInstanceReadsNewRange && result.oldUnboundedViewLength === oldLength / 4, result);
  booted.worker.terminate();
};

/** Same as sharedGrowth, but main views go through memory.toResizableBuffer() (a growable SharedArrayBuffer). */
const sharedGrowthGrowable = async (variant, log) => {
  const booted = await boot(variant);
  const { abi, memory, call } = booted;
  if (typeof memory.toResizableBuffer !== 'function') { log.info('shared toResizableBuffer unsupported', {}); booted.worker.terminate(); return; }
  const growable = memory.toResizableBuffer();
  const tracking = new Uint32Array(growable);
  const oldLength = growable.byteLength;
  await call('grow', { delta: 64 });
  const newAddr = oldLength + 1024;
  await call('poke', { addr: newAddr, value: 0xCCCC });
  const result = {
    oldLength,
    sameBufferObject: memory.buffer === growable,
    growableLengthAfterWorkerGrow: growable.byteLength,
    trackingViewLength: tracking.length,
    trackingViewSeesNewRange: tracking[newAddr / 4] === 0xCCCC,
  };
  log.check('S5 growable SAB: a length-tracking view created once follows a grow done by the worker instance', result.sameBufferObject && result.growableLengthAfterWorkerGrow === oldLength + 64 * PAGE && result.trackingViewSeesNewRange, result);
  booted.worker.terminate();
};

const nonSharedGrowth = (log) => {
  const memory = new WebAssembly.Memory({ initial: 1, maximum: 8 });
  const view = new Uint8Array(memory.buffer, 0, 16);
  memory.grow(1);
  log.check('S5 fallback (non-shared): grow detaches every existing view', view.length === 0 && view.byteLength === 0, { viewLengthAfterGrow: view.length });
};

const resizableBuffers = (log) => {
  const supported = typeof WebAssembly.Memory.prototype.toResizableBuffer === 'function';
  if (!supported) { log.info('Memory.prototype.toResizableBuffer', { supported }); return; }
  const memory = new WebAssembly.Memory({ initial: 1, maximum: 8 });
  const buffer = memory.toResizableBuffer();
  const tracking = new Uint8Array(buffer);
  const fixed = new Uint8Array(buffer, 0, 16);
  fixed[0] = 42;
  memory.grow(1);
  const shared = new WebAssembly.Memory({ initial: 1, maximum: 8, shared: true });
  const growable = shared.toResizableBuffer();
  const sharedTracking = new Uint8Array(growable);
  shared.grow(2);
  const result = {
    supported,
    nonShared: { sameBuffer: memory.buffer === buffer, trackingLength: tracking.length, fixedLength: fixed.length, fixedValue: fixed[0] },
    shared: { growable: growable.growable, sameBuffer: shared.buffer === growable, trackingLength: sharedTracking.length },
  };
  log.check('S5 toResizableBuffer: views survive grow and length-tracking views follow it (shared and non-shared)', result.nonShared.sameBuffer && result.nonShared.trackingLength === 2 * PAGE && result.nonShared.fixedLength === 16 && result.nonShared.fixedValue === 42 && result.shared.sameBuffer && result.shared.trackingLength === 3 * PAGE, result);
};

/** Creation cost and success of shared memories by maximum, and how many large reservations the process tolerates. */
const maximumCost = (log) => {
  const rows = [];
  for (const maximumPages of [4096, 16384, 32768, 65536]) {
    const t0 = performance.now();
    let error = null;
    try { new WebAssembly.Memory({ initial: 256, maximum: maximumPages, shared: true }); } catch (e) { error = String(e); }
    rows.push({ maximumMiB: maximumPages / 16, createMs: +(performance.now() - t0).toFixed(3), error });
  }
  log.info('shared memory creation by maximum (initial 16 MiB)', rows);

  const held = [];
  let failure = null;
  for (let i = 0; i < 64 && failure === null; i++) {
    try { held.push(new WebAssembly.Memory({ initial: 1, maximum: 65536, shared: true })); } catch (e) { failure = String(e); }
  }
  log.info('simultaneous shared memories with 4 GiB maximum before failure (address-space reservation probe, cap 64)', { created: held.length, failure });

  const memory = new WebAssembly.Memory({ initial: 256, maximum: 32768, shared: true });
  const t0 = performance.now();
  memory.grow(1024);
  const growMs = performance.now() - t0;
  const view = new Uint8Array(memory.buffer);
  const t1 = performance.now();
  for (let i = 256 * PAGE; i < view.length; i += 4096) view[i] = 1;
  log.info('commit cost: grow +64 MiB then touch every 4 KiB page', { growMs: +growMs.toFixed(3), touchMs: +(performance.now() - t1).toFixed(3) });
};

export const runS5 = async (variant, log) => {
  await sharedGrowth(variant, log);
  await sharedGrowthGrowable(variant, log);
  nonSharedGrowth(log);
  resizableBuffers(log);
  maximumCost(log);
};
