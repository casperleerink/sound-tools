use std::sync::atomic::Ordering;

use plugin_host::{PluginFormat, PluginRecord};
use runtime::input::Devices;
use runtime::templates;
use sound_core::Changes;
use sound_typescript::window::Want;
use sound_typescript::{HEARD, Heard, MONITOR};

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
    song
}

fn monitoring(song: &Opened) -> bool {
    song.project
        .watched(&id("song/audio-1/rec"), MONITOR)
        .unwrap()
        > 0.0
}

#[test]
fn a_live_mic_and_keyboard_play_through_the_effect_until_bypassed_or_rerouted() {
    for format in [PluginFormat::Clap, PluginFormat::Vst3] {
        let input = SimulatedInput::default();
        let mut song = audio_track(input.devices(), Some(format));
        song.press("song", "solo-audio-1");
        assert_eq!(input.started.load(Ordering::Relaxed), 0);
        song.press("song", "monitor-audio-1");
        song.until("the microphone", |o| !o.input.input_levels().is_empty());
        song.settle();
        assert!(!song.input.is_recording());
        assert!(!song.clock().transport.playing);

        let midi = song.input.midi_input().unwrap();
        assert!(midi.read(&[0x92, 60, 64]));
        assert!(midi.read(&[0xb2, 64, 64]));
        let mic = 0.25 * test_plugin_support::EFFECT_GAIN;
        input.write_until(64, |_| [0.25, 0.5]);
        let samples = song.render(64);
        for sample in &samples[..2] {
            assert!(
                (*sample - (mic + 64.0 / 127.0)).abs() < 0.0001,
                "{format:?} heard {sample} with mic {mic}"
            );
        }

        song.press("song", "slot-fx-power");
        assert!(midi.read(&[0x82, 60, 0]));
        assert!(midi.read(&[0xb2, 64, 0]));
        input.write_until(128, |_| [0.25, 0.5]);
        assert_eq!(song.render(64), vec![0.25; 128]);
        song.press("song", "slot-fx-power");
        input.write_until(192, |_| [0.25, 0.5]);
        assert_eq!(song.render(64), vec![mic; 128]);

        song.press("song", "monitor-audio-1");
        song.until("the input to close", |o| o.input.input_levels().is_empty());
        song.play_midi(60);
        assert!(song.loudest(128) > 0.5);
        song.press("song", "notes-from-fx-t00");
        assert_eq!(song.loudest(128), 0.0);
        song.play_midi(62);
        assert_eq!(song.loudest(128), 0.0);
        let vocal = song.selected.replace(id("song/t00"));
        song.settle();
        song.play_midi(63);
        assert_eq!(song.loudest(128), 0.0);
        song.selected = vocal;
        song.start_playing();
        assert!(song.loudest(256) > 0.5);
        song.press("song", "notes-from-fx-");
        song.play_midi(64);
        assert_eq!(song.loudest(128), 0.0);
        assert!(song.notices.is_empty(), "{:?}", song.notices);
    }
}

fn record(song: &mut Opened) {
    let clock = song.clock();
    assert!(
        song.tools
            .action(&song.project, &id("song"), &["record".into()], clock)
    );
    song.tools
        .settle(&mut song.project, &mut Vec::new())
        .unwrap();
}

#[test]
fn punching_in_keeps_dry_audio_and_notes_at_the_playhead_despite_effect_latency() {
    let input = SimulatedInput::default();
    let mut song = audio_track(input.devices(), Some(PluginFormat::Clap));
    song.press("song", "solo-audio-1");
    song.press("song", "monitor-audio-1");
    song.until("the microphone", |o| !o.input.input_levels().is_empty());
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

    song.record_for(&input, 12_000);
    song.play_midi(60);
    song.record_for(&input, 12_000);
    assert!(song.input.midi_input().unwrap().read(&[0x80, 60, 0]));
    song.settle();
    record(&mut song);
    let notes = "song/audio-1/notes-rec-take-1";
    song.until("both clips", |song| {
        song.record_for(&input, 2_048);
        !song.record(notes).is_null() && !song.record("song/audio-1/rec-sound-1").is_null()
    });
    assert_eq!(song.record(notes)["notes"][0]["pitch"], 60);
    song.press("song", "monitor-audio-1");
    song.press("song", "slot-fx-power");
    song.until("the dry vocal", |song| {
        song.project.engine().stop();
        song.start_playing();
        (song.loudest(24_000) - 0.5).abs() < 0.001
    });
    song.press("song", "slot-fx-power");
    song.project.engine().stop();
    song.start_playing();
    assert!(song.loudest(24_000) > 0.5);
    assert!(song.notices.is_empty(), "{:?}", song.notices);
}

#[test]
fn monitoring_follows_the_chosen_channels_and_stays_off_when_reopened() {
    let input = SimulatedInput::default();
    let folder = {
        let mut song = audio_track(input.devices(), None);
        song.press("song", "arm-audio-1");
        song.until("the microphone", |o| !o.input.input_levels().is_empty());
        song.settle();
        let hear = |song: &mut Opened, until, expected: [f32; 2]| {
            input.write_until(until, |_| [0.25, -0.5]);
            assert_eq!(song.render(64), expected.repeat(64));
        };
        hear(&mut song, 64, [0.; 2]);
        song.press("song", "monitor-audio-1");
        song.press("song", "input-audio-1-1");
        hear(&mut song, 128, [-0.5; 2]);
        song.press("song", "arm-audio-1");
        song.press("song", "input-audio-1-2");
        hear(&mut song, 192, [0.25, -0.5]);
        song.folder
    };
    let mut reopened = open(folder, input.devices());
    reopened.settle();
    assert!(!monitoring(&reopened));
    assert_eq!(input.started.load(Ordering::Relaxed), 1);
}

#[test]
fn losing_the_microphone_turns_monitoring_off_until_the_composer_retries() {
    let input = SimulatedInput::default();
    input.fails.store(true, Ordering::Relaxed);
    let mut song = audio_track(input.devices(), None);
    song.press("song", "monitor-audio-1");
    song.until("the failed opening", |o| !o.notices.is_empty());
    assert!(!monitoring(&song));
    input.fails.store(false, Ordering::Relaxed);
    song.press("song", "monitor-audio-1");
    song.until("the microphone", |o| !o.input.input_levels().is_empty());
    input.unplug();
    song.until("the input to close", |o| o.input.input_levels().is_empty());
    song.settle();
    assert!(!monitoring(&song));
    assert_eq!(input.started.load(Ordering::Relaxed), 2);
}

#[test]
fn monitoring_rejects_a_missing_channel_or_a_different_sample_rate_and_closes_the_input() {
    for (rate, channels, why) in [(48_000, 1, "channel 2"), (44_100, 2, "same sample rate")] {
        let devices = Devices {
            open_input: Some(SimulatedInput::default().opener(rate, channels)),
            ..Devices::default()
        };
        let mut song = audio_track(devices, None);
        song.press("song", "input-audio-1-1");
        song.press("song", "monitor-audio-1");
        song.until("the input notice", |o| !o.notices.is_empty());
        assert!(song.notices[0].contains(why), "{:?}", song.notices);
        assert!(!monitoring(&song));
        assert!(song.input.input_levels().is_empty());
    }
}
