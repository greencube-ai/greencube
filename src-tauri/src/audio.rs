//! Audio decoding for the multimodal engine's ears: any common audio file
//! (wav, mp3, m4a/aac voice memos, ogg) -> mono f32 PCM at the sample rate the
//! model's audio encoder expects (Gemma/mtmd: typically 16 kHz). Pure Rust via
//! symphonia — no system codecs, no ffmpeg, nothing for users to install.

use anyhow::{anyhow, Context, Result};
use symphonia::core::audio::{AudioBufferRef, Signal};
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Hard cap on decoded audio length (in samples at the TARGET rate) so a huge
/// file can't balloon memory: 10 minutes at 16 kHz ≈ 9.6M f32 ≈ 38 MB.
/// Long lectures get transcribed in chunks at a higher layer, never refused.
pub const MAX_AUDIO_SECONDS: usize = 600;

/// Decode arbitrary audio bytes to mono f32 PCM at `target_rate` Hz.
/// Downmixes multi-channel by averaging; resamples linearly (fine for speech
/// transcription — the encoder was trained on far worse phone audio).
pub fn decode_to_pcm(bytes: &[u8], target_rate: u32) -> Result<Vec<f32>> {
    if bytes.is_empty() {
        return Err(anyhow!("empty audio data"));
    }

    let cursor = std::io::Cursor::new(bytes.to_vec());
    let stream = MediaSourceStream::new(Box::new(cursor), Default::default());

    let probed = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .context("Unrecognized audio format")?;
    let mut format = probed.format;

    let track = format
        .default_track()
        .ok_or_else(|| anyhow!("No audio track found"))?;
    let track_id = track.id;
    let src_rate = track
        .codec_params
        .sample_rate
        .ok_or_else(|| anyhow!("Unknown sample rate"))?;

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .context("Unsupported audio codec")?;

    // Decode everything to mono f32 at the SOURCE rate first.
    let max_src_samples = MAX_AUDIO_SECONDS.saturating_mul(src_rate as usize);
    let mut mono: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(symphonia::core::errors::Error::IoError(e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break; // normal end of stream
            }
            Err(symphonia::core::errors::Error::ResetRequired) => break,
            Err(e) => return Err(anyhow!("Audio read error: {e}")),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // A corrupt packet mid-file shouldn't kill the transcript.
            Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
            Err(e) => return Err(anyhow!("Audio decode error: {e}")),
        };
        append_mono(&decoded, &mut mono);
        if mono.len() >= max_src_samples {
            mono.truncate(max_src_samples);
            break;
        }
    }

    if mono.is_empty() {
        return Err(anyhow!("Audio contained no decodable samples"));
    }

    Ok(resample_linear(&mono, src_rate, target_rate))
}

/// Downmix one decoded buffer to mono and append. Every symphonia sample
/// format is converted through f32.
fn append_mono(decoded: &AudioBufferRef<'_>, out: &mut Vec<f32>) {
    use symphonia::core::audio::AudioBuffer;
    use symphonia::core::conv::IntoSample;

    fn mix<S>(buf: &AudioBuffer<S>, out: &mut Vec<f32>)
    where
        S: symphonia::core::sample::Sample + IntoSample<f32> + Copy,
    {
        let channels = buf.spec().channels.count().max(1);
        let frames = buf.frames();
        for frame in 0..frames {
            let mut acc = 0.0f32;
            for ch in 0..channels {
                let s: f32 = buf.chan(ch)[frame].into_sample();
                acc += s;
            }
            out.push(acc / channels as f32);
        }
    }

    match decoded {
        AudioBufferRef::U8(b) => mix(b, out),
        AudioBufferRef::U16(b) => mix(b, out),
        AudioBufferRef::U24(b) => mix(b, out),
        AudioBufferRef::U32(b) => mix(b, out),
        AudioBufferRef::S8(b) => mix(b, out),
        AudioBufferRef::S16(b) => mix(b, out),
        AudioBufferRef::S24(b) => mix(b, out),
        AudioBufferRef::S32(b) => mix(b, out),
        AudioBufferRef::F32(b) => mix(b, out),
        AudioBufferRef::F64(b) => mix(b, out),
    }
}

/// Linear-interpolation resampler. Speech-transcription grade: simple, fast,
/// allocation-light, and unable to panic (all indexing clamped).
fn resample_linear(input: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if src_rate == dst_rate || input.is_empty() {
        return input.to_vec();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((input.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len.max(1));
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos as usize;
        let frac = (pos - idx as f64) as f32;
        let a = input[idx.min(input.len() - 1)];
        let b = input[(idx + 1).min(input.len() - 1)];
        out.push(a + (b - a) * frac);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal valid 16-bit PCM WAV in memory.
    fn wav_bytes(rate: u32, samples: &[i16]) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data_len).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes()); // PCM
        w.extend_from_slice(&1u16.to_le_bytes()); // mono
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            w.extend_from_slice(&s.to_le_bytes());
        }
        w
    }

    #[test]
    fn decodes_and_resamples_wav() {
        // 1 second of 440 Hz sine at 44100 -> expect ~16000 samples out.
        let rate = 44100u32;
        let samples: Vec<i16> = (0..rate)
            .map(|i| {
                let t = i as f32 / rate as f32;
                ((t * 440.0 * std::f32::consts::TAU).sin() * 20000.0) as i16
            })
            .collect();
        let wav = wav_bytes(rate, &samples);

        let pcm = decode_to_pcm(&wav, 16000).expect("decode");
        assert!(
            (15900..=16100).contains(&pcm.len()),
            "expected ~16000 samples, got {}",
            pcm.len()
        );
        // Signal survived: sine peaks near ±0.6 after int16 scaling.
        let peak = pcm.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.4 && peak <= 1.0, "peak {peak}");
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode_to_pcm(b"not audio at all", 16000).is_err());
        assert!(decode_to_pcm(b"", 16000).is_err());
    }

    #[test]
    fn caps_length() {
        // 700s of silence at 8kHz gets capped to MAX_AUDIO_SECONDS.
        let rate = 8000u32;
        let samples = vec![0i16; rate as usize * 700];
        let wav = wav_bytes(rate, &samples);
        let pcm = decode_to_pcm(&wav, 16000).expect("decode");
        assert!(pcm.len() <= MAX_AUDIO_SECONDS * 16000 + 16000);
    }
}
