//! Sound that follows the pointer: Windows only for now (stubs here).

pub type AudioCallback = Box<dyn FnMut(u32, u16, &[i16]) + Send>;

pub struct AudioCapture;

pub fn start_audio_capture(_cb: AudioCallback) -> Option<AudioCapture> {
    None
}

pub struct AudioPlayer;

impl AudioPlayer {
    pub fn new() -> Option<Self> {
        None
    }
    pub fn play(&self, _rate: u32, _channels: u16, _pcm: Vec<i16>) {}
}
