//! The looks `--tree` warns of: a background flush with one edge of its frame but a little in
//! from the edges beside it, as the mixer's chosen name once stood, and a background over a
//! border around it, as the mixer once lay over the line above it.

use serde_json::json;

use super::{act, key, laid_out, new_project, opened, redraw};
use crate::app::State;
use crate::tree::looks::{Seen, mistakes, paints};

fn seen(window: &rune::Runtime<State>) -> Vec<String> {
    let shown: Vec<Seen> = (window.elements().into_iter())
        .map(|element| Seen {
            moving: element.moving || element.exiting,
            path: element.path,
            key: element.key,
            label: element.label,
            rect: element.rect,
            fill: element.fill.hex(),
        })
        .collect();
    mistakes(&shown, &paints(&window.state))
}

/// Frames until what opened or moved has come to rest: what still moves is not checked.
fn settle(window: &mut rune::Runtime<State>) {
    redraw(window);
    for _ in 0..4 {
        window.frame(0.5);
    }
}

/// The template's pages as the composer opens them: the song with every effect's card and each
/// instrument's and a return, a track's lanes, the master and a return chosen, the mixer with a
/// strip chosen, the note editor, the open menus, the gallery.
#[test]
fn the_template_has_no_mistakes_in_its_looks() {
    let scratch = new_project();
    let folder = scratch.path().join("song");
    let song = folder.join("state/song");
    let effects = [
        "eq",
        "filter",
        "saturator",
        "vocoder",
        "pitch-correction",
        "compressor",
        "gate",
        "limiter",
        "modulation",
        "delay",
        "reverb",
        "utility",
        "analyzer",
    ];
    for name in effects {
        let record = json!({ "tool": name, "state": {} }).to_string();
        std::fs::write(song.join(format!("t00/chain/{name}.json")), record).unwrap();
    }
    let order = json!({ "tool": "chain", "state": { "order": effects } }).to_string();
    std::fs::write(song.join("t00/chain/instance.json"), order).unwrap();
    for (track, instrument) in [
        ("t01", "wavetable"),
        ("t02", "sampler"),
        ("t03", "drum-pad"),
    ] {
        if track != "t01" {
            super::copy_folder(&song.join("t01"), &song.join(track)).unwrap();
        }
        let record = json!({ "tool": instrument, "state": {} }).to_string();
        std::fs::write(song.join(format!("{track}/synth.json")), record).unwrap();
    }
    let mut window = laid_out(opened(&folder));
    act(
        &mut window.state,
        json!({ "key": "add-track-kind", "action": "open" }),
    );
    act(
        &mut window.state,
        json!({ "key": "add-track-kind-Return track", "action": "press" }),
    );
    act(
        &mut window.state,
        json!({ "key": "track-t00", "action": "press" }),
    );
    settle(&mut window);
    let mut said = Vec::new();
    let mut look = |window: &rune::Runtime<State>, scene: &str| {
        said.extend(
            seen(window)
                .into_iter()
                .map(|line| format!("{scene}: {line}")),
        );
    };
    look(&window, "song");
    let steps = [
        ("lanes", json!({ "key": "lanes-t00", "action": "press" })),
        (
            "wavetable",
            json!({ "key": "track-t01", "action": "press" }),
        ),
        ("sampler", json!({ "key": "track-t02", "action": "press" })),
        ("drum pad", json!({ "key": "track-t03", "action": "press" })),
        ("master", json!({ "key": "master", "action": "press" })),
        ("return", json!({ "key": "track-ret-a", "action": "press" })),
        (
            "note editor",
            json!({ "key": "clip-t00/bass", "action": "press", "value": { "clicks": 2 } }),
        ),
        ("mixer", json!({ "action": "song.mixer" })),
        (
            "chosen strip",
            json!({ "key": "strip-name-t01", "action": "press" }),
        ),
    ];
    for (scene, step) in steps {
        act(&mut window.state, step);
        settle(&mut window);
        look(&window, scene);
    }
    act(&mut window.state, json!({ "action": "song.mixer" }));
    act(
        &mut window.state,
        json!({ "key": "track-t00", "action": "press" }),
    );
    let menus = [
        json!({ "key": "add-track-kind", "action": "open" }),
        json!({ "key": "add-effect", "action": "open" }),
        json!({ "key": "snap", "action": "open" }),
        json!({ "key": "colour-t00", "action": "open" }),
        json!({ "key": "slot-instrument-title", "action": "open" }),
        json!({ "key": "slot-compressor-sidechain", "action": "open" }),
        json!({ "key": "t00/chain/eq:bands[0].shape", "action": "open" }),
        json!({ "key": "t00/synth:cutoff_hz-value", "action": "open" }),
        json!({ "key": "t00/synth:card-more", "action": "press" }),
        json!({ "key": "track-t00", "action": "menu" }),
        json!({ "key": "clip-t00/bass", "action": "menu" }),
    ];
    for menu in menus {
        let scene = format!("menu of {}", menu["key"]);
        act(&mut window.state, menu);
        settle(&mut window);
        look(&window, &scene);
        key(&mut window, rune::Key::Escape);
    }
    window.state.main = Some(sound_core::InstanceId::new("gallery").unwrap());
    settle(&mut window);
    look(&window, "gallery");
    assert!(said.is_empty(), "{said:#?}");
}
