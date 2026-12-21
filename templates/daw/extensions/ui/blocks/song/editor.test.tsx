import { expect, test } from "bun:test";
import { act, find, h, press, render, type Node, type Self } from "../../../sdk";
import type { song } from "../../../song";
import { clipOf, trackOf } from "../../../song/fake";
import { memory as fresh, type Memory, type Song } from "../../../song/model";
import { BAR, BEAT } from "../../../song/time";
import { pageOf } from "../../../song/view";
import { Editor } from "./editor";

type Drawn = Self<typeof song>;
type Shown = { start: number; length: number; pitch: number; velocity: number };
const note = (start: number, pitch = 60, velocity = 100, length = BEAT): Shown => ({ start, length, pitch, velocity });
const ROLL = "roll-t00-c00";

/** The editor of the clip `t00/c00` alone, as the song draws it, with the song's memory. */
function shown(notes: Shown[], { length = BAR as number | null, track = trackOf("t00", [clipOf("c00", BAR, length, notes)]), signatures = [{ signature: "4/4", bars: 1 }] } = {}) {
  let memory = undefined as unknown as Memory;
  const draw = (self: Drawn, ctx: Song) => {
    if (!("rolls" in ctx.memory)) Object.assign(ctx.memory, fresh(), { below: { kind: "editor", clip: "t00/c00" } });
    memory = ctx.memory;
    const clock = { ...ctx.clock, tempo_map: { ...ctx.clock.tempo_map, time_signatures: signatures } };
    return <Editor page={pageOf(self, Object.assign(Object.create(ctx), { clock }))} clip="t00/c00" />;
  };
  let self = { name: "song", state: { order: [], solo: [], sidechains: [], limit_off: false, sections: [] }, children: [track] } as unknown as Drawn;
  render(draw, self);
  return {
    get memory() { return memory; },
    /** The notes of the clip after the changes `ops` asked for, drawn again as the window draws them. */
    notes: () => ((self.children[0] as any).children[1].state.notes as Shown[]),
    apply(ops: ReturnType<typeof act>) {
      for (const [path, value] of ops) {
        let at: any = self;
        path.slice(0, -1).forEach((step) => (at = at[step]));
        at[path.at(-1)!] = value;
      }
      self = structuredClone(self);
      render(draw, self);
    },
    /** The row of the roll a pitch is on. */
    row: (pitch: number) => 127 - pitch - memory.rolls["t00/c00"]!.top,
  };
}

/** The words a part of the view shows. */
const words = (node: Node | undefined): string[] =>
  !node ? [] : node.t === "text" ? [node.text] : "children" in node && Array.isArray(node.children) ? node.children.flatMap((child) => words(child as Node)) : [];

test("the head says the chosen note only while one is chosen: its pitch, its start in the song, its length and velocity", () => {
  const editor = shown([note(BEAT / 4, 61, 90, 3 * (BEAT / 4)), note(BEAT, 64)]);
  expect(find("note-pitch")).toBeUndefined();
  editor.apply(press("note-0"));
  expect([find("note-pitch"), find("note-start"), find("note-length"), find("note-velocity")]).toMatchObject([{ value: "C#4" }, { value: "2.1.2" }, { value: "3/16" }, { value: "90" }]);
  editor.apply(press("note-1", { shift: true }));
  expect(editor.memory.notes.length).toBe(2);
  expect(find("note-pitch")).toMatchObject({ value: "C#4" });
  editor.apply(press(ROLL, { x: 3000, y: 0 }));
  expect(find("note-pitch")).toBeUndefined();
});

test("a drag of a chosen note moves every chosen one on the snap, up a row a pitch, as one change", () => {
  const editor = shown([note(0), note(BEAT, 64), note(2 * BEAT, 67)]);
  editor.apply(press("note-0"));
  editor.apply(press("note-2", { shift: true }));
  const ops = act("note-0", "drag", { dx: 250, dy: -2 });
  editor.apply(ops);
  expect(editor.notes()).toEqual([note(240, 62), note(BEAT, 64), note(2 * BEAT + 240, 69)]);
  expect(ops.length).toBeGreaterThan(0);
  expect(find("note-0")).toMatchObject({ value: true });
  expect(find("note-1")).toMatchObject({ value: false });
});

test("a right press on a note chooses it and opens the note menu; on empty roll with none chosen the menu adds and pastes", () => {
  const editor = shown([note(0), note(BEAT, 64)]);
  press(ROLL, { x: 3000, y: editor.row(50), right: true });
  expect([find("Add a note"), find("Cut")]).toMatchObject([{ role: "menuitem" }, undefined]);
  press("note-1", { right: true });
  expect(find("note-1")).toMatchObject({ value: true });
  editor.apply(act("Duplicate", "press"));
  expect(editor.notes().map((each) => each.start)).toEqual([0, BEAT, 2 * BEAT]);
  expect(find("Strength 100%")).toMatchObject({ value: true });
});

test("a drag of a velocity bar changes every chosen note, and a line across the lane draws velocities", () => {
  const editor = shown([note(0), note(BEAT), note(2 * BEAT)]);
  editor.apply(press("note-0"));
  editor.apply(press("note-1", { shift: true }));
  editor.apply(act("velocity-1", "drag", { dy: 30 }));
  expect(editor.notes().map((each) => each.velocity)).toEqual([70, 70, 100]);
  editor.apply(act(`${ROLL}-velocity`, "drag", { x: 0, y: 127 - 20, dx: 2 * BEAT, dy: -100 }));
  expect(editor.notes().map((each) => each.velocity)).toEqual([20, 70, 120]);
});

test("an edit of one note draws only its bar again: of 2,000 notes, the other bars' memos are kept", () => {
  const many = Array.from({ length: 2000 }, (_, at) => note(at * (BEAT / 4), 36 + ((at * 7) % 48), 100, BEAT / 4));
  const editor = shown(many, { length: null });
  const [far, near] = [find("note-1500"), find("note-5")];
  editor.apply(act("note-5", "drag", { dx: 0, dy: -1 }));
  expect(find("note-1500")).toBe(far);
  expect(find("note-5")).not.toBe(near);
});

/** The ticks of the clip where the roll draws a thin line: its beats and the snap's lines. */
function thinLines(node: Node | undefined): number[] {
  if (!node || typeof node !== "object") return [];
  const own = "lines" in node && Array.isArray(node.lines) ? node.lines.flatMap((line: { color: string; points: unknown }) => (line.color === "border" && Array.isArray(line.points) ? line.points.filter((_: number, at: number) => at % 4 === 0) : [])) : [];
  return [...own, ...("children" in node && Array.isArray(node.children) ? node.children.flatMap((child) => thinLines(child as Node)) : [])];
}

test("in 6/8 the ruler numbers the eighths, as the head counts them, and in 3/4 the roll draws every beat", () => {
  shown([], { length: 2880, track: trackOf("t00", [clipOf("c00", 2880, 2880, [])]), signatures: [{ signature: "6/8", bars: 1 }] });
  expect(words(find(`${ROLL}-numbers`)).filter((word) => word.startsWith("2."))).toEqual(["2.2", "2.3", "2.4", "2.5", "2.6"]);
  shown([], { length: 2 * 2880, track: trackOf("t00", [clipOf("c00", 0, 2 * 2880, [])]), signatures: [{ signature: "3/4", bars: 1 }] });
  // The beats of bar 2 of 3/4, in the clip's ticks drawn after the room before it.
  expect([3840, 4800].map((tick) => thinLines(find(`${ROLL}-grid`)).includes(tick + BEAT))).toEqual([true, true]);
});
