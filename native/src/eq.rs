use rodio::Source;
use std::{sync::{Arc, Mutex}, time::Duration};

pub const EQ_FREQ: [f32; 5] = [80.0, 250.0, 1000.0, 4000.0, 12000.0];
pub const EQ_LABEL: [&str; 5] = ["Bass", "Low Mid", "Mid", "High Mid", "Treble"];

#[derive(Debug, Clone, Copy)]
pub struct EqSettings {
    pub bands: [f32; 5],
    pub bypass: bool,
}
impl Default for EqSettings {
    fn default() -> Self { Self { bands: [0.0; 5], bypass: false } }
}

pub type SharedEq = Arc<Mutex<EqSettings>>;

#[derive(Debug, Clone, Copy)]
struct Biquad {
    b0: f32, b1: f32, b2: f32, a1: f32, a2: f32,
    z1: f32, z2: f32,
}
impl Biquad {
    const FLAT: Self = Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 };
    fn set_peak(&mut self, sample_rate: f32, freq: f32, gain_db: f32) {
        // RBJ Audio EQ Cookbook peaking filter, with continuous coefficient updates.
        let freq = freq.min(sample_rate * 0.44);
        let w0 = 2.0 * std::f32::consts::PI * freq / sample_rate;
        let a = 10.0_f32.powf(gain_db.clamp(-12.0, 12.0) / 40.0);
        let alpha = w0.sin() / (2.0 * 1.1);
        let a0 = 1.0 + alpha / a;
        self.b0 = (1.0 + alpha * a) / a0;
        self.b1 = (-2.0 * w0.cos()) / a0;
        self.b2 = (1.0 - alpha * a) / a0;
        self.a1 = self.b1;
        self.a2 = (1.0 - alpha / a) / a0;
    }
    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let output = self.b0 * input + self.z1;
        self.z1 = self.b1 * input - self.a1 * output + self.z2;
        self.z2 = self.b2 * input - self.a2 * output;
        output
    }
    fn reset(&mut self) { self.z1 = 0.0; self.z2 = 0.0; }
}

/// Per-channel five-band parametric EQ. Does not intercept or copy files.
/// Parameter changes take effect during playback without rebuilding the decoder.
pub struct Equalizer<S: Source<Item = f32>> {
    source: S,
    eq: SharedEq,
    states: Vec<[Biquad; 5]>,
    current: EqSettings,
    channel_index: usize,
    samples_to_update: usize,
    headroom: f32,
}
impl<S: Source<Item = f32>> Equalizer<S> {
    pub fn new(source: S, eq: SharedEq) -> Self {
        let n = usize::from(source.channels()).max(1);
        let mut this = Self {
            source, eq, states: vec![[Biquad::FLAT; 5]; n],
            current: EqSettings::default(), channel_index: 0,
            samples_to_update: 0, headroom: 1.0,
        };
        this.update();
        this
    }
    fn update(&mut self) {
        if let Ok(s) = self.eq.try_lock() { self.current = *s; }
        let sr = self.source.sample_rate() as f32;
        for channel in &mut self.states {
            for (band, node) in channel.iter_mut().enumerate() {
                node.set_peak(sr, EQ_FREQ[band], if self.current.bypass { 0.0 } else { self.current.bands[band] });
            }
        }
        // Conservative automatic headroom to reduce clipping from boosted bands.
        let sum_boost: f32 = if self.current.bypass { 0.0 } else {
            self.current.bands.iter().map(|v| v.max(0.0)).sum()
        };
        self.headroom = 10.0_f32.powf(-sum_boost.min(24.0) / 20.0);
        self.samples_to_update = 2048;
    }
}
impl<S: Source<Item = f32>> Iterator for Equalizer<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.samples_to_update == 0 { self.update(); }
        self.samples_to_update -= 1;
        let sample = self.source.next()?;
        let n = self.states.len();
        let index = self.channel_index;
        self.channel_index = (index + 1) % n;
        let channel = &mut self.states[index];
        if self.current.bypass { return Some(sample); }
        let mut output = sample;
        for filter in channel { output = filter.process(output); }
        Some((output * self.headroom).clamp(-1.0, 1.0))
    }
}
impl<S: Source<Item = f32>> Source for Equalizer<S> {
    fn current_span_len(&self) -> Option<usize> { self.source.current_span_len() }
    fn channels(&self) -> u16 { self.source.channels() }
    fn sample_rate(&self) -> u32 { self.source.sample_rate() }
    fn total_duration(&self) -> Option<Duration> { self.source.total_duration() }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.source.try_seek(pos)?;
        for channel in &mut self.states {
            for node in channel { node.reset(); }
        }
        self.samples_to_update = 0;
        Ok(())
    }
}
