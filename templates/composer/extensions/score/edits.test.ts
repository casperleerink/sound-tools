import { expect, test } from "bun:test";
import type { ActionKey } from "../sdk";
import { editsOf } from "../song/edits";
import { clipOf, fakeSong, regionOf, tapeOf, trackOf } from "../song/fake";
import type { Music, Song } from "../song/model";
import { BAR, BEAT } from "../song/time";
import { chosenPassage, scoreEdits, tempoMarks } from "./edits";
import { actions } from "./keys";

/** What the track `index` of the song holds at `at`, the fader first. */
const childOf = (self: unknown, index: number, at: number) => (self as { children: { children: unknown[] }[] }).children[index]?.children[at];

/** A key as the window gives it: the score's actions with that key, from the top, until one does it. */
const press = (song: Song, key: ActionKey) => Object.entries(actions).find(([, action]) => action.keys?.includes(key) && action.run(song) !== false)?.[0] ?? null;

/** A song of one track with a clip of eight bars, at 100 bpm. */
const songOf = (piece = {}) => fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 8 * BAR)])] }, { piece: { tempo_map: { time_signatures: [{ signature: "4/4", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 100 }] }, ...piece } });

test("a rit. over chosen bars is written once where it goes is typed, held from their end; typing it again moves what holds it", () => {
  const f = songOf();
  const edits = scoreEdits(f.song);
  edits.addGlide(2 * BAR, 4 * BAR);
  expect([f.memory.typing, f.steps]).toEqual([{ kind: "target", tick: 2 * BAR, end: 4 * BAR }, []]);
  edits.typed(f.memory.typing!, "75");
  expect(f.piece.tempo_map.tempo_changes).toEqual([{ tick: 0, bpm: 100 }, { tick: 2 * BAR, bpm: 100, to: 75 }, { tick: 4 * BAR, bpm: 75 }]);
  f.memory.typing = { kind: "target", tick: 2 * BAR };
  edits.typed(f.memory.typing!, "120");
  expect(f.piece.tempo_map.tempo_changes).toEqual([{ tick: 0, bpm: 100 }, { tick: 2 * BAR, bpm: 100, to: 120 }, { tick: 4 * BAR, bpm: 120 }]);
  // Where it goes above where it starts makes it an accel.; the mark that held it says nothing new.
  expect(tempoMarks(f.piece.tempo_map.tempo_changes).map((mark) => mark.shows)).toEqual([true, false, false]);
  expect(f.steps).toEqual(["Add a rit.", "Change where the tempo goes"]);
});

test("typing nothing where a rit. goes takes it out, and the mark that held where it went", () => {
  const f = songOf();
  const edits = scoreEdits(f.song);
  edits.addGlide(2 * BAR, 3 * BAR);
  edits.typed(f.memory.typing!, "75");
  f.memory.typing = { kind: "target", tick: 2 * BAR };
  edits.typed(f.memory.typing!, "");
  expect(f.piece.tempo_map.tempo_changes).toEqual([{ tick: 0, bpm: 100 }]);
});

test("clearing where a rit. goes on a bar with a tempo mark and no rit. leaves the mark", () => {
  const f = songOf({ tempo_map: { time_signatures: [{ signature: "4/4", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 100 }, { tick: 4 * BAR, bpm: 72 }] } });
  const edits = scoreEdits(f.song);
  edits.addGlide(4 * BAR, 5 * BAR);
  edits.typed(f.memory.typing!, "");
  expect([f.piece.tempo_map.tempo_changes, f.steps]).toEqual([[{ tick: 0, bpm: 100 }, { tick: 4 * BAR, bpm: 72 }], []]);
});

test("a tempo mark is one step when typed, Escape adds nothing, and the tempo that already plays takes it out", () => {
  const f = songOf();
  const edits = scoreEdits(f.song);
  edits.addTempo(5 * BAR);
  edits.typed(f.memory.typing!, null);
  edits.addTempo(4 * BAR);
  expect(f.memory.typing).toEqual({ kind: "tempo", tick: 4 * BAR });
  edits.typed(f.memory.typing!, "72");
  expect(f.piece.tempo_map.tempo_changes).toEqual([{ tick: 0, bpm: 100 }, { tick: 4 * BAR, bpm: 72 }]);
  expect(f.steps).toEqual(["Add a tempo mark"]);
  f.memory.typing = { kind: "tempo", tick: 4 * BAR };
  edits.typed(f.memory.typing!, "100");
  expect(f.piece.tempo_map.tempo_changes).toEqual([{ tick: 0, bpm: 100 }]);
});

test("a tempo mark typed inside a rit. ends the rit. on its tempo, with no jump", () => {
  const f = songOf({ tempo_map: { time_signatures: [{ signature: "4/4", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 120, to: 60 }, { tick: 4 * BAR, bpm: 60 }] } });
  const edits = scoreEdits(f.song);
  edits.addTempo(2 * BAR);
  edits.typed(f.memory.typing!, "90");
  expect(f.piece.tempo_map.tempo_changes).toEqual([{ tick: 0, bpm: 120, to: 90 }, { tick: 2 * BAR, bpm: 90 }, { tick: 4 * BAR, bpm: 60 }]);
});

test("a time signature changes only its bars: a shorter bar loses its last beats and their notes, a longer one gains silent beats, and the music after keeps its beats", () => {
  const note = (start: number) => ({ start, length: BEAT, pitch: 60, velocity: 100 });
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR, [note(2 * BAR - BEAT), note(2 * BAR), note(3 * BAR + BEAT)])])] });
  const edits = scoreEdits(f.song);
  const starts = () => (childOf(f.self, 0, 1) as { state: { notes: { start: number }[] } }).state.notes.map((each) => each.start);
  edits.signature(2, 2, "3/4");
  expect(f.piece.tempo_map.time_signatures).toEqual([{ signature: "4/4", bars: 1 }, { signature: "3/4", bars: 1 }, { signature: "4/4", bars: 1 }]);
  expect(starts()).toEqual([2 * BAR - BEAT, 3 * BAR]);
  edits.signature(2, 2, "5/4");
  expect(starts()).toEqual([2 * BAR + BEAT, 3 * BAR + 2 * BEAT]);
  expect(edits.end()).toBe(4 * BAR + BEAT);
  // Nothing typed gives the bars the time signature of the bar before them.
  edits.signature(2, 2, "");
  expect(f.piece.tempo_map.time_signatures).toEqual([{ signature: "4/4", bars: 3 }]);
  expect(starts()).toEqual([2 * BAR, 3 * BAR + BEAT]);
  // Words the clock does not take, or the time signature the bars have, change nothing.
  const steps = f.steps.length;
  edits.signature(2, 2, "5 / 9");
  edits.signature(5, 6, "4/4");
  expect([f.steps.length, new Set(f.steps)]).toEqual([steps, new Set(["Change the time signature"])]);
});

test("the last bars in another time signature leave none of the old after the end, and a press in the beats they gain opens the track's clip, grown to the end", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR)])] });
  const edits = scoreEdits(f.song);
  edits.signature(4, 4, "5/4");
  expect(f.piece.tempo_map.time_signatures).toEqual([{ signature: "4/4", bars: 3 }, { signature: "5/4", bars: 1 }]);
  edits.openMusic("t00", 4 * BAR + BEAT / 2);
  expect([f.memory.below, childOf(f.self, 0, 1)]).toMatchObject([{ kind: "editor", clip: "t00/music" }, { state: { start: 0, length: 4 * BAR + BEAT } }]);
});

test("a track's notes closed, Delete takes no clip the score does not draw; a chosen section takes the key from the chosen bars", () => {
  const f = songOf({ sections: [{ bar: 2, name: "Verse" }] });
  const edits = scoreEdits(f.song);
  edits.openMusic("t00", BAR);
  press(f.song, "escape");
  press(f.song, "delete");
  expect(childOf(f.self, 0, 1)).toMatchObject({ name: "music" });
  edits.choose(3);
  editsOf(f.song).marks.pressMark({ kind: "section", bar: 2, tick: BAR }, { clicks: 1 });
  expect(press(f.song, "delete")).toBe("delete_mark");
});

test("chosen bars in a shorter time signature take the tempo changes after them along, and a fermata on a beat they lose", () => {
  const f = songOf({ tempo_map: { time_signatures: [{ signature: "4/4", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 100 }, { tick: 3 * BAR, bpm: 72 }], fermatas: [{ tick: 2 * BAR - BEAT, hold: 2 }] } });
  scoreEdits(f.song).signature(2, 3, "3/4");
  expect(f.piece.tempo_map).toEqual({ time_signatures: [{ signature: "4/4", bars: 1 }, { signature: "3/4", bars: 2 }, { signature: "4/4", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 100 }, { tick: 3 * BAR - 2 * BEAT, bpm: 72 }] });
});

test("a drag chooses beats in the beat of their time signature, and a fermata goes over one of them and a second time comes out", () => {
  const f = songOf({ tempo_map: { time_signatures: [{ signature: "4/4", bars: 1 }, { signature: "6/8", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 100 }] } });
  const edits = scoreEdits(f.song);
  edits.chooseAcross(BAR + 700, BAR + 800);
  expect(chosenPassage(f.song)).toMatchObject({ from: BAR + BEAT / 2, to: BAR + BEAT, first: 2, last: 2, whole: false });
  edits.toggleFermata(BAR + BEAT / 2);
  expect(f.piece.tempo_map.fermatas).toEqual([{ tick: BAR + BEAT / 2, hold: 2 }]);
  edits.toggleFermata(BAR + BEAT / 2);
  expect(f.piece.tempo_map.fermatas).toEqual([]);
});

test("a fermata's menu takes out that fermata, also one a longer bar left off its last beat", () => {
  const f = songOf();
  const edits = scoreEdits(f.song);
  edits.toggleFermata(2 * BAR - BEAT);
  edits.signature(2, 2, "5/4");
  edits.removeFermata(BAR + 3 * BEAT);
  expect(f.piece.tempo_map.fermatas).toEqual([]);
});

test("a key typed at a bar holds from it, one the music is already in adds nothing, and keys move with bars", () => {
  const f = songOf();
  const edits = scoreEdits(f.song);
  edits.typed({ kind: "key", bar: 1 }, "G");
  edits.typed({ kind: "key", bar: 5 }, "e minor");
  edits.typed({ kind: "key", bar: 3 }, "D");
  edits.typed({ kind: "key", bar: 3 }, "Bb major");
  edits.typed({ kind: "key", bar: 6 }, "nonsense");
  expect(f.self.state.keys).toEqual([{ bar: 1, key: "G major" }, { bar: 3, key: "Bb major" }, { bar: 5, key: "e minor" }]);
  edits.typed({ kind: "key", bar: 3 }, "");
  edits.addBars(2);
  expect(f.self.state.keys).toEqual([{ bar: 1, key: "G major" }, { bar: 6, key: "e minor" }]);
});

test("a value typed in one field lands on its own mark, whichever field is open", () => {
  const f = songOf();
  const edits = scoreEdits(f.song);
  edits.addTempo(8 * BAR);
  edits.typed({ kind: "tempo", tick: 4 * BAR }, "72");
  expect(f.piece.tempo_map.tempo_changes).toEqual([{ tick: 0, bpm: 100 }, { tick: 4 * BAR, bpm: 72 }]);
  expect(f.memory.typing).toEqual({ kind: "tempo", tick: 8 * BAR });
});

test("a bar added keeps the notes, the tempo map and the sections as one step, and the view where it is", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR, [{ start: 2 * BAR, length: BEAT, pitch: 60, velocity: 100 }])])] }, { piece: { sections: [{ bar: 3, name: "Theme" }] } });
  scoreEdits(f.song).addBars(2);
  expect(f.piece.sections).toEqual([{ bar: 4, name: "Theme" }]);
  expect(childOf(f.self, 0, 1)).toMatchObject({ state: { length: 5 * BAR, notes: [{ start: 3 * BAR }] } });
  expect(new Set(f.steps)).toEqual(new Set(["Add a bar"]));
  expect(f.shown).toEqual([]);
});

test("a bar added after the last bar of a run is in its time signature", () => {
  const f = songOf({ tempo_map: { time_signatures: [{ signature: "4/4", bars: 2 }, { signature: "3/4", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 100 }] } });
  scoreEdits(f.song).addBars(2, 1, true);
  expect(f.piece.tempo_map.time_signatures).toEqual([{ signature: "4/4", bars: 3 }, { signature: "3/4", bars: 1 }]);
});

test("a bar added at the end line makes the piece longer, also when its music ends inside the last bar", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 3 * BAR + BEAT)])] });
  const edits = scoreEdits(f.song);
  expect(edits.end()).toBe(4 * BAR);
  edits.addBars(4, 1, true);
  expect(edits.end()).toBe(5 * BAR);
});

test("a bar added after the last grows the track's clip to the end line, and its last note does not ring on", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR, [{ start: 3 * BAR, length: 2 * BAR, pitch: 60, velocity: 100 }])])] });
  const edits = scoreEdits(f.song);
  edits.addBars(4, 1, true);
  expect(childOf(f.self, 0, 1)).toMatchObject({ state: { length: 5 * BAR, notes: [{ start: 3 * BAR, length: BAR }] } });
  expect(edits.end()).toBe(5 * BAR);
});

test("taking out a bar where the end line already moves makes no clip", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, null, [{ start: 3 * BAR, length: BEAT, pitch: 60, velocity: 100 }])])] });
  const edits = scoreEdits(f.song);
  edits.removeBars(1, 1);
  expect((f.self as { children: { children: unknown[] }[] }).children[0]?.children.length).toBe(2);
  expect(edits.end()).toBe(3 * BAR);
});

test("audio that starts in a bar taken out starts where the bar was", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR)]), tapeOf("audio-1", [regionOf("voice", BAR + BEAT, 1)])] });
  scoreEdits(f.song).removeBars(2, 2);
  expect(childOf(f.self, 1, 1)).toMatchObject({ state: { start: BAR } });
});

test("a piece of audio and no clip gains a bar at its end", () => {
  const f = fakeSong({ children: [trackOf("t00"), tapeOf("audio-1", [regionOf("voice", 0, 8)])] });
  const edits = scoreEdits(f.song);
  expect(edits.end()).toBe(4 * BAR);
  edits.addBars(4, 1, true);
  expect(edits.end()).toBe(5 * BAR);
});

test("taking out the bar of the last clip moves the end line one bar, and no note before it plays longer", () => {
  const held = { start: 0, length: 2 * BAR, pitch: 60, velocity: 100 };
  const f = fakeSong({ children: [trackOf("t00", [clipOf("first", 0, BAR, [held]), clipOf("last", 2 * BAR, BAR)])] });
  const edits = scoreEdits(f.song);
  edits.removeBars(3, 3);
  expect(edits.end()).toBe(2 * BAR);
  expect(childOf(f.self, 0, 1)).toMatchObject({ state: { length: 2 * BAR, notes: [{ ...held, length: BAR }] } });
});

test("a press opens a track's clips made one, from the start to the end, with all their notes", () => {
  const note = { start: 0, length: BEAT, pitch: 60, velocity: 100 };
  const f = fakeSong({ children: [trackOf("t00", [clipOf("short", 0, null, [note]), clipOf("long", 4 * BAR, 4 * BAR, [note])])] });
  scoreEdits(f.song).openMusic("t00", 4 * BAR + BEAT);
  expect(f.memory.below).toEqual({ kind: "editor", clip: "t00/short" });
  expect((f.self as { children: { children: unknown[] }[] }).children[0]?.children).toMatchObject([{ tool: "fader" }, { name: "short", state: { start: 0, length: 8 * BAR, notes: [note, { ...note, start: 4 * BAR }] } }]);
});

test("a piece with no music still gains and loses bars, and a press past its end makes no clip", () => {
  const f = fakeSong({ children: [trackOf("t00")] });
  const edits = scoreEdits(f.song);
  edits.addBars(17);
  expect(edits.end()).toBe(17 * BAR);
  edits.removeBars(1, 2);
  expect(edits.end()).toBe(15 * BAR);
  edits.openMusic("t00", 15 * BAR + BEAT);
  expect(f.memory.below).toBe(null);
});

test("a press on a track opens its notes, in a new clip over the whole piece when it has none", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR)]), trackOf("t01")] });
  const edits = scoreEdits(f.song);
  edits.openMusic("t00", 2 * BAR + 100);
  expect(f.memory.below).toEqual({ kind: "editor", clip: "t00/music" });
  edits.openMusic("t01", 2 * BAR + 100);
  expect(f.memory.below).toEqual({ kind: "editor", clip: "t01/music" });
  expect(childOf(f.self, 1, 1)).toMatchObject({ state: { start: 0, length: 4 * BAR } });
});

test("chosen bars across time signatures come out as one step, all after them moving earlier, and the choice goes", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 6 * BAR, [{ start: 4 * BAR, length: BEAT, pitch: 60, velocity: 100 }])])] }, { piece: { tempo_map: { time_signatures: [{ signature: "4/4", bars: 2 }, { signature: "3/4", bars: 2 }, { signature: "4/4", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 100 }] } } });
  const edits = scoreEdits(f.song);
  edits.choose(2);
  edits.choose(3, true);
  expect(f.memory.passage).toEqual({ from: BAR, to: 2 * BAR + 3 * BEAT, tracks: null, pitches: null });
  expect(edits.removeBars(2, 3)).toBe(true);
  expect(f.piece.tempo_map.time_signatures).toEqual([{ signature: "4/4", bars: 1 }, { signature: "3/4", bars: 1 }, { signature: "4/4", bars: 1 }]);
  // Bar 2 of 4/4 and bar 3 of 3/4 are a bar and three beats.
  expect(childOf(f.self, 0, 1)).toMatchObject({ state: { notes: [{ start: 4 * BAR - BAR - 3 * BEAT }] } });
  expect([new Set(f.steps), f.memory.passage]).toEqual([new Set(["Remove bars"]), null]);
  // A bar stays.
  expect(edits.removeBars(1, 99)).toBe(false);
});

test("a bar added before the chosen bars moves the choice with them", () => {
  const f = songOf();
  const edits = scoreEdits(f.song);
  edits.chooseAcross(3 * BAR, 2 * BAR, null, true);
  edits.addBars(3);
  expect(f.memory.passage).toEqual({ from: 3 * BAR, to: 5 * BAR, tracks: null, pitches: null });
  edits.addBars(5, 1, true);
  expect(f.memory.passage).toEqual({ from: 3 * BAR, to: 5 * BAR, tracks: null, pitches: null });
});

test("Delete clears the notes of the chosen passage's tracks and cuts one ringing into it; the bars stay", () => {
  const note = (start: number, length = BEAT) => ({ start, length, pitch: 60, velocity: 100 });
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR, [note(BAR - BEAT, 2 * BEAT), note(BAR + BEAT), note(2 * BAR)])]), trackOf("t01", [clipOf("music", 0, 4 * BAR, [note(BAR + BEAT)])])] });
  // With nothing chosen, and with notes chosen in the editor, the key is not theirs.
  expect(press(f.song, "delete")).toBe(null);
  scoreEdits(f.song).choose(2, false, "t00");
  f.memory.notes = ["0"];
  expect(press(f.song, "delete")).not.toBe("clear_passage");
  f.memory.notes = [];
  expect(press(f.song, "delete")).toBe("clear_passage");
  expect(childOf(f.self, 0, 1)).toMatchObject({ state: { length: 4 * BAR, notes: [note(BAR - BEAT), note(2 * BAR)] } });
  expect(childOf(f.self, 1, 1)).toMatchObject({ state: { notes: [note(BAR + BEAT)] } });
  expect(f.steps).toEqual(["Clear the notes"]);
});

test("a copied passage of two tracks pastes from the chosen bar and track down, in place of what was there, as one step, and is chosen", () => {
  const note = (start: number) => ({ start, length: BEAT, pitch: 60, velocity: 100 });
  const track = (name: string, notes: ReturnType<typeof note>[]) => trackOf(name, [clipOf("music", 0, 8 * BAR, notes)]);
  const f = fakeSong({ children: [track("t00", [note(BAR)]), track("t01", [note(BAR + BEAT), note(4 * BAR + 2 * BEAT)]), track("t02", [])] });
  const edits = scoreEdits(f.song);
  edits.chooseAcross(BAR, 2 * BAR - 1, { from: "t01", to: "t00" });
  expect(press(f.song, "cmd-c")).toBe("copy_passage");
  edits.choose(5, false, "t01");
  expect(press(f.song, "cmd-v")).toBe("paste_passage");
  const notes = (index: number) => (childOf(f.self, index, 1) as { state: { notes: unknown[] } }).state.notes;
  expect([notes(1), notes(2)]).toEqual([[note(BAR + BEAT), note(4 * BAR)], [note(4 * BAR + BEAT)]]);
  expect([f.steps, f.memory.passage]).toEqual([["Paste"], { from: 4 * BAR, to: 5 * BAR, tracks: { from: "t01", to: "t02" }, pitches: null }]);
});

test("beats pasted on another beat replace only as many beats as were copied", () => {
  const note = (start: number, pitch: number) => ({ start, length: BEAT, pitch, velocity: 100 });
  const beats = (bar: number, pitch: number) => [0, 1, 2, 3].map((beat) => note(bar * BAR + beat * BEAT, pitch));
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR, [...beats(0, 60), ...beats(2, 62)])])] });
  const edits = scoreEdits(f.song);
  const track = { from: "t00", to: "t00" };
  edits.chooseAcross(BEAT, 2 * BEAT + 10, track);
  edits.copy(chosenPassage(f.song)!);
  edits.chooseAcross(2 * BAR + BEAT, 2 * BAR + BEAT, track);
  edits.paste(chosenPassage(f.song)!);
  const notes = (childOf(f.self, 0, 1) as { state: Music }).state.notes.filter((each) => each.start >= 2 * BAR);
  expect(notes.map((each) => each.pitch)).toEqual([62, 60, 60, 62]);
  expect(f.memory.passage).toEqual({ from: 2 * BAR + BEAT, to: 2 * BAR + 3 * BEAT, tracks: track, pitches: null });
});

test("a copy takes a take recorded over the track's clip along, and a paste leaves the track one clip", () => {
  const note = (start: number, pitch: number) => ({ start, length: BEAT, pitch, velocity: 100 });
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR, [note(BAR, 60)]), clipOf("take", BAR, BAR, [note(BEAT, 64)])])] });
  const edits = scoreEdits(f.song);
  edits.choose(2, false, "t00");
  edits.copy(chosenPassage(f.song)!);
  edits.choose(3, false, "t00");
  edits.paste(chosenPassage(f.song)!);
  expect((f.self as { children: { children: unknown[] }[] }).children[0]?.children).toMatchObject([
    { tool: "fader" },
    { name: "music", state: { start: 0, length: 4 * BAR, notes: [note(BAR, 60), note(BAR + BEAT, 64), note(2 * BAR, 60), note(2 * BAR + BEAT, 64)] } },
  ]);
});

test("a chosen note dragged to another track lands there at its pitch, added to what plays there, as one step, and stays chosen", () => {
  const note = (start: number, pitch: number) => ({ start, length: BEAT, pitch, velocity: 100 });
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR, [note(0, 72), note(0, 60)])]), trackOf("t01", [clipOf("music", 0, 4 * BAR, [note(BAR, 48)])])] });
  const edits = scoreEdits(f.song);
  edits.chooseNote("t00", note(0, 72));
  edits.move(chosenPassage(f.song)!, BAR, 1, (pitch) => pitch, false);
  const notes = (index: number) => (childOf(f.self, index, 1) as { state: Music }).state.notes;
  expect([notes(0), notes(1)]).toEqual([[note(0, 60)], [note(BAR, 48), note(BAR, 72)]]);
  expect([f.steps, f.memory.passage]).toEqual([["Move notes"], { from: BAR, to: BAR + BEAT, tracks: { from: "t01", to: "t01" }, pitches: { low: 72, high: 72 } }]);
});

test("notes of some pitches copy, paste and clear only those pitches, and Up moves them a semitone", () => {
  const note = (start: number, pitch: number) => ({ start, length: BEAT, pitch, velocity: 100 });
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR, [note(0, 72), note(0, 60), note(BAR, 74), note(BAR, 62)])])] });
  const edits = scoreEdits(f.song);
  const notes = () => (childOf(f.self, 0, 1) as { state: Music }).state.notes.map((each) => [each.start, each.pitch]);
  edits.chooseAcross(0, 0, { from: "t00", to: "t00" }, false, { low: 70, high: 80 });
  edits.copy(chosenPassage(f.song)!);
  edits.chooseAcross(BAR, BAR, { from: "t00", to: "t00" });
  edits.paste(chosenPassage(f.song)!);
  expect(notes()).toEqual([[0, 60], [0, 72], [BAR, 62], [BAR, 72]]);
  expect(press(f.song, "up")).toBe("passage_up");
  expect(notes()).toEqual([[0, 60], [0, 72], [BAR, 62], [BAR, 73]]);
  expect(press(f.song, "delete")).toBe("clear_passage");
  expect(notes()).toEqual([[0, 60], [0, 72], [BAR, 62]]);
});

test("a pasted passage brings its pedal and lanes, and what plays after it goes on as it did", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 5 * BAR)])] });
  const clip = () => (childOf(f.self, 0, 1) as { state: Music }).state;
  Object.assign(clip(), {
    pedal: [{ start: BAR, value: 127 }, { start: 2 * BAR - BEAT, value: 0 }, { start: 3 * BAR - BEAT, value: 127 }],
    bend: [{ tick: BAR, value: 0 }, { tick: 2 * BAR - 1, value: 4096 }],
    controllers: { 11: [{ tick: BAR + BEAT, value: 100 }] },
  });
  const edits = scoreEdits(f.song);
  edits.choose(2, false, "t00");
  edits.copy(chosenPassage(f.song)!);
  edits.choose(4, false, "t00");
  edits.paste(chosenPassage(f.song)!);
  expect(clip().pedal).toEqual([{ start: BAR, value: 127 }, { start: 2 * BAR - BEAT, value: 0 }, { start: 3 * BAR - BEAT, value: 127 }, { start: 4 * BAR - BEAT, value: 0 }, { start: 4 * BAR, value: 127 }]);
  expect(clip().bend).toEqual([{ tick: BAR, value: 0 }, { tick: 2 * BAR - 1, value: 4096 }, { tick: 3 * BAR - 1, value: 4096 }, { tick: 3 * BAR, value: 0 }, { tick: 4 * BAR - 1, value: 4096 }, { tick: 4 * BAR, value: 4096 }]);
  expect(clip().controllers).toEqual({ 11: [{ tick: BAR + BEAT, value: 100 }, { tick: 3 * BAR - 1, value: 100 }, { tick: 3 * BAR + BEAT, value: 100 }, { tick: 4 * BAR - 1, value: 100 }] });
});

test("a passage duplicated past the end lands right after it, the track's clip and the piece longer, and it chosen", () => {
  const note = { start: 7 * BAR, length: BAR, pitch: 60, velocity: 100 };
  const f = songOf();
  (childOf(f.self, 0, 1) as { state: { notes: unknown[] } }).state.notes.push(note);
  const edits = scoreEdits(f.song);
  edits.choose(8, false, "t00");
  expect(press(f.song, "cmd-d")).toBe("duplicate_passage");
  expect(childOf(f.self, 0, 1)).toMatchObject({ state: { start: 0, length: 9 * BAR, notes: [note, { ...note, start: 8 * BAR }] } });
  expect([edits.end(), f.memory.passage]).toEqual([9 * BAR, { from: 8 * BAR, to: 9 * BAR, tracks: { from: "t00", to: "t00" }, pitches: null }]);
});

test("a MIDI file of one part dropped on a track plays with what it has from the bar's start, pedal and all; one of two parts makes a track each; each one step, chosen", () => {
  const note = (start: number, pitch: number) => ({ start, length: BEAT, pitch, velocity: 100 });
  const part = (name: string, pitch: number) => ({ name, start: 0, length: BAR, notes: [note(BEAT, pitch)], pedal: [{ start: 0, value: 127 }] });
  const f = fakeSong({ children: [trackOf("t00", [clipOf("music", 0, 4 * BAR, [note(0, 60)])])] });
  const edits = scoreEdits(f.song);
  edits.drop([part("Lead", 72)], 3, "t00");
  expect(childOf(f.self, 0, 1)).toMatchObject({ name: "music", state: { start: 0, length: 4 * BAR, notes: [note(0, 60), note(2 * BAR + BEAT, 72)], pedal: [{ start: 2 * BAR, value: 127 }, { start: 3 * BAR, value: 0 }] } });
  expect(f.memory.passage).toEqual({ from: 2 * BAR, to: 3 * BAR, tracks: { from: "t00", to: "t00" }, pitches: null });
  edits.drop([part("Bass", 48), part("Lead", 72)], 5, "t00");
  const tracks = (f.self as { children: { name: string; state: { title?: string }; children: { tool: string; state: Music & { start: number } }[] }[] }).children.slice(1);
  expect(tracks.map((track) => [track.state.title, track.children.find((child) => child.tool === "timeline")?.state])).toMatchObject([
    ["Bass", { start: 0, notes: [note(4 * BAR + BEAT, 48)], pedal: [{ start: 4 * BAR, value: 127 }] }],
    ["Lead", { start: 0, notes: [note(4 * BAR + BEAT, 72)] }],
  ]);
  expect(f.steps).toEqual(["Import notes", "Import notes"]);
});
