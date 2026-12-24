//! A sound file for tests: a tone with many overtones, so that a wall has something to take.

use std::fs;
use std::path::Path;

use hound::{SampleFormat, WavSpec, WavWriter};

pub const TONE: &str = "sounds/tone.wav";
pub const HERTZ: f32 = 300.0;

pub fn put(project: &Path, file: &str, seconds: f32) {
    let file = project.join("assets").join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let spec = WavSpec {
        channels: 1,
        sample_rate: 24_000,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut wav = WavWriter::create(file, spec).unwrap();
    for sample in 0..(seconds * 24_000.0) as u32 {
        let turn = (sample as f32 * HERTZ / 24_000.0).fract();
        wav.write_sample(if turn < 0.5 { 12_000_i16 } else { -12_000 })
            .unwrap();
    }
    wav.finalize().unwrap();
}
