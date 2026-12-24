//! For systems whose sound devices the engine does not know yet: all goes on in silence.

use firewheel::processor::FirewheelProcessor;

pub struct Device;

pub fn open(_: FirewheelProcessor) -> Result<Device, String> {
    Err("the engine can't use the sound devices of this system yet".into())
}
