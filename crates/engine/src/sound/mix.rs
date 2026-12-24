//! Makes one sound of all that play, for two ears: with Firewheel, and for what has a place with its node for how a head
//! and its ears change a sound by where it comes from (HRTF).

use std::fs::File;
use std::io::BufWriter;
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use audioadapter_buffers::direct::InterleavedSlice;
use bevy::platform::time::Instant;
use bevy::prelude::Vec3;
use firewheel::backend::BackendProcessInfo;
use firewheel::diff::Memo;
use firewheel::dsp::distance_attenuation::DistanceAttenuation;
use firewheel::node::{NodeID, StreamStatus};
use firewheel::nodes::sampler::{PlayFrom, RepeatMode, SamplerNode};
use firewheel::nodes::volume::VolumeNode;
use firewheel::processor::FirewheelProcessor;
use firewheel::{ActivateInfo, FirewheelConfig, FirewheelContext, Volume};
use firewheel_ircam_hrtf::HrtfNode;
use hound::{SampleFormat, WavSpec, WavWriter};
use locus_protocol::Bus;

use super::device::{self, Device};
use super::file::{Samples, Shared};

pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
/// How many are heard at a time: the loudest.
const MOST: usize = 48;
/// Quieter than this is silence.
const SILENCE: f32 = 0.001;

/// One that plays, as it is heard.
pub struct Heard {
    /// Another one each time that a sound begins.
    pub key: u64,
    pub samples: Arc<Samples>,
    /// How far into it it is, in seconds.
    pub clock: f64,
    pub looped: bool,
    pub pitch: f32,
    pub loudness: f32,
    /// Where it is for the listener, with +X to the right and -Z in front; none is in no place.
    pub from: Option<Vec3>,
    /// From 0 to 1.
    pub muffled: f32,
    pub bus: Bus,
}

enum Out {
    Device(#[allow(dead_code, reason = "it plays as long as it is kept")] Device),
    File {
        processor: Box<FirewheelProcessor>,
        file: WavWriter<BufWriter<File>>,
    },
}

pub struct Mixer {
    context: FirewheelContext,
    out: Out,
    all: Slider,
    buses: [(Bus, Slider); 3],
    voices: Vec<Voice>,
    runs: bool,
}

/// How loud what goes through it is.
struct Slider(NodeID, Memo<VolumeNode>);

struct Voice {
    key: u64,
    sampler: NodeID,
    play: Memo<SamplerNode>,
    ear: Ear,
    /// Its last frames, in which it fades out. Cut off it would click.
    leaves: Option<u8>,
}

enum Ear {
    Placed(NodeID, Memo<HrtfNode>),
    Everywhere(Slider),
}

/// Mixes on, as much as there is room for.
pub fn next(processor: &mut FirewheelProcessor, out: &mut [f32]) {
    let frames = out.len() / CHANNELS;
    let nothing = vec![0.0; out.len()];
    let input = InterleavedSlice::new(&nothing[..], CHANNELS, frames).expect("as long");
    let mut output = InterleavedSlice::new_mut(&mut out[..], CHANNELS, frames).expect("as long");
    let info = BackendProcessInfo {
        frames,
        process_timestamp: Some(Instant::now()),
        duration_since_stream_start: Duration::ZERO,
        input_stream_status: StreamStatus::empty(),
        output_stream_status: StreamStatus::empty(),
        dropped_frames: 0,
        process_to_playback_delay: None,
    };
    processor.process(&input, &mut output, info);
    // Many at a time are more than there is room for; bent they sound better than cut off.
    const BENDS: f32 = 0.7;
    for sample in out {
        let over = sample.abs() - BENDS;
        if over > 0.0 {
            let room = 1.0 - BENDS;
            *sample = sample.signum() * (BENDS + room * (over / room).tanh());
        }
    }
}

fn context() -> Result<(FirewheelContext, FirewheelProcessor), String> {
    let mut context = FirewheelContext::new(FirewheelConfig {
        channel_capacity: 512,
        ..Default::default()
    });
    let rate = NonZeroU32::new(RATE).expect("not zero");
    let processor = context.activate(ActivateInfo {
        sample_rate: rate,
        max_block_frames: NonZeroU32::new(1024).expect("not zero"),
        num_stream_in_channels: CHANNELS as u32,
        num_stream_out_channels: CHANNELS as u32,
        input_to_output_latency_seconds: 0.0,
    });
    Ok((context, processor.map_err(|error| error.to_string())?))
}

impl Mixer {
    /// To be heard.
    pub fn aloud() -> Result<Self, String> {
        let (context, processor) = context()?;
        Self::new(context, Out::Device(device::open(processor)?))
    }

    /// Into a WAV file.
    pub fn into_file(path: &Path) -> Result<Self, String> {
        let (context, processor) = context()?;
        let spec = WavSpec {
            channels: CHANNELS as u16,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let file = WavWriter::create(path, spec);
        let file = file.map_err(|error| format!("{}: {error}", path.display()))?;
        Self::new(
            context,
            Out::File {
                processor: Box::new(processor),
                file,
            },
        )
    }

    fn new(mut context: FirewheelContext, out: Out) -> Result<Self, String> {
        let end = context.graph_out_node_id();
        let all = Slider::new(&mut context, end)?;
        let mut bus = |bus| Ok::<_, String>((bus, Slider::new(&mut context, all.0)?));
        let buses = [bus(Bus::Music)?, bus(Bus::Effects)?, bus(Bus::Voices)?];
        Ok(Self {
            context,
            out,
            all,
            buses,
            voices: Vec::new(),
            runs: true,
        })
    }

    /// Whether it goes by the ticks and not by the clock of a device.
    pub fn is_file(&self) -> bool {
        matches!(self.out, Out::File { .. })
    }

    /// Brings it to what is heard now. `runs` says whether the game does; else all hold still.
    pub fn follow(
        &mut self,
        heard: &[Heard],
        volume: impl Fn(Bus) -> f32,
        runs: bool,
    ) -> Result<(), String> {
        let context = &mut self.context;
        self.all.set(context, volume(Bus::All));
        for (bus, slider) in &mut self.buses {
            slider.set(context, volume(*bus));
        }
        let mut heard: Vec<&Heard> = (heard.iter())
            .filter(|heard| heard.loudness > SILENCE)
            .collect();
        heard.sort_by(|a, b| b.loudness.total_cmp(&a.loudness));
        heard.truncate(MOST);
        for voice in &mut self.voices {
            if voice.leaves.is_some() || !heard.iter().any(|heard| heard.key == voice.key) {
                voice.leave(context);
            }
            if runs != self.runs && voice.leaves.is_none() {
                match runs {
                    true => voice.play.resume(),
                    false => voice.play.pause(),
                }
                (voice.play).update_memo(&mut context.event_queue(voice.sampler));
            }
        }
        self.runs = runs;
        let gone = |voice: &mut Voice| voice.leaves == Some(0);
        for voice in self.voices.extract_if(.., gone) {
            for node in [voice.sampler, voice.ear.node()] {
                context
                    .remove_node(node)
                    .map_err(|error| error.to_string())?;
            }
        }
        for heard in heard {
            let known = |voice: &&mut Voice| voice.key == heard.key && voice.leaves.is_none();
            if let Some(voice) = self.voices.iter_mut().find(known) {
                voice.follow(context, heard);
            } else if runs {
                let bus = self.buses.iter().find(|(bus, _)| *bus == heard.bus);
                let (_, Slider(bus, _)) = bus.expect("a sound is on one of them");
                self.voices.push(Voice::new(context, heard, *bus)?);
            }
        }
        self.context.update().map_err(|error| error.to_string())
    }

    /// Ends all that is heard, as another game goes on from here.
    pub fn silence(&mut self) {
        for voice in &mut self.voices {
            voice.leave(&mut self.context);
        }
    }

    /// Writes so many seconds of it, if it is for a file.
    pub fn write(&mut self, seconds: f64) -> Result<(), String> {
        let Out::File { processor, file } = &mut self.out else {
            return Ok(());
        };
        let mut mixed = vec![0.0; (seconds * f64::from(RATE)).round() as usize * CHANNELS];
        next(processor, &mut mixed);
        for sample in mixed {
            let sample = (sample * f32::from(i16::MAX)) as i16;
            file.write_sample(sample)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    /// Ends the file.
    pub fn finish(self) -> Result<(), String> {
        match self.out {
            Out::Device(_) => Ok(()),
            Out::File { file, .. } => file.finalize().map_err(|error| error.to_string()),
        }
    }
}

impl Slider {
    fn new(context: &mut FirewheelContext, to: NodeID) -> Result<Self, String> {
        let node = VolumeNode::default();
        let id = add(context, node, to)?;
        Ok(Self(id, Memo::new(node)))
    }

    fn set(&mut self, context: &mut FirewheelContext, volume: f32) {
        self.1.volume = Volume::Linear(volume);
        self.1.update_memo(&mut context.event_queue(self.0));
    }
}

fn add<T: firewheel::node::AudioNode<Configuration: Default> + 'static>(
    context: &mut FirewheelContext,
    node: T,
    to: NodeID,
) -> Result<NodeID, String> {
    let id = (context.add_node(node, None)).map_err(|error| error.to_string())?;
    (context.connect(id, to, &[(0, 0), (1, 1)], false)).map_err(|error| error.to_string())?;
    Ok(id)
}

impl Ear {
    fn node(&self) -> NodeID {
        match self {
            Self::Placed(node, _) | Self::Everywhere(Slider(node, _)) => *node,
        }
    }
}

/// Tells the node where a sound is. It makes one quieter by its distance, and smoothly, so that is where one is put that is
/// to be so loud. All else it takes in only as it gets another place.
fn place(context: &mut FirewheelContext, to: NodeID, node: &mut Memo<HrtfNode>, heard: &Heard) {
    /// What still comes through a wall, in hertz.
    const THROUGH: f32 = 700.0;
    let open = 20_480.0_f32;
    node.muffle_cutoff_hz = open * (THROUGH / open).powf(heard.muffled);
    node.update_memo(&mut context.event_queue(to));
    let far = 1.0 / heard.loudness.clamp(SILENCE, 1.0);
    node.offset = heard.from.unwrap_or_default().normalize_or(Vec3::NEG_Z) * far;
    node.update_memo(&mut context.event_queue(to));
}

impl Voice {
    fn new(context: &mut FirewheelContext, heard: &Heard, bus: NodeID) -> Result<Self, String> {
        let ear = match heard.from {
            Some(_) => {
                let node = HrtfNode {
                    distance_attenuation: DistanceAttenuation {
                        reference_distance: 1.0,
                        max_distance: 1.0 / SILENCE,
                        distance_muffle_factor: 0.0,
                        ..Default::default()
                    },
                    min_gain: SILENCE,
                    ..Default::default()
                };
                let id = add(context, node.clone(), bus)?;
                Ear::Placed(id, Memo::new(node))
            }
            None => Ear::Everywhere(Slider::new(context, bus)?),
        };
        let silent = SamplerNode {
            repeat_mode: match heard.looped {
                true => RepeatMode::RepeatEndlessly,
                false => RepeatMode::PlayOnce,
            },
            speed: speed(heard),
            ..Default::default()
        };
        let sampler = add(context, silent, ear.node())?;
        let samples = SamplerNode::set_sample_event(Shared(heard.samples.clone()));
        context.queue_event_for(sampler, samples);
        let mut play = Memo::new(silent);
        let at = heard.clock * f64::from(heard.samples.head.rate);
        play.start_from(PlayFrom::Frames(at as u64));
        play.update_memo(&mut context.event_queue(sampler));
        let mut voice = Self {
            key: heard.key,
            sampler,
            play,
            ear,
            leaves: None,
        };
        voice.follow(context, heard);
        Ok(voice)
    }

    fn follow(&mut self, context: &mut FirewheelContext, heard: &Heard) {
        self.play.speed = speed(heard);
        (self.play).update_memo(&mut context.event_queue(self.sampler));
        match &mut self.ear {
            Ear::Placed(node, memo) => place(context, *node, memo, heard),
            Ear::Everywhere(slider) => slider.set(context, heard.loudness),
        }
    }

    fn leave(&mut self, context: &mut FirewheelContext) {
        /// Firewheel fades out in 10 milliseconds.
        const FRAMES: u8 = 3;
        if self.leaves.is_none() {
            self.play.stop();
            (self.play).update_memo(&mut context.event_queue(self.sampler));
        }
        self.leaves = Some(self.leaves.map_or(FRAMES, |left| left - 1));
    }
}

fn speed(heard: &Heard) -> f64 {
    f64::from(heard.pitch) * f64::from(heard.samples.head.rate) / f64::from(RATE)
}
