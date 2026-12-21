import { expect, test } from "bun:test";
import { editsOf } from "./edits";
import { clipOf, fakeSong, trackOf } from "./fake";
import { noteCommand } from "./notes";
import { BAR, BEAT } from "./time";

const note = (start: number, pitch = 60, velocity = 100, length = BEAT) => ({ start, length, pitch, velocity });
/** A song with the editor open on `t00/c00`, `length` long, holding `notes`. */
const open = (notes: ReturnType<typeof note>[], length: number | null = BAR, tick = 0) => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("c00", BAR, length, notes)])] }, { tick });
  f.memory.below = { kind: "editor", clip: "t00/c00" };
  return Object.assign(f, { edits: editsOf(f.song).notes("t00/c00"), notes: () => (f.self.children[0] as any).children[1].state.notes as ReturnType<typeof note>[] });
};

test("a double click adds a note on the grid, chosen, and a double click on it removes it", () => {
  const f = open([]);
  f.edits.pressEmpty({ x: 250, y: 127 - 64, clicks: 2, shift: false, cmd: false });
  expect(f.notes()).toEqual([note(240, 64, 100, BEAT / 2)]);
  expect(f.memory.notes.length).toBe(1);
  f.edits.remove(f.notes()[0]!);
  expect(f.notes()).toEqual([]);
  expect(f.steps).toEqual(["Add a note", "Delete notes"]);
});

test("a drag moves the chosen notes as one step, and with alt copies them, the copies chosen", () => {
  const f = open([note(0), note(BEAT, 62)]);
  f.edits.press(f.notes()[0]!, { shift: false, cmd: false, right: false });
  f.edits.move({ dx: BEAT / 2, dy: -2, alt: false });
  expect(f.notes()).toEqual([note(BEAT / 2, 62), note(BEAT, 62)]);
  f.edits.move({ dx: BEAT, dy: 0, alt: true });
  expect(f.notes().length).toBe(3);
  expect(f.memory.notes).toEqual([`${BEAT * 1.5}:62:${BEAT}:100`]);
  expect(f.steps).toEqual(["Move notes", "Copy notes"]);
});

test("copy, paste after the chosen, duplicate right after, and choose all work from the keys", () => {
  const f = open([note(0), note(BEAT)], 2 * BAR);
  noteCommand(f.song, "all");
  noteCommand(f.song, "copy");
  noteCommand(f.song, "paste");
  expect(f.notes().map((each) => each.start)).toEqual([0, BEAT, 2 * BEAT, 3 * BEAT]);
  noteCommand(f.song, "duplicate");
  expect(f.notes().map((each) => each.start)).toEqual([0, BEAT, 2 * BEAT, 3 * BEAT, 4 * BEAT, 5 * BEAT]);
  expect(f.steps).toEqual(["Paste notes", "Duplicate notes"]);
});

/** The length of the open clip of `open`. */
const lengthIn = (f: ReturnType<typeof open>) => (f.self.children[0] as any).children[1].state.length as number;

test("a paste goes to the playhead inside the clip, and one past its end grows it to the bar line after, in the same step", () => {
  const f = open([note(0)], BAR, BAR + 3 * BEAT);
  f.memory.copied = [note(0), note(2 * BEAT)];
  noteCommand(f.song, "paste");
  expect(f.notes().map((each) => each.start)).toEqual([0, 3 * BEAT, 5 * BEAT]);
  expect(f.memory.notes).toEqual([`${3 * BEAT}:60:960:100`, `${5 * BEAT}:60:960:100`]);
  expect([lengthIn(f), f.steps]).toEqual([2 * BAR, ["Paste notes"]]);
});

test("a chosen note stays chosen when the notes move in the list, and one an undo took is not chosen", () => {
  const f = open([note(0), note(BEAT, 64)]);
  f.memory.notes = [`${BEAT}:64:960:100`];
  (f.self.children[0] as any).children[1].state.notes.reverse();
  noteCommand(f.song, "louder");
  expect(f.notes().find((each) => each.pitch === 64)?.velocity).toBe(110);
  (f.self.children[0] as any).children[1].state.notes = [note(0)];
  expect(noteCommand(f.song, "louder")).toBe(false);
});

test("the values of the head are typed, and unreadable text changes nothing", () => {
  const f = open([note(0), note(BEAT, 64)]);
  noteCommand(f.song, "all");
  f.edits.typePitch("D4");
  expect(f.notes().map((each) => each.pitch)).toEqual([62, 66]);
  f.edits.typeLength("3/16");
  expect(f.notes()[0]!.length).toBe(3 * (BEAT / 4));
  f.edits.typeVelocity("90");
  f.edits.typeVelocity("loud");
  f.edits.typePitch("H2");
  expect(f.notes().map((each) => each.velocity)).toEqual([90, 90]);
  f.edits.typeStart(BAR + 2 * BEAT);
  expect(f.notes().map((each) => each.start)).toEqual([2 * BEAT, 3 * BEAT]);
  expect(f.steps).toEqual(["Move notes", "Resize notes", "Change velocity", "Move notes"]);
});

test("a point added in the bend lane lands on the grid at its height, and the last removed leaves it empty", () => {
  const f = open([]);
  f.edits.addPoint("bend", { x: 500, y: 0.25 });
  const clip = () => (f.self.children[0] as any).children[1].state;
  expect(clip().bend).toEqual([{ tick: 480, value: 4095 }]);
  f.edits.addPoint(7, { x: 0, y: 0 });
  expect(clip().controllers).toEqual({ 7: [{ tick: 0, value: 127 }] });
  f.edits.removePoint(7, 0);
  expect(clip().controllers).toEqual({});
});

test("a drag of the start keeps the end, down to 1/64, and shift-left and shift-right resize by the snap", () => {
  const f = open([note(BEAT)]);
  noteCommand(f.song, "all");
  f.edits.resizeStart({ dx: -BEAT / 2 });
  expect(f.notes()[0]).toEqual(note(BEAT / 2, 60, 100, 1.5 * BEAT));
  f.edits.resizeStart({ dx: 5 * BEAT });
  expect(f.notes()[0]).toEqual(note(2 * BEAT - BEAT / 16, 60, 100, BEAT / 16));
  noteCommand(f.song, "longer");
  noteCommand(f.song, "shorter");
  noteCommand(f.song, "shorter");
  expect(f.notes()[0]!.length).toBe(BEAT / 16);
  // The last changed nothing: no step.
  expect(f.steps).toEqual(["Resize notes", "Resize notes", "Resize notes", "Resize notes"]);
});

test("notes moved past 0 or the clip's end stop there together, keeping their rhythm, and none goes", () => {
  const f = open([note(0), note(BEAT, 64), note(3 * BEAT, 67)]);
  noteCommand(f.song, "all");
  noteCommand(f.song, "left");
  f.edits.move({ dx: -BEAT, dy: 0, alt: false });
  expect(f.notes().map((each) => each.start)).toEqual([0, BEAT, 3 * BEAT]);
  f.edits.move({ dx: 2 * BAR, dy: 0, alt: false });
  expect(f.notes().map((each) => each.start)).toEqual([BAR - 1 - 3 * BEAT, BAR - 1 - 2 * BEAT, BAR - 1]);
  f.edits.move({ dx: 0, dy: -100, alt: false });
  expect(f.notes().map((each) => each.pitch)).toEqual([67, 71, 74].map((pitch) => pitch + 127 - 74));
  expect(f.memory.notes.length).toBe(3);
});

test("quantize lines up with the song's grid in a clip that starts off it, and after a bar of 7/8", () => {
  const late = fakeSong({ children: [trackOf("t00", [clipOf("c00", 1000, BAR, [note(2 * BEAT + 10 - 1000)])])] });
  late.memory.below = { kind: "editor", clip: "t00/c00" };
  noteCommand(late.song, "quantize");
  expect((late.self.children[0] as any).children[1].state.notes[0].start + 1000).toBe(2 * BEAT);
  const piece = { tempo_map: { time_signatures: [{ signature: "7/8", bars: 1 }, { signature: "4/4", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 120 }] } };
  const seven = fakeSong({ children: [trackOf("t00", [clipOf("c00", 0, 2 * BAR, [note(4.5 * BEAT + 100)])])] }, { piece });
  seven.memory.below = { kind: "editor", clip: "t00/c00" };
  seven.memory.snap = BEAT;
  noteCommand(seven.song, "quantize");
  expect((seven.self.children[0] as any).children[1].state.notes[0].start).toBe(4.5 * BEAT);
});
