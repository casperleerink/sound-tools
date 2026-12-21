//! Timelines that loop under a launcher: what they play from their
//! records in a render, the launches a cable sends them, and the notes they hold when what they
//! play into changes.

use crate::owners::{closed, rendered_frames};
use crate::support::{BAR, Harness, first_sound, write};

/// A launcher of the timelines `low` and `high`, which play on `synth` through `fx`.
const LAUNCHER: &str = r#"import { tool, type Declaration } from "./sdk";

const children = { low: "timeline", high: "timeline", synth: "instrument.synth", fx: "utility" } as const;

tool({
  name: "loops",
  title: "Loops",
  when: "You want bass loops to launch in time with the bars",
  doc: "Loops the timelines `low` and `high` on `synth` through `fx`.",
  state: {},
  children,
  behaviour: (): Declaration<typeof children> => ({
    connections: [
      { from: { child: "low", notes: "notes" }, to: { child: "synth", notes: "notes" } },
      { from: { child: "high", notes: "notes" }, to: { child: "synth", notes: "notes" } },
      { from: { child: "synth" }, to: { child: "fx" } },
      { from: { child: "fx" }, to: { port: "audio" } },
    ],
  }),
});
"#;

/// A looping timeline of a bar that waits for a launch, with one note on the second beat.
const HIGH: &str = r#"{"tool": "timeline", "state": {"length": 3840, "loop": true, "plays": false, "notes": [
  {"start": 960, "length": 480, "pitch": 48, "velocity": 100}]}}"#;

/// A looping timeline of a bar with notes on beats 1 and 3, each an eighth long.
const LOW: &str = r#"{"tool": "timeline", "state": {"length": 3840, "loop": true, "notes": [
  {"start": 0, "length": 480, "pitch": 36, "velocity": 100}, {"start": 1920, "length": 480, "pitch": 43, "velocity": 100}]}}"#;

/// A project of the [`LAUNCHER`] `loops` at the top, connected to the device, with the
/// timeline `low` of `low` and [`HIGH`], a synth that lets go at once, a utility, and
/// the tools of `extra` in `extensions/extra.ts`.
fn loops(low: &str, extra: &str) -> Harness {
    assert!(
        sound_typescript::has_bun(),
        "these tests run tools in Bun: see tooling/fetch-bun.sh"
    );
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let project = r#"{"format": 1, "extensions": ["instrument", "utility"],
  "tempo_map": {"time_signature": "4/4", "tempo_changes": [{"tick": 0, "bpm": 120.0}]},
  "connections": [{"from": {"instance": "loops", "port": "audio"}, "to": {"device_output": 0}}]}"#;
    write(root, "project.json", project);
    write(root, "extensions/loops.ts", LAUNCHER);
    write(root, "extensions/extra.ts", extra);
    write(
        root,
        "state/loops/instance.json",
        r#"{"tool": "loops", "state": {}}"#,
    );
    let synth = r#"{"tool": "instrument.synth", "state": {"release_seconds": 0.01}}"#;
    write(root, "state/loops/synth.json", synth);
    let utility = r#"{"tool": "utility", "state": {}}"#;
    write(root, "state/loops/fx.json", utility);
    write(root, "state/loops/high.json", HIGH);
    let mut harness = Harness::open(folder);
    harness.write_and_apply("state/loops/low.json", low);
    harness
}

/// Sends the number `first`, 1 until the third beat of the first bar, and `second`, 1 from
/// there.
const CONDUCTOR: &str = r#"import { beat, output, tool } from "./sdk";

tool({
  name: "conductor",
  title: "Conductor",
  when: "Never",
  doc: "Sends what to play.",
  state: {},
  sound: () => {
    output("first", beat.lt(2));
    output("second", beat.ge(2));
    return 0;
  },
});
"#;

#[test]
fn a_number_a_cable_sends_starts_and_stops_loops_at_the_next_bar_in_a_render() {
    let mut harness = loops(LOW, CONDUCTOR);
    harness.write_and_apply(
        "state/loops/conductor.json",
        r#"{"tool": "conductor", "state": {}}"#,
    );
    let launcher = LAUNCHER.replace(
        "connections: [",
        r#"connections: [
      { from: { child: "conductor", number: "first" }, to: { child: "low", number: "launch" } },
      { from: { child: "conductor", number: "second" }, to: { child: "high", number: "launch" } },"#,
    )
    .replace(
        "{ low: \"timeline\", high: \"timeline\",",
        "{ conductor: \"conductor\", low: \"timeline\", high: \"timeline\",",
    );
    let folder = closed(harness);
    write(folder.path(), "extensions/loops.ts", &launcher);
    let played = rendered_frames(folder.path(), 2 * BAR);
    // `low` plays its bar out and stops at the next bar line; `high`, one note on the second
    // beat, starts there.
    for (from, start) in [(0, 0), (24_000, 48_000), (72_000, 120_000)] {
        let sound = first_sound(&played, from).unwrap();
        assert!((start..start + 48).contains(&sound), "{sound} for {start}");
    }
    assert_eq!(first_sound(&played, 144_000), None);
}

/// Plays a loop of one note held for most of a bar into the child `to` names, or none.
const KEYS: &str = r#"import { text, tool } from "./sdk";

tool({
  name: "keys",
  title: "Keys",
  when: "You want a note held on a child",
  doc: "Holds one note on the child `to` names.",
  state: { to: text({ default: "synth" }) },
  behaviour: ({ state: { to } }) => ({
    connections: [
      ...(to === "none" ? [] : [{ from: { child: "held", notes: "notes" }, to: { child: to, notes: "notes" } }]),
      { from: { child: "synth" }, to: { port: "audio" } },
      { from: { child: "other" }, to: { port: "audio" } },
    ],
  }),
});
"#;

#[test]
fn a_note_a_loop_holds_ends_when_it_plays_into_nothing_or_into_another_child() {
    for to in ["none", "other"] {
        assert!(
            sound_typescript::has_bun(),
            "these tests run tools in Bun: see tooling/fetch-bun.sh"
        );
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let project = r#"{"format": 1, "extensions": ["instrument"],
  "tempo_map": {"time_signature": "4/4", "tempo_changes": [{"tick": 0, "bpm": 120.0}]},
  "connections": [{"from": {"instance": "keys", "port": "audio"}, "to": {"device_output": 0}}]}"#;
        write(root, "project.json", project);
        write(root, "extensions/keys.ts", KEYS);
        write(
            root,
            "state/keys/instance.json",
            r#"{"tool": "keys", "state": {}}"#,
        );
        let held = r#"{"tool": "timeline", "state": {"length": 3840, "loop": true, "notes": [{"start": 0, "length": 3800, "pitch": 60, "velocity": 100}]}}"#;
        write(root, "state/keys/held.json", held);
        let synth = r#"{"tool": "instrument.synth", "state": {"release_seconds": 0.01}}"#;
        write(root, "state/keys/synth.json", synth);
        write(root, "state/keys/other.json", synth);
        let mut harness = Harness::open(folder);
        assert_eq!(harness.project.problems(), []);
        let held = harness.play(12_000);
        assert!(first_sound(&held, 0).is_some_and(|frame| frame < 48));

        let record = format!(r#"{{"tool": "keys", "state": {{"to": "{to}"}}}}"#);
        harness.write_and_apply("state/keys/instance.json", &record);
        let after = harness.render(24_000);
        // `other` gets the note of the loop at the next round, not before.
        assert_eq!(first_sound(&after, 1_200), None, "{to}");
    }
}
