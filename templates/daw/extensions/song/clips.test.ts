import { expect, test } from "bun:test";
import { editsOf } from "./edits";
import { clipOf, fakeSong, laneOf, regionOf, tapeOf, trackOf } from "./fake";
import { BAR, BEAT } from "./time";

type Self = ReturnType<typeof fakeSong>["self"];
const note = (start: number, pitch = 60) => ({ start, length: BEAT, pitch, velocity: 100 });
const row = (self: Self, name: string) => (self.children as { name: string; children: { name: string; tool: string; state: any }[]; state: any }[]).find((each) => each.name === name)!;
const items = (self: Self, name: string) => row(self, name).children.filter((child) => child.tool === "timeline" || child.tool === "region");
const starts = (self: Self, name: string) => items(self, name).map((item) => item.state.start).sort((a, b) => a - b);

test("a clip's start dragged left keeps its notes where they are in the song, as one step", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("c00", 2 * BAR, BAR, [note(BEAT)])])] });
  const { clips } = editsOf(f.song);
  clips.choose(["t00/c00"]);
  clips.resizeStart({ dx: -BAR });
  const clip = items(f.self, "t00")[0]!;
  expect(clip.state).toMatchObject({ start: BAR, length: 2 * BAR });
  expect(clip.state.notes[0].start).toBe(BAR + BEAT);
  expect(f.steps).toEqual(["Resize clips"]);
  // Later than its first note it does not go.
  clips.resizeStart({ dx: 3 * BAR });
  expect(items(f.self, "t00")[0]!.state).toMatchObject({ start: 2 * BAR + BEAT, length: 3 * BEAT });
});

test("a clip made shorter cuts what starts past its end, and is at least a step of the snap", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("c00", 0, BAR, [note(0), note(3 * BEAT)])])] });
  const { clips } = editsOf(f.song);
  clips.choose(["t00/c00"]);
  clips.resizeEnd({ dx: -2 * BEAT });
  expect(items(f.self, "t00")[0]!.state.notes).toEqual([note(0)]);
  clips.resizeEnd({ dx: -BAR });
  expect(items(f.self, "t00")[0]!.state.length).toBe(BEAT / 4);
});

test("clips of two tracks paste at the playhead on the chosen track and the one under it", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("c00", 0, BAR)]), trackOf("t01", [clipOf("c00", 0, BAR)]), trackOf("t02", [clipOf("c00", 0, BAR)])] });
  const { clips } = editsOf(f.song);
  clips.choose(["t00/c00", "t01/c00"]);
  clips.command("copy");
  clips.choose(["t01/c00"]);
  f.clock.tick = 2 * BAR;
  clips.paste();
  expect([starts(f.self, "t00"), starts(f.self, "t01"), starts(f.self, "t02")]).toEqual([[0], [0, 2 * BAR], [0, 2 * BAR]]);
  expect(f.steps).toEqual(["Paste clips"]);
});

test("pasting notes needs the notes lane, and closing it keeps those notes out of the audio selection", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("c00", 0, BAR)]), tapeOf("audio-1", [regionOf("r", 0, 2)])] });
  const { clips } = editsOf(f.song);
  clips.choose(["t00/c00"]);
  clips.command("copy");
  clips.choose(["audio-1/r"]);
  clips.paste();
  expect(f.steps).toEqual([]);
  editsOf(f.song).tracks.showNotes("audio-1", true);
  clips.paste();
  expect(items(f.self, "audio-1")).toMatchObject([{ name: "r" }, { name: "notes-c00", tool: "timeline" }]);
  editsOf(f.song).tracks.showNotes("audio-1", false);
  clips.all();
  expect(f.memory.selected).toEqual(["audio-1/r", "t00/c00"]);
});

test("cut, paste and drag keep a vocal and its last notes clip on one track", () => {
  const f = fakeSong({ children: [tapeOf("audio-1", [regionOf("voice", 0, 2), clipOf("notes-keys", 0, BAR)]), trackOf("t00")] });
  const { clips } = editsOf(f.song);
  clips.all();
  clips.command("cut");
  f.clock.tick = BAR;
  clips.paste();
  expect(starts(f.self, "audio-1")).toEqual([BAR, BAR]);
  clips.move({ dx: 0, dy: 1, alt: false });
  expect(starts(f.self, "audio-1")).toEqual([BAR, BAR]);
  clips.choose(["audio-1/notes-keys"]);
  clips.command("cut");
  f.clock.tick = 2 * BAR;
  clips.paste();
  expect(starts(f.self, "audio-1")).toEqual([BAR, 2 * BAR]);
});

test("clips and regions are chosen, copied, pasted, nudged and deleted together", () => {
  const f = fakeSong({ state: { order: ["t00", "audio-1"] }, children: [trackOf("t00", [clipOf("c00", 0, BAR)]), tapeOf("audio-1", [regionOf("r", 0, 2)])] });
  const { clips } = editsOf(f.song);
  clips.all();
  expect(f.memory.selected).toEqual(["t00/c00", "audio-1/r"]);
  clips.command("copy");
  f.clock.tick = 2 * BAR;
  clips.paste();
  expect([starts(f.self, "t00"), starts(f.self, "audio-1")]).toEqual([[0, 2 * BAR], [0, 2 * BAR]]);
  clips.nudge(1);
  expect([starts(f.self, "t00"), starts(f.self, "audio-1")]).toEqual([[0, 2 * BAR + BEAT / 4], [0, 2 * BAR + BEAT / 4]]);
  clips.command("delete");
  expect([starts(f.self, "t00"), starts(f.self, "audio-1")]).toEqual([[0], [0]]);
  expect(f.steps).toEqual(["Paste clips", "Move clips", "Remove clips"]);
});

const volumeLane = (points: { tick: number; value: number }[]) => trackOf("t00", [clipOf("c00", BAR, BAR), laneOf("lane-vol", points, "fader")], [{ lane: "lane-vol", target: "mix.gain_db" }]);

test("a clip moved on its track takes its automation along, and the old place is a straight line", () => {
  const f = fakeSong({ children: [volumeLane([{ tick: 0, value: 0 }, { tick: BAR + BEAT, value: -12 }, { tick: 3 * BAR, value: 0 }])] });
  const { clips } = editsOf(f.song);
  clips.choose(["t00/c00"]);
  clips.move({ dx: 2 * BAR, dy: 0, alt: false });
  const points = row(f.self, "t00").children.find((child) => child.name === "lane-vol")!.state.points as { tick: number; value: number }[];
  expect(points.find((point) => point.tick === 3 * BAR + BEAT)?.value).toBe(-12);
  expect(points.some((point) => point.tick === BAR + BEAT)).toBe(false);
  expect(f.steps).toEqual(["Move clips"]);
});

test("a cut takes the automation under the clip and a paste puts it down; a delete leaves it", () => {
  const lane = [{ tick: 0, value: 0 }, { tick: BAR + BEAT, value: -12 }, { tick: 3 * BAR, value: 0 }];
  const pointsOf = (self: Self) => row(self, "t00").children.find((child) => child.name === "lane-vol")!.state.points as { tick: number; value: number }[];
  const cut = fakeSong({ children: [volumeLane(lane)] });
  const edits = editsOf(cut.song).clips;
  edits.choose(["t00/c00"]);
  edits.command("cut");
  expect(pointsOf(cut.self).some((point) => point.value === -12)).toBe(false);
  cut.clock.tick = 4 * BAR;
  edits.paste();
  expect(pointsOf(cut.self).find((point) => point.tick === 4 * BAR + BEAT)?.value).toBe(-12);
  const removed = fakeSong({ children: [volumeLane(lane)] });
  editsOf(removed.song).clips.choose(["t00/c00"]);
  editsOf(removed.song).clips.command("delete");
  expect(pointsOf(removed.self)).toEqual(lane);
});

test("audio dropped on a song with no audio track makes one for each file, named after it, in one step", () => {
  const f = fakeSong({ state: { order: ["t00"] }, children: [trackOf("t00")] });
  editsOf(f.song).clips.dropAudio(["assets/audio/kick.wav", "assets/audio/Snare Hit.aif"], { x: 2 * BEAT, y: 0.5 });
  expect(f.self.state.order).toEqual(["t00", "audio-1", "audio-2"]);
  expect([row(f.self, "audio-1").state.title, row(f.self, "audio-2").state.title]).toEqual(["kick", "Snare Hit"]);
  expect(items(f.self, "audio-2")[0]!.state).toMatchObject({ asset: "assets/audio/Snare Hit.aif", start: 2 * BEAT });
  expect(f.memory.selected).toEqual(["audio-1/region", "audio-2/region"]);
  expect(f.steps).toEqual(["Add audio"]);
});

test("clips dragged past tick 0 stop there together, and so do their starts", () => {
  const f = fakeSong({ children: [trackOf("t00", [clipOf("c00", BEAT, BAR), clipOf("c01", 2 * BAR, BAR)])] });
  const { clips } = editsOf(f.song);
  clips.all();
  clips.move({ dx: -BAR, dy: 0, alt: false });
  expect(starts(f.self, "t00")).toEqual([0, 2 * BAR - BEAT]);
  clips.move({ dx: BEAT, dy: 0, alt: false });
  clips.resizeStart({ dx: -BAR });
  expect(starts(f.self, "t00")).toEqual([0, 2 * BAR - BEAT]);
});

/** Two bars of 4/4, then 3/4: bars start at 0, 4, 8, 11 and 14 beats. */
const threeAfterFour = { tempo_map: { time_signatures: [{ signature: "4/4", bars: 2 }, { signature: "3/4", bars: 1 }], tempo_changes: [{ tick: 0, bpm: 120 }] } };

test("a Bar snap after a time signature change adds and nudges on the bar lines of the song", () => {
  const f = fakeSong({ children: [trackOf("t00")] }, { piece: threeAfterFour });
  f.memory.snap = BAR;
  const { clips } = editsOf(f.song);
  clips.add({ x: 11 * BEAT + 100, y: 0.5 });
  expect(items(f.self, "t00")[0]!.state).toMatchObject({ start: 11 * BEAT, length: 3 * BEAT });
  clips.nudge(1);
  expect(starts(f.self, "t00")).toEqual([14 * BEAT]);
  clips.nudge(-1);
  clips.nudge(-1);
  expect(starts(f.self, "t00")).toEqual([8 * BEAT]);
});
