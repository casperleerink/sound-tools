//! Built-in devices as the children of a tool of the project, and the SDK of their records.

use crate::support::{Harness, write};

/// `rig` plays its child `hiss`, which it imports from `HISS`, through its child `room`, the
/// built-in reverb. `alone` names no child.
const TOOLS: &str = r#"import { tool, type Declaration } from "./sdk";
import { hiss } from "./wind";

const children = { hiss, room: "reverb" } as const;

tool({
  name: "rig",
  title: "Rig",
  when: "Never",
  doc: "Plays hiss through room.",
  state: {},
  children,
  behaviour: (): Declaration<typeof children> => ({
    connections: [
      { from: { child: "hiss" }, to: { child: "room" } },
      { from: { child: "room" }, to: { port: "audio" } },
    ],
  }),
});

tool({
  name: "alone",
  title: "Alone",
  when: "Never",
  doc: "Has no children.",
  state: {},
  children: {},
  behaviour: () => ({ connections: [] }),
});
"#;

/// In a file after `TOOLS` in name order, so `rig` loads it first.
const HISS: &str = r#"import { noise, tool } from "./sdk";

export const hiss = tool({
  name: "hiss",
  title: "Hiss",
  when: "Never",
  doc: "Noise.",
  state: {},
  sound: () => noise().times(0.25),
});
"#;

/// A project that plays the instance `top` of `TOOLS` with `records`.
fn project(top: &str, records: &[(&str, &str)]) -> Harness {
    assert!(
        sound_typescript::has_bun(),
        "these tests run tools in Bun: see tooling/fetch-bun.sh"
    );
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let project = format!(
        r#"{{"format": 1, "extensions": ["reverb"],
  "tempo_map": {{"time_signature": "4/4", "tempo_changes": [{{"tick": 0, "bpm": 120.0}}]}},
  "connections": [{{"from": {{"instance": "{top}", "port": "audio"}}, "to": {{"device_output": 0}}}}]}}"#
    );
    write(root, "project.json", &project);
    write(root, "extensions/tools.ts", TOOLS);
    write(root, "extensions/wind.ts", HISS);
    for (path, record) in records {
        write(root, path, record);
    }
    Harness::open(folder)
}

fn record(tool: &str, state: &str) -> String {
    format!(r#"{{"tool": "{tool}", "state": {state}}}"#)
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt()
}

#[test]
fn a_built_in_device_plays_as_the_child_of_a_parent() {
    let records = [
        ("state/rig/instance.json", record("rig", "{}")),
        ("state/rig/hiss.json", record("hiss", "{}")),
        ("state/rig/room.json", record("reverb", "{}")),
    ];
    let records: Vec<(&str, &str)> = (records.iter())
        .map(|(path, record)| (*path, record.as_str()))
        .collect();
    let mut harness = project("rig", &records);
    assert_eq!(harness.project.problems(), []);
    let played = harness.play(24_000);
    assert!(rms(&played[2 * 4_800..]) > 0.01, "{}", rms(&played));
}

/// So the docs of a built-in record give the range of every number a lane or a signal moves:
/// the type that holds it has a `ranges` transform with the right parameters.
#[test]
fn every_number_a_lane_moves_has_its_range_in_the_docs() {
    let mut missing = Vec::new();
    for tool in runtime::tool_schemas().unwrap() {
        let record = sound_core::RecordSchema::new(&tool.schema);
        for (number, _) in &tool.numbers {
            let field = record.property(&number.field);
            let range = field.and_then(|field| record.field(&number.field, field).range);
            let ends = range.map(|range| (range.min, range.max));
            let expected = (number.range.min.to_string(), number.range.max.to_string());
            if ends != Some(expected) {
                missing.push(format!("{}: {}", tool.tool, number.field));
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

/// Types an agent's tool must get right, checked with `bun check` next to the SDK of the
/// built-in tools, as the doc for agents says to check a tool.
#[test]
fn the_types_of_the_sdk_refuse_what_an_agent_gets_wrong() {
    let bun = sound_typescript::bun_program().expect("Bun is installed, see tooling/fetch-bun.sh");
    let project = tempfile::tempdir().unwrap();
    let extensions = project.path().join("extensions");
    std::fs::create_dir(&extensions).unwrap();
    let built_in = runtime::built_in().unwrap();
    assert!(sound_typescript::Extensions::load(project.path(), &built_in, false).is_some());
    write(&extensions, "types.ts", include_str!("sdk-types.ts"));
    // The host checks with the SDK it runs next to.
    write(&extensions, "host.ts", sound_typescript::HOST);
    write(&extensions, "node.d.ts", sound_typescript::HOST_TYPES);
    // `sdk/view.ts` reads the tokens of the project's theme.
    let theme = include_str!("../../../../templates/daw/extensions/theme.json");
    write(&extensions, "theme.json", theme);
    let checked = sound_core::process::background_command(bun)
        .args(["check", "-p", "extensions"])
        .current_dir(project.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&checked.stdout);
    assert!(checked.status.success(), "{said}");
}
