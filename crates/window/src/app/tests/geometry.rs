//! The pointer, the drag and the plane, driven as a composer and an agent drive them.

use serde_json::{Value, json};
use sound_core::InstanceId;

use super::{act, drawn_frame, key, laid_out, opened, redraw, travel, with_tools};
use crate::app::{MAIN_MODIFIER, State};
use crate::controls;

/// Clips on a plane with a ruler that shares its time, a far clip, a menu and the plane's
/// left as text: every pointer they hear is written down, in its units.
const LANES: &str = r#"import { h, input, live, number, text, tool, type Pointer } from "./sdk";
const said = (p: Pointer) => `${p.x} ${p.y} ${p.dx} ${p.dy} ${p.clicks} ${p.right} ${p.over ?? ""}`;
export const lanes = tool({
  name: "lanes", title: "Lanes", when: "Never", doc: "Clips in time.", sound: () => input,
  state: { heard: text({ default: "" }), picked: number({ min: 0, max: 9, default: 0 }), wide: number({ min: 0, max: 1, default: 0 }) },
  view: (self, { update }) => {
    const hear = (p: Pointer) => update("Hear", (draft) => void (draft.state.heard = said(p)));
    return (
      <col w={400}>
        <box key="ruler" label="Ruler" w={400} h={20} plane={{ x: "song" }}>
          <box key="bar-2" label="Bar 2" place={[3840, 10]} w={4} h={10} fill="text" onPress={hear} />
        </box>
        <box key="song" label="Song" w={400} h={160} plane={{ x: 0.1, y: 1, zoom: [0.025, 0.8] }} drag={{ x: true, y: true, id: "band" }} onPress={hear} onDragEnd={hear}>
          {[0, 1, 2].map((i) => {
            const d = live.drag(`clip-${i}`);
            return <box key={`clip-${i}`} label={`Clip ${i + 1}`} place={[d.dx.plus(i * 3840), d.dy.plus(i * 40), 1920, 30]} fill="text/8"
              drag={{ x: true, y: true, snap: [240, 40] }} onPress={hear} onDragEnd={hear} />;
          })}
          <box key="far" label="Far" place={[96000, 0, 960, 30]} onPress={hear} />
          <col overlay={{ open: "menu" }} role="menu" w={80} fill="raised">
            <box key="pick" label="Pick" w={80} h={24} onPress={() => update("Pick", (draft) => void (draft.state.picked = 1))} />
          </col>
        </box>
        <text key="left" live={live.plane("song").left} digits={0} />
      </col>
    );
  },
});
"#;

const PREFIX: &str = "t00/chain/lanes:";

fn lanes() -> (tempfile::TempDir, rune::Runtime<State>) {
    let (scratch, folder) = with_tools(&[("lanes", LANES)]);
    (scratch, laid_out(opened(&folder)))
}

fn heard(state: &State) -> String {
    let id = InstanceId::new("song/t00/chain/lanes").unwrap();
    let record: Value = serde_json::from_str(&state.project().state_json(&id).unwrap()).unwrap();
    record["heard"].as_str().unwrap_or_default().to_string()
}

/// The drawn rect of the element `key` of the lanes: [x, y, w, h] in window points.
fn rect(window: &rune::Runtime<State>, key: &str) -> [f32; 4] {
    let key = format!("{PREFIX}{key}");
    window
        .presented(&key)
        .unwrap_or_else(|| panic!("no {key}"))
        .0
}

fn press_at(window: &mut rune::Runtime<State>, x: f32, y: f32) {
    window.pointer_down(x, y);
    window.frame(0.01);
    window.pointer_up(x, y);
    window.frame(0.01);
}

fn view_runs(window: &rune::Runtime<State>) -> u64 {
    window.state.tools.as_ref().unwrap().view_runs()
}

fn wheel(window: &mut rune::Runtime<State>, at: [f32; 2], by: [f32; 2], mods: rune::Mods) {
    let event = rune::WheelEvent::new(by[0], by[1])
        .at(at[0], at[1])
        .mods(mods);
    window.wheel_event(event);
    window.frame(1.0 / 60.0);
}

fn left(window: &rune::Runtime<State>) -> f32 {
    window
        .state
        .planes
        .view(&format!("{PREFIX}song"))
        .unwrap()
        .left
}

#[test]
fn a_drag_moves_on_both_axes_snapped_and_says_what_it_ended_over() {
    let (_scratch, mut window) = lanes();
    let runs = view_runs(&window);
    let (x, y) = window.find(&format!("{PREFIX}clip-0")).unwrap();
    window.pointer_down(x, y);
    window.frame(1.0 / 60.0);
    let end = travel(&mut window, (x, y), (48.0, 5.375), 8);
    // While it moves, the clip follows on the grid and Bun runs no view.
    let hand = window.state.lives.hand(&format!("{PREFIX}clip-0"));
    assert_eq!(hand.moved, [3840.0, 40.0]);
    assert!(hand.active);
    assert_eq!(view_runs(&window), runs);
    let moved = rect(&window, "clip-0");
    assert_eq!(moved[0] - rect(&window, "clip-1")[0], 0.0, "{moved:?}");
    window.pointer_up(end.0, end.1);
    redraw(&mut window);
    assert_eq!(heard(&window.state), "960 15 3840 40 1 false clip-1");
    // Over nothing placed, it is over the plane.
    let (x, y) = window.find(&format!("{PREFIX}clip-0")).unwrap();
    window.pointer_down(x, y);
    window.frame(1.0 / 60.0);
    let end = travel(&mut window, (x, y), (0.0, 10.0), 10);
    window.pointer_up(end.0, end.1);
    redraw(&mut window);
    assert!(
        heard(&window.state).ends_with(" song"),
        "{}",
        heard(&window.state)
    );
}

#[test]
fn escape_puts_a_drag_back_and_tells_nobody() {
    let (_scratch, mut window) = lanes();
    let before = rect(&window, "clip-0");
    let (x, y) = window.find(&format!("{PREFIX}clip-0")).unwrap();
    window.pointer_down(x, y);
    window.frame(1.0 / 60.0);
    travel(&mut window, (x, y), (10.0, 0.0), 10);
    key(&mut window, rune::Key::Escape);
    window.pointer_up(x + 100.0, y);
    redraw(&mut window);
    assert_eq!(heard(&window.state), "");
    assert_eq!(rect(&window, "clip-0"), before);
}

#[test]
fn a_right_press_opens_the_menu_at_the_pointer_after_its_press_and_a_pick_closes_it() {
    let (_scratch, mut window) = lanes();
    let [x, y, ..] = rect(&window, "clip-0");
    window.secondary_down(x + 20.0, y + 10.0);
    window.secondary_up(x + 20.0, y + 10.0);
    redraw(&mut window);
    assert_eq!(heard(&window.state), "200 10 0 0 1 true ");
    let song = format!("{PREFIX}song");
    assert_eq!(window.state.open, std::slice::from_ref(&song));
    redraw(&mut window);
    let [mx, my, ..] = rect(&window, "pick");
    assert!(
        (mx - x - 20.0).abs() < 1.0 && (my - y - 10.0).abs() < 1.0,
        "{mx} {my}"
    );
    let controls = controls::collect(&window.state).controls;
    let opener = controls.iter().find(|control| control.key == song).unwrap();
    assert!(opener.actions.contains(&"menu".to_string()));
    assert_eq!(opener.expanded, Some(true));
    let (px, py) = window.find(&format!("{PREFIX}pick")).unwrap();
    press_at(&mut window, px, py);
    redraw(&mut window);
    assert!(window.state.open.is_empty());
    let id = InstanceId::new("song/t00/chain/lanes").unwrap();
    let record: Value =
        serde_json::from_str(&window.state.project().state_json(&id).unwrap()).unwrap();
    assert_eq!(record["picked"], 1);
    // Escape closes it as it closes any overlay.
    window.secondary_down(x + 20.0, y + 10.0);
    window.secondary_up(x + 20.0, y + 10.0);
    redraw(&mut window);
    assert_eq!(window.state.open, [song]);
    key(&mut window, rune::Key::Escape);
    assert!(window.state.open.is_empty());
}

#[test]
fn a_wheel_scrolls_a_plane_and_its_ruler_with_no_view_run_and_no_build() {
    let (_scratch, mut window) = lanes();
    redraw(&mut window);
    let (runs, builds) = (view_runs(&window), window.state.planes.builds.get());
    let clip = rect(&window, "clip-0");
    let bar = rect(&window, "bar-2");
    let shift = rune::Mods {
        shift: true,
        ..rune::Mods::default()
    };
    wheel(
        &mut window,
        [clip[0] + 5.0, clip[1] + 5.0],
        [0.0, -50.0],
        shift,
    );
    assert_eq!(left(&window), 500.0);
    assert_eq!(rect(&window, "clip-0")[0], clip[0] - 50.0);
    assert_eq!(rect(&window, "bar-2")[0], bar[0] - 50.0);
    let ruler = window.state.planes.view(&format!("{PREFIX}ruler")).unwrap();
    assert_eq!(ruler.left, 500.0);
    assert_eq!(
        (view_runs(&window), window.state.planes.builds.get()),
        (runs, builds)
    );
    // What binds to the plane follows it.
    let texts = window.state.lives.texts();
    assert!(texts.iter().any(|(_, text)| text == "500"), "{texts:?}");
    // It stops where what is placed in it ends, a view of room after.
    for _ in 0..40 {
        wheel(
            &mut window,
            [clip[0] + 5.0, clip[1] + 5.0],
            [0.0, -500.0],
            shift,
        );
    }
    assert_eq!(left(&window), 96960.0);
    assert_eq!(view_runs(&window), runs);
}

#[test]
fn a_pinch_zooms_about_the_pointer_moving_what_is_placed_and_builds_again_in_rust_once_it_rests() {
    let (_scratch, mut window) = lanes();
    redraw(&mut window);
    let song = rect(&window, "song");
    let (runs, builds) = (view_runs(&window), window.state.planes.builds.get());
    let at = [song[0] + 200.0, song[1] + 50.0];
    let before = window.state.planes.units(&format!("{PREFIX}song"), at);
    window.magnify_event(rune::MagnifyEvent::new(1.0).at(at[0], at[1]));
    window.frame(1.0 / 60.0);
    let after = window.state.planes.units(&format!("{PREFIX}song"), at);
    assert!((before[0] - after[0]).abs() < 0.01, "{before:?} {after:?}");
    let view = window.state.planes.view(&format!("{PREFIX}song")).unwrap();
    assert!((view.zoom - 0.2).abs() < 1e-6, "{view:?}");
    assert_eq!(rect(&window, "clip-0")[2], 384.0);
    assert_eq!(
        window.state.planes.builds.get(),
        builds,
        "a zoom frame built"
    );
    // A press finds what is placed where it shows, not where it was built.
    let clip = rect(&window, "clip-0");
    let picked = window.element_at(clip[0] + clip[2] - 10.0, clip[1] + 5.0);
    let key = format!("{PREFIX}clip-0");
    assert_eq!(
        picked.as_ref().and_then(rune::Picked::key),
        Some(key.as_str())
    );
    for _ in 0..12 {
        let seconds = window.state.last + 1.0 / 60.0;
        drawn_frame(&mut window, seconds);
    }
    assert_eq!(rect(&window, "clip-0")[2], 384.0);
    assert_eq!(view_runs(&window), runs);
    assert!(
        window.state.planes.builds.get() > builds,
        "the rested zoom never built"
    );
    // Cmd and the wheel zoom too, within the plane's zoom.
    let cmd = MAIN_MODIFIER;
    for _ in 0..20 {
        wheel(&mut window, at, [0.0, 400.0], cmd);
    }
    assert_eq!(
        window
            .state
            .planes
            .view(&format!("{PREFIX}song"))
            .unwrap()
            .zoom,
        0.8
    );
}

#[test]
fn what_is_far_is_not_built_but_an_agent_sees_it_and_shows_it() {
    let (_scratch, folder) = with_tools(&[("lanes", LANES)]);
    let mut window = laid_out(opened(&folder));
    redraw(&mut window);
    assert!(window.presented(&format!("{PREFIX}far")).is_none());
    let controls = controls::collect(&window.state).controls;
    let far = controls
        .iter()
        .find(|control| control.label == "Far")
        .unwrap();
    assert_eq!(far.place, Some(vec![96000.0, 0.0, 960.0, 30.0]));
    act(
        &mut window.state,
        json!({ "key": format!("{PREFIX}song"), "action": "view", "value": { "x": [95000, 97000] } }),
    );
    window.invalidate();
    window.frame(1.0 / 60.0);
    redraw(&mut window);
    let view = window.state.planes.view(&format!("{PREFIX}song")).unwrap();
    assert_eq!(view.left, 95000.0);
    assert!((view.zoom - 0.2).abs() < 1e-6, "{view:?}");
    let [x, ..] = rect(&window, "far");
    assert_eq!(x - rect(&window, "song")[0], 200.0);
    let report = window.state.report();
    let planes = report["planes"].as_array().unwrap();
    let song = planes
        .iter()
        .find(|plane| plane["key"] == format!("{PREFIX}song"))
        .unwrap();
    assert_eq!(song["left"], 95000.0);
    assert_eq!(song["right"], 97000.0);
}

/// A plane that keeps the playhead in view, and buttons whose code shows a range of it.
const FOLLOWS: &str = r#"import { h, input, live, tool } from "./sdk";
export const follows = tool({
  name: "follows", title: "Follows", when: "Never", doc: "Follows.", state: {}, sound: () => input,
  view: (_, { show }) => (
    <col w={400}>
      <box key="song" label="Song" w={400} h={100} plane={{ x: 0.1, y: 1, zoom: [0.025, 0.8], follow: live.playhead }}>
        <box key="far" label="Far" place={[96000, 0, 960, 30]} />
      </box>
      <box key="fit" label="Fit" w={20} h={20} onPress={() => show("song", { x: [9600, 11520] })} />
      <box key="all" label="All" w={20} h={20} onPress={() => show("song", { x: [0, 1e9] })} />
    </col>
  ),
});
"#;

const FOLLOWING: &str = "t00/chain/follows:song";

fn follows() -> (tempfile::TempDir, rune::Runtime<State>) {
    let (scratch, folder) = with_tools(&[("follows", FOLLOWS)]);
    (scratch, laid_out(opened(&folder)))
}

/// Frames of the window, a 60th of a second apart, until `seconds` after it opened.
fn until(window: &mut rune::Runtime<State>, seconds: f64) {
    while window.state.last < seconds {
        let next = window.state.last + 1.0 / 60.0;
        super::drawn_frame(window, next);
    }
}

fn shown(window: &rune::Runtime<State>) -> (f32, f32) {
    let view = window.state.planes.view(FOLLOWING).unwrap();
    (view.left, view.right)
}

fn playhead(window: &rune::Runtime<State>) -> f32 {
    window.state.playhead.0 as f32
}

/// The old rule of a DAW's follow: the view pages on as the playhead leaves it; a scroll by
/// hand leaves the view where it put it until the piece plays again.
#[test]
fn a_plane_that_follows_the_playhead_pages_on_until_a_hand_moves_it() {
    let (_scratch, mut window) = follows();
    let runs = view_runs(&window);
    let engine = |window: &mut rune::Runtime<State>, play: bool| {
        (window.state.session).background(|project| match play {
            true => project.engine().play(),
            false => project.engine().pause(),
        });
    };
    engine(&mut window, true);
    // 400 points at 0.1 a tick show 4000 ticks, 2 seconds at 120 beats a minute.
    until(&mut window, 2.5);
    let (left, right) = shown(&window);
    assert!(
        left > 3000.0 && (left..right).contains(&playhead(&window)),
        "{left} {right}"
    );
    assert_eq!(view_runs(&window), runs);
    let [x, y, w, h] = window.presented(FOLLOWING).unwrap().0;
    wheel(
        &mut window,
        [x + w / 2.0, y + h / 2.0],
        [-2000.0, 0.0],
        rune::Mods::default(),
    );
    let scrolled = shown(&window).0;
    until(&mut window, 3.5);
    assert_eq!(shown(&window).0, scrolled);
    engine(&mut window, false);
    until(&mut window, 4.0);
    engine(&mut window, true);
    until(&mut window, 4.2);
    let (left, right) = shown(&window);
    assert!(
        (left..right).contains(&playhead(&window)),
        "{left} {right} {}",
        playhead(&window)
    );
}

/// A line in a memo through a point that drags.
const LINE: &str = r#"import { h, input, live, memo, tool } from "./sdk";
export const line = tool({
  name: "line", title: "Line", when: "Never", doc: "A line through a point that drags.", state: {}, sound: () => input,
  view: () => {
    const d = live.drag("point");
    return (
      <col w={400}>
        <box key="song" label="Song" w={400} h={200} plane={{ x: 1, y: 1 }}>
          {memo("line", [], () => <shapes place={[0, 0, 400, 200]} lines={[{ color: "text", width: 1, points: [0, 100, d.dx.plus(200), d.dy.plus(100), d.dx.plus(200), d.dy.plus(100), 400, 100] }]} />)}
          {memo("still", [], () => <shapes place={[0, 0, 400, 200]} lines={[{ color: "text", width: 1, points: [0, 150, 400, 150] }]} />)}
          <box key="point" label="Point" place={[d.dx.plus(200), d.dy.plus(100)]} w={8} h={8} drag={{ x: true, y: true }} />
        </box>
      </col>
    );
  },
});
"#;

#[test]
fn a_line_through_a_point_that_drags_is_drawn_again_as_it_moves_and_bun_runs_no_view() {
    let (_scratch, folder) = with_tools(&[("line", LINE)]);
    let mut window = laid_out(opened(&folder));
    redraw(&mut window);
    let runs = view_runs(&window);
    let drawn = window.state.lives.drawings.get();
    let (x, y) = window.find("t00/chain/line:point").unwrap();
    let next = |window: &mut rune::Runtime<State>| {
        let seconds = window.state.last + 1.0 / 60.0;
        super::drawn_frame(window, seconds);
    };
    window.pointer_down(x, y);
    next(&mut window);
    for step in 1..=4 {
        window.pointer_move(x + step as f32 * 5.0, y + step as f32 * 5.0);
        next(&mut window);
    }
    // Built again for each move.
    let again = window.state.lives.drawings.get() - drawn;
    assert!((3..=5).contains(&again), "{again}");
    assert_eq!(view_runs(&window), runs);
}
