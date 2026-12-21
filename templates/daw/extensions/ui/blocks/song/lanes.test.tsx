import { expect, test } from "bun:test";
import { act, find, h, press, render, type Drawn, type Node } from "../../../sdk";
import { clipOf, laneOf, tapeOf, trackOf } from "../../../song/fake";
import { memory as fresh, type Song } from "../../../song/model";
import { HEAD, laneGroups, pageOf, PLANE, TIME } from "../../../song/view";
import { LaneHeads, LaneTimes } from "./lanes";

type Self = Parameters<typeof pageOf>[0];
/** The song as the tests change it: its memory, one object as the window keeps it, and the context of the last run. */
const memory = fresh();
let last: Song | undefined;

/** The heads and the timeline of the song's page, with only the lanes in them. */
const Lanes = (self: Drawn<unknown>, ctx: Song) => {
  const song = { ...ctx, memory } as Song;
  last = song;
  const page = pageOf(self as unknown as Self, song);
  return (
    <row>
      <box key="heads" label="Tracks" w={HEAD} h={600} plane={{ y: PLANE }}>{laneGroups(page.rows).map((rows) => <LaneHeads page={page} rows={rows} />)}</box>
      <box key={PLANE} label="Timeline" w={1000} h={600} plane={TIME}>{laneGroups(page.rows).map((rows) => <LaneTimes page={page} rows={rows} />)}</box>
    </row>
  ) as Node;
};

const BAR = 3840;
/** The synth's two numbers these tests move, as its facts say them. */
const lane = (name: string, min: number, max: number, scale: "linear" | "log", value: number) => ({ kind: "number", name, label: name, min, max, scale, integer: false, lane: true, unit: null, default: value });
const synth = { name: "synth", tool: "instrument.synth", state: { cutoff_hz: 2000 }, children: [], facts: { title: "Synth", fields: [lane("cutoff_hz", 20, 20000, "log", 2000), lane("resonance", 0, 1, "linear", 0.2)] } };
const volume = laneOf("lane-vol", [{ tick: 0, value: -12 }, { tick: BAR, value: 0, curve: 0.5 }, { tick: 2 * BAR, value: -6 }, { tick: 3 * BAR, value: -6 }], "fader");
const cutoff = laneOf("lane-cut", [{ tick: 0, value: 400 }, { tick: 2 * BAR, value: 6000 }], "log");
const lfo = { name: "lfo-cut", tool: "lfo", state: { shape: "sine", rate: "1/2", low: 500, high: 4000, scale: "log" }, children: [] };
const song = () => ({
  name: "song",
  state: { order: ["t00", "t01", "audio-1"], solo: [], sidechains: [], limit_off: false, sections: [] },
  children: [
    trackOf("t00", [synth, clipOf("c00", 0, BAR), volume, cutoff], [{ lane: "lane-vol", target: "mix.gain_db" }, { lane: "lane-cut", target: "synth.cutoff_hz" }]),
    trackOf("t01", [synth, lfo], [{ lane: "lfo-cut", target: "synth.cutoff_hz" }]),
    { ...tapeOf("audio-1", [structuredClone(volume)]), state: { colour: "teal", title: "", automation: [{ lane: "lane-vol", target: "mix.gain_db" }] } },
  ],
});
/** The song drawn afresh with every track's lanes showing. */
const shown = () => {
  // The volume lane of Track 1 open: its points take the pointer.
  Object.assign(memory, fresh(), { lanes: ["t00", "t01", "audio-1"], point: { track: "t00", lane: "lane-vol", ticks: [] } });
  render(Lanes as never, song() as never);
};
/** The state of the child `name` of the track `track` after the last change. */
const childOf = (track: string, name: string) => (last!.children.find((each) => each.name === track) as unknown as { children: { name: string; tool: string; state: any }[] }).children.find((each) => each.name === name);
const pointsOf = (track: string, lane: string) => childOf(track, lane)?.state.points as { tick: number; value: number; curve?: number }[];

test("a track's lanes show under it: a head that says what each moves and what plays, the points of the open one, and a row to add one", () => {
  shown();
  expect(find("lane-name-t00-lane-vol")).toMatchObject({ label: "Menu of the Volume lane of Track 1" });
  expect(find("lane-name-t00-lane-cut")).toMatchObject({ label: "Menu of the Synth · Cutoff lane of Track 1" });
  expect(JSON.stringify(find("lane-head-t00-lane-vol"))).toContain('"live":{"op":"value","name":"t00/mix.gain_db"');
  expect(find("point-t00-lane-vol-3840")).toMatchObject({ label: "Point at 2.1, 0 dB", role: "button", value: false });
  expect(find("Add a lane to Track 1")).toBeDefined();
  // A line bends from beside a chosen point, and a flat one not at all.
  expect(find("bend-t00-lane-vol-3840")).toBeUndefined();
  press("point-t00-lane-vol-7680");
  expect(find("bend-t00-lane-vol-3840")).toBeDefined();
  expect(find("bend-t00-lane-vol-7680")).toBeUndefined();
  // A lane opens by a press: then its points take the pointer.
  expect(find("point-t00-lane-cut-0")).toBeUndefined();
  press("lane-t00-lane-cut", { x: 100 * BAR });
  expect(find("point-t00-lane-cut-0")).toMatchObject({ label: "Point at 1.1, 400 Hz" });
  expect(find("point-t00-lane-vol-0")).toBeUndefined();
});

test("an LFO's head picks its shape and rate, and its band's edges drag and step by the arrows", () => {
  shown();
  act("lfo-rate-t01-lfo-cut-1/4", "press");
  expect(childOf("t01", "lfo-cut")?.state.rate).toBe("1/4");
  act("lfo-shape-t01-lfo-cut-square", "press");
  expect(childOf("t01", "lfo-cut")?.state.shape).toBe("square");
  const high = childOf("t01", "lfo-cut")?.state.high;
  act("band-high-t01-lfo-cut", "increment", 1);
  expect(childOf("t01", "lfo-cut")?.state.high).toBeGreaterThan(high);
  // Dragged down a tenth of its travel, its low is a tenth lower on a log scale: 20 Hz to 20 kHz is three decades.
  act("band-low-t01-lfo-cut", "drag", { dy: 0.076 });
  expect(Math.round(childOf("t01", "lfo-cut")?.state.low)).toBe(Math.round(500 / 10 ** 0.3));
});

test("a point drags on the snap and in its unit, between its neighbours; alt-click removes it", () => {
  shown();
  // A tenth of the travel down from 0 dB, on the fader's scale.
  act("point-t00-lane-vol-3840", "drag", { dx: 500, dy: 0.076 });
  expect(pointsOf("t00", "lane-vol")[1]).toMatchObject({ tick: 4320, curve: 0.5 });
  expect(pointsOf("t00", "lane-vol")[1]!.value).toBe(-3.6);
  expect(find("point-t00-lane-vol-4320")).toMatchObject({ label: "Point at 2.1.3, −3.6 dB", value: true });
  act("point-t00-lane-vol-4320", "drag", { dx: 10 * BAR });
  expect(pointsOf("t00", "lane-vol")[1]?.tick).toBe(2 * BAR - 1);
  press("point-t00-lane-vol-0", { alt: true });
  expect(pointsOf("t00", "lane-vol").map((point) => point.tick)).toEqual([2 * BAR - 1, 2 * BAR, 3 * BAR]);
});

test("an edit of one lane draws only that lane again", () => {
  shown();
  // What a kept memo drew is the same element, not one drawn again.
  const [other, edited] = [find("lane-t00-lane-cut"), find("point-t00-lane-vol-0")];
  act("point-t00-lane-vol-3840", "drag", { dy: 0.076 });
  expect(find("lane-t00-lane-cut")).toBe(other);
  expect(find("point-t00-lane-vol-0")).not.toBe(edited);
});
