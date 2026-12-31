// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The stored messages: the audio files of the messages folder, decoded whole into mono 48 kilohertz.
//!
//! Why a separate file: the codecs are one job. The decode is the Cart Library's (Cart-Library.WBSps.ca rust/src/
//! decode.rs), here again because a Tap plugin may not depend on another (host/tests/modular.rs); a page plays from
//! memory, so the engine never waits for the disk. wbs-wave reads the WAVE files that symphonia cannot: RF64 and BW64 (more
//! than 4 gigabytes) and more than 26 channels.
//!
//! The folder: WBS_PAGING_DIR, else ~/Music/Paging.

use std::fs::File;
use std::path::{Path, PathBuf};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// The file extensions of a message. Why: the list skips other files.
const EXTENSIONS: [&str; 10] = ["wav", "wave", "aif", "aiff", "flac", "mp3", "m4a", "aac", "ogg", "oga"];

/// Gives the messages folder. Why: the list and the decode read the same folder.
pub fn messages_folder() -> PathBuf {
    if let Some(folder) = std::env::var_os("WBS_PAGING_DIR") {
        return PathBuf::from(folder);
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    home.join("Music").join("Paging")
}

/// Gives the names of the messages (their file names), sorted. Why: GET lists them for the faces' pickers.
pub fn list() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(messages_folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().and_then(|extension| extension.to_str()).is_some_and(|extension| EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())))
        .filter_map(|entry| entry.file_name().to_str().map(String::from))
        .collect();
    names.sort();
    names
}

/// Decodes message `name` (a file name in the folder, no path) to mono at `rate`. Why: a page plays it from memory.
pub fn load(name: &str, rate: u32) -> Result<Vec<f32>, String> {
    if name.contains('/') || name.contains('\\') || name.contains(':') || name.starts_with('.') {
        return Err(format!("message '{name}': a file name in the messages folder"));
    }
    decode(&messages_folder().join(name), rate)
}

/// Decodes a whole file into mono f32 at `rate` (the channels averaged). Why: `load`.
pub fn decode(path: &Path, rate: u32) -> Result<Vec<f32>, String> {
    if let Some(wave) = wbs_wave::open_file(path)? {
        return decode_wave(wave, path, rate);
    }
    let file = File::open(path).map_err(|open_error| format!("{}: {open_error}", path.display()))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .format(&hint, stream, &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default())
        .map_err(|probe_error| format!("{}: {probe_error}", path.display()))?
        .format;
    let track = format.tracks().iter().find(|track| track.codec_params.codec != CODEC_TYPE_NULL).ok_or("no audio track")?;
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(|codec_error| format!("{}: {codec_error}", path.display()))?;
    let mut source_rate = track.codec_params.sample_rate.unwrap_or(rate);
    let mut mono: Vec<f32> = Vec::new();
    let mut buffer: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(Error::IoError(read_error)) if read_error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(other) => return Err(format!("{}: {other}", path.display())),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(audio) => audio,
            Err(Error::DecodeError(_)) => continue,
            Err(other) => return Err(format!("{}: {other}", path.display())),
        };
        let specification = *audio.spec();
        source_rate = specification.rate;
        let channels = specification.channels.count().max(1);
        let samples = buffer.get_or_insert_with(|| SampleBuffer::new(audio.capacity() as u64, specification));
        if samples.capacity() < audio.capacity() * channels {
            *samples = SampleBuffer::new(audio.capacity() as u64, specification);
        }
        samples.copy_interleaved_ref(audio);
        add_mono(&mut mono, samples.samples(), channels);
    }
    check_rate(source_rate, path)?;
    Ok(if source_rate == rate { mono } else { resample(&mono, source_rate, rate) })
}

/// Adds the average of the channels of `samples` to `mono`.
fn add_mono(mono: &mut Vec<f32>, samples: &[f32], channels: usize) {
    mono.extend(samples.chunks(channels).map(|frame| frame.iter().sum::<f32>() / channels as f32));
}

/// Decodes a WAVE file that symphonia cannot read.
fn decode_wave<Source: std::io::Read>(mut wave: wbs_wave::Wave<Source>, path: &Path, rate: u32) -> Result<Vec<f32>, String> {
    let (channels, source_rate) = (wave.channel_count(), wave.sample_rate());
    check_rate(source_rate, path)?;
    let mut mono: Vec<f32> = Vec::new();
    loop {
        let samples = wave.read().map_err(|error| format!("{}: {error}", path.display()))?;
        if samples.is_empty() {
            return Ok(if source_rate == rate { mono } else { resample(&mono, source_rate, rate) });
        }
        add_mono(&mut mono, samples, channels);
    }
}

/// The sample rates of a file that is played, in hertz.
///
/// Why: a file is made longer by the ratio of the rates, in memory. a header that says 1 hertz makes a file of some megabytes
/// 48000 times as long, and that ends the whole Tap.
const RATES: std::ops::RangeInclusive<u32> = 4_000..=768_000;

/// Gives an error for a file whose sample rate is not played. Why: see `RATES`.
fn check_rate(source_rate: u32, path: &Path) -> Result<(), String> {
    if RATES.contains(&source_rate) { Ok(()) } else { Err(format!("{}: a sample rate of {source_rate} Hz is not played", path.display())) }
}

/// Changes the rate of mono from `from` to `to`, linear. Why: messages recorded at 44.1 kilohertz play at 48 kilohertz.
fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    let output_length = (samples.len() as u64 * to as u64 / from.max(1) as u64) as usize;
    let step = from as f64 / to as f64;
    (0..output_length)
        .map(|index| {
            let position = index as f64 * step;
            let before = (position as usize).min(samples.len() - 1);
            let after = (before + 1).min(samples.len() - 1);
            let fraction = (position - before as f64) as f32;
            samples[before] * (1.0 - fraction) + samples[after] * fraction
        })
        .collect()
}

#[cfg(test)]
mod tests {
    /// A file that says it has a rate no audio has is refused before it is made longer.
    #[test]
    fn a_file_with_no_real_rate_is_refused() {
        let wav = |form: &[u8; 4], rate: u32| {
            let (samples, mut bytes) = ([0u8; 9_600], Vec::new());
            for part in [&form[..], &(36 + samples.len() as u32).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &rate.to_le_bytes(), &(rate.saturating_mul(2)).to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &(samples.len() as u32).to_le_bytes(), &samples] {
                bytes.extend_from_slice(part);
            }
            let path = std::env::temp_dir().join(format!("wbs-decode-rate-pages-{}-{rate}.wav", std::process::id()));
            std::fs::write(&path, bytes).unwrap();
            let decoded = super::decode(&path, 48_000);
            let _ = std::fs::remove_file(&path);
            decoded
        };
        // RF64 is the form of a long recording, which another reader reads.
        for form in [b"RIFF", b"RF64"] {
            assert!(wav(form, 44_100).is_ok());
            for rate in [1, 100, 3_999] {
                assert!(wav(form, rate).is_err_and(|error| error.contains("sample rate")), "{rate}");
            }
        }
    }

    #[test]
    fn resamples_to_length_and_refuses_paths() {
        assert_eq!(super::resample(&vec![0.0f32; 44_100], 44_100, 48_000).len(), 48_000);
        assert!(super::load("../x.wav", 48_000).is_err());
    }

    #[test]
    fn an_rf64_message_plays() {
        let path = std::env::temp_dir().join(format!("wbs-paging-long-{}.wav", std::process::id()));
        let mut file = b"RF64\xff\xff\xff\xffWAVEds64\x1c\0\0\0".to_vec();
        [80u64, 8, 2].iter().for_each(|number| file.extend(number.to_le_bytes()));
        file.extend(b"\0\0\0\0fmt \x10\0\0\0\x01\0\x02\0\x80\xBB\0\0\0\xEE\x02\0\x04\0\x10\0data\xff\xff\xff\xff");
        file.extend(b"\0\x40\0\x20\0\xC0\0\xE0");
        std::fs::write(&path, file).unwrap();
        assert_eq!(super::decode(&path, 48_000).unwrap(), [0.375, -0.375]);
        let _ = std::fs::remove_file(&path);
    }
}
