#![allow(clippy::unwrap_used)]

//! The `Signals` processor in an engine: notes into an instrument and a source, a trigger and a
//! live control from the interface, a watch back to it, and the beat of the transport.

use std::f32::consts::TAU;

use sound_core::{
    AudioOutput, Automation, Connection, Engine, EngineConfig, EngineControl, EventOutput, Node,
    Ports, PrepareConfig, ProcessContext, Processor, Watch,
};
use sound_notes::{NoteEvent, Performed, Pitch, Velocity};
use sound_signals::{Bang, Cable, Code, Control, Kind, Machine, Signals, SignalsUpdate, Values};

mod score;
mod sound;

use sound::*;

const SAMPLE_RATE: u32 = 48_000;

/// Plays notes at frames from the start.
struct Score {
    notes: Vec<(usize, NoteEvent)>,
    frame: usize,
}

const SCORE_OUT: EventOutput<NoteEvent> = EventOutput::new(0);

impl Processor for Score {
    type Update = ();

    fn ports(&self) -> Ports {
        Ports::new().event_output(SCORE_OUT)
    }

    fn prepare(&mut self, _: &PrepareConfig) {}

    fn update(&mut self, (): &mut ()) {}

    fn process(&mut self, context: &mut ProcessContext<'_>) {
        let block = self.frame..self.frame + context.frames;
        for (frame, event) in &self.notes {
            if block.contains(frame) {
                context
                    .event_outputs
                    .push(SCORE_OUT, frame - self.frame, *event);
            }
        }
        self.frame += context.frames;
    }
}

fn on(pitch: u8) -> NoteEvent {
    NoteEvent::On {
        pitch: Pitch::new(pitch).unwrap(),
        velocity: Velocity::new(100).unwrap(),
    }
}

fn off(pitch: u8) -> NoteEvent {
    NoteEvent::Off {
        pitch: Pitch::new(pitch).unwrap(),
    }
}

struct Played {
    control: EngineControl,
    engine: Engine,
    signals: Node<Signals>,
    watches: Vec<Watch>,
}

/// An engine that plays `code` as `kind` to the device, with `notes` into it.
fn play(kind: Kind, code: Code, notes: Vec<(usize, NoteEvent)>) -> Played {
    let watches: Vec<Watch> = code.watches.iter().map(|_| Watch::new()).collect();
    let machine = Box::new(Machine::new(code, SAMPLE_RATE as f32));
    let signals = Signals::new(kind, machine, Values::default(), watches.clone());
    let (mut control, engine) = Engine::new(EngineConfig::new(SAMPLE_RATE, 2));
    let mut edit = control.edit();
    let signals = edit.add_processor("signals", signals).unwrap();
    edit.connect(Connection::to_device(signals.id(), Signals::OUTPUT, 0))
        .unwrap();
    if !notes.is_empty() {
        let score = edit
            .add_processor("score", Score { notes, frame: 0 })
            .unwrap();
        edit.connect(Connection::new(
            score.id(),
            SCORE_OUT,
            signals.id(),
            Signals::NOTES,
        ))
        .unwrap();
    }
    edit.commit().unwrap();
    Played {
        control,
        engine,
        signals,
        watches,
    }
}

impl Played {
    /// The left channel of the next `frames` frames.
    fn render(&mut self, frames: usize) -> Vec<f32> {
        let mut output = vec![0.0; frames * 2];
        for block in output.chunks_mut(64 * 2) {
            self.engine.process_block(block);
        }
        let status = self.control.poll().unwrap();
        assert_eq!((status.event_overflows, status.port_misuses), (0, 0));
        output.iter().step_by(2).copied().collect()
    }
}

fn loudest(samples: &[f32]) -> f32 {
    samples
        .iter()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
}

/// The frequency of a steady tone, from the first to the last upward zero crossing.
fn frequency(samples: &[f32]) -> f32 {
    let rises: Vec<usize> = (samples.windows(2).enumerate())
        .filter(|(_, pair)| pair[0] <= 0.0 && pair[1] > 0.0)
        .map(|(frame, _)| frame)
        .collect();
    match (rises.first(), rises.last()) {
        (Some(first), Some(last)) if last > first => {
            (rises.len() - 1) as f32 * SAMPLE_RATE as f32 / (last - first) as f32
        }
        _ => 0.0,
    }
}

fn sine_voice() -> Code {
    compile(|| {
        let level = adsr(gate(), 5.0, 50.0, 0.5, 100.0);
        0.2 * velocity() * level * sin(phasor(freq()) * TAU)
    })
}

/// A sine at the note that plays while the gate is up.
fn sine_note() -> Code {
    compile(|| 0.2 * sin(phasor(freq()) * TAU) * adsr(gate(), 1.0, 1.0, 1.0, 1.0))
}

#[test]
fn an_instrument_plays_each_note_at_its_pitch_until_its_release_is_over() {
    let notes = vec![(4_800, on(69)), (28_800, off(69))];
    let mut played = play(Kind::Instrument { voices: 4 }, sine_voice(), notes);
    let output = played.render(48_000);
    assert_eq!(loudest(&output[..4_800]), 0.0);
    let held = &output[9_600..28_800];
    assert!((frequency(held) - 440.0).abs() < 1.0, "{}", frequency(held));
    // The release is 100 ms: 4800 frames, and the voice is quiet after it.
    assert_eq!(loudest(&output[28_800 + 4_900..]), 0.0);
}

#[test]
fn a_pluck_into_a_delay_echoes_after_each_note_and_only_its_own() {
    let pluck = || 0.5 * sin(phasor(freq()) * TAU) * adsr(gate(), 1.0, 5.0, 0.0, 1.0);
    let once = compile(|| {
        let pluck = pluck();
        pluck + delay_up_to(pluck, 300.0, 300.0)
    });
    let twice = compile(|| {
        let pluck = pluck();
        pluck + delay_up_to(delay_up_to(pluck, 300.0, 300.0), 300.0, 300.0)
    });
    // 300 ms is 14400 frames.
    for (code, echo) in [(once, 14_400), (twice, 28_800)] {
        // Quiet from the end of the pluck, at 6 ms, until its echo. The first note is let go
        // of at once, the second is held past its echo.
        let notes = vec![
            (0, on(69)),
            (480, off(69)),
            (96_000, on(69)),
            (96_000 + echo + 4_800, off(69)),
        ];
        let mut played = play(Kind::Instrument { voices: 1 }, code, notes);
        let output = played.render(144_000);
        for note in [0, 96_000] {
            let quiet = loudest(&output[note + 960..note + echo - 400]);
            assert_eq!(quiet, 0.0, "{note} {echo}");
            let echoed = loudest(&output[note + echo..note + echo + 480]);
            assert!(echoed > 0.1, "{note} {echo}");
        }
    }
}

#[test]
fn a_released_voice_that_is_not_heard_ends_even_when_its_delays_hold_something() {
    fn note() -> Signal {
        0.2 * sin(phasor(freq()) * TAU) * adsr(gate(), 1.0, 1.0, 1.0, 1.0)
    }
    // An instrument hears no input, so its delays of 4 s hold only silence.
    let unused = || note() + delay(input(), 4_000.0) + delay(input(), 4_000.0);
    // A delay writes what is not a number as 0.
    let infinite = || note() + delay_up_to(1.0 / (gate() - gate()), 250.0, 250.0);
    // A pulse goes round for ever, and is not heard after the release.
    let unheard = || {
        let echo = feedback();
        let wet = delay_up_to(note() + echo.read(), 250.0, 250.0);
        echo.set(wet);
        wet * gate()
    };
    let sounds: [(fn() -> Signal, usize); 3] = [
        (unused, 0),
        (infinite, 0),
        // Quiet for as long as its delays reach, 250 ms.
        (unheard, 12_000),
    ];
    for (sound, late) in sounds {
        let code = compile(|| {
            let frames = feedback();
            frames.set(frames.read() + 1.0);
            watch("frames", frames.read());
            sound()
        });
        let notes = vec![(0, on(69)), (4_800, off(69))];
        let mut played = play(Kind::Instrument { voices: 1 }, code, notes);
        played.render(48_000);
        // It ends 50 ms after its release, and `late`. The watch shows it up to the block
        // before.
        let ends = (4_800 + 2_400 + late) as f32;
        let frames = played.watches[0].get();
        assert!(
            frames > ends - 128.0 && frames < ends + 128.0,
            "{late} {frames}"
        );
    }
}

#[test]
fn a_note_that_takes_a_held_voice_starts_its_envelope_again() {
    let code = compile(|| {
        let level = adsr(gate(), 10.0, 10.0, 0.5, 10.0);
        watch("shown", level);
        0.01 * level
    });
    // Eight voices, all held at their sustain: the ninth note takes the oldest.
    let mut notes: Vec<(usize, NoteEvent)> = (60..68).map(|pitch| (0, on(pitch))).collect();
    notes.push((4_800, on(72)));
    let mut played = play(Kind::Instrument { voices: 8 }, code, notes);
    played.render(4_800);
    assert_eq!(played.watches[0].get(), 0.5);
    // 5 ms of a 10 ms attack from 0.5 reaches the top.
    played.render(256);
    assert!(played.watches[0].get() > 0.9, "{}", played.watches[0].get());
}

#[test]
fn a_source_sounds_with_no_note_and_follows_the_newest_held_one() {
    // Before any note `gate` is 0, so this drone plays 110 Hz until a note comes.
    let code = compile(|| 0.2 * sin(phasor(mix(110.0, freq(), gate())) * TAU));
    let notes = vec![(24_000, on(69)), (36_000, on(81)), (42_000, off(81))];
    let mut played = play(Kind::One, code, notes);
    let output = played.render(48_000);
    assert!((frequency(&output[..24_000]) - 110.0).abs() < 1.0);
    assert!((frequency(&output[24_100..36_000]) - 440.0).abs() < 1.0);
    assert!((frequency(&output[36_100..42_000]) - 880.0).abs() < 1.0);
    // Letting go of the newest goes back to the one still held.
    assert!((frequency(&output[42_100..]) - 440.0).abs() < 1.0);
}

#[test]
fn a_release_when_the_list_of_what_waits_for_its_frame_is_full_lets_go_of_its_key_at_once() {
    let mut played = play(Kind::Instrument { voices: 8 }, sine_note(), Vec::new());
    let pitch = Pitch::new(69).unwrap();
    let velocity = Velocity::new(100).unwrap();
    let held = || {
        let event = NoteEvent::On { pitch, velocity };
        SignalsUpdate::Note(Performed::Send { event, at: 0 })
    };
    played.control.update(played.signals, held()).unwrap();
    played.render(64);
    // The same key again, from frame 48000 to 96000, waits in the list, which holds 256, with
    // triggers far ahead.
    let waiting = SignalsUpdate::Note(Performed::Play {
        pitch,
        velocity,
        at: 48_000,
        frames: 48_000,
    });
    played.control.update(played.signals, waiting).unwrap();
    for _ in 0..254 {
        let hit = SignalsUpdate::Trigger {
            index: 0,
            at: Some(u64::MAX),
        };
        played.control.update(played.signals, hit).unwrap();
        played.render(64);
    }
    assert!(loudest(&played.render(4_800)) > 0.1);
    let release = SignalsUpdate::Note(Performed::Send {
        event: NoteEvent::Off { pitch },
        at: 0,
    });
    played.control.update(played.signals, release).unwrap();
    // Past frame 48000, where the waiting note would start.
    assert_eq!(loudest(&played.render(48_000)[4_800..]), 0.0);
    // A newer note of the key plays on past frame 96000, where the waiting one would end.
    played.control.update(played.signals, held()).unwrap();
    assert!(loudest(&played.render(48_000)[38_400..]) > 0.1);
}

#[test]
fn a_live_control_glides_to_where_the_interface_puts_it() {
    let mut played = play(
        Kind::One,
        compile(|| live("x", 0.0, [0.0, 1.0])),
        Vec::new(),
    );
    assert_eq!(played.render(64)[63], 0.0);
    let live = SignalsUpdate::Live {
        index: 0,
        value: 1.0,
        at: None,
    };
    played.control.update(played.signals, live).unwrap();
    let output = played.render(1_920);
    // It takes 20 ms, 960 frames, and does not jump.
    assert!(output[479] > 0.4 && output[479] < 0.6, "{}", output[479]);
    assert_eq!(output[1_919], 1.0);
    let steps = output.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    assert!(steps.fold(0.0_f32, f32::max) < 0.002);
}

#[test]
fn a_live_control_stays_where_it_is_when_the_code_is_new() {
    let mut played = play(
        Kind::One,
        compile(|| live("x", 0.0, [0.0, 1.0])),
        Vec::new(),
    );
    let moved = SignalsUpdate::Live {
        index: 0,
        value: 1.0,
        at: None,
    };
    played.control.update(played.signals, moved).unwrap();
    played.render(1_920);
    // New code, with another live control first: `x` keeps its value under its name.
    let code = compile(|| {
        let y = live("y", 0.5, [0.0, 1.0]);
        live("x", 0.0, [0.0, 1.0]) + y
    });
    let new = SignalsUpdate::Set {
        machines: vec![Some(Box::new(Machine::new(code, SAMPLE_RATE as f32)))],
        values: Box::default(),
        watches: Vec::new(),
    };
    played.control.update(played.signals, new).unwrap();
    assert_eq!(played.render(1_920)[1_919], 1.5);
}

/// The update the behaviour sends when the code of a tool of `kind` is new.
fn new_code(kind: Kind, code: Code) -> SignalsUpdate {
    let made = || Some(Box::new(Machine::new(code.clone(), SAMPLE_RATE as f32)));
    SignalsUpdate::Set {
        machines: (0..kind.machines()).map(|_| made()).collect(),
        values: Box::default(),
        watches: Vec::new(),
    }
}

#[test]
fn new_code_fades_in_without_a_jump() {
    let mut played = play(Kind::One, compile(|| 0.5), Vec::new());
    played.render(640);
    let update = new_code(Kind::One, compile(|| -0.5));
    played.control.update(played.signals, update).unwrap();
    let output = played.render(1_920);
    let steps = output.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    // From 0.5 to -0.5 over 10 ms, 480 frames.
    assert!(steps.fold(0.0_f32, f32::max) < 0.003);
    assert_eq!(output[1_919], -0.5);
}

/// Sends one lane of automation, as a `lane` child does, for its first `blocks` blocks.
struct Lane {
    value: f32,
    blocks: usize,
}

const LANE_OUT: EventOutput<Automation> = EventOutput::new(0);

impl Processor for Lane {
    type Update = ();

    fn ports(&self) -> Ports {
        Ports::new().event_output(LANE_OUT)
    }

    fn prepare(&mut self, _: &PrepareConfig) {}

    fn update(&mut self, (): &mut ()) {}

    fn process(&mut self, context: &mut ProcessContext<'_>) {
        if self.blocks > 0 {
            self.blocks -= 1;
            let lane = Automation {
                parameter: 0,
                value: self.value,
            };
            context.event_outputs.push(LANE_OUT, 0, lane);
        }
    }
}

#[test]
fn a_lane_moves_a_param_and_the_record_takes_it_back_when_the_lane_stops() {
    let code = compile(|| param("tone", 0.25, [0.0, 1.0]));
    let mut values = Values::default();
    values.parameters[0] = 0.25;
    values.automated = vec![0];
    let machine = Box::new(Machine::new(code, SAMPLE_RATE as f32));
    let signals = Signals::new(Kind::One, machine, values, Vec::new());
    let (mut control, engine) = Engine::new(EngineConfig::new(SAMPLE_RATE, 2));
    let mut edit = control.edit();
    let signals = edit.add_processor("signals", signals).unwrap();
    let lane = edit
        .add_processor(
            "lane",
            Lane {
                value: 1.0,
                blocks: 100,
            },
        )
        .unwrap();
    edit.connect(Connection::to_device(signals.id(), Signals::OUTPUT, 0))
        .unwrap();
    edit.connect(Connection::new(
        lane.id(),
        LANE_OUT,
        signals.id(),
        Signals::AUTOMATION,
    ))
    .unwrap();
    edit.commit().unwrap();
    let mut played = Played {
        control,
        engine,
        signals,
        watches: Vec::new(),
    };
    // 100 blocks of 64 frames: the lane holds it at 1 after its 20 ms glide.
    let output = played.render(6_400);
    assert_eq!(output[6_399], 1.0);
    // Then no lane: back to the record.
    let output = played.render(1_920);
    assert_eq!(output[1_919], 0.25);
}

/// Every param at its default, and the first one moved by a lane.
fn defaults(code: &Code) -> Values {
    let mut values = Values::default();
    for (value, spec) in values.parameters.iter_mut().zip(&code.parameters) {
        *value = spec.default;
    }
    values.automated = vec![0];
    values
}

fn score_tool(kind: Kind, code: Code, other: Code) -> score::Tool {
    score::Tool {
        kind,
        values: defaults(&code),
        code,
        other,
    }
}

fn scored_instrument(bright: bool) -> Code {
    compile(|| {
        let cutoff = param("cutoff", 2000.0, [200.0, 8000.0]);
        let level = param("level", 0.5, [0.0, 1.0]);
        let x = live("x", 0.2, [0.0, 1.0]);
        let hit = trigger("hit");
        let level_of_note = adsr(gate(), 3.0, 30.0, 0.6, 40.0);
        let count = feedback();
        count.set(count.read() + onset() + hit);
        watch("count", count.read());
        watch("level", level_of_note);
        let mut tone = sin(phasor(freq()) * TAU) + 0.3 * phasor(pitch() * 2.0);
        if bright {
            tone = saturate(tone * 3.0);
        }
        0.2 * level * velocity() * level_of_note * lowpass(tone, cutoff, 0.7)
            + 0.01 * x * hold(noise(), hit)
    })
}

fn scored_source(low: f32) -> Code {
    compile(|| {
        let rate = param("rate", 3.0, [0.5, 10.0]);
        let x = live("x", 0.5, [0.0, 1.0]);
        let hits = trigger("hit") + trigger("other");
        let tick = rise(wrap(beat()).lt(0.5));
        let level = adsr(gate(), 2.0, 20.0, 0.5, 30.0);
        watch("beat", beat());
        let tone = sin(phasor(mix(low, freq(), gate())) * TAU) * (0.5 + 0.5 * level);
        0.2 * tone * (1.0 + x) + 0.3 * (tick + hits + onset()) + 0.01 * sin(phasor(rate) * TAU)
    })
}

fn scored_effect(stereo: bool) -> Code {
    if stereo {
        return compile(|| {
            let width = param("width", 0.5, [0.0, 1.0]);
            (input_right() * width, delay(input_left(), 3.0))
        });
    }
    compile(|| {
        let time = param("time", 120.0, [10.0, 400.0]);
        let again = param("again", 0.4, [0.0, 0.9]);
        let echo = feedback();
        let wet = delay(input() + echo.read() * again, time);
        echo.set(lowpass(wet, 3000.0, 0.7));
        mix(input(), wet, live("wet", 0.3, [0.0, 1.0]))
    })
}

/// A tape: a feedback through a filter and a buffer, read before it is set, and a lookup that
/// plays the tape back.
fn scored_tape(behind: f32) -> Code {
    compile(|| {
        let again = param("again", 0.6, [0.0, 0.9]);
        let tape = buffer(0.05);
        let echo = feedback();
        let back = echo.read();
        let head = phasor(20.0) * 2400.0;
        tape.write(head, input() + back * again);
        let old = tape.at(head - behind);
        echo.set(lowpass(old, 2500.0, 0.7));
        mix(input(), old + 0.2 * lookup(&tape, phasor(3.0)), 0.5)
    })
}

/// The hashes are of renders on macOS on Apple silicon: `sin` and `tan` are of the platform,
/// and may differ in their last bit elsewhere.
#[test]
#[cfg_attr(
    not(all(target_os = "macos", target_arch = "aarch64")),
    ignore = "hashes of macOS on Apple silicon"
)]
fn a_score_of_every_timing_renders_as_it_did() {
    let tools = [
        score_tool(
            Kind::Instrument { voices: 4 },
            scored_instrument(false),
            scored_instrument(true),
        ),
        score_tool(Kind::One, scored_source(110.0), scored_source(220.0)),
        score_tool(Kind::One, scored_effect(false), scored_effect(true)),
        score_tool(Kind::One, scored_tape(600.0), scored_tape(1_000.0)),
    ];
    let mut found = Vec::new();
    for tool in &tools {
        for buffer in [37, 512] {
            let (output, shown) = score::render(tool, buffer);
            found.push((score::hash(&output), score::hash(&shown)));
        }
    }
    let expected = [
        (5776360306822237945, 6672061644954794190),
        (9782693442129799630, 6622498506930331513),
        (9453197873779793825, 1517712285991712962),
        (16517895486679873485, 7353583470673154908),
        (7202922979984856391, 14695981039346656037),
        (8568832297698623357, 14695981039346656037),
        (9607617552142065038, 14695981039346656037),
        (13040295354306799557, 14695981039346656037),
    ];
    assert_eq!(found, expected);
}

/// Counts the frames from 0, as a sound reads it: `n` in frame `n`.
fn frame_count() -> Signal {
    let count = feedback();
    count.set(count.read() + 1.0);
    count.read()
}

/// 1 in the frames from `start` up to `end`.
fn between(count: Signal, start: f32, end: f32) -> Signal {
    count.lt(end) - count.lt(start)
}

/// An engine that plays `receiver` as `kind` to the device, joined by `join` to the source
/// `sender`, which plays nothing itself.
fn patched(
    sender: Code,
    (kind, receiver): (Kind, Code),
    join: impl FnOnce(&mut sound_core::Edit<'_>, Node<Signals>, Node<Signals>),
) -> Played {
    patched_in(
        EngineConfig::new(SAMPLE_RATE, 2),
        sender,
        (kind, receiver),
        join,
    )
    .0
}

/// [`patched`] in an engine of `config`, and the sender.
fn patched_in(
    config: EngineConfig,
    sender: Code,
    (kind, receiver): (Kind, Code),
    join: impl FnOnce(&mut sound_core::Edit<'_>, Node<Signals>, Node<Signals>),
) -> (Played, Node<Signals>) {
    let signals = |kind, code: Code| {
        let watches: Vec<Watch> = code.watches.iter().map(|_| Watch::new()).collect();
        let machine = Box::new(Machine::new(code, SAMPLE_RATE as f32));
        Signals::new(kind, machine, Values::default(), watches)
    };
    let (mut control, engine) = Engine::new(config);
    let mut edit = control.edit();
    let sender = edit
        .add_processor("sender", signals(Kind::One, sender))
        .unwrap();
    let receiver = edit
        .add_processor("receiver", signals(kind, receiver))
        .unwrap();
    edit.connect(Connection::to_device(receiver.id(), Signals::OUTPUT, 0))
        .unwrap();
    join(&mut edit, sender, receiver);
    edit.commit().unwrap();
    let played = Played {
        control,
        engine,
        signals: receiver,
        watches: Vec::new(),
    };
    (played, sender)
}

/// A [`Cable`] from `output` of `sender` into the controls of `receiver`, at `place`.
fn cable<From: sound_core::Event + sound_signals::Shown>(
    edit: &mut sound_core::Edit<'_>,
    (sender, output): (Node<Signals>, EventOutput<From>),
    (receiver, place): (Node<Signals>, u16),
) where
    Control: sound_signals::Placed<From>,
{
    let cable = edit
        .add_processor("cable", Cable::<From, Control>::default())
        .unwrap();
    edit.update(cable, place).unwrap();
    let input = Cable::<From, Control>::INPUT;
    edit.connect(Connection::new(sender.id(), output, cable.id(), input))
        .unwrap();
    let to = Signals::CONTROLS;
    let output = Cable::<From, Control>::OUTPUT;
    edit.connect(Connection::new(cable.id(), output, receiver.id(), to))
        .unwrap();
}

#[test]
fn a_bang_of_one_sound_fires_a_trigger_of_another_on_its_frame() {
    // Up from frame 100 to 103 and from 1000 on: a bang at each start, none while it stays up.
    let sender = compile(|| {
        let count = frame_count();
        output_bang(
            "hit",
            between(count, 100.0, 103.0) + 1.0 - count.lt(1_000.0),
        );
        0.0
    });
    let receiver = compile(|| {
        let _first = trigger("first");
        trigger("second")
    });
    let mut played = patched(sender, (Kind::One, receiver), |edit, sender, receiver| {
        cable::<Bang>(edit, (sender, Signals::bang(0)), (receiver, 1));
    });
    let output = played.render(2_048);
    let fired: Vec<usize> = (0..output.len()).filter(|&at| output[at] == 1.0).collect();
    assert_eq!(fired, [100, 1_000]);
}

#[test]
fn notes_a_sound_makes_from_a_signal_play_an_instrument_on_their_frames() {
    // A gate from frame 100 to 500, at A4 and an octave up from frame 300.
    let sender = compile(|| {
        let count = frame_count();
        let up = 1.0 - count.lt(300.0);
        output_notes(
            "notes",
            between(count, 100.0, 500.0),
            69.0 + up * 12.0,
            0.8.into(),
        );
        0.0
    });
    let receiver = compile(|| gate() * pitch() / 100.0);
    let kind = Kind::Instrument { voices: 2 };
    let mut played = patched(sender, (kind, receiver), |edit, sender, receiver| {
        let connection = Connection::new(
            sender.id(),
            Signals::notes(0),
            receiver.id(),
            Signals::NOTES,
        );
        edit.connect(connection).unwrap();
    });
    let output = played.render(1_024);
    let at = |frame: usize| (output[frame] * 100.0).round();
    assert_eq!(
        [at(99), at(100), at(299), at(300), at(499), at(500)],
        [0.0, 69.0, 69.0, 81.0, 81.0, 0.0]
    );
}

/// Plays a sound with the values a copy could get wrong: numbers too loud, and no numbers.
struct Odd {
    frame: usize,
}

const ODD_OUT: AudioOutput = AudioOutput::new(0);

impl Processor for Odd {
    type Update = ();

    fn ports(&self) -> Ports {
        Ports::new().audio_output(ODD_OUT)
    }

    fn prepare(&mut self, _: &PrepareConfig) {}

    fn update(&mut self, (): &mut ()) {}

    fn process(&mut self, context: &mut ProcessContext<'_>) {
        let odd = [0.25, 5.0, -7.0, f32::NAN, f32::INFINITY, -0.5];
        for channel in context.audio_outputs.get(ODD_OUT) {
            for (offset, sample) in channel.iter_mut().enumerate() {
                *sample = odd[(self.frame + offset) % odd.len()];
            }
        }
        self.frame += context.frames;
    }
}

/// An effect of `code` that hears [`Odd`] and the notes of `notes`.
fn hearing_odd(code: Code, notes: Vec<(usize, NoteEvent)>) -> Played {
    let watches: Vec<Watch> = code.watches.iter().map(|_| Watch::new()).collect();
    let machine = Box::new(Machine::new(code, SAMPLE_RATE as f32));
    let signals = Signals::new(Kind::One, machine, Values::default(), watches.clone());
    let (mut control, engine) = Engine::new(EngineConfig::new(SAMPLE_RATE, 2));
    let mut edit = control.edit();
    let signals = edit.add_processor("signals", signals).unwrap();
    let odd = edit.add_processor("odd", Odd { frame: 0 }).unwrap();
    let score = (edit.add_processor("score", Score { notes, frame: 0 })).unwrap();
    let odd = Connection::new(odd.id(), ODD_OUT, signals.id(), Signals::INPUT);
    let notes = Connection::new(score.id(), SCORE_OUT, signals.id(), Signals::NOTES);
    let out = Connection::to_device(signals.id(), Signals::OUTPUT, 0);
    for connection in [odd, notes, out] {
        edit.connect(connection).unwrap();
    }
    edit.commit().unwrap();
    Played {
        control,
        engine,
        signals,
        watches,
    }
}

#[test]
fn code_that_passes_its_input_plays_the_bytes_the_code_plays_and_leaves_the_same_after_it() {
    let notes = vec![(100, on(60)), (2_000, on(64)), (5_000, off(64))];
    let copied = hearing_odd(compile(input), notes.clone());
    // A watch makes it run as code.
    let run = hearing_odd(
        compile(|| {
            watch("x", input());
            input()
        }),
        notes,
    );
    let mut both = [copied, run];
    let render = |both: &mut [Played; 2], frames: usize| {
        let bits = |samples: Vec<f32>| samples.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
        let [copied, run] = both.each_mut().map(|played| bits(played.render(frames)));
        assert!(copied == run);
    };
    for played in &mut both {
        played.control.play();
    }
    render(&mut both, 9_600);
    for played in &mut both {
        played.control.stop();
    }
    render(&mut both, 4_800);
    // New code hears where the beat stopped, the key that is still down and no new note.
    for played in &mut both {
        let code = compile(|| beat() + hold(beat(), onset()) + pitch() * gate() / 1_000.0);
        let update = new_code(Kind::One, code);
        played.control.update(played.signals, update).unwrap();
    }
    render(&mut both, 1_920);
}
