import { expect, test } from "bun:test";
import { editsOf } from "./edits";
import { clipOf, fakeSong, laneOf, tapeOf, trackOf } from "./fake";
import { BAR } from "./time";

type Fake = ReturnType<typeof fakeSong>;
const named = (f: Fake, name: string) => (f.self.children as any[]).find((each) => each.name === name);
const names = (f: Fake, name: string) => named(f, name).children.map((child: { name: string }) => child.name);
const back = (name: string) => ({ name, tool: "bus", state: { title: "", colour: "teal", pre_fader: false }, children: [{ name: "chain", tool: "chain", state: { order: [], off: [] }, children: [] }] });

test("a track added has an instrument, effects, a fader, a recorder and a silent send into every return, in the next colour", () => {
  const f = fakeSong({ state: { order: ["t00"] }, children: [trackOf("t00"), back("ret-a")] });
  editsOf(f.song).tracks.add("instrument");
  const added = named(f, "track");
  expect(added.state).toMatchObject({ title: "Track 2", colour: "peach" });
  expect(names(f, "track")).toEqual(["synth", "chain", "mix", "rec", "send-ret-a"]);
  expect(added.children[4].state).toEqual({ gain_db: "-inf" });
  expect(f.self.state.order).toEqual(["t00", "track"]);
  expect(f.steps).toEqual(["Add a track"]);
});

test("three returns added have three names, each a silent send from every track, and the returns open", () => {
  const f = fakeSong({ children: [trackOf("t00"), tapeOf("audio-1")] });
  const { tracks } = editsOf(f.song);
  for (let times = 0; times < 3; times++) tracks.add("return");
  expect(["ret-a", "ret-b", "ret-c"].map((name) => named(f, name).state.title)).toEqual(["Return 1", "Return 2", "Return 3"]);
  expect(names(f, "audio-1").filter((name: string) => name.startsWith("send-"))).toEqual(["send-ret-a", "send-ret-b", "send-ret-c"]);
  expect(f.memory.returnsOpen).toBe(true);
});

test("a track is coloured, and deleted with the sends into it, its solo, its sidechains and what chose it", () => {
  const f = fakeSong({ state: { order: ["t00", "ret-a"], solo: ["ret-a"], sidechains: [{ effect: "t00/chain/comp", from: "ret-a", tap: "post_fader" }] }, children: [trackOf("t00", [{ name: "send-ret-a", tool: "fader", state: { gain_db: 0 } }]), back("ret-a")] });
  const { tracks } = editsOf(f.song);
  tracks.colour("t00", "sapphire");
  expect(named(f, "t00").state.colour).toBe("sapphire");
  f.memory.below = { kind: "track", name: "ret-a" };
  tracks.remove("ret-a");
  expect(names(f, "t00")).toEqual(["mix"]);
  expect(f.self.state).toMatchObject({ order: ["t00"], solo: [], sidechains: [] });
  expect(f.memory.below).toBe(null);
  expect(f.steps).toEqual(["Colour a track", "Delete a track"]);
});

test("a return deleted takes the lanes of the sends into it with it", () => {
  const send = { name: "send-ret-a", tool: "fader", state: { gain_db: 0 } };
  const f = fakeSong({ state: { order: ["t00"] }, children: [trackOf("t00", [send, laneOf("lane-send", [{ tick: 0, value: 0 }])], [{ lane: "lane-send", target: "send-ret-a.gain_db" }]), back("ret-a")] });
  editsOf(f.song).tracks.remove("ret-a");
  expect([names(f, "t00"), named(f, "t00").state.automation]).toEqual([["mix"], []]);
});

test("deleting a track can be cancelled and disconnects its keyboard and listeners when confirmed", async () => {
  const kept = fakeSong({ children: [trackOf("t00")] }, { answers: { confirm: false } });
  await editsOf(kept.song).tracks.askToRemove("t00");
  expect(named(kept, "t00")).toBeDefined();
  const effect = "audio-1/chain/fx";
  const gone = fakeSong({ state: { note_sources: [{ effect, from: "t00" }] }, children: [trackOf("t00"), tapeOf("audio-1")] }, { answers: { confirm: true } });
  const { tracks } = editsOf(gone.song);
  tracks.lockKeyboard("t00");
  await tracks.askToRemove("t00");
  expect(named(gone, "t00")).toBeUndefined();
  expect(gone.memory.keyboard).toBe(null);
  expect(gone.self.state.note_sources).toEqual([{ effect, from: "" }]);
});

test("arm opens the recorder's input, and R records every armed track and the keyboard on the chosen track", () => {
  const rec = { name: "rec", tool: "recorder", state: { channels: [] } };
  const f = fakeSong({ state: { order: ["t00", "audio-1"] }, children: [trackOf("t00", [rec]), tapeOf("audio-1", [rec])] });
  const { tracks } = editsOf(f.song);
  tracks.arm("audio-1");
  tracks.record();
  expect(f.sent).toEqual([
    [{ child: "audio-1/rec", number: "arm" }, 1],
    [{ child: "audio-1/rec", number: "record" }, 1],
    [{ child: "t00/rec", number: "record" }, 1],
  ]);
  expect(f.clock.asked).toBe(true);
  f.clock.playing = true;
  tracks.stopped();
  f.clock.playing = false;
  tracks.stopped();
  expect(f.memory.recording).toBe(null);
  expect(f.sent.slice(3)).toEqual([[{ child: "t00/rec", number: "record" }, 0], [{ child: "audio-1/rec", number: "record" }, 0]]);
});

test("a track renders onto an audio track under it that takes its fader, sends and their lanes, and mutes it", async () => {
  const f = fakeSong(
    { state: { order: ["t00", "t01"], solo: ["t00"] }, children: [trackOf("t00", [clipOf("c00", BAR, BAR), { name: "send-ret-a", tool: "fader", state: { gain_db: -6 } }, laneOf("lane-vol", [{ tick: 0, value: -3 }], "fader")], [{ lane: "lane-vol", target: "mix.gain_db" }]), trackOf("t01")] },
    { answers: { render: "Track 1.wav" } },
  );
  await editsOf(f.song).tracks.render("t00", ["t00/c00"], true);
  const audio = named(f, "audio-1");
  expect(audio.state).toMatchObject({ title: "Track 1 (audio)", automation: [{ lane: "lane-vol", target: "mix.gain_db" }] });
  expect(audio.children.map((child: { name: string }) => child.name)).toEqual(["rec", "chain", "mix", "send-ret-a", "lane-vol", "render"]);
  expect(audio.children.at(-1).state).toEqual({ asset: "Track 1.wav", start: BAR });
  expect(f.self.state).toMatchObject({ order: ["t00", "audio-1", "t01"], solo: ["t00", "audio-1"] });
  expect(named(f, "t00").children[0].state.mute).toBe(true);
  expect(f.steps).toEqual(["Render to audio track"]);
});

const chained = (order: string[], sidechains: { effect: string; from: string; tap: "pre_fx" | "post_fx" | "post_fader" }[] = []) =>
  fakeSong({ state: { sidechains }, children: [trackOf("t00", [{ name: "chain", tool: "chain", state: { order, off: [] }, children: order.map((name) => ({ name, tool: "eq", state: {}, children: [] })) }]), trackOf("t01")] });
const order = (f: Fake) => named(f, "t00").children[1].state;

test("an effect added joins the chain last, chosen; it moves a step, before another, or last", () => {
  const f = chained(["eq", "comp"]);
  const effects = editsOf(f.song).effects("t00");
  effects.add("reverb");
  expect(f.offers).toEqual([["reverb", "t00/chain/reverb", "Add an effect"]]);
  expect(order(f).order).toEqual(["eq", "comp", "reverb"]);
  expect(f.memory.effect).toEqual({ track: "t00", name: "reverb" });
  effects.step("reverb", -1);
  expect(order(f).order).toEqual(["eq", "reverb", "comp"]);
  effects.moveBefore("eq", null);
  expect(order(f).order).toEqual(["reverb", "comp", "eq"]);
  effects.step("eq", 1);
  expect(f.steps).toEqual(["Add an effect", "Move an effect", "Move an effect"]);
});

test("a sidechain from its own track keys before its effects, from another after them, and Off takes it away", () => {
  const f = chained(["comp"]);
  const effects = editsOf(f.song).effects("t00");
  effects.sidechain("comp", "t00");
  expect(f.self.state.sidechains).toEqual([{ effect: "t00/chain/comp", from: "t00", tap: "pre_fx" }]);
  effects.sidechain("comp", null);
  effects.sidechain("comp", "t01");
  effects.tap("comp", "post_fader");
  expect(f.self.state.sidechains).toEqual([{ effect: "t00/chain/comp", from: "t01", tap: "post_fader" }]);
  expect(f.steps).toEqual(["Turn on sidechain", "Turn off sidechain", "Turn on sidechain", "Change sidechain tap"]);
});

/** Track 1 with `chain` holding an EQ and a compressor, a lane on the EQ, an LFO on the compressor and a lane on its volume. */
const automated = () => {
  const f = chained(["eq", "comp"]);
  const t00 = named(f, "t00");
  t00.children.push(laneOf("lane-eq", [{ tick: 0, value: 0 }]), { name: "lfo-comp", tool: "lfo", state: {}, children: [] }, laneOf("lane-vol", [{ tick: 0, value: 0 }]));
  t00.state.automation = [{ lane: "lane-eq", target: "chain/eq.bands[0].gain_db" }, { lane: "lfo-comp", target: "chain/comp.ratio" }, { lane: "lane-vol", target: "mix.gain_db" }];
  return f;
};

test("an effect removed or replaced takes the lanes of its numbers with it, in the same step", () => {
  const f = automated();
  const effects = editsOf(f.song).effects("t00");
  effects.remove("eq");
  expect(named(f, "t00").state.automation.map(({ lane }: { lane: string }) => lane)).toEqual(["lfo-comp", "lane-vol"]);
  expect(names(f, "t00")).toEqual(["mix", "chain", "lfo-comp", "lane-vol"]);
  effects.replace("delay", "comp");
  expect(names(f, "t00")).toEqual(["mix", "chain", "lane-vol"]);
  expect(f.steps).toEqual(["Remove an effect", "Change an effect"]);
});

test("R, then Stop before the engine plays, or an engine that never plays, puts Record back off, and the next Play records nothing", () => {
  const rec = { name: "rec", tool: "recorder", state: { channels: [] } };
  const stop = fakeSong({ state: { order: ["t00"] }, children: [trackOf("t00", [rec])] }, { tick: BAR });
  editsOf(stop.song).tracks.record(0);
  stop.clock.jump(0);
  editsOf(stop.song).tracks.stopped(100);
  stop.clock.playing = true;
  editsOf(stop.song).tracks.stopped(200);
  expect(stop.memory.recording).toBe(null);
  expect(stop.sent).toEqual([[{ child: "t00/rec", number: "record" }, 1], [{ child: "t00/rec", number: "record" }, 0]]);
  const silent = fakeSong({ state: { order: ["t00"] }, children: [trackOf("t00", [rec])] });
  editsOf(silent.song).tracks.record(0);
  editsOf(silent.song).tracks.stopped(1000);
  expect(silent.memory.recording).not.toBe(null);
  editsOf(silent.song).tracks.stopped(3000);
  expect(silent.memory.recording).toBe(null);
});
