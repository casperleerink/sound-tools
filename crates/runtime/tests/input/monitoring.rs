use std::sync::Arc;
use std::sync::atomic::Ordering;

use plugin_host::{PluginFormat, PluginRecord};
use runtime::input::{Devices, OpenedInput};
use runtime::templates;
use sound_core::Changes;
use sound_typescript::window::{Clock, Transport, Want};
use sound_typescript::{HEARD, Heard};

use crate::support::{Opened, SimulatedInput, id, open};

fn audio_track(devices: Devices, effect: Option<PluginFormat>) -> Opened {
    let folder = tempfile::tempdir().unwrap();
    templates::write(folder.path(), templates::named("DAW").unwrap()).unwrap();
    let plugin = effect.map(|format| {
        let plugins = folder.path().join("plugins");
        let plugin_id = match format {
            PluginFormat::Clap => {
                test_clap_plugin::install_into(&plugins);
                test_clap_plugin::PLUGIN_ID
            }
            PluginFormat::Vst3 => {
                test_vst3_plugin::install_into(&plugins);
                test_vst3_plugin::PLUGIN_ID
            }
        };
        PluginRecord::new(format, plugin_id, "voice").unwrap()
    });
    let mut song = open(folder, devices);
    song.press("song", "add-track-kind-Audio track");
    for want in song.tools.take_wants() {
        if let Want::Select { instance, .. } = want {
            song.selected = instance;
        }
    }
    assert_eq!(song.selected, Some(id("song/audio-1")));
    if let Some(plugin) = plugin {
        let mut changes = Changes::new();
        let effect = id("song/audio-1/chain/fx");
        changes.create(effect.clone(), plugin);
        song.project
            .set_json(
                &mut changes,
                id("song/audio-1/chain"),
                "chain",
                serde_json::json!({"order":["fx"]}),
            )
            .unwrap();
        song.project.commit("Add effect", changes).unwrap();
        song.until("the effect", |o| o.plugins.parameters(&effect).is_some());
    }
    song.settle();
    assert!(
        song.project.problems().is_empty(),
        "{:?}",
        song.project.problems()
    );
    song
}

#[test]
fn a_monitored_audio_track_plays_the_input_and_the_live_keyboard_through_one_effect() {
    for format in [PluginFormat::Clap, PluginFormat::Vst3] {
        let input = SimulatedInput::default();
        let mut song = audio_track(input.devices(), Some(format));
        assert_eq!(input.started.load(Ordering::Relaxed), 0);
        song.press("song", "monitor-audio-1");
        song.until("the microphone", |o| !o.input.input_levels().is_empty());
        song.settle();
        assert!(song.input.armed().is_empty());
        assert!(!song.input.is_recording());
        assert!(!song.project.engine().poll().unwrap().playing);

        let mic = 0.25 * test_plugin_support::EFFECT_GAIN;
        input.write_until(64, |_| [0.25, 0.5]);
        assert_eq!(song.render(64), vec![mic; 128], "{format:?}");

        let midi = song.input.midi_input().unwrap();
        assert!(midi.read(&[0x92, 60, 64]));
        assert!(midi.read(&[0xb2, 64, 64]));
        input.write_until(128, |_| [0.25, 0.5]);
        let samples = song.render(64);
        let together = mic + 64.0 / 127.0;
        assert!(
            (samples[0] - together).abs() < 0.0001,
            "{format:?} note: {}",
            samples[0]
        );
        assert!(
            (samples[1] - together).abs() < 0.0001,
            "{format:?} pedal: {}",
            samples[1]
        );

        song.press("song", "slot-fx-power");
        assert!(midi.read(&[0x82, 60, 0]));
        assert!(midi.read(&[0xb2, 64, 0]));
        input.write_until(192, |_| [0.25, 0.5]);
        assert_eq!(song.render(64), vec![0.25; 128]);
        song.press("song", "slot-fx-power");
        input.write_until(256, |_| [0.25, 0.5]);
        assert_eq!(song.render(64), vec![mic; 128]);
        song.press("song", "monitor-audio-1");
        song.until("the input to close", |o| o.input.input_levels().is_empty());
        assert!(midi.read(&[0x92, 62, 64]));
        midi.release_held();
        song.render(128);
        assert_eq!(song.loudest(64), 0.0);
        assert!(song.notices.is_empty(), "{:?}", song.notices);
    }
}

#[test]
fn an_effect_can_follow_another_tracks_clips_or_ignore_notes_and_releases_when_switched() {
    for format in [PluginFormat::Clap, PluginFormat::Vst3] {
        let mut song = audio_track(Devices::default(), Some(format));
        song.press("song", "solo-audio-1");
        song.play_midi(60);
        assert!(song.loudest(128) > 0.5);
        song.press("song", "notes-from-fx-t00");
        assert_eq!(song.loudest(128), 0.0);
        song.play_midi(62);
        assert_eq!(song.loudest(128), 0.0);
        song.start_playing();
        assert!(song.loudest(256) > 0.5);
        song.press("song", "notes-from-fx-");
        assert_eq!(song.loudest(128), 0.0);
        song.play_midi(64);
        assert_eq!(song.loudest(128), 0.0);
        song.press("song", "notes-from-fx-audio-1");
        song.play_midi(67);
        assert!(song.loudest(128) > 0.5);
        assert!(
            song.project.problems().is_empty(),
            "{:?}",
            song.project.problems()
        );
    }
}

fn record(song: &mut Opened) {
    let status = song.project.engine().poll().unwrap();
    let clock = Clock {
        time: status.frames as f64 / 48_000.0,
        transport: Transport {
            playing: status.playing,
            tick: status.playhead_tick.0,
            ..Transport::default()
        },
    };
    assert!(
        song.tools
            .action(&song.project, &id("song"), &["record".into()], clock)
    );
    song.tools
        .settle(&mut song.project, &mut Vec::new())
        .unwrap();
}

#[test]
fn one_audio_track_keeps_the_dry_input_and_keyboard_as_independent_clips() {
    let input = SimulatedInput::default();
    let mut song = audio_track(input.devices(), Some(PluginFormat::Clap));
    song.press("song", "solo-audio-1");
    song.press("song", "monitor-audio-1");
    song.until("the microphone", |o| !o.input.input_levels().is_empty());
    let supply = |song: &mut Opened| {
        input.write_until(song.engine.frames() + 2048, |_| [0.25, 0.5]);
        song.render(2048);
        song.poll();
    };
    record(&mut song);
    for _ in 0..6 {
        supply(&mut song);
    }
    assert!(song.input.is_recording());
    let midi = song.input.midi_input().unwrap();
    for message in [
        [0x90, 60, 65],
        [0xb0, 64, 127],
        [0xb0, 66, 127],
        [0xb0, 1, 96],
        [0xe0, 0, 96],
    ] {
        assert!(midi.read(&message));
    }
    for _ in 0..6 {
        supply(&mut song);
    }
    for message in [
        [0x80, 60, 0],
        [0xb0, 64, 0],
        [0xb0, 66, 0],
        [0xb0, 1, 0],
        [0xe0, 0, 64],
    ] {
        assert!(midi.read(&message));
    }
    supply(&mut song);
    record(&mut song);
    let notes = "song/audio-1/notes-rec-take-1";
    let audio = "song/audio-1/rec-sound-1";
    song.until("both clips", |song| {
        supply(song);
        !song.record(notes).is_null() && !song.record(audio).is_null()
    });
    let clip = song.record(notes);
    assert_eq!(clip["notes"].as_array().unwrap().len(), 1);
    assert_eq!(clip["notes"][0]["pitch"], 60);
    for (lane, value) in [
        (&clip["pedal"], 127),
        (&clip["controllers"]["66"], 127),
        (&clip["mod_wheel"], 96),
        (&clip["bend"], 4096),
    ] {
        assert!(
            lane.as_array()
                .unwrap()
                .iter()
                .any(|point| point["value"] == value),
            "{clip}"
        );
    }
    assert_eq!(song.record(audio)["asset"], "rec-sound-1.wav");
    song.press("song", "monitor-audio-1");
    song.press("song", "slot-fx-power");
    song.until("the dry vocal", |song| {
        song.project.engine().stop();
        song.start_playing();
        (song.loudest(24000) - 0.25).abs() < 0.001
    });
    song.press("song", "slot-fx-power");
    song.project.engine().stop();
    song.start_playing();
    assert!(song.loudest(24000) > 0.5);
    assert!(song.notices.is_empty(), "{:?}", song.notices);
    assert!(
        song.project.problems().is_empty(),
        "{:?}",
        song.project.problems()
    );
}

#[test]
fn a_quick_key_press_ends_at_the_effect() {
    let mut song = audio_track(Devices::default(), Some(PluginFormat::Clap));
    let midi = song.input.midi_input().unwrap();
    assert!(midi.read(&[0x90, 60, 64]));
    assert!(midi.read(&[0x80, 60, 0]));
    assert!(song.loudest(128) > 0.0);
    assert_eq!(song.loudest(64), 0.0);
}

#[test]
fn switching_tracks_releases_the_same_pitch_from_two_channels() {
    let mut song = audio_track(Devices::default(), Some(PluginFormat::Clap));
    let midi = song.input.midi_input().unwrap();
    assert!(midi.read(&[0x90, 60, 64]));
    assert!(song.loudest(64) > 0.0);
    assert!(midi.read(&[0x91, 60, 92]));
    assert!(song.loudest(64) > 0.0);
    song.selected = Some(id("song/t00"));
    song.poll();
    song.settle();
    song.settle();
    assert_eq!(song.loudest(64), 0.0);
}

#[test]
fn punching_in_records_at_the_playhead_even_with_lookahead_downstream() {
    let mut song = audio_track(SimulatedInput::default().devices(), None);
    let mut changes = Changes::new();
    song.project
        .set_json(
            &mut changes,
            id("song/limit"),
            "limiter",
            serde_json::json!({"lookahead_ms": 5}),
        )
        .unwrap();
    song.project.commit("Look ahead", changes).unwrap();
    song.start_playing();
    song.render(1024);
    let status = song.project.engine().poll().unwrap();
    assert!(status.latency > 0);
    record(&mut song);
    song.render(64);
    let heard = song
        .project
        .tap::<Heard>(&id("song/audio-1/rec"), HEARD)
        .unwrap();
    let mut events = Vec::new();
    heard.read(0, &mut events);
    assert_eq!(events, [(status.playhead_frame.0, Heard::Started)]);
}

#[test]
fn monitoring_follows_the_input_choice_and_is_independent_of_arming() {
    let input = SimulatedInput::default();
    let mut song = audio_track(input.devices(), None);
    song.press("song", "arm-audio-1");
    song.until("the microphone", |o| !o.input.input_levels().is_empty());
    song.settle();
    let hear = |song: &mut Opened, until, expected: [f32; 2]| {
        input.write_until(until, |_| [0.25, -0.5]);
        let samples = song.render(64);
        assert!(
            samples.chunks_exact(2).all(|frame| frame == expected),
            "{expected:?} vs {:?}",
            &samples[..6]
        );
    };
    hear(&mut song, 64, [0.; 2]);
    song.press("song", "monitor-audio-1");
    song.settle();
    song.press("song", "input-audio-1-1");
    hear(&mut song, 128, [-0.5; 2]);
    song.press("song", "input-audio-1-2");
    hear(&mut song, 192, [0.25, -0.5]);
    song.press("song", "monitor-audio-1");
    hear(&mut song, 256, [0.; 2]);
    assert!(!song.input.input_levels().is_empty());
    assert_eq!(input.openings.load(Ordering::Relaxed), 1);
    song.press("song", "arm-audio-1");
    song.until("the input to close", |o| o.input.input_levels().is_empty());
}

#[test]
fn losing_the_microphone_turns_monitoring_off_until_the_composer_retries() {
    let input = SimulatedInput::default();
    input.fails.store(true, Ordering::Relaxed);
    let mut song = audio_track(input.devices(), None);
    song.press("song", "monitor-audio-1");
    song.until("the failed opening", |o| !o.notices.is_empty());
    let rec = id("song/audio-1/rec");
    assert_eq!(
        song.project.watched(&rec, sound_typescript::MONITOR),
        Some(0.0)
    );
    input.fails.store(false, Ordering::Relaxed);
    song.press("song", "monitor-audio-1");
    song.until("the microphone", |o| !o.input.input_levels().is_empty());
    input.unplug();
    song.until("the input to close", |o| o.input.input_levels().is_empty());
    song.settle();
    assert_eq!(
        song.project.watched(&rec, sound_typescript::MONITOR),
        Some(0.0)
    );
    assert_eq!(input.started.load(Ordering::Relaxed), 2);
}

#[test]
fn reopening_a_monitored_song_leaves_the_microphone_closed() {
    let input = SimulatedInput::default();
    let folder = {
        let mut song = audio_track(input.devices(), None);
        song.press("song", "monitor-audio-1");
        song.until("the microphone", |o| !o.input.input_levels().is_empty());
        song.folder
    };
    let mut reopened = open(folder, input.devices());
    reopened.settle();
    assert_eq!(
        reopened
            .project
            .watched(&id("song/audio-1/rec"), sound_typescript::MONITOR),
        Some(0.0)
    );
    assert_eq!(input.started.load(Ordering::Relaxed), 1);
}

#[test]
fn monitoring_rejects_a_missing_channel_or_a_different_sample_rate_and_closes_the_input() {
    for (rate, channels, why) in [(48_000, 1, "channel 2"), (44_100, 2, "same sample rate")] {
        let devices = Devices {
            open_input: Some(Arc::new(move || {
                let (writer, reader) = sound_core::capture(rate, channels);
                let (input, live) = sound_core::live_input(rate, channels);
                Ok(OpenedInput {
                    stream: Some(Box::new((writer, input))),
                    reader,
                    live,
                    notice: None,
                })
            })),
            ..Devices::default()
        };
        let mut song = audio_track(devices, None);
        song.press("song", "input-audio-1-1");
        song.press("song", "monitor-audio-1");
        song.until("the input notice", |o| !o.notices.is_empty());
        assert!(song.notices[0].contains(why), "{:?}", song.notices);
        assert_eq!(
            song.project
                .watched(&id("song/audio-1/rec"), sound_typescript::MONITOR),
            Some(0.0)
        );
        assert!(song.input.input_levels().is_empty());
    }
}
