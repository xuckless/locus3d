// A Runtime stand-in over fake engine memory (fake-memory.ts) that takes every commit at once, for driving FrameCommit
// in unit tests without the wasm engine.
import { Commit_Buffer } from '../../../js/src/abi/abi.ts';
import { channelWords, consumeCommits, FrameCommitter } from '../../../js/src/runtime/frame-protocol.ts';
import type { Runtime } from '../../../js/src/runtime/runtime.ts';
import { FAKE_ADDRESSES, fakeStore } from './fake-memory.ts';

/** A Runtime stand-in over fake engine memory that takes every commit at once. */
export const fakeRuntime = () => {
  const { store, engine } = fakeStore();
  const ch = channelWords(engine.mem.buffer, FAKE_ADDRESSES);
  const committer = new FrameCommitter(ch);
  return {
    records: store,
    mode: 'main-single',
    state: 'ready',
    beginCommit: () => committer.begin(),
    bufferAddress: (i: number) => ch.buffers[i]!,
    publish: (i: number) => {
      const id = committer.publish(i);
      consumeCommits(ch, (b) => {
        for (const f of [Commit_Buffer.fields.matrix_count, Commit_Buffer.fields.update_count]) store.u32[(ch.buffers[b]! + f.offset) / 4] = 0;
        return ch.i32[ch.commits[b]!]!;
      });
      return id;
    },
    poolGrown: async () => {},
  } as unknown as Runtime;
};

