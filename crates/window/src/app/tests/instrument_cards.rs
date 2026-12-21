//! The template's cards of the drum pad, the sampler and the wavetable, driven as a composer
//! does: a file dropped from the system, a drag on a drawing that plays before release.

use serde_json::{Value, json};
use sound_core::InstanceId;

use super::host::wav;
use super::{act, laid_out, new_project, opened, redraw};
use crate::app::State;

/// A new song whose first track plays `record`, shown in its panel.
fn with_instrument(record: Value) -> (tempfile::TempDir, rune::Runtime<State>) {
    let scratch = new_project();
    let folder = scratch.path().join("song");
    std::fs::write(folder.join("state/song/t00/synth.json"), record.to_string()).unwrap();
    (scratch, laid_out(opened(&folder)))
}

/// The instrument's record as the engine plays it, saved or not.
fn played(state: &State) -> Value {
    let id = InstanceId::new("song/t00/synth").unwrap();
    serde_json::from_str(&state.project().state_json(&id).unwrap()).unwrap()
}

fn centre(window: &rune::Runtime<State>, key: &str) -> (f32, f32) {
    let ([x, y, w, h], _) = window
        .presented(&format!("t00/synth:{key}"))
        .unwrap_or_else(|| panic!("no {key}"));
    (x + w / 2.0, y + h / 2.0)
}

fn dropped(window: &mut rune::Runtime<State>, key: &str) -> tempfile::TempDir {
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("Clap.wav");
    wav(&file);
    let at = centre(window, key);
    window.drop_files(vec![file], Some(at));
    window.frame(1.0 / 60.0);
    for _ in 0..3 {
        redraw(window);
    }
    outside
}

#[test]
fn a_file_dropped_on_a_drum_pad_makes_that_pad_play_it_as_one_undo_step() {
    let (_scratch, mut window) = with_instrument(json!({ "tool": "drum-pad", "state": {} }));
    let _file = dropped(&mut window, "pad-39");
    assert_eq!(played(&window.state)["pads"]["39"]["sample"], "clap.wav");
    // Half again as long as the file of 0.1 s, so its fade takes almost nothing off its end.
    assert_eq!(
        played(&window.state)["pads"]["39"]["decay_ms"],
        json!(150.0)
    );
    assert_eq!(played(&window.state)["pads"]["38"]["sound"], Value::Null);
    act(&mut window.state, json!({ "action": "undo" }));
    assert_eq!(played(&window.state)["pads"], json!({}));
}
