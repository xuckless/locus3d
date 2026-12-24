//! The sound device of a Linux desktop, by the protocol of PulseAudio that PipeWire speaks too. Without one all goes on in
//! silence. It is spoken here itself, so that neither those who build the engine nor those who play need a library.

use std::ffi::CString;

use bevy::tasks::block_on;
use firewheel::processor::FirewheelProcessor;
use pulseaudio::protocol::stream::BufferAttr;
use pulseaudio::protocol::{
    ChannelMap, DEFAULT_SINK, PlaybackStreamParams, SampleFormat, SampleSpec,
};
use pulseaudio::{AsPlaybackSource, Client, PlaybackStream};

use super::mix::{self, CHANNELS, RATE};

/// It plays as long as this is kept.
pub struct Device {
    _stream: PlaybackStream,
    _client: Client,
}

pub fn open(mut processor: FirewheelProcessor) -> Result<Device, String> {
    /// How late a sound may be, in seconds. Shorter ones stutter where the machine is busy.
    const LATE: f32 = 0.04;
    const BYTES: usize = size_of::<f32>();
    let name = CString::new("locus3d").expect("without a zero");
    let client = Client::from_env(name).map_err(|error| error.to_string())?;
    let params = PlaybackStreamParams {
        sample_spec: SampleSpec {
            format: SampleFormat::Float32Le,
            channels: CHANNELS as u8,
            sample_rate: RATE,
        },
        channel_map: ChannelMap::stereo(),
        sink_name: Some(DEFAULT_SINK.to_owned()),
        buffer_attr: BufferAttr {
            target_length: (LATE * RATE as f32) as u32 * (CHANNELS * BYTES) as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut mixed = Vec::new();
    let source = move |bytes: &mut [u8]| {
        mixed.resize(bytes.len() / BYTES / CHANNELS * CHANNELS, 0.0);
        mix::next(&mut processor, &mut mixed);
        for (bytes, sample) in bytes.as_chunks_mut::<BYTES>().0.iter_mut().zip(&mixed) {
            *bytes = sample.to_le_bytes();
        }
        mixed.len() * BYTES
    };
    let stream = block_on(client.create_playback_stream(params, source.as_playback_source()));
    Ok(Device {
        _stream: stream.map_err(|error| error.to_string())?,
        _client: client,
    })
}
