#![allow(clippy::unwrap_used)]
//! Reading WAV, AIFF and FLAC, playing at another rate, and importing into a project.

use std::f64::consts::TAU;
use std::path::Path;
use std::sync::Arc;

use sound_core::Assets;
use sound_media::{
    Audio, AudioAsset, Container, Encoding, MediaError, Resampler, SCRATCH_FRAMES, SampleLoop,
    varispeed,
};

/// A WAV file of these frames, through `hound`, which is not the code under test.
fn wav(
    path: &Path,
    rate: u32,
    channels: u16,
    spec: (u16, hound::SampleFormat),
    frames: &[[f64; 2]],
) {
    let (bits, format) = spec;
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: bits,
        sample_format: format,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for frame in frames {
        for sample in &frame[..usize::from(channels)] {
            match format {
                hound::SampleFormat::Float => writer.write_sample(*sample as f32).unwrap(),
                hound::SampleFormat::Int => {
                    let scale = f64::from(1_u32 << (bits - 1));
                    let value = (sample * scale).round().clamp(-scale, scale - 1.0) as i32;
                    writer.write_sample(value).unwrap();
                }
            }
        }
    }
    writer.finalize().unwrap();
}

/// An AIFF or AIFF-C file of big-endian 16-bit, 24-bit, little-endian 16-bit (`sowt`) or
/// 32-bit float samples, written by hand from the specification.
fn aiff(path: &Path, rate: u32, kind: &[u8; 4], bits: u16, frames: &[[f64; 2]]) {
    let compressed = kind != b"NONE";
    let mut samples = Vec::new();
    for frame in frames {
        for sample in frame {
            match (kind, bits) {
                (b"fl32", _) => samples.extend((*sample as f32).to_be_bytes()),
                (b"sowt", 16) => samples.extend(((sample * 32768.0).round() as i16).to_le_bytes()),
                (_, 16) => samples.extend(((sample * 32768.0).round() as i16).to_be_bytes()),
                (_, 24) => {
                    let value = ((sample * 8_388_608.0).round() as i32).to_be_bytes();
                    samples.extend(&value[1..]);
                }
                _ => unreachable!(),
            }
        }
    }
    let mut common = Vec::new();
    common.extend(2_u16.to_be_bytes());
    common.extend((frames.len() as u32).to_be_bytes());
    common.extend(bits.to_be_bytes());
    // The rate as an 80-bit extended float: exponent, then the mantissa with its leading one.
    let exponent = 63 - u64::from(rate).leading_zeros();
    common.extend((16_383 + exponent as u16).to_be_bytes());
    common.extend((u64::from(rate) << (63 - exponent)).to_be_bytes());
    if compressed {
        common.extend(kind);
        common.extend([0, 0]);
    }
    let mut body = Vec::new();
    body.extend(if compressed { b"AIFC" } else { b"AIFF" });
    body.extend(b"COMM");
    body.extend((common.len() as u32).to_be_bytes());
    body.extend(&common);
    body.extend(b"SSND");
    body.extend((samples.len() as u32 + 8).to_be_bytes());
    body.extend([0; 8]);
    body.extend(&samples);
    let mut file = b"FORM".to_vec();
    file.extend((body.len() as u32).to_be_bytes());
    file.extend(body);
    std::fs::write(path, file).unwrap();
}

/// A few frames that reach both ends of the range and differ between the channels.
fn frames() -> Vec<[f64; 2]> {
    vec![
        [0.0, 0.5],
        [0.25, -0.25],
        [-0.5, 0.75],
        [0.999, -1.0],
        [-1.0, 0.125],
    ]
}

fn read_all(path: &Path) -> (Audio, Vec<[f32; 2]>) {
    let audio = Audio::parse(std::fs::read(path).unwrap()).unwrap();
    let mut out = vec![[9.0; 2]; audio.frames() as usize];
    audio.read(0, &mut out);
    (audio, out)
}

fn assert_close(read: &[[f32; 2]], expected: &[[f64; 2]], within: f64, what: &str) {
    assert_eq!(read.len(), expected.len(), "{what}");
    for (index, (read, expected)) in read.iter().zip(expected).enumerate() {
        for channel in 0..2 {
            let error = (f64::from(read[channel]) - expected[channel]).abs();
            assert!(
                error <= within,
                "{what}: frame {index} channel {channel}: {read:?} and {expected:?}"
            );
        }
    }
}

#[test]
fn every_wav_encoding_reads_as_its_samples() {
    let folder = tempfile::tempdir().unwrap();
    let cases = [
        (8, hound::SampleFormat::Int, Encoding::U8, 1.0 / 128.0),
        (
            16,
            hound::SampleFormat::Int,
            Encoding::I16Le,
            1.0 / 32_768.0,
        ),
        (
            24,
            hound::SampleFormat::Int,
            Encoding::I24Le,
            1.0 / 8_388_608.0,
        ),
        (32, hound::SampleFormat::Int, Encoding::I32Le, 1e-7),
        (32, hound::SampleFormat::Float, Encoding::F32Le, 1e-7),
    ];
    for (bits, format, encoding, within) in cases {
        let path = folder.path().join(format!("{bits}-{format:?}.wav"));
        wav(&path, 44_100, 2, (bits, format), &frames());
        let (audio, read) = read_all(&path);
        assert_eq!(audio.encoding(), encoding);
        assert_eq!(
            (audio.channels(), audio.sample_rate(), audio.frames()),
            (2, 44_100, 5)
        );
        assert_close(&read, &frames(), within, &format!("{bits}-bit {format:?}"));
        // It costs its size on disk.
        assert_eq!(
            audio.memory() as u64,
            std::fs::metadata(&path).unwrap().len()
        );
    }
}

#[test]
fn every_aiff_encoding_reads_as_its_samples() {
    let folder = tempfile::tempdir().unwrap();
    for (kind, bits, encoding, within) in [
        (b"NONE", 16, Encoding::I16Be, 1.0 / 32_768.0),
        (b"NONE", 24, Encoding::I24Be, 1.0 / 8_388_608.0),
        (b"sowt", 16, Encoding::I16Le, 1.0 / 32_768.0),
        (b"fl32", 32, Encoding::F32Be, 1e-7),
    ] {
        let path = folder.path().join("take.aiff");
        let clamped: Vec<[f64; 2]> = frames()
            .iter()
            .map(|frame| frame.map(|sample| sample.min(0.999)))
            .collect();
        aiff(&path, 96_000, kind, bits, &clamped);
        let (audio, read) = read_all(&path);
        assert_eq!(audio.encoding(), encoding);
        assert_eq!(
            (audio.channels(), audio.sample_rate(), audio.frames()),
            (2, 96_000, 5)
        );
        let name = String::from_utf8_lossy(kind);
        assert_close(&read, &clamped, within, &format!("{name} {bits}"));
    }
}

#[test]
fn frames_outside_the_file_are_silence() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("short.wav");
    wav(
        &path,
        48_000,
        2,
        (32, hound::SampleFormat::Float),
        &frames(),
    );
    let audio = Audio::parse(std::fs::read(&path).unwrap()).unwrap();
    let mut out = [[9.0_f32; 2]; 9];
    audio.read(-2, &mut out);
    assert_eq!(out[..2], [[0.0; 2]; 2]);
    assert_eq!(out[2], [0.0, 0.5]);
    assert_eq!(out[6], [-1.0, 0.125]);
    assert_eq!(out[7..], [[0.0; 2]; 2]);
    audio.read(100, &mut out);
    assert_eq!(out, [[0.0; 2]; 9]);
}

/// One second of a sine of `hz` at half of full scale in a float WAV at `file_rate`, played
/// at `engine_rate` in blocks of 64 frames from its start.
fn played(folder: &Path, file_rate: u32, engine_rate: u32, hz: f64) -> Vec<[f32; 2]> {
    let sine: Vec<[f64; 2]> = (0..file_rate as usize)
        .map(|frame| [0.5 * (TAU * hz * frame as f64 / f64::from(file_rate)).sin(); 2])
        .collect();
    let path = folder.join(format!("sine-{file_rate}-{hz}.wav"));
    wav(&path, file_rate, 2, (32, hound::SampleFormat::Float), &sine);
    let audio = Audio::parse(std::fs::read(&path).unwrap()).unwrap();
    // One second of the file is one second of the engine.
    let frames = sound_media::engine_frames(audio.frames(), file_rate, engine_rate);
    assert_eq!(frames, u64::from(engine_rate));
    let resampler = Resampler::new(file_rate, engine_rate);
    let mut out = vec![[0.0_f32; 2]; frames as usize];
    let mut scratch = vec![[0.0_f32; 2]; SCRATCH_FRAMES];
    for (index, block) in out.chunks_mut(64).enumerate() {
        resampler.render(&audio, 0, index as u64 * 64, block, &mut scratch);
    }
    out
}

/// Away from the two ends, where the filter reaches past the file: the level of the sine of
/// `hz` in the output against the half of full scale that went in, and the worst difference
/// from that sine at the engine rate in the right phase, both in dB.
fn measure(out: &[[f32; 2]], engine_rate: u32, hz: f64) -> (f64, f64) {
    let rate = f64::from(engine_rate);
    let middle = (engine_rate / 10) as usize..(engine_rate - engine_rate / 10) as usize;
    let (mut sine, mut cosine) = (0.0, 0.0);
    for frame in middle.clone() {
        let angle = TAU * hz * frame as f64 / rate;
        sine += f64::from(out[frame][0]) * angle.sin();
        cosine += f64::from(out[frame][0]) * angle.cos();
    }
    let count = middle.len() as f64;
    let level = 2.0 * (sine * sine + cosine * cosine).sqrt() / count;
    let worst = middle
        .map(|frame| {
            let expected = 0.5 * (TAU * hz * frame as f64 / rate).sin();
            (f64::from(out[frame][0]) - expected).abs()
        })
        .fold(0.0, f64::max);
    (20.0 * (level / 0.5).log10(), 20.0 * (worst / 0.5).log10())
}

#[test]
fn a_file_at_another_rate_plays_at_its_pitch_and_length_and_flat_to_twenty_kilohertz() {
    let folder = tempfile::tempdir().unwrap();
    for (file_rate, engine_rate) in [(44_100, 48_000), (48_000, 44_100), (96_000, 48_000)] {
        for hz in [
            100.0, 1_000.0, 5_000.0, 10_000.0, 15_000.0, 19_000.0, 20_000.0,
        ] {
            let out = played(folder.path(), file_rate, engine_rate, hz);
            let (level, worst) = measure(&out, engine_rate, hz);
            println!(
                "{file_rate} Hz file at {engine_rate} Hz, {hz} Hz: level {level:+.4} dB, worst error {worst:.1} dB under the sine"
            );
            assert!(
                level.abs() < 0.01,
                "{file_rate} to {engine_rate}, {hz} Hz: {level} dB"
            );
            assert!(
                worst < -80.0,
                "{file_rate} to {engine_rate}, {hz} Hz: {worst} dB"
            );
        }
    }
    // Below 43 kHz the pass band ends at 95 % of the Nyquist frequency.
    let out = played(folder.path(), 22_050, 48_000, 9_000.0);
    let (level, worst) = measure(&out, 48_000, 9_000.0);
    println!("22050 Hz file at 48000 Hz, 9000 Hz: level {level:+.4} dB, worst error {worst:.1} dB");
    assert!(level.abs() < 0.01 && worst < -80.0, "{level} {worst}");
}

#[test]
fn nothing_above_the_nyquist_frequency_of_the_engine_folds_back() {
    let folder = tempfile::tempdir().unwrap();
    // Tones a 48 kHz file can hold and a 44.1 kHz engine cannot: they must go, not fold down.
    for hz in [22_100.0, 22_500.0, 23_000.0, 23_500.0] {
        let out = played(folder.path(), 48_000, 44_100, hz);
        let middle = &out[4_410..39_690];
        let power: f64 = middle
            .iter()
            .map(|frame| f64::from(frame[0]).powi(2))
            .sum::<f64>();
        let rms = (power / middle.len() as f64).sqrt();
        let decibels = 20.0 * (rms / (0.5 / 2.0_f64.sqrt())).log10();
        println!("{hz} Hz in a 48 kHz file at 44.1 kHz: what is left is {decibels:.1} dB");
        assert!(decibels < -90.0, "{hz} Hz: {decibels} dB");
    }
}

/// A float WAV of a sine of `hz` at half of full scale, `seconds` long, at `rate`.
fn sine_file(folder: &Path, rate: u32, hz: f64, seconds: f64) -> Audio {
    let frames = (seconds * f64::from(rate)) as usize;
    let sine: Vec<[f64; 2]> = (0..frames)
        .map(|frame| [0.5 * (TAU * hz * frame as f64 / f64::from(rate)).sin(); 2])
        .collect();
    let path = folder.join(format!("sine-{rate}-{hz}-{seconds}.wav"));
    wav(&path, rate, 2, (32, hound::SampleFormat::Float), &sine);
    Audio::parse(std::fs::read(&path).unwrap()).unwrap()
}

/// The frequency of a steady sine, from the first and the last of its rising zero crossings,
/// each placed between two frames on a straight line.
fn frequency(samples: &[f32], rate: f64) -> f64 {
    let crossings: Vec<f64> = samples
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0] < 0.0 && pair[1] >= 0.0)
        .map(|(frame, pair)| {
            let (a, b) = (f64::from(pair[0]), f64::from(pair[1]));
            frame as f64 + a / (a - b)
        })
        .collect();
    let (first, last) = (crossings[0], crossings[crossings.len() - 1]);
    (crossings.len() - 1) as f64 * rate / (last - first)
}

/// A sine played at the steps of keys from four octaves down to four up, also from a file at
/// another rate than the engine: each comes out at its frequency and its level.
#[test]
fn varispeed_plays_a_sine_at_the_frequency_of_its_step_and_at_its_level() {
    let folder = tempfile::tempdir().unwrap();
    let engine_rate = 48_000.0;
    for file_rate in [48_000_u32, 44_100, 96_000] {
        let audio = sine_file(folder.path(), file_rate, 440.0, 4.0);
        for semitones in [-48, -31, -12, -7, -1, 0, 1, 5, 12, 19, 24, 36, 48] {
            let pitch = 2.0_f64.powf(f64::from(semitones) / 12.0);
            let step = pitch * f64::from(file_rate) / engine_rate;
            // Half a second, or as much as the file holds from its second frame on.
            let frames = (engine_rate / 2.0).min((audio.frames() as f64 - 64.0) / step) as usize;
            let mut out = vec![[0.0_f32; 2]; frames];
            let mut scratch = vec![[0.0_f32; 2]; SCRATCH_FRAMES];
            for (index, block) in out.chunks_mut(64).enumerate() {
                let position = 32.0 + step * (index * 64) as f64;
                varispeed().render(&audio, position, step, block, &mut scratch);
            }
            let left: Vec<f32> = out.iter().map(|frame| frame[0]).collect();
            let measured = frequency(&left, engine_rate);
            let expected = 440.0 * pitch;
            let cents = 1200.0 * (measured / expected).log2();
            let peak = left
                .iter()
                .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
            let level = 20.0 * f64::from(peak / 0.5).log10();
            println!(
                "{file_rate} Hz file, {semitones:+} semitones: {measured:.3} Hz for {expected:.3} Hz ({cents:+.4} cents), level {level:+.3} dB"
            );
            assert!(cents.abs() < 0.01, "{file_rate} {semitones}: {cents} cents");
            assert!(level.abs() < 0.05, "{file_rate} {semitones}: {level} dB");
        }
    }
}

/// The level of what a sine of `file_hz` in a file at `file_rate`, played at `step` into an
/// engine at 48 kHz, comes out as, in dB against the sine: the whole output, so for a tone
/// above the Nyquist frequency of the output it is what folds back.
fn played_level(folder: &Path, file_rate: u32, file_hz: f64, step: f64) -> f64 {
    let audio = sine_file(folder, file_rate, file_hz, 2.0);
    let frames = ((audio.frames() as f64 - 2_000.0) / step).min(48_000.0) as usize;
    let mut out = vec![[0.0_f32; 2]; frames];
    let mut scratch = vec![[0.0_f32; 2]; SCRATCH_FRAMES];
    for (index, block) in out.chunks_mut(64).enumerate() {
        let position = 1_000.0 + step * (index * 64) as f64;
        varispeed().render(&audio, position, step, block, &mut scratch);
    }
    let middle = &out[frames / 10..frames - frames / 10];
    let power: f64 = middle.iter().map(|frame| f64::from(frame[0]).powi(2)).sum();
    let rms = (power / middle.len() as f64).sqrt();
    20.0 * (rms / (0.5 / 2.0_f64.sqrt())).log10()
}

/// Above a step of 1 the kernel follows the output: a tone that lands above the Nyquist
/// frequency of the engine is gone, not folded back; one under 16 kHz keeps its level.
#[test]
fn varispeed_folds_nothing_back_above_a_step_of_one() {
    let folder = tempfile::tempdir().unwrap();
    // (the rate of the file, the step, where the tone lands in the output)
    let cases: [(u32, f64, &[f64]); 4] = [
        (
            48_000,
            1.06,
            &[10_000.0, 16_000.0, 20_000.0, 23_000.0, 24_500.0, 25_000.0],
        ),
        (
            48_000,
            2.0,
            &[10_000.0, 16_000.0, 20_000.0, 25_000.0, 30_000.0, 40_000.0],
        ),
        (
            48_000,
            4.0,
            &[10_000.0, 16_000.0, 25_000.0, 40_000.0, 60_000.0, 80_000.0],
        ),
        // A file at 96 kHz at its root: a step of 2.
        (
            96_000,
            2.0,
            &[10_000.0, 16_000.0, 20_000.0, 25_000.0, 30_000.0, 40_000.0],
        ),
    ];
    for (file_rate, step, lands) in cases {
        let ratio = f64::from(file_rate) / 48_000.0;
        for out_hz in lands {
            // The tone in the file that lands there at this step.
            let file_hz = out_hz / step * ratio;
            let level = played_level(folder.path(), file_rate, file_hz, step);
            let what = match *out_hz > 24_000.0 {
                true => format!("folds back to {:.0} Hz at", 48_000.0 - (out_hz % 48_000.0)),
                false => "comes out at".to_string(),
            };
            println!(
                "{file_rate} Hz file, step {step}: {file_hz:.0} Hz in the file lands at {out_hz:.0} Hz, {what} {level:+.1} dB"
            );
            if *out_hz > 24_000.0 {
                assert!(level < -70.0, "{file_rate} {step} {out_hz}: {level} dB");
            } else if *out_hz <= 16_000.0 {
                assert!(
                    level.abs() < 0.05,
                    "{file_rate} {step} {out_hz}: {level} dB"
                );
            }
        }
    }
}

#[test]
fn an_import_copies_the_file_in_under_a_free_name_and_never_writes_over_one() {
    let project = tempfile::tempdir().unwrap();
    let assets = Assets::new(project.path());
    let outside = tempfile::tempdir().unwrap();
    let source = outside.path().join("My Take (2).WAV");
    wav(
        &source,
        48_000,
        2,
        (16, hound::SampleFormat::Int),
        &frames(),
    );

    let first = sound_media::import(&assets, &source).unwrap();
    assert_eq!(first.asset.to_string(), "my-take-2.wav");
    let copied = project.path().join("assets/audio/my-take-2.wav");
    assert_eq!(
        std::fs::read(&copied).unwrap(),
        std::fs::read(&source).unwrap()
    );

    let second = sound_media::import(&assets, &source).unwrap();
    assert_eq!(second.asset.to_string(), "my-take-2-2.wav");
    // Nothing else is left in the folder.
    let mut names: Vec<String> = std::fs::read_dir(project.path().join("assets/audio"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["my-take-2-2.wav", "my-take-2.wav"]);

    // A file that does not play is refused, and nothing lands in the project.
    let text = outside.path().join("notes.wav");
    std::fs::write(&text, "not audio").unwrap();
    let refused = sound_media::import(&assets, &text);
    assert!(
        matches!(refused, Err(MediaError::Format { .. })),
        "{refused:?}"
    );
    assert!(!project.path().join("assets/audio/notes.wav").exists());
}

#[test]
fn a_loaded_file_is_shared_and_a_missing_one_says_where_it_should_be() {
    let project = tempfile::tempdir().unwrap();
    let assets = Assets::new(project.path());
    let asset = AudioAsset::new("voice.wav").unwrap();
    match sound_media::load(&assets, &asset) {
        Err(MediaError::Missing { path }) => assert_eq!(path, "assets/audio/voice.wav"),
        other => panic!("{other:?}"),
    }
    std::fs::create_dir_all(project.path().join("assets/audio")).unwrap();
    let path = project.path().join("assets/audio/voice.wav");
    wav(&path, 48_000, 2, (16, hound::SampleFormat::Int), &frames());
    let first = sound_media::load(&assets, &asset).unwrap();
    let second = sound_media::load(&assets, &asset).unwrap();
    assert!(Arc::ptr_eq(&first, &second));

    // A file replaced under its name is read again.
    wav(
        &path,
        48_000,
        2,
        (16, hound::SampleFormat::Int),
        &frames()[..2],
    );
    let replaced = sound_media::load(&assets, &asset).unwrap();
    assert_eq!(replaced.frames(), 2);
}

/// What a file is comes from its header, whatever the file holds after it, and a header that
/// is cut short is no audio.
#[test]
fn the_header_says_how_long_a_file_is() {
    let outside = tempfile::tempdir().unwrap();
    let source = outside.path().join("long.wav");
    let long: Vec<[f64; 2]> = (0..200_000).map(|_| [0.25, -0.25]).collect();
    wav(&source, 44_100, 2, (24, hound::SampleFormat::Int), &long);
    let info = sound_media::probe(&source).unwrap();
    assert_eq!(
        (info.frames, info.sample_rate, info.channels),
        (200_000, 44_100, 2)
    );
    let text = outside.path().join("notes.wav");
    std::fs::write(&text, "not audio").unwrap();
    assert!(matches!(
        sound_media::probe(&text),
        Err(MediaError::Format { .. })
    ));
    let gone = outside.path().join("gone.wav");
    assert!(matches!(
        sound_media::probe(&gone),
        Err(MediaError::Missing { .. })
    ));
}

/// The FLAC files in `tests/fixtures/`, made with `flac -8 --no-padding --no-seektable` from
/// 300 frames of WAV of these samples: (name, bits, channels, rate).
const FLAC_FIXTURES: [(&str, u16, u16, u32); 2] =
    [("stereo-16", 16, 2, 44_100), ("mono-24", 24, 1, 48_000)];

/// The sample of a FLAC fixture: a hash of its place, wrapped into the range of `bits`, so
/// the encoder can predict little of it.
fn fixture_sample(frame: u64, channel: u64, bits: u16) -> i32 {
    let full = 1_u64 << bits;
    let value = (frame * 2_654_435_761 + channel * 104_729) % full;
    (value as i64 - (full / 2) as i64) as i32
}

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/{name}.flac"))
}

#[test]
fn a_flac_file_reads_as_the_samples_of_the_wav_it_was_made_from() {
    let folder = tempfile::tempdir().unwrap();
    for (name, bits, channels, rate) in FLAC_FIXTURES {
        let path = folder.path().join(format!("{name}.wav"));
        let spec = hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: bits,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for frame in 0..300 {
            for channel in 0..u64::from(channels) {
                writer
                    .write_sample(fixture_sample(frame, channel, bits))
                    .unwrap();
            }
        }
        writer.finalize().unwrap();
        let (wav, expected) = read_all(&path);
        let (flac, read) = read_all(&fixture(name));
        assert_eq!(flac.container(), Container::Flac);
        assert_eq!(flac.encoding(), wav.encoding(), "{name}");
        assert_eq!(flac.info().frames, 300, "{name}");
        assert_eq!(read, expected, "{name}");
        // It holds its decoded samples.
        assert_eq!(flac.memory(), 300 * usize::from(bits / 8 * channels));
    }
}

/// The body of a `smpl` chunk with these loops: (type, start, end).
fn smpl(loops: &[(u32, u32, u32)]) -> Vec<u8> {
    let mut body = vec![0; 28];
    body.extend((loops.len() as u32).to_le_bytes());
    body.extend(0_u32.to_le_bytes());
    for (index, (kind, start, end)) in loops.iter().enumerate() {
        for field in [index as u32, *kind, *start, *end, 0, 0] {
            body.extend(field.to_le_bytes());
        }
    }
    body
}

/// A WAV file of 300 frames, with `smpl` after its data chunk when it has `loops`.
fn wav_with_loops(path: &Path, loops: Option<&[(u32, u32, u32)]>) -> Vec<u8> {
    let silence = vec![[0.0; 2]; 300];
    wav(path, 44_100, 2, (16, hound::SampleFormat::Int), &silence);
    let mut bytes = std::fs::read(path).unwrap();
    if let Some(loops) = loops {
        let body = smpl(loops);
        bytes.extend(b"smpl");
        bytes.extend((body.len() as u32).to_le_bytes());
        bytes.extend(body);
        let riff = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&riff.to_le_bytes());
        std::fs::write(path, &bytes).unwrap();
    }
    bytes
}

#[test]
fn a_wav_file_gives_the_first_forward_loop_of_its_smpl_chunk_after_its_data() {
    const FORWARD: u32 = 0;
    const BACKWARD: u32 = 2;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("loop.wav");
    let cases: [(Option<&[(u32, u32, u32)]>, Option<SampleLoop>); 6] = [
        (None, None),
        (
            Some(&[(FORWARD, 10, 299)]),
            Some(SampleLoop {
                start: 10,
                end: 299,
            }),
        ),
        (
            Some(&[(BACKWARD, 0, 5), (FORWARD, 20, 100), (FORWARD, 30, 40)]),
            Some(SampleLoop {
                start: 20,
                end: 100,
            }),
        ),
        // A one-frame loop is a loop.
        (
            Some(&[(FORWARD, 7, 7)]),
            Some(SampleLoop { start: 7, end: 7 }),
        ),
        // An end past the last frame, or before the start, is no loop.
        (Some(&[(FORWARD, 10, 300)]), None),
        (Some(&[(FORWARD, 50, 40)]), None),
    ];
    for (loops, expected) in cases {
        let bytes = wav_with_loops(&path, loops);
        let audio = Audio::parse(bytes).unwrap();
        assert_eq!(audio.frames(), 300, "{loops:?}");
        assert_eq!(audio.sample_loop(), expected, "{loops:?}");
        // The chunk after the samples changes nothing of what the header says.
        assert_eq!(sound_media::probe(&path).unwrap().frames, 300, "{loops:?}");
    }
}

/// Reads all of `audio` in blocks of an odd length, so a block straddles the end of the start
/// held in memory.
fn read_in_blocks(audio: &Audio) -> Vec<[f32; 2]> {
    let mut read = vec![[0.0; 2]; audio.frames() as usize];
    for (index, block) in read.chunks_mut(997).enumerate() {
        audio.read((index * 997) as i64, block);
    }
    read
}

#[test]
fn a_streamed_file_holds_its_start_and_reads_the_same_frames_as_a_whole_one() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("long.wav");
    let frames: Vec<[f64; 2]> = (0..48_000)
        .map(|frame| {
            let time = frame as f64 / 48_000.0;
            [
                (TAU * 440.0 * time).sin() * 0.5,
                (TAU * 660.0 * time).cos() * 0.25,
            ]
        })
        .collect();
    wav(&path, 48_000, 2, (24, hound::SampleFormat::Int), &frames);
    let whole = sound_media::load_path(&path, "whole").unwrap();
    let streamed_path = folder.path().join("streamed.wav");
    std::fs::copy(&path, &streamed_path).unwrap();
    let streamed = sound_media::load_streamed(&streamed_path, "streamed").unwrap();
    assert!(streamed.is_streamed());
    assert!(!whole.is_streamed());
    assert_eq!(streamed.info(), whole.info());
    // The start of 24-bit stereo, and the header before it.
    let head = (sound_media::HEAD_SECONDS * 48_000.0) as usize * 6;
    assert!(streamed.memory() > head && streamed.memory() < head + 100);
    assert_eq!(read_in_blocks(&streamed), read_in_blocks(&whole));
    // Asking for it to be read ahead, as a note does, changes nothing of what it reads.
    sound_media::ReadAhead::new().ask(&streamed, 0);
    assert_eq!(read_in_blocks(&streamed), read_in_blocks(&whole));
}

/// The regions of a library instrument load on every core at once, and several may name one
/// FLAC file that was never decoded. It is read once and shared.
#[test]
fn a_flac_file_streamed_from_several_threads_at_once_is_read_once_and_plays_whole() {
    let (_, expected) = read_all(&fixture("stereo-16"));
    let threads = 8;
    for round in 0..20 {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("stereo-16.flac");
        std::fs::copy(fixture("stereo-16"), &path).unwrap();
        let start = std::sync::Barrier::new(threads);
        std::thread::scope(|scope| {
            let loads: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        sound_media::load_streamed(&path, "streamed")
                    })
                })
                .collect();
            let loaded: Vec<_> = (loads.into_iter())
                .map(|load| load.join().unwrap())
                .map(|audio| audio.unwrap_or_else(|error| panic!("round {round}: {error}")))
                .collect();
            for audio in &loaded {
                assert!(Arc::ptr_eq(audio, &loaded[0]), "round {round}");
            }
            assert_eq!(read_in_blocks(&loaded[0]), expected, "round {round}");
        });
    }
}
