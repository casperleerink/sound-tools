//! Fields, icons, shapes and the keys of the views.

use super::*;
use crate::app::MAIN_MODIFIER;

const ICONS: &str = r#"import { h, input, tool } from "./sdk";
export const icons = tool({
  name: "icons", title: "Icons", when: "Never", doc: "Icons.", state: {}, sound: () => input,
  view: () => (
    <row gap={8}>
      <icon name="plus" />
      {/* @ts-expect-error: not yet a file */}
      <icon name="sparkle" size={24} color="sound" />
    </row>
  ),
});
"#;

fn icon_problems(state: &State) -> Vec<String> {
    let problems = state.project().problems().into_iter();
    problems
        .filter(|problem| problem.path.starts_with("extensions/ui/icons/"))
        .map(|problem| format!("{}: {}", problem.path, problem.message))
        .collect()
}

#[test]
fn an_icon_without_a_file_is_a_problem_until_the_file_comes_and_the_code_loads() {
    let (_scratch, folder) = with_tools(&[("icons", ICONS)]);
    let mut state = opened(&folder);
    assert_eq!(
        icon_problems(&state),
        [
            "extensions/ui/icons/sparkle.svg: a view draws the icon \"sparkle\", which has no file here"
        ]
    );
    let icons = state.project().root().join("extensions/ui/icons");
    std::fs::copy(icons.join("plus.svg"), icons.join("sparkle.svg")).unwrap();
    state.tools.as_mut().unwrap().code_changed();
    frame(&mut state, 0.1);
    state.settle();
    frame(&mut state, 0.2);
    assert_eq!(icon_problems(&state), Vec::<String>::new());
    let names =
        std::fs::read_to_string(state.project().root().join("extensions/sdk/icons.ts")).unwrap();
    assert!(names.contains("\"sparkle\""), "{names}");
}

/// A name a press renames in place, a field that takes the keys as it appears.
const RENAME: &str = r#"import { h, input, number, text, tool } from "./sdk";
export const rename = tool({
  name: "rename", title: "Rename", when: "Never", doc: "Rename.", state: { name: text({ default: "Bass" }), left: number({ min: 0, max: 99, default: 0 }) }, sound: () => input,
  memory: () => ({ renaming: false }),
  view: (self, { memory, update }) => (
    <row gap={8}>
      <row key="track" label="Track" w={120} h={24} onPress={() => (memory.renaming = true)}>
        {memory.renaming
          ? <field key="rename" label="Name" value={self.state.name} focus w={120} onCommit={(name) => {
              memory.renaming = false;
              if (name === null) update("Left", (draft) => void (draft.state.left += 1));
              else update("Rename", (draft) => void (draft.state.name = name));
            }} />
          : <text>{self.state.name}</text>}
      </row>
      <box key="other" label="Other" w={24} h={24} onPress={() => {}} />
    </row>
  ),
});
"#;

fn renamer() -> (tempfile::TempDir, rune::Runtime<State>) {
    let (scratch, folder) = with_tools(&[("rename", RENAME)]);
    (scratch, laid_out(opened(&folder)))
}

fn renamed(state: &State) -> Value {
    let id = InstanceId::new("song/t00/chain/rename").unwrap();
    serde_json::from_str(&state.project().state_json(&id).unwrap()).unwrap()
}

fn name(state: &State) -> Value {
    renamed(state)["name"].clone()
}

fn type_in(window: &mut rune::Runtime<State>, text: &str) {
    for letter in text.chars() {
        key(window, rune::Key::Text(letter.to_string()));
    }
}

const TRACK: &str = "t00/chain/rename:track";
const FIELD: &str = "t00/chain/rename:rename";

#[test]
fn a_field_that_appears_after_a_press_takes_the_keys_with_its_text_chosen_and_enter_keeps_it() {
    let (_scratch, mut window) = renamer();
    click(&mut window, TRACK);
    redraw(&mut window);
    assert_eq!(focused(&window).as_deref(), Some(FIELD));
    type_in(&mut window, "Kick");
    key(&mut window, rune::Key::Enter);
    assert_eq!(name(&window.state), "Kick");
    redraw(&mut window);
    assert!(window.find(FIELD).is_none());
    assert_eq!(focused(&window).as_deref(), Some(TRACK));
}

#[test]
fn escape_in_a_field_says_null_changes_nothing_and_gives_the_keys_back() {
    let (_scratch, mut window) = renamer();
    click(&mut window, TRACK);
    redraw(&mut window);
    type_in(&mut window, "Kick");
    key(&mut window, rune::Key::Escape);
    redraw(&mut window);
    assert_eq!(name(&window.state), Value::Null);
    assert!(window.find(FIELD).is_none());
    assert_eq!(focused(&window).as_deref(), Some(TRACK));
    // Null once, and no text as the field went.
    assert_eq!(renamed(&window.state)["left"], 1);
}

#[test]
fn keys_typed_in_a_field_are_typing_never_a_shortcut() {
    let (_scratch, mut window) = renamer();
    click(&mut window, TRACK);
    redraw(&mut window);
    type_in(&mut window, "A");
    key(&mut window, rune::Key::Enter);
    assert_eq!(name(&window.state), "A");
    click(&mut window, TRACK);
    redraw(&mut window);
    type_in(&mut window, "B C");
    assert!(!window.state.playing);
    window.key(rune::KeyEvent {
        key: rune::Key::Text("z".into()),
        mods: MAIN_MODIFIER,
    });
    redraw(&mut window);
    // Undo took back typing in the field, not the rename to A.
    assert_eq!(name(&window.state), "A");
    assert_eq!(focused(&window).as_deref(), Some(FIELD));
    key(&mut window, rune::Key::Escape);
    click(&mut window, TRACK);
    redraw(&mut window);
    type_in(&mut window, "B C");
    key(&mut window, rune::Key::Enter);
    assert_eq!(name(&window.state), "B C");
    assert!(!window.state.playing);
}

/// A rack of a branch with a leaf in it. Its button takes the branch out and adds a timeline
/// that loops with no length, which is refused as the sound is built; its view counts the
/// leaves inside its children as its code knows them.
const RACK: &str = r#"import { h, input, number, tool } from "./sdk";
export const leaf = tool({ name: "leaf", title: "Leaf", when: "Never", doc: "A leaf.", state: {}, sound: () => input });
export const branch = tool({ name: "branch", title: "Branch", when: "Never", doc: "A branch.", state: {}, behaviour: () => ({ connections: [] }) });
export const rack = tool({
  name: "rack", title: "Rack", when: "Never", doc: "A rack.", state: { count: number({ min: 0, max: 100, integer: true, default: 0 }) },
  behaviour: () => ({ connections: [] }),
  view: (self, { update }) => (
    <row>
      <box key="inner" label={`Inner ${self.children.flatMap((child) => child.children).length} ${self.state.count}`} w={20} h={20} onPress={() => {}} />
      <box key="swap" label="Swap" w={20} h={20} onPress={() => update("Swap", (draft) => {
        draft.children = draft.children.filter((child) => child.name !== "a");
        draft.children.push({ name: "bad", tool: "timeline", state: { loop: true } });
      })} />
      <box key="count" label="Count" w={20} h={20} onPress={() => update("Count", (draft) => void (draft.state.count += 1))} />
    </row>
  ),
});
"#;

/// An update refused as the sound is built leaves the code the children the project has: the
/// sound is built deepest first, so the refusal comes before the rack tells its code its new
/// children.
#[test]
fn an_update_refused_as_the_sound_is_built_leaves_the_code_the_children_there_are() {
    let (_scratch, folder) = with_tools(&[("rack", RACK)]);
    let chain = folder.join("state/song/t00/chain");
    std::fs::create_dir_all(chain.join("rack/a")).unwrap();
    std::fs::rename(chain.join("rack.json"), chain.join("rack/instance.json")).unwrap();
    let branch = r#"{"tool": "branch", "state": {}}"#;
    std::fs::write(chain.join("rack/a/instance.json"), branch).unwrap();
    std::fs::write(
        chain.join("rack/a/x.json"),
        r#"{"tool": "leaf", "state": {}}"#,
    )
    .unwrap();
    let mut state = opened(&folder);
    let swapped = try_act(&mut state, json!({ "label": "Swap", "action": "press" }));
    assert!(
        swapped
            .unwrap_err()
            .to_string()
            .contains("loops needs a `length`"),
        "refused as the sound is built"
    );
    act(&mut state, json!({ "label": "Count", "action": "press" }));
    frame(&mut state, 0.1);
    state.settle();
    let inner: Vec<String> = (labels(&state).into_iter())
        .filter(|label| label.starts_with("Inner"))
        .collect();
    assert_eq!(inner, ["Inner 1 1"]);
}
