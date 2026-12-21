//! The record: `{}` is the default patch, and a value out of range names its field.

use sound_core::State;
use wavetable::WavetableState;
use wavetable::state::AUTOMATED;

use crate::support::{Harness, id};

/// Writes a record with this state, as an agent would, and reads back what loaded.
fn load(harness: &mut Harness, state: &str) -> Option<WavetableState> {
    let record = format!("{{\"tool\": \"wavetable\", \"state\": {state}}}");
    harness.write_and_apply("state/synth.json", &record);
    let instance = harness.project.resolve::<WavetableState>(&id("synth"))?;
    harness.project.state(&instance).cloned()
}

/// Every problem the project lists, one per line.
fn problems(harness: &Harness) -> String {
    let problems = harness.project.problems();
    let messages = problems.iter().map(|problem| problem.message.clone());
    messages.collect::<Vec<_>>().join("\n")
}

#[test]
fn a_value_out_of_range_or_a_field_that_does_not_exist_does_not_load() {
    let cases = [
        (r#"{"osc_1": {"position": 2.0}}"#, "osc_1.position"),
        (r#"{"filter_2": {"cutoff_hz": 5.0}}"#, "filter_2.cutoff_hz"),
        (r#"{"env_3": {"sustain": -1.0}}"#, "env_3.sustain"),
        (r#"{"unison": {"voices": 9}}"#, "unison.voices"),
        (r#"{"voicing": {"polyphony": 0}}"#, "voicing.polyphony"),
        (
            r#"{"matrix": [{"source": "key", "destination": "pan", "amount": 3.0}]}"#,
            "matrix[0].amount",
        ),
        (r#"{"osc_1": {"pitch": 0.5}}"#, "pitch"),
        (r#"{"sub": {"octave": -3}}"#, "octave"),
        (r#"{"filter_1": {"slope": 18}}"#, "slope"),
        (r#"{"osc_1": {"table": "nope"}}"#, "table"),
    ];
    for (state, field) in cases {
        let mut harness = Harness::new();
        assert_eq!(load(&mut harness, state), None, "{state}");
        let problems = problems(&harness);
        assert!(problems.contains(field), "{state}: {problems}");
    }
}

/// An automation lane names a number by its path in the record, as an error does: each path
/// leads to its number in the saved record, moves it alone, and has its range. Whole numbers
/// are left out.
#[test]
fn each_automated_number_is_named_by_its_path_in_the_record() {
    let default = serde_json::to_value(WavetableState::default()).unwrap();
    for lane in AUTOMATED {
        let mut state = WavetableState::default();
        let value = lane.min + 0.37 * (lane.max - lane.min);
        (lane.set)(&mut state, value);
        assert_eq!((lane.get)(&state), value);
        let pointer = format!("/{}", lane.field.replace('.', "/"));
        let mut record = serde_json::to_value(&state).unwrap();
        let saved = record.pointer_mut(&pointer).unwrap();
        assert_eq!(*saved, serde_json::json!(value), "{}", lane.field);
        *saved = default.pointer(&pointer).unwrap().clone();
        assert_eq!(record, default, "{}", lane.field);
        (lane.set)(&mut state, lane.max * 2.0 + 1.0);
        let error = state.validate().unwrap_err();
        assert!(error.starts_with(lane.field), "{error}");
    }
    let fields: Vec<&str> = AUTOMATED.iter().map(|lane| lane.field).collect();
    assert!(fields.contains(&"filter_2.cutoff_hz"), "{fields:?}");
    assert!(!fields.contains(&"osc_1.octave"), "{fields:?}");
}
