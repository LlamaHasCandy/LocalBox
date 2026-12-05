use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink};
use crate::eq::{Equalizer, EqSettings, SharedEq};
use std::sync::{Arc, Mutex};
use std::{fs::File, path::Path, time::Duration};

pub struct AudioEngine {
    _stream: OutputStream,
    sink: Option<Sink>,
    volume: f32,
    eq: SharedEq,
}

impl AudioEngine {
    pub fn new(volume: f32) -> Result<Self, String> {
        let stream = OutputStreamBuilder::open_default_stream().map_err(|e| e.to_string())?;
        Ok(Self { _stream: stream, sink: None, volume, eq: Arc::new(Mutex::new(EqSettings::default())) })
    }

    pub fn set_eq(&mut self, bands: [f32;5], bypass: bool) {
        if let Ok(mut state) = self.eq.lock() { *state = EqSettings { bands, bypass }; }
    }

    pub fn play_file(&mut self, path: &Path) -> Result<(), String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let decoder = Decoder::try_from(file).map_err(|e| e.to_string())?;
        // Stop the old source before switching to a new one.
        if let Some(sink) = self.sink.take() { sink.stop(); }
        let sink = Sink::connect_new(self._stream.mixer());
        sink.set_volume(self.volume);
        sink.append(Equalizer::new(decoder, self.eq.clone()));
        self.sink = Some(sink);
        Ok(())
    }

    pub fn paused(&self) -> bool {
        self.sink.as_ref().is_none_or(Sink::is_paused)
    }

    pub fn toggle(&self) {
        if let Some(sink) = &self.sink {
            if sink.is_paused() { sink.play(); } else { sink.pause(); }
        }
    }

    pub fn stop(&mut self) {
        if let Some(sink) = self.sink.take() { sink.stop(); }
    }

    pub fn empty(&self) -> bool {
        self.sink.as_ref().is_some_and(Sink::empty)
    }

    pub fn position(&self) -> Duration {
        self.sink.as_ref().map(Sink::get_pos).unwrap_or_default()
    }

    pub fn seek(&self, secs: f32) -> Result<(), String> {
        if let Some(sink) = &self.sink {
            sink.try_seek(Duration::from_secs_f32(secs.max(0.0))).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        if let Some(sink) = &self.sink { sink.set_volume(self.volume); }
    }
}
