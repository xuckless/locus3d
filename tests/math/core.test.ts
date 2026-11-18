// Differential tests for EventDispatcher, Layers, Clock, Timer (with deterministic performance.now) vs three@0.187.0.
import { describe } from 'vitest';
import { differential, surface } from './diff-harness.ts';

describe('EventDispatcher differential', () => {
  surface('EventDispatcher');
  differential({
    name: 'EventDispatcher', covers: 'EventDispatcher', init: 'ed',
    methods: { addEventListener: 'etype listener', hasEventListener: 'etype listener', removeEventListener: 'etype listener', dispatchEvent: 'evt' },
  });
});

describe('Layers differential', () => {
  surface('Layers');
  differential({
    name: 'Layers', covers: 'Layers', init: 'ly',
    methods: { set: 'layer', enable: 'layer', enableAll: '', toggle: 'layer', disable: 'layer', disableAll: '', test: 'ly', isEnabled: 'layer' },
  });
});

describe('Clock differential', () => {
  surface('Clock');
  differential({
    name: 'Clock', covers: 'Clock', init: 'clk',
    methods: { start: '', stop: '', getElapsedTime: '', getDelta: '' },
  });
});

describe('Timer differential', () => {
  surface('Timer', false); // instance JSON embeds the real start time
  differential({
    name: 'Timer', covers: 'Timer', init: 'tmr',
    methods: {
      connect: 'doc', disconnect: '', getDelta: '', getElapsed: '', getTimescale: '', setTimescale: 'n', reset: '', dispose: '', update: 'n | ',
    },
  });
});
