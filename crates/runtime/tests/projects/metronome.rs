//! The click next to a real project: it sounds in the engine the window plays, and it never
//! reaches an offline render.

use metronome::Click;

use crate::plugin_hosts::open_read_only;
use crate::support::{BAR, Harness};

/// The `--render` path: a second, read-only project on the same folder, next to the live one.
fn render_offline(harness: &Harness, frames: usize) -> Vec<f32> {
    let (mut project, mut engine, plugins) = open_read_only(harness.project.root());
    project.engine().play();
    runtime::render(&mut project, &mut engine, &plugins, frames).unwrap()
}

#[test]
fn a_render_is_the_same_whatever_the_click_does() {
    let mut harness = Harness::piece();
    let quiet = render_offline(&harness, 2 * BAR);

    let mut click = Click::attach(harness.project.engine()).unwrap();
    click.set_on(harness.project.engine(), true).unwrap();
    // The live project, which is what the window plays, now has the click in it.
    let heard = harness.play(2 * BAR);
    assert_ne!(heard, quiet, "the click did not sound in the window");

    // The render path builds its own project and never attaches a click, so it is untouched.
    assert_eq!(render_offline(&harness, 2 * BAR), quiet);
    click.set_on(harness.project.engine(), false).unwrap();
    assert_eq!(render_offline(&harness, 2 * BAR), quiet);
}
