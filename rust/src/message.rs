// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The stored messages: the audio files of the messages folder, decoded whole into mono 48 kHz.
//!
//! Why a separate file: the codecs are one job. The decode is the Cart Library's (Cart-Library.WBSps.ca rust/src/
//! decode.rs), here again because a Tap plugin may not depend on another (host/tests/modular.rs); a page plays from
//! memory, so the engine never waits for the disk.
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
const EXTS: [&str; 10] = ["wav", "wave", "aif", "aiff", "flac", "mp3", "m4a", "aac", "ogg", "oga"];

/// Gives the messages folder. Why: the list and the decode read the same folder.
pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("WBS_PAGING_DIR") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    home.join("Music").join("Paging")
}

/// Gives the names of the messages (their file names), sorted. Why: GET lists them for the faces' pickers.
pub fn list() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()).is_some_and(|x| EXTS.contains(&x.to_ascii_lowercase().as_str())))
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .collect();
    v.sort();
    v
}

/// Decodes message `name` (a file name in the folder, no path) to mono at `rate`. Why: a page plays it from memory.
pub fn load(name: &str, rate: u32) -> Result<Vec<f32>, String> {
    if name.contains('/') || name.contains('\\') || name.starts_with('.') {
        return Err(format!("message '{name}': a file name in the messages folder"));
    }
    decode(&dir().join(name), rate)
}

/// Decodes a whole file into mono f32 at `rate` (the channels averaged). Why: `load`.
pub fn decode(path: &Path, rate: u32) -> Result<Vec<f32>, String> {
    let f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(f), Default::default());
    let mut hint = Hint::new();
    if let Some(x) = path.extension().and_then(|x| x.to_str()) {
        hint.with_extension(x);
    }
    let mut fmt = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default())
        .map_err(|e| format!("{}: {e}", path.display()))?
        .format;
    let track = fmt.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or("no audio track")?;
    let id = track.id;
    let mut dec = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut src_rate = track.codec_params.sample_rate.unwrap_or(rate);
    let mut out: Vec<f32> = Vec::new();
    let mut buf: Option<SampleBuffer<f32>> = None;
    loop {
        let pkt = match fmt.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        if pkt.track_id() != id {
            continue;
        }
        let audio = match dec.decode(&pkt) {
            Ok(a) => a,
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let spec = *audio.spec();
        src_rate = spec.rate;
        let ch = spec.channels.count().max(1);
        let b = buf.get_or_insert_with(|| SampleBuffer::new(audio.capacity() as u64, spec));
        if b.capacity() < audio.capacity() * ch {
            *b = SampleBuffer::new(audio.capacity() as u64, spec);
        }
        b.copy_interleaved_ref(audio);
        out.extend(b.samples().chunks(ch).map(|fr| fr.iter().sum::<f32>() / ch as f32));
    }
    Ok(if src_rate == rate { out } else { resample(&out, src_rate, rate) })
}

/// Changes the rate of mono from `from` to `to`, linear. Why: messages recorded at 44.1 kHz play at 48 kHz.
fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if x.is_empty() {
        return Vec::new();
    }
    let m = (x.len() as u64 * to as u64 / from.max(1) as u64) as usize;
    let step = from as f64 / to as f64;
    (0..m)
        .map(|k| {
            let t = k as f64 * step;
            let i = (t as usize).min(x.len() - 1);
            let j = (i + 1).min(x.len() - 1);
            let f = (t - i as f64) as f32;
            x[i] * (1.0 - f) + x[j] * f
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn resamples_to_length_and_refuses_paths() {
        assert_eq!(super::resample(&vec![0.0f32; 44_100], 44_100, 48_000).len(), 48_000);
        assert!(super::load("../x.wav", 48_000).is_err());
    }
}
