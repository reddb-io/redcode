//! 1:1 port of `packages/util/src/voice-recorder.ts`.
//!
//! Local audio capture DSP helpers (16 kHz mono downsampling, RMS level metering, 44-byte
//! RIFF/WAVE PCM16 encoding, base64 encoding) and [`VoiceRecorder`] lifecycle wrapper.

use crate::util::base64::bytes_to_base64;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
pub const STREAM_CHUNK_SAMPLES: usize = 3_200;
pub const MAX_RECORDING_SECONDS: u64 = 300;
pub const MAX_WAV_SAMPLES: usize = 4_800_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecordingMeter {
    pub seconds: u64,
    pub level: f64,
}

/// Computes normalized RMS meter level `[0.0, 1.0]` matching `VoiceRecorder` analyser readout.
pub fn compute_level(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples
        .iter()
        .map(|&s| {
            let v = f64::from(s);
            v * v
        })
        .sum();
    ((sum_sq / samples.len() as f64).sqrt() * 4.0).min(1.0)
}

/// Incremental box-averaged downsampler from arbitrary input sample rate to 16 kHz PCM16-LE.
#[derive(Clone, Debug)]
pub struct Pcm16kDownsampler {
    input_sample_rate: u32,
    phase: u64,
    sum: f64,
    count: usize,
    pending: Vec<i16>,
}

impl Pcm16kDownsampler {
    pub fn new(input_sample_rate: u32) -> Self {
        Self {
            input_sample_rate: input_sample_rate.max(1),
            phase: 0,
            sum: 0.0,
            count: 0,
            pending: Vec::new(),
        }
    }

    /// Feeds mono `f32` samples and invokes `on_chunk` whenever `STREAM_CHUNK_SAMPLES` accumulate.
    pub fn push(&mut self, samples: &[f32], mut on_chunk: impl FnMut(&[u8])) {
        let rate = u64::from(self.input_sample_rate);
        let target = u64::from(TARGET_SAMPLE_RATE);
        for &sample in samples {
            self.sum += f64::from(sample);
            self.count += 1;
            self.phase += target;
            while self.phase >= rate {
                let avg = (self.sum / self.count as f64).clamp(-1.0, 1.0);
                let scale = if avg < 0.0 { 32_768.0 } else { 32_767.0 };
                let pcm = (avg * scale).round().clamp(-32_768.0, 32_767.0) as i16;
                self.pending.push(pcm);
                self.phase -= rate;
                if self.pending.len() >= STREAM_CHUNK_SAMPLES {
                    let bytes = self.take_bytes();
                    on_chunk(&bytes);
                }
            }
            if self.phase < target {
                self.sum = 0.0;
                self.count = 0;
            }
        }
    }

    /// Flushes any remaining buffered PCM16-LE bytes.
    pub fn flush(&mut self) -> Vec<u8> {
        self.take_bytes()
    }

    fn take_bytes(&mut self) -> Vec<u8> {
        if self.pending.is_empty() {
            return Vec::new();
        }
        let mut bytes = Vec::with_capacity(self.pending.len() * 2);
        for sample in self.pending.drain(..) {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        bytes
    }
}

/// Encodes normalized mono 16 kHz `f32` PCM samples into a standard 44-byte RIFF/WAVE PCM16 buffer.
pub fn encode_wav_16k_mono(pcm: &[f32]) -> Vec<u8> {
    let sample_count = pcm.len().min(MAX_WAV_SAMPLES);
    let data_bytes = (sample_count * 2) as u32;
    let total_bytes = 44 + sample_count * 2;
    let mut wav = Vec::with_capacity(total_bytes);

    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&((total_bytes - 8) as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&TARGET_SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(TARGET_SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    for &sample in &pcm[..sample_count] {
        let clamped = f64::from(sample).clamp(-1.0, 1.0);
        let scale = if clamped < 0.0 { 32_768.0 } else { 32_767.0 };
        let value = (clamped * scale).trunc().clamp(-32_768.0, 32_767.0) as i16;
        wav.extend_from_slice(&value.to_le_bytes());
    }
    wav
}

/// Abstract audio capture backend implemented by native desktop audio capture (e.g. `cpal`).
pub trait AudioCaptureBackend {
    fn sample_rate(&self) -> u32;
    fn stop_capture(&mut self) -> Result<Vec<f32>, String>;
    fn cancel_capture(&mut self);
}

/// Local capture shared by the Desktop composer and CLI recorder.
#[derive(Default)]
pub struct VoiceRecorder<B: AudioCaptureBackend> {
    backend: Option<B>,
    downsampler: Option<Pcm16kDownsampler>,
    recording: bool,
}

pub type FlushCallback<'a> = &'a mut dyn FnMut(&[u8]);

impl<B: AudioCaptureBackend> VoiceRecorder<B> {
    pub fn new() -> Self {
        Self {
            backend: None,
            downsampler: None,
            recording: false,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }

    pub fn start(&mut self, backend: B) {
        let rate = backend.sample_rate();
        self.backend = Some(backend);
        self.downsampler = Some(Pcm16kDownsampler::new(rate));
        self.recording = true;
    }

    pub fn push_samples(&mut self, samples: &[f32], on_chunk: impl FnMut(&[u8])) {
        if let Some(downsampler) = self.downsampler.as_mut() {
            downsampler.push(samples, on_chunk);
        }
    }

    pub fn stop(&mut self, mut on_flush: Option<FlushCallback<'_>>) -> Result<Vec<u8>, String> {
        self.recording = false;
        if let Some(mut downsampler) = self.downsampler.take() {
            let tail = downsampler.flush();
            if !tail.is_empty()
                && let Some(cb) = on_flush.as_mut()
            {
                cb(&tail);
            }
        }
        let Some(mut backend) = self.backend.take() else {
            return Err("empty".into());
        };
        let pcm = backend.stop_capture()?;
        if pcm.is_empty() {
            return Err("empty".into());
        }
        Ok(encode_wav_16k_mono(&pcm))
    }

    pub fn cancel(&mut self) {
        self.recording = false;
        self.downsampler = None;
        if let Some(mut backend) = self.backend.take() {
            backend.cancel_capture();
        }
    }
}

/// Encodes raw WAV / audio bytes to standard base64 matching browser `btoa` chunking.
pub fn voice_audio_base64(audio: &[u8]) -> String {
    bytes_to_base64(audio)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockCapture {
        samples: Vec<f32>,
        cancelled: bool,
    }

    impl AudioCaptureBackend for MockCapture {
        fn sample_rate(&self) -> u32 {
            48_000
        }
        fn stop_capture(&mut self) -> Result<Vec<f32>, String> {
            Ok(std::mem::take(&mut self.samples))
        }
        fn cancel_capture(&mut self) {
            self.cancelled = true;
        }
    }

    #[test]
    fn encodes_valid_16khz_mono_wav_and_base64() {
        let wav = encode_wav_16k_mono(&[0.0, 0.5, -0.5, 1.0]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + 8);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 8);
        assert!(!voice_audio_base64(&wav).is_empty());
    }

    #[test]
    fn downsamples_48khz_to_16khz_and_computes_rms_level() {
        let mut ds = Pcm16kDownsampler::new(48_000);
        let mut chunks = Vec::new();
        ds.push(&[0.5; 9_600], |b| chunks.push(b.to_vec()));
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].len(), STREAM_CHUNK_SAMPLES * 2);

        let level = compute_level(&[0.25, -0.25, 0.25, -0.25]);
        assert!((level - 1.0).abs() < 1e-6);
        assert_eq!(compute_level(&[]), 0.0);
    }

    #[test]
    fn recorder_lifecycle_produces_wav_on_stop_and_clears_on_cancel() {
        let mut rec = VoiceRecorder::new();
        rec.start(MockCapture {
            samples: vec![0.0, 0.25, -0.25],
            cancelled: false,
        });
        assert!(rec.is_recording());
        let wav = rec.stop(None).expect("wav");
        assert!(!rec.is_recording());
        assert_eq!(&wav[0..4], b"RIFF");

        rec.start(MockCapture {
            samples: vec![],
            cancelled: false,
        });
        assert_eq!(rec.stop(None).unwrap_err(), "empty");

        rec.start(MockCapture {
            samples: vec![0.1],
            cancelled: false,
        });
        rec.cancel();
        assert!(!rec.is_recording());
    }
}
