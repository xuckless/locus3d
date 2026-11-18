// Differential tests for KeyframeTrack (+ the six track types), AnimationUtils and AnimationClip vs three@0.187.0.
import { describe } from 'vitest';
import { differential, surface } from './diff-harness.ts';

const trackMethods = {
  InterpolantFactoryMethodDiscrete: ' | ta', InterpolantFactoryMethodLinear: ' | ta', InterpolantFactoryMethodSmooth: ' | ta', InterpolantFactoryMethodBezier: ' | ta',
  setInterpolation: 'imode', getInterpolation: '', getValueSize: '', shift: 'n', scale: 'n', trim: 'n n', validate: '', optimize: '', clone: '',
};

// Prototype data members: their values are compared by the surface test.
const DATA_MEMBERS = Object.fromEntries(['ValueTypeName', 'TimeBufferType', 'ValueBufferType', 'DefaultInterpolation'].map((k) => [k, 'value compared by the surface test']));

const TRACKS: [name: string, init: string][] = [
  ['KeyframeTrack', 'ktrk'], ['NumberKeyframeTrack', 'ntrk'], ['VectorKeyframeTrack', 'vtrk'], ['ColorKeyframeTrack', 'ctrk'],
  ['QuaternionKeyframeTrack', 'qtrk'], ['BooleanKeyframeTrack', 'btrk'], ['StringKeyframeTrack', 'strk'],
];

for (const [name, init] of TRACKS) {
  describe(`${name} differential`, () => {
    surface(name, false); // constructing a track needs a name and keyframes
    differential({ name, covers: name, init, methods: trackMethods, covered: DATA_MEMBERS });
  });
}

describe('KeyframeTrack statics differential', () => {
  differential({ name: 'KeyframeTrack (static)', init: null, owner: (l) => l.KeyframeTrack, methods: { toJSON: 'trk' } });
});

describe('AnimationUtils differential', () => {
  surface('AnimationUtils', false);
  differential({
    name: 'AnimationUtils', init: null, owner: (l) => l.AnimationUtils,
    methods: {
      convertArray: 'arr tarr | f32 tarr | ta tarr', isTypedArray: 'arr | f32 | ta | n', hasTangents: ' | tset', getKeyframeOrder: 'arr',
      sortedArray: 'arr12 stride ords | arr12 stride intarr', flattenJSON: 'jkeys arr arr vname',
      subclip: 'clip str n n | clip str n n n', makeClipAdditive: 'clip | clip n | clip n clip | clip n clip n',
    },
  });
});

describe('AnimationClip differential', () => {
  surface('AnimationClip', false); // instance JSON embeds a random uuid
  differential({
    name: 'AnimationClip', covers: 'AnimationClip', init: 'clip',
    methods: { resetDuration: '', trim: '', validate: '', optimize: '', clone: '', toJSON: '' },
  });
  differential({
    name: 'AnimationClip (static)', init: null, owner: (l) => l.AnimationClip,
    methods: {
      parse: 'clipj | clipkeys', toJSON: 'clip', CreateFromMorphTargetSequence: 'str morphs p bool', findByName: 'clips clipname | clipholder clipname',
      CreateClipsFromMorphTargetSequences: 'morphsn p bool',
    },
  });
});
