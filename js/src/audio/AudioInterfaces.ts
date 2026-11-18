// Structural shapes of what the audio update hooks (AudioListener.ts, PositionalAudio.ts) read and write (the WebAudio nodes are the DOM lib's own types); no runtime imports.
import type { Timer } from '../core/Timer.ts';
import type { Matrix4 } from '../math/Matrix4.ts';

/** What the listener update reads and writes of an AudioListener. */
export interface SpatialAudioListenerLike {
  context: BaseAudioContext;
  _timer: Timer;
  timeDelta: number;
  matrixWorld: Matrix4;
}

/** What the panner update reads and writes of a PositionalAudio. */
export interface PositionalAudioParamsLike {
  context: BaseAudioContext;
  listener: { timeDelta: number };
  hasPlaybackControl: boolean;
  isPlaying: boolean;
  panner: PannerNode;
  matrixWorld: Matrix4;
}
