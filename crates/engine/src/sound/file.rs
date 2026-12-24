//! Reads sound files: WAV, OGG Vorbis and FLAC, whole and into memory.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::num::NonZeroUsize;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use claxon::FlacReader;
use firewheel::sample_resource::{SampleResource, SampleResourceInfo};
use hound::{SampleFormat, WavReader};
use lewton::inside_ogg::OggStreamReader;

/// What the files are called.
pub const ENDINGS: [&str; 3] = ["wav", "ogg", "flac"];

/// What there is to know without reading all of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub rate: u32,
    pub channels: usize,
    /// Of each channel.
    frames: u64,
}

impl Head {
    pub fn seconds(&self) -> f32 {
        (self.frames as f64 / f64::from(self.rate)) as f32
    }
}

pub struct Samples {
    pub head: Head,
    /// Those of a moment beside each other. In half the memory that the mixer's own numbers take.
    all: Vec<i16>,
}

/// So that many can play one.
#[derive(Clone)]
pub struct Shared(pub Arc<Samples>);

fn ending(path: &Path) -> &str {
    path.extension().and_then(|end| end.to_str()).unwrap_or("")
}

pub fn head(path: &Path) -> Result<Head, String> {
    let head = match ending(path) {
        "wav" => {
            let file = WavReader::open(path).map_err(|error| error.to_string())?;
            wav_head(&file)
        }
        "flac" => {
            let file = FlacReader::open(path).map_err(|error| error.to_string())?;
            let info = file.streaminfo();
            Head {
                rate: info.sample_rate,
                channels: info.channels as usize,
                frames: info.samples.ok_or("the file does not say how long it is")?,
            }
        }
        "ogg" => ogg(path)?.1,
        _ => return Err("sounds are WAV, OGG (Vorbis) and FLAC files".into()),
    };
    match (head.channels, head.frames) {
        (1 | 2, 1..) => Ok(head),
        (1 | 2, 0) => Err("there is nothing in it".into()),
        (many, _) => Err(format!("it has {many} channels; it can have one or two")),
    }
}

fn wav_head<R: Read>(file: &WavReader<R>) -> Head {
    let spec = file.spec();
    Head {
        rate: spec.sample_rate,
        channels: spec.channels.into(),
        frames: file.duration().into(),
    }
}

type Ogg = OggStreamReader<BufReader<File>>;

fn ogg(path: &Path) -> Result<(Ogg, Head), String> {
    /// An Ogg page is no larger.
    const PAGE: i64 = 65_307;
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    // The last page says how many samples there are up to its end.
    let _ = file.seek(SeekFrom::End(-PAGE));
    let mut end = Vec::new();
    file.read_to_end(&mut end)
        .map_err(|error| error.to_string())?;
    let last = end.windows(14).rfind(|part| part.starts_with(b"OggS"));
    let frames = last.map_or(0, |page| {
        u64::from_le_bytes(page[6..].try_into().expect("8 of its 14"))
    });
    file.rewind().map_err(|error| error.to_string())?;
    let file = Ogg::new(BufReader::new(file)).map_err(|error| error.to_string())?;
    let head = Head {
        rate: file.ident_hdr.audio_sample_rate,
        channels: file.ident_hdr.audio_channels.into(),
        frames,
    };
    Ok((file, head))
}

pub fn samples(path: &Path) -> Result<Samples, String> {
    /// To 16 bits from more or fewer.
    fn fit(sample: i32, bits: u32) -> i16 {
        (i64::from(sample) << 16 >> bits) as i16
    }
    let head = head(path)?;
    let all: Result<Vec<i16>, String> = match ending(path) {
        "wav" => {
            let mut file = WavReader::open(path).map_err(|error| error.to_string())?;
            let bits = u32::from(file.spec().bits_per_sample);
            match file.spec().sample_format {
                SampleFormat::Int => (file.samples::<i32>())
                    .map(|sample| Ok(fit(sample.map_err(|error| error.to_string())?, bits)))
                    .collect(),
                SampleFormat::Float => (file.samples::<f32>())
                    .map(|sample| {
                        let sample = sample.map_err(|error| error.to_string())?;
                        Ok((sample * f32::from(i16::MAX)) as i16)
                    })
                    .collect(),
            }
        }
        "flac" => {
            let mut file = FlacReader::open(path).map_err(|error| error.to_string())?;
            let bits = file.streaminfo().bits_per_sample;
            (file.samples())
                .map(|sample| Ok(fit(sample.map_err(|error| error.to_string())?, bits)))
                .collect()
        }
        _ => {
            let mut file = ogg(path)?.0;
            let mut all = Vec::new();
            while let Some(some) = file
                .read_dec_packet_itl()
                .map_err(|error| error.to_string())?
            {
                all.extend(some);
            }
            Ok(all)
        }
    };
    let mut all = all?;
    // The last packet of an OGG file may hold more than belongs to it.
    all.truncate(head.frames as usize * head.channels);
    Ok(Samples { head, all })
}

impl SampleResourceInfo for Shared {
    fn num_channels(&self) -> NonZeroUsize {
        NonZeroUsize::new(self.0.head.channels).expect("refused by `head`")
    }

    fn len_frames(&self) -> u64 {
        (self.0.all.len() / self.0.head.channels) as u64
    }
}

impl SampleResource for Shared {
    fn fill_buffers(&self, out: &mut [&mut [f32]], range: Range<usize>, start: u64) -> usize {
        let channels = self.0.head.channels;
        let from = (start as usize * channels).min(self.0.all.len());
        let count = range.len().min((self.0.all.len() - from) / channels);
        let some = &self.0.all[from..][..count * channels];
        for (channel, out) in out.iter_mut().take(channels).enumerate() {
            let own = some.iter().skip(channel).step_by(channels);
            for (out, sample) in out[range.clone()].iter_mut().zip(own) {
                *out = f32::from(*sample) / 32768.0;
            }
        }
        count
    }
}
