// Reads frequency data of an Audio through an AnalyserNode; behaviour-identical to three.js AudioAnalyser.
// Translated from three.js r187 src/audio/AudioAnalyser.js

import type { Audio } from './Audio.ts';

/** This class can be used to analyse audio data. */
class AudioAnalyser {

  declare analyser: AnalyserNode;
  declare data: Uint8Array;

  /**
   * Constructs a new audio analyzer.
   *
   * @param audio - The audio to analyze.
   * @param fftSize - The window size in samples that is used when performing a Fast Fourier Transform (FFT) to get frequency domain data.
   */
  constructor( audio: Audio<AudioNode>, fftSize = 2048 ) {

    /** The analyser node of the audio's context. */
    this.analyser = audio.context.createAnalyser();
    this.analyser.fftSize = fftSize;

    /** Holds the analyzed data. */
    this.data = new Uint8Array( this.analyser.frequencyBinCount );

    audio.getOutput().connect( this.analyser );

  }

  /**
   * Returns an array with frequency data of the audio.
   *
   * Each item in the array represents the decibel value for a specific frequency.
   * The frequencies are spread linearly from 0 to 1/2 of the sample rate.
   * For example, for 48000 sample rate, the last item of the array will represent
   * the decibel value for 24000 Hz.
   */
  getFrequencyData(): Uint8Array {

    this.analyser.getByteFrequencyData( this.data as Uint8Array<ArrayBuffer> );

    return this.data;

  }

  /** Returns the average of the frequencies returned by `getFrequencyData`. */
  getAverageFrequency(): number {

    let value = 0;
    const data = this.getFrequencyData();

    for ( let i = 0; i < data.length; i ++ ) {

      value += data[ i ]!;

    }

    return value / data.length;

  }

}

export { AudioAnalyser };
