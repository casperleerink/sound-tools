import { expect, test } from "bun:test";
import { editsOf } from "./edits";
import { clipOf, fakeSong, trackOf } from "./fake";
import { withoutSignature, withSignature } from "./marks";
import { BAR, BEAT } from "./time";

test("the ruler's menu adds a tempo change at the tempo there, chosen with the playhead on it", () => {
  const f = fakeSong({ children: [] }, { piece: { tempo_map: { time_signatures: [], tempo_changes: [{ tick: 0, bpm: 90 }] } } });
  const { marks } = editsOf(f.song);
  const menu = marks.menuAt(2 * BAR + 200);
  expect(menu).toEqual({ tempo: 2 * BAR + 240, signature: 2 * BAR, section: 2 * BAR, removed: null });
  marks.addTempo(menu.tempo!);
  expect(f.piece.tempo_map.tempo_changes).toEqual([{ tick: 0, bpm: 90 }, { tick: 2 * BAR + 240, bpm: 90 }]);
  expect(f.memory.mark).toEqual({ kind: "tempo", bar: 3, tick: 2 * BAR + 240 });
  expect(f.clock.tick).toBe(2 * BAR + 240);
  expect(marks.menuAt(2 * BAR + 240).tempo).toBe(null);
  expect(f.steps).toEqual(["Add a tempo change"]);
});

test("a section added at the nearest bar line is named, and an empty name removes it", () => {
  const f = fakeSong({ children: [] });
  const { marks } = editsOf(f.song);
  marks.press({ x: BAR + 100, clicks: 2 });
  expect(f.piece.sections).toEqual([{ bar: 2, name: "Section 1" }]);
  expect(f.memory.renamingSection).toEqual({ bar: 2, tick: BAR });
  marks.nameSection("Verse");
  expect(f.piece.sections).toEqual([{ bar: 2, name: "Verse" }]);
  marks.pressMark({ kind: "section", bar: 2, tick: BAR }, { clicks: 2 });
  marks.nameSection("");
  expect(f.piece.sections).toEqual([]);
  expect(f.steps).toEqual(["Add a section", "Name a section", "Name a section"]);
});

test("a time signature change splits its run so nothing moves, and its removal joins the bars to the run before", () => {
  const split = withSignature([{ signature: "3/4", bars: 8 }], 3);
  expect(split).toEqual([{ signature: "3/4", bars: 2 }, { signature: "3/4", bars: 6 }]);
  expect(withoutSignature(split, 3)).toEqual([{ signature: "3/4", bars: 8 }]);
  const f = fakeSong({ children: [] });
  expect(editsOf(f.song).marks.addSignature(BAR / 4)).toBe(false);
  expect(editsOf(f.song).marks.addSignature(BAR * 2 - 100)).toBe(true);
  expect([f.memory.mark, f.clock.tick]).toEqual([{ kind: "signature", bar: 3, tick: 2 * BAR }, 2 * BAR]);
});

test("a mark dragged lands on the nearest bar line, or a tempo change on its tick, as one step that keeps it chosen; never onto another", () => {
  const f = fakeSong({ children: [] }, { piece: { sections: [{ bar: 2, name: "A" }, { bar: 5, name: "B" }], tempo_map: { time_signatures: [{ signature: "4/4", bars: 4 }, { signature: "3/4", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 120 }, { tick: BAR, bpm: 140 }] } } });
  const { marks } = editsOf(f.song);
  marks.pressMark({ kind: "section", bar: 2, tick: BAR }, { clicks: 1 });
  expect(marks.moveMark({ kind: "section", bar: 2, tick: BAR }, BAR + 300)).toBe(true);
  expect(f.piece.sections).toEqual([{ bar: 3, name: "A" }, { bar: 5, name: "B" }]);
  expect(f.memory.mark).toEqual({ kind: "section", bar: 3, tick: 2 * BAR });
  expect(marks.moveMark({ kind: "section", bar: 3, tick: 2 * BAR }, 2 * BAR)).toBe(false);
  marks.moveMark({ kind: "signature", bar: 5, tick: 4 * BAR }, -2 * BAR);
  expect(f.piece.tempo_map.time_signatures).toEqual([{ signature: "4/4", bars: 2 }, { signature: "3/4", bars: 3 }]);
  marks.moveMark({ kind: "tempo", bar: 2, tick: BAR }, BEAT, 150);
  expect(marks.moveMark({ kind: "tempo", bar: 1, tick: 0 }, BAR, 90)).toBe(true);
  expect(f.piece.tempo_map.tempo_changes).toEqual([{ tick: 0, bpm: 90 }, { tick: BAR + BEAT, bpm: 150 }]);
  expect(f.steps).toEqual(["Move a section", "Move a time signature change", "Move a tempo change", "Change the tempo"]);
});

test("after a bar of 7/8, L, a drag on the ruler and a press on it keep to the beats of the song", () => {
  const piece = { tempo_map: { time_signatures: [{ signature: "7/8", bars: 1 }, { signature: "4/4", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 120 }] } };
  const f = fakeSong({ children: [trackOf("t00", [clipOf("c00", 3.5 * BEAT, BAR)])] }, { piece });
  f.memory.snap = BEAT;
  const { marks } = editsOf(f.song);
  f.memory.selected = ["t00/c00"];
  marks.repeatChosen();
  expect(f.clock.repeat).toEqual({ from: 3.5 * BEAT, to: 7.5 * BEAT });
  marks.loop({ x: 3.5 * BEAT + 100, dx: 2 * BEAT - 200 });
  expect(f.clock.repeat).toEqual({ from: 3.5 * BEAT, to: 5.5 * BEAT });
  marks.press({ x: 4.5 * BEAT - 100, clicks: 1 });
  expect(f.clock.tick).toBe(4.5 * BEAT);
});
