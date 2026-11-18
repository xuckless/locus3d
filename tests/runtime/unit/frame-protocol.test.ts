// Frame commit protocol (js/src/runtime/frame-protocol.ts): legal transitions, merge/handoff sequences, and a randomized
// operation-level interleaving check of buffer ownership. Real concurrency is covered by `pnpm test:runtime`.
import { describe, expect, it } from 'vitest';
import { Commit_State as CommitState } from '../../../js/src/abi/abi.ts';
import { channelWords, consumeCommits, FrameCommitter, transition, type ChannelWords } from '../../../js/src/runtime/frame-protocol.ts';
import { fakeEngine, FAKE_ADDRESSES } from './fake-memory.ts';

const setup = () => {
  const ch = channelWords(fakeEngine().mem.buffer, FAKE_ADDRESSES);
  const i32 = ch.i32;
  const inner = new FrameCommitter(ch);
  /** Records which buffer main wrote into on each commit. */
  const writes: number[] = [];
  const committer = {
    commit: (): number => {
      const index = inner.begin();
      writes.push(index);
      return inner.publish(index);
    },
  };
  return { i32, ch, committer, writes };
};

const states = (ch: ChannelWords) => ch.states.map((w) => Atomics.load(ch.i32, w));
const commitOf = (ch: ChannelWords, i: number) => ch.i32[ch.commits[i]!]!;

describe('frame protocol', () => {
  it('publishes a commit into a Free buffer, stores `published` and bumps `wake`', () => {
    const { ch, committer, writes } = setup();
    expect(committer.commit()).toBe(1);
    expect(states(ch)).toEqual([CommitState.Ready, CommitState.Free]);
    expect(Atomics.load(ch.i32, ch.published)).toBe(1);
    expect(Atomics.load(ch.i32, ch.wake)).toBe(1);
    expect(writes).toEqual([0]);
  });

  it('merges commits into the Ready buffer until the engine takes it', () => {
    const { ch, committer, writes } = setup();
    committer.commit();
    committer.commit();
    committer.commit();
    expect(writes).toEqual([0, 0, 0]);
    expect(commitOf(ch, 0)).toBe(3);
    const applied: number[] = [];
    expect(consumeCommits(ch, (i) => { applied.push(i); return commitOf(ch, i); })).toBe(3);
    expect(applied).toEqual([0]);
    expect(states(ch)).toEqual([CommitState.Free, CommitState.Free]);
  });

  it('uses the other buffer while the engine holds one, and the engine applies them in order', () => {
    const { ch, committer, writes } = setup();
    committer.commit();
    expect(transition(ch, 0, 'Ready', 'Reading', 'engine')).toBe(true);
    committer.commit();
    committer.commit();
    expect(writes).toEqual([0, 1, 1]);
    transition(ch, 0, 'Reading', 'Free', 'engine');
    expect(consumeCommits(ch, (i) => commitOf(ch, i))).toBe(3);
  });

  it('a main reopen CAS loses once the engine has taken the buffer', () => {
    const { ch, committer } = setup();
    committer.commit();
    transition(ch, 0, 'Ready', 'Reading', 'engine');
    expect(transition(ch, 0, 'Ready', 'Writing', 'main')).toBe(false);
  });

  it('rejects moves outside the transition table and stores from a non-owner state', () => {
    const { ch } = setup();
    expect(() => transition(ch, 0, 'Reading', 'Free', 'main')).toThrow(/may not move/);
    expect(() => transition(ch, 0, 'Free', 'Writing', 'engine')).toThrow(/may not move/);
    expect(() => transition(ch, 0, 'Reading', 'Free', 'engine')).toThrow(/expected buffer 0 Reading/);
  });

  it('keeps ownership exclusive under random interleavings of commit, acquire and release', () => {
    const { ch, committer, writes } = setup();
    let seed = 12345;
    const rand = () => ((seed = (seed * 1103515245 + 12345) >>> 0) / 2 ** 32);
    let held = -1;
    let lastAcquired = 0;
    let readyMax = 0;
    for (let step = 0; step < 20000; step++) {
      const r = rand();
      if (r < 0.5) {
        committer.commit();
        expect(writes.at(-1)).not.toBe(held); // main never writes the buffer the engine holds
      } else if (r < 0.75 && held < 0) {
        const ready = states(ch).indexOf(CommitState.Ready);
        if (ready >= 0 && transition(ch, ready, 'Ready', 'Reading', 'engine')) {
          held = ready;
          expect(commitOf(ch, held)).toBeGreaterThan(lastAcquired); // commits arrive in order
          lastAcquired = commitOf(ch, held);
        }
      } else if (held >= 0) {
        transition(ch, held, 'Reading', 'Free', 'engine');
        held = -1;
      }
      readyMax = Math.max(readyMax, states(ch).filter((s) => s === CommitState.Ready).length);
    }
    expect(readyMax).toBe(1); // at most one published, untaken buffer at any time
    expect(lastAcquired).toBeGreaterThan(1000);
  });
});
