//! Zero-dependency pure-Rust 16 kHz mono 16-bit PCM WAV microphone recorder and encoder
//! matching `packages/schema/src/voice.ts` (`MaxAudioBytes = 9_600_044`, 5 minutes max).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Canonical capture sample rate expected by `/api/voice/transcribe` (16 kHz mono PCM16).
pub const SAMPLE_RATE_HZ: u32 = 16_000;

/// Maximum WAV payload size in bytes (5 minutes of 16 kHz mono 16-bit PCM + 44-byte WAV header).
pub const MAX_AUDIO_BYTES: usize = 9_600_044;

/// Maximum number of 16-bit PCM samples that fit within [`MAX_AUDIO_BYTES`].
pub const MAX_PCM_SAMPLES: usize = (MAX_AUDIO_BYTES - 44) / 2;

/// Lifecycle state for push-to-talk / click-to-record voice dictation in the composer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum VoiceCaptureState {
    #[default]
    Idle,
    Recording {
        started_epoch_ms: u64,
    },
    Transcribing,
    Error(String),
}

/// Active background microphone recording handle.
/// Dropping the handle automatically signals capture shutdown and releases the audio device.
pub struct VoiceRecorderHandle {
    stop: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<Result<Vec<i16>, String>>>,
}

impl Drop for VoiceRecorderHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Starts capturing 16 kHz mono 16-bit PCM audio from the default system microphone.
pub fn start_recording() -> Result<VoiceRecorderHandle, String> {
    #[cfg(windows)]
    {
        winmm::start_recording()
    }
    #[cfg(not(windows))]
    {
        Err("Native microphone capture is currently supported on Windows (winmm).".to_owned())
    }
}

/// Stops an active recording handle, clamps to [`MAX_PCM_SAMPLES`], encodes a RIFF/WAVE
/// PCM16 payload, and returns `(wav_base64, sample_count)`.
pub fn stop_and_encode_wav_base64(
    mut handle: VoiceRecorderHandle,
) -> Result<(String, usize), String> {
    handle.stop.store(true, Ordering::SeqCst);
    let join = handle
        .join
        .take()
        .ok_or_else(|| "Voice recording handle was already stopped.".to_owned())?;
    let mut samples = join
        .join()
        .map_err(|_| "Voice capture thread panicked.".to_owned())??;
    if samples.is_empty() {
        return Err("No audio captured from microphone.".to_owned());
    }
    if samples.len() > MAX_PCM_SAMPLES {
        samples.truncate(MAX_PCM_SAMPLES);
    }
    let sample_count = samples.len();
    let wav = encode_pcm16_wav(&samples, SAMPLE_RATE_HZ);
    let b64 = encode_base64(&wav);
    Ok((b64, sample_count))
}

/// Encodes mono 16-bit little-endian PCM samples into a canonical 44-byte RIFF/WAVE buffer.
/// Input is clamped to [`MAX_PCM_SAMPLES`] so output never exceeds [`MAX_AUDIO_BYTES`].
pub fn encode_pcm16_wav(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let clamped = &samples[..samples.len().min(MAX_PCM_SAMPLES)];
    let data_bytes = (clamped.len() * 2) as u32;
    let chunk_size = 36u32.saturating_add(data_bytes);
    let byte_rate = sample_rate.saturating_mul(2);

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&chunk_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // Mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // Block align (1 channel * 16 bits / 8)
    out.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &sample in clamped {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

/// Encodes raw bytes using standard RFC 4648 Base64 with `=` padding.
pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let (chunks, rem) = bytes.as_chunks::<3>();
    for &[a, b, c] in chunks {
        let n = (u32::from(a) << 16) | (u32::from(b) << 8) | u32::from(c);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(n & 0x3f) as usize] as char);
    }
    match rem {
        [a] => {
            let n = u32::from(*a) << 16;
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push('=');
            out.push('=');
        }
        [a, b] => {
            let n = (u32::from(*a) << 16) | (u32::from(*b) << 8);
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

/// Formats elapsed recording duration as `M:SS` (e.g. `"0:04"`, `"1:23"`).
pub fn format_recording_elapsed(started_epoch_ms: u64, now_epoch_ms: u64) -> String {
    let total_secs = now_epoch_ms.saturating_sub(started_epoch_ms) / 1_000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}

#[cfg(windows)]
mod winmm {
    use super::{MAX_PCM_SAMPLES, SAMPLE_RATE_HZ, VoiceRecorderHandle};
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;

    type HWaveIn = *mut c_void;
    type MmResult = u32;

    const WAVE_MAPPER: u32 = u32::MAX;
    const WAVE_FORMAT_PCM: u16 = 1;
    const CALLBACK_NULL: u32 = 0;
    const MMSYSERR_NOERROR: MmResult = 0;
    const WHDR_DONE: u32 = 0x0000_0001;
    const BUFFER_COUNT: usize = 2;
    const CHUNK_SAMPLES: usize = 1_600; // 100 ms at 16 kHz mono

    #[repr(C)]
    struct WaveFormatEx {
        w_format_tag: u16,
        n_channels: u16,
        n_samples_per_sec: u32,
        n_avg_bytes_per_sec: u32,
        n_block_align: u16,
        w_bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        lp_data: *mut u8,
        dw_buffer_length: u32,
        dw_bytes_recorded: u32,
        dw_user: usize,
        dw_flags: u32,
        dw_loops: u32,
        lp_next: *mut WaveHdr,
        reserved: usize,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveInOpen(
            phwi: *mut HWaveIn,
            u_device_id: u32,
            pwfx: *const WaveFormatEx,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> MmResult;
        fn waveInPrepareHeader(hwi: HWaveIn, pwh: *mut WaveHdr, cbwh: u32) -> MmResult;
        fn waveInUnprepareHeader(hwi: HWaveIn, pwh: *mut WaveHdr, cbwh: u32) -> MmResult;
        fn waveInAddBuffer(hwi: HWaveIn, pwh: *mut WaveHdr, cbwh: u32) -> MmResult;
        fn waveInStart(hwi: HWaveIn) -> MmResult;
        fn waveInStop(hwi: HWaveIn) -> MmResult;
        fn waveInReset(hwi: HWaveIn) -> MmResult;
        fn waveInClose(hwi: HWaveIn) -> MmResult;
    }

    struct ActiveWaveIn {
        hwi: HWaveIn,
        headers: Vec<*mut WaveHdr>,
        buffers: Vec<*mut [i16; CHUNK_SAMPLES]>,
        prepared_count: usize,
        started: bool,
        reset: bool,
    }

    impl ActiveWaveIn {
        fn stop_and_reset(&mut self) {
            if self.started {
                // SAFETY: `self.hwi` is an open waveIn device handle owned by this thread.
                unsafe {
                    let _ = waveInStop(self.hwi);
                }
                self.started = false;
            }
            if !self.reset {
                // SAFETY: `waveInReset` marks all queued buffers WHDR_DONE and returns them.
                unsafe {
                    let _ = waveInReset(self.hwi);
                }
                self.reset = true;
            }
        }
    }

    impl Drop for ActiveWaveIn {
        fn drop(&mut self) {
            self.stop_and_reset();
            let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
            for &hdr in self.headers.iter().take(self.prepared_count) {
                // SAFETY: `hdr` was prepared and all queued buffers were reset above.
                unsafe {
                    let _ = waveInUnprepareHeader(self.hwi, hdr, hdr_size);
                }
            }
            // SAFETY: all headers are unprepared; close the device before freeing memory.
            unsafe {
                let _ = waveInClose(self.hwi);
            }
            for hdr in self.headers.drain(..) {
                // SAFETY: allocated with `Box::into_raw` and no longer referenced by winmm.
                unsafe {
                    drop(Box::from_raw(hdr));
                }
            }
            for buf in self.buffers.drain(..) {
                // SAFETY: allocated with `Box::into_raw` and no longer referenced by winmm.
                unsafe {
                    drop(Box::from_raw(buf));
                }
            }
        }
    }

    unsafe fn drain_buffer(
        hdr: *mut WaveHdr,
        buf: *mut [i16; CHUNK_SAMPLES],
        captured: &mut Vec<i16>,
    ) -> bool {
        // SAFETY: `hdr` and `buf` are valid heap allocations owned by this capture thread.
        let flags = unsafe { ptr::read_volatile(&raw const (*hdr).dw_flags) };
        if (flags & WHDR_DONE) == 0 {
            return false;
        }
        let bytes_recorded =
            unsafe { ptr::read_volatile(&raw const (*hdr).dw_bytes_recorded) } as usize;
        let sample_count = (bytes_recorded / 2).min(CHUNK_SAMPLES);
        let remaining = MAX_PCM_SAMPLES.saturating_sub(captured.len());
        let to_copy = sample_count.min(remaining);
        if to_copy > 0 {
            let slice = unsafe { std::slice::from_raw_parts(buf.cast::<i16>(), to_copy) };
            captured.extend_from_slice(slice);
        }
        unsafe {
            (*hdr).dw_bytes_recorded = 0;
            (*hdr).dw_flags &= !WHDR_DONE;
        }
        true
    }

    pub fn start_recording() -> Result<VoiceRecorderHandle, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();

        let join = std::thread::Builder::new()
            .name("redcode-voice-capture".to_owned())
            .spawn(move || capture_loop(stop_thread, ready_tx))
            .map_err(|err| format!("Failed to start voice capture thread: {err}"))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(VoiceRecorderHandle {
                stop,
                join: Some(join),
            }),
            Ok(Err(msg)) => {
                let _ = join.join();
                Err(msg)
            }
            Err(_) => {
                let _ = join.join();
                Err("Voice capture thread exited before microphone initialized.".to_owned())
            }
        }
    }

    fn capture_loop(
        stop: Arc<AtomicBool>,
        ready_tx: mpsc::Sender<Result<(), String>>,
    ) -> Result<Vec<i16>, String> {
        let format = WaveFormatEx {
            w_format_tag: WAVE_FORMAT_PCM,
            n_channels: 1,
            n_samples_per_sec: SAMPLE_RATE_HZ,
            n_avg_bytes_per_sec: SAMPLE_RATE_HZ * 2,
            n_block_align: 2,
            w_bits_per_sample: 16,
            cb_size: 0,
        };

        let mut hwi: HWaveIn = ptr::null_mut();
        // SAFETY: `format` is a valid PCM16 mono 16 kHz `WAVEFORMATEX`; `hwi` receives the handle.
        let open_res = unsafe {
            waveInOpen(
                &raw mut hwi,
                WAVE_MAPPER,
                &raw const format,
                0,
                0,
                CALLBACK_NULL,
            )
        };
        if open_res != MMSYSERR_NOERROR || hwi.is_null() {
            let msg = format!("Could not open default microphone (winmm error {open_res}).");
            let _ = ready_tx.send(Err(msg.clone()));
            return Err(msg);
        }

        let mut buffers = Vec::with_capacity(BUFFER_COUNT);
        let mut headers = Vec::with_capacity(BUFFER_COUNT);
        for _ in 0..BUFFER_COUNT {
            let buf_ptr = Box::into_raw(Box::new([0i16; CHUNK_SAMPLES]));
            let hdr_ptr = Box::into_raw(Box::new(WaveHdr {
                lp_data: buf_ptr.cast::<u8>(),
                dw_buffer_length: (CHUNK_SAMPLES * 2) as u32,
                dw_bytes_recorded: 0,
                dw_user: 0,
                dw_flags: 0,
                dw_loops: 0,
                lp_next: ptr::null_mut(),
                reserved: 0,
            }));
            buffers.push(buf_ptr);
            headers.push(hdr_ptr);
        }

        let mut session = ActiveWaveIn {
            hwi,
            headers,
            buffers,
            prepared_count: 0,
            started: false,
            reset: false,
        };

        let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
        for &hdr in &session.headers {
            // SAFETY: `hdr` points to a heap-allocated `WaveHdr` referencing a live buffer.
            let prep_res = unsafe { waveInPrepareHeader(session.hwi, hdr, hdr_size) };
            if prep_res != MMSYSERR_NOERROR {
                let msg = format!("Failed to prepare microphone buffer (winmm error {prep_res}).");
                let _ = ready_tx.send(Err(msg.clone()));
                return Err(msg);
            }
            session.prepared_count += 1;

            // SAFETY: `hdr` is prepared and ready to be queued with winmm.
            let add_res = unsafe { waveInAddBuffer(session.hwi, hdr, hdr_size) };
            if add_res != MMSYSERR_NOERROR {
                let msg = format!("Failed to queue microphone buffer (winmm error {add_res}).");
                let _ = ready_tx.send(Err(msg.clone()));
                return Err(msg);
            }
        }

        // SAFETY: `session.hwi` is open with prepared buffers queued.
        let start_res = unsafe { waveInStart(session.hwi) };
        if start_res != MMSYSERR_NOERROR {
            let msg = format!("Failed to start microphone capture (winmm error {start_res}).");
            let _ = ready_tx.send(Err(msg.clone()));
            return Err(msg);
        }
        session.started = true;
        let _ = ready_tx.send(Ok(()));

        let mut captured: Vec<i16> = Vec::with_capacity(SAMPLE_RATE_HZ as usize * 8);
        while !stop.load(Ordering::Acquire) && captured.len() < MAX_PCM_SAMPLES {
            let mut progressed = false;
            for (&hdr, &buf) in session.headers.iter().zip(session.buffers.iter()) {
                // SAFETY: `hdr` and `buf` remain valid until `session` is dropped below.
                if unsafe { drain_buffer(hdr, buf, &mut captured) } {
                    progressed = true;
                    if !stop.load(Ordering::Acquire) && captured.len() < MAX_PCM_SAMPLES {
                        // SAFETY: `hdr` is prepared and was just returned by winmm.
                        let add_res = unsafe { waveInAddBuffer(session.hwi, hdr, hdr_size) };
                        if add_res != MMSYSERR_NOERROR {
                            stop.store(true, Ordering::Release);
                            break;
                        }
                    }
                }
            }
            if !progressed {
                std::thread::sleep(Duration::from_millis(15));
            }
        }

        session.stop_and_reset();
        for (&hdr, &buf) in session.headers.iter().zip(session.buffers.iter()) {
            // SAFETY: `waveInReset` returned all in-flight buffers; drain any final partial audio.
            let _ = unsafe { drain_buffer(hdr, buf, &mut captured) };
        }
        drop(session);
        Ok(captured)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_pcm16_wav_header_and_samples() {
        let samples = [0i16, 1_234, -1_234, i16::MAX, i16::MIN];
        let wav = encode_pcm16_wav(&samples, SAMPLE_RATE_HZ);

        assert_eq!(wav.len(), 44 + samples.len() * 2);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().expect("riff size")),
            (wav.len() - 8) as u32
        );
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(
            u32::from_le_bytes(wav[16..20].try_into().expect("fmt size")),
            16
        );
        assert_eq!(
            u16::from_le_bytes(wav[20..22].try_into().expect("audio format")),
            1
        );
        assert_eq!(
            u16::from_le_bytes(wav[22..24].try_into().expect("channels")),
            1
        );
        assert_eq!(
            u32::from_le_bytes(wav[24..28].try_into().expect("sample rate")),
            16_000
        );
        assert_eq!(
            u32::from_le_bytes(wav[28..32].try_into().expect("byte rate")),
            32_000
        );
        assert_eq!(
            u16::from_le_bytes(wav[32..34].try_into().expect("block align")),
            2
        );
        assert_eq!(
            u16::from_le_bytes(wav[34..36].try_into().expect("bits per sample")),
            16
        );
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(
            u32::from_le_bytes(wav[40..44].try_into().expect("data size")),
            (samples.len() * 2) as u32
        );

        for (idx, &expected) in samples.iter().enumerate() {
            let offset = 44 + idx * 2;
            let actual = i16::from_le_bytes(wav[offset..offset + 2].try_into().expect("sample"));
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn encodes_base64_rfc4648_vectors() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foob"), "Zm9vYg==");
        assert_eq!(encode_base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(encode_base64(&[0x00, 0xff, 0x80]), "AP+A");
    }

    #[test]
    fn clamps_wav_and_base64_to_max_audio_bytes() {
        assert_eq!(MAX_PCM_SAMPLES, 4_800_000);
        let oversized = vec![0i16; MAX_PCM_SAMPLES + 128];
        let wav = encode_pcm16_wav(&oversized, SAMPLE_RATE_HZ);
        assert_eq!(wav.len(), MAX_AUDIO_BYTES);
        assert_eq!(encode_base64(&wav).len(), 12_800_060);
    }

    #[test]
    fn formats_recording_elapsed_durations() {
        assert_eq!(format_recording_elapsed(1_000, 1_000), "0:00");
        assert_eq!(format_recording_elapsed(1_000, 5_500), "0:04");
        assert_eq!(format_recording_elapsed(0, 59_999), "0:59");
        assert_eq!(format_recording_elapsed(0, 60_000), "1:00");
        assert_eq!(format_recording_elapsed(0, 83_000), "1:23");
        assert_eq!(format_recording_elapsed(5_000, 1_000), "0:00");
    }

    #[test]
    fn stop_and_encode_validates_empty_and_encodes_captured_samples() {
        let empty_handle = VoiceRecorderHandle {
            stop: Arc::new(AtomicBool::new(false)),
            join: Some(std::thread::spawn(|| Ok(Vec::new()))),
        };
        let err = stop_and_encode_wav_base64(empty_handle).expect_err("empty audio must error");
        assert!(err.contains("No audio captured"));

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let handle = VoiceRecorderHandle {
            stop,
            join: Some(std::thread::spawn(move || {
                while !stop_flag.load(Ordering::Acquire) {
                    std::thread::yield_now();
                }
                Ok(vec![100i16, -100, 200, -200])
            })),
        };
        let (b64, count) = stop_and_encode_wav_base64(handle).expect("encode synthetic audio");
        assert_eq!(count, 4);
        assert!(b64.starts_with("UklGR")); // "RIFF" header in Base64
    }
}
