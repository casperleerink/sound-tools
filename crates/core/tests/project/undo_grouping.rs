//! Outside groups of one request, or that follow each other closely, are one undo step,
//! because an agent writes the files of one request seconds apart. The times are given, so no
//! test sleeps.

use std::time::{Duration, Instant};

use sound_core::{Changes, GROUPING_WINDOW, OUTSIDE_POINT_WINDOW};

use crate::tools::{BANK_RECORD, Dc, Harness, dc_record, id, level_record};

/// Writes a bank folder the way an agent does, one file per group, `gap` apart.
fn write_bank(harness: &mut Harness, start: Instant, gap: Duration) {
    let files = [
        ("state/bank/instance.json", BANK_RECORD.to_string()),
        ("state/bank/a.json", level_record(0.25)),
        ("state/bank/b.json", level_record(0.5)),
    ];
    for (index, (path, record)) in files.iter().enumerate() {
        let path = harness.write(path, record);
        let at = start + gap * index as u32;
        let changed = harness.project.apply_outside_changes_at(&[path], at);
        assert_eq!(changed.unwrap(), 1);
    }
}

#[test]
fn groups_three_seconds_apart_are_one_undo_step() {
    let mut harness = Harness::new();
    write_bank(&mut harness, Instant::now(), Duration::from_secs(3));
    assert_eq!(harness.level(), 0.75);

    assert_eq!(
        harness.project.undo().unwrap().as_deref(),
        Some("File change")
    );
    assert_eq!(harness.project.instances().count(), 0);
    assert!(!harness.path("state/bank").join("instance.json").exists());
    assert_eq!(harness.project.undo().unwrap(), None);

    // Redo brings all three back, as one step too.
    harness.project.redo().unwrap();
    assert_eq!(harness.project.instances().count(), 3);
    assert_eq!(harness.level(), 0.75);
    assert_eq!(harness.project.redo().unwrap(), None);
}

#[test]
fn groups_twenty_seconds_apart_are_separate_undo_steps() {
    assert!(OUTSIDE_POINT_WINDOW < Duration::from_secs(20));
    let mut harness = Harness::new();
    write_bank(&mut harness, Instant::now(), Duration::from_secs(20));
    harness.project.undo().unwrap();
    assert_eq!(harness.project.instances().count(), 2);
    harness.project.undo().unwrap();
    assert_eq!(harness.project.instances().count(), 1);
    harness.project.undo().unwrap();
    assert_eq!(harness.project.instances().count(), 0);
}

#[test]
fn an_interface_edit_an_undo_or_a_redo_in_between_ends_the_step() {
    let start = Instant::now();
    let second = start + Duration::from_secs(3);

    // An interface edit in between.
    let mut harness = Harness::new();
    let first = harness.write("state/a.json", &dc_record(0.1));
    harness
        .project
        .apply_outside_changes_at(&[first], start)
        .unwrap();
    let mut changes = Changes::new();
    changes.create(id("by-hand"), Dc { value: 0.2 });
    harness.project.commit("Add by hand", changes).unwrap();
    let later = harness.write("state/b.json", &dc_record(0.3));
    harness
        .project
        .apply_outside_changes_at(&[later], second)
        .unwrap();
    assert_eq!(
        harness.project.undo().unwrap().as_deref(),
        Some("File change")
    );
    assert_eq!(harness.project.instances().count(), 2);
    assert_eq!(
        harness.project.undo().unwrap().as_deref(),
        Some("Add by hand")
    );
    assert_eq!(
        harness.project.undo().unwrap().as_deref(),
        Some("File change")
    );
    assert_eq!(harness.project.instances().count(), 0);

    // An undo and a redo in between: the step on top is an outside one again, but the
    // composer has acted on it, so what comes next is a new step.
    let mut harness = Harness::new();
    let first = harness.write("state/a.json", &dc_record(0.1));
    harness
        .project
        .apply_outside_changes_at(&[first], start)
        .unwrap();
    harness.project.undo().unwrap();
    harness.project.redo().unwrap();
    let later = harness.write("state/b.json", &dc_record(0.3));
    harness
        .project
        .apply_outside_changes_at(&[later], second)
        .unwrap();
    harness.project.undo().unwrap();
    assert_eq!(harness.project.instances().count(), 1);
}

const REQUEST: &str = "Add a bank";

/// Writes `state/<name>.json` and applies it as heard at `at`.
fn write_dc(harness: &mut Harness, name: &str, value: f32, at: Instant) {
    let path = harness.write(&format!("state/{name}.json"), &dc_record(value));
    harness
        .project
        .apply_outside_changes_at(&[path], at)
        .unwrap();
}

#[test]
fn groups_thirty_seconds_apart_in_one_request_are_one_step_with_its_label() {
    let mut harness = Harness::new();
    let start = Instant::now();
    let gap = Duration::from_secs(30);
    harness.project.begin_request(REQUEST);
    write_bank(&mut harness, start, gap);
    harness.project.end_request_at(start + gap * 3);
    assert_eq!(harness.project.undo().unwrap().as_deref(), Some(REQUEST));
    assert_eq!(harness.project.instances().count(), 0);
    assert_eq!(harness.project.undo().unwrap(), None);
}

#[test]
fn a_write_heard_just_after_the_end_joins_the_request() {
    let mut harness = Harness::new();
    let start = Instant::now();
    let end = start + Duration::from_secs(10);
    harness.project.begin_request(REQUEST);
    write_dc(&mut harness, "a", 0.1, start);
    harness.project.end_request_at(end);
    let late = Duration::from_millis(50);
    assert!(late < GROUPING_WINDOW);
    write_dc(&mut harness, "b", 0.2, end + late);

    assert_eq!(harness.project.undo().unwrap().as_deref(), Some(REQUEST));
    assert_eq!(harness.project.instances().count(), 0);
}

#[test]
fn undo_of_a_request_brings_back_every_file_it_touched() {
    let mut harness = Harness::new();
    let start = Instant::now();
    write_dc(&mut harness, "dc", 0.1, start);
    // Two seconds later: without the request, this would join the step above.
    let begin = start + Duration::from_secs(2);
    harness.project.begin_request(REQUEST);
    write_dc(&mut harness, "dc", 0.4, begin);
    write_bank(
        &mut harness,
        begin + Duration::from_secs(1),
        Duration::from_secs(20),
    );
    harness
        .project
        .end_request_at(begin + Duration::from_secs(60));

    assert_eq!(harness.project.undo().unwrap().as_deref(), Some(REQUEST));
    assert_eq!(harness.read("state/dc.json"), dc_record(0.1));
    assert!(!harness.path("state/bank").exists());
    assert_eq!(harness.project.instances().count(), 1);
    assert_eq!(harness.project.undo_label().as_deref(), Some("File change"));
}
