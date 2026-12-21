//! What the cards of the built-in devices read as their sound plays: feeds from the code that
//! makes the sound, and facts, through the one read a window makes per binding.

use std::time::{Duration, Instant};

use runtime::files::Files;
use serde_json::Value;
use sound_core::feeds::{self, Feed, FeedRequest, Readings};
use sound_core::{InstanceId, Ticks, facts};

use crate::support::{BAR, Harness, clip, synth, write_samples};

/// A frame of a window at 60 frames a second, in frames of the engine.
const FRAME: usize = 800;

fn request(points: usize, range: Option<[f64; 2]>) -> FeedRequest {
    FeedRequest {
        tick: Ticks(0),
        points,
        range,
    }
}

fn read(harness: &Harness, readings: &Readings, path: &str, name: &str, at: FeedRequest) -> Feed {
    let id = InstanceId::new(path).unwrap();
    feeds::read(&harness.project, readings, &Files::new(), &id, name, at)
        .unwrap_or_else(|| panic!("{path} has no feed {name}"))
}

fn number(feed: Feed) -> f32 {
    match feed {
        Feed::Number(value) => value,
        Feed::List(_) => panic!("a list where a number was read"),
    }
}

fn list(feed: Feed) -> Vec<f32> {
    match feed {
        Feed::List(values) => values,
        Feed::Number(_) => panic!("a number where a list was read"),
    }
}

fn facts_of(harness: &Harness, path: &str) -> Value {
    let id = InstanceId::new(path).unwrap();
    facts::of(&harness.project, &Files::new(), &id, None)
        .unwrap()
        .to_value()
}

/// A rack that plays a loud chord for four bars into `device`, named `device`.
fn chord_into(device: &str) -> Harness {
    let chord = clip(0, 15360, &[(0, 15360, 48), (0, 15360, 55), (0, 15360, 64)]);
    Harness::rack(&[
        ("instrument", &synth(0.5)),
        ("chord", &chord),
        ("device", device),
    ])
}

#[test]
fn the_compressor_curve_is_flat_under_its_threshold_and_a_loud_chord_is_turned_down() {
    let record =
        r#"{"tool": "compressor", "state": {"threshold_db": -40.0, "ratio": 4.0, "knee_db": 0.0}}"#;
    let mut harness = chord_into(record);
    let mut readings = Readings::new();
    let curve = list(read(
        &harness,
        &readings,
        "rack/device",
        "transfer",
        request(61, None),
    ));
    // One a dB, from -60 dBFS in.
    assert_eq!(curve.len(), 61);
    for (step, output) in curve.iter().enumerate() {
        let input = -60.0 + step as f32;
        let expected = match input <= -40.0 {
            true => input,
            false => -40.0 + (input + 40.0) / 4.0,
        };
        assert!((output - expected).abs() < 1e-3, "{input} gave {output}");
    }

    harness.play_from_the_start(BAR / 2);
    readings.next_frame(1.0 / 60.0);
    let reduction = number(read(
        &harness,
        &readings,
        "rack/device",
        "reduction",
        request(0, None),
    ));
    let level = number(read(
        &harness,
        &readings,
        "rack/device",
        "level",
        request(0, None),
    ));
    assert!(
        reduction > 3.0 && level > -40.0,
        "{reduction} dB down at {level} dBFS"
    );
    // Nothing played since: the next frame shows rest.
    readings.next_frame(1.0 / 60.0);
    let reduction = number(read(
        &harness,
        &readings,
        "rack/device",
        "reduction",
        request(0, None),
    ));
    assert_eq!(reduction, 0.0);
}

#[test]
fn a_low_pass_is_3_db_down_at_its_cutoff_and_an_eq_bell_has_its_gain_at_its_frequency() {
    let low_pass = r#"{"tool": "filter", "state": {"type": "low_pass", "cutoff_hz": 1000.0, "resonance": 0.0}}"#;
    let harness = chord_into(low_pass);
    let at = |hz: f64| (hz / 20.0).log2();
    let one = |harness: &Harness, hz| {
        let at = request(1, Some([at(hz), at(hz)]));
        (list(read(
            harness,
            &Readings::new(),
            "rack/device",
            "response",
            at,
        )))[0]
    };
    let cutoff = one(&harness, 1000.0);
    assert!((-3.3..=-2.7).contains(&cutoff), "{cutoff}");
    assert!(one(&harness, 50.0).abs() < 0.1);
    assert!(one(&harness, 10_000.0) < -30.0);

    let bell = r#"{"tool": "eq", "state": {"bands": [{"on": true, "shape": "bell", "frequency_hz": 1000.0, "gain_db": 6.0, "q": 1.0}]}}"#;
    let harness = chord_into(bell);
    assert!((one(&harness, 1000.0) - 6.0).abs() < 0.05);
    assert!(one(&harness, 30.0).abs() < 0.05);
    // The whole response by default: 20 Hz to 20 kHz.
    let curve = list(read(
        &harness,
        &Readings::new(),
        "rack/device",
        "response",
        request(157, None),
    ));
    assert_eq!(curve.len(), 157);
    assert!(curve[0].abs() < 0.05 && curve[156].abs() < 0.05);
}

/// The wave of a file comes from a thread of its own: read again until it is there. Its
/// heights, each rect of it centred, so it draws mirrored about its middle.
fn wave_when_read(harness: &Harness, path: &str, at: FeedRequest) -> Vec<f32> {
    let rects = rects_when_read(harness, path, at);
    for rect in rects.chunks_exact(4) {
        assert!((rect[1] + rect[3] / 2.0 - 0.5).abs() < 1e-6, "{rects:?}");
    }
    rects.chunks_exact(4).map(|rect| rect[3]).collect()
}

fn rects_when_read(harness: &Harness, path: &str, at: FeedRequest) -> Vec<f32> {
    let (files, readings, id) = (
        Files::new(),
        Readings::new(),
        InstanceId::new(path).unwrap(),
    );
    let started = Instant::now();
    loop {
        let wave = feeds::read(&harness.project, &readings, &files, &id, "wave", at).unwrap();
        let wave = list(wave);
        if !wave.is_empty() || started.elapsed() > Duration::from_secs(10) {
            return wave;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_sampler_shows_its_file_and_where_its_last_note_plays() {
    let harness = Harness::new();
    // Quiet for its first half second, then loud.
    write_samples(&harness, "rise.wav", 48_000, 1.0, |second| {
        match second < 0.5 {
            true => 0.1,
            false => 0.8,
        }
    });
    let held = clip(0, 7680, &[(0, 7680, 60)]);
    let sampler = r#"{"tool": "sampler", "state": {"sample": "rise.wav"}}"#;
    let mut harness = harness.with_racks(&[("rack", &[("instrument", sampler), ("held", &held)])]);
    let facts = facts_of(&harness, "rack/instrument");
    assert_eq!(facts["file"]["state"], "plays");
    assert_eq!(facts["file"]["seconds"], 1.0);

    let wave = wave_when_read(&harness, "rack/instrument", request(4, None));
    assert_eq!(wave.len(), 4);
    assert!(
        (wave[0] - 0.1).abs() < 1e-3 && (wave[3] - 0.8).abs() < 1e-3,
        "{wave:?}"
    );
    // The second half alone, as a view zoomed in shows it.
    let zoomed = wave_when_read(&harness, "rack/instrument", request(2, Some([0.5, 1.0])));
    assert!(
        zoomed.iter().all(|peak| (peak - 0.8).abs() < 1e-3),
        "{zoomed:?}"
    );

    let mut readings = Readings::new();
    harness.play_from_the_start(BAR / 8);
    readings.next_frame(1.0 / 60.0);
    let position = number(read(
        &harness,
        &readings,
        "rack/instrument",
        "position",
        request(0, None),
    ));
    assert!((0.2..0.3).contains(&position), "{position}");
}

/// An instrument of the project: a sine for each key down.
const PIANO: &str = r#"import { note, sine, tool } from "./sdk";
export const piano = tool({
  name: "piano", title: "Piano", when: "Never", doc: "Keys.", state: {}, voices: 4,
  sound: () => sine(note.freq).times(note.gate),
});
"#;

#[test]
fn the_keys_down_on_a_sound_are_a_feed_of_every_instance() {
    let harness = Harness::new();
    harness.write("extensions/piano.tsx", PIANO);
    let chord = clip(0, 15360, &[(0, 15360, 60), (0, 15360, 64)]);
    let piano = r#"{"tool": "piano", "state": {}}"#;
    let mut harness = harness.with_racks(&[("rack", &[("instrument", piano), ("chord", &chord)])]);
    assert_eq!(harness.project.problems(), []);
    let readings = Readings::new();
    harness.play_from_the_start(FRAME);
    let down = |pitch: u8| {
        let name = format!("sounding.{pitch}");
        number(read(
            &harness,
            &readings,
            "rack/instrument",
            &name,
            request(0, None),
        ))
    };
    assert_eq!((down(60), down(61), down(64)), (1.0, 0.0, 1.0));
}
