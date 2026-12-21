import { expect, test } from "bun:test";
import { act, find, h, render, type Card, type FilledStateOfTool, type Tools } from "../../sdk";
import { drawingOf } from "../display";
import { card as compressor } from "./cards/compressor";
import { card as delay } from "./cards/delay";
import { card as utility } from "./cards/utility";
import { curveArea } from "./dynamics";

/** The card of `tool` on `state` again, as after an edit from outside: its memory stays, its facts are the tool's; `held` the numbers a lane moves. */
const draw = <T extends keyof Tools>(card: Card<T, any>, tool: T, state: Partial<FilledStateOfTool<T>>, held: string[] = []) => render(card, { tool, state }, { held });
/** The card opened anew: its memory as the window first gives it. */
const open: typeof draw = (card, tool, state, held) => {
  render((() => <box />) as Card, { name: "other", state: {}, children: [] });
  return draw(card, tool, state, held);
};
/** What a press, act or drag changes, path and value, values to two decimals. */
const changes = (ops: ReturnType<typeof act>) => ops.map(([path, value]) => [path.at(-1), typeof value === "number" ? Math.round(value * 100) / 100 : value]);

const openCompressor = (held: string[] = [], state: object = {}) =>
  open(compressor, "compressor", { threshold_db: -18, ratio: 4, attack_ms: 10, release_ms: 120, knee_db: 6, makeup_db: 0, mix: 1, lookahead_ms: 0, ...state }, held);

test("compressor: the threshold's handle drags the threshold sideways, the ratio's drags the ratio up and down to two decimals", () => {
  openCompressor();
  const { w, h: tall } = curveArea();
  // The drawing is 60 dB across.
  expect(changes(act("Compressor threshold point", "drag", { dx: w / 6, dy: -40 }))).toEqual([["threshold_db", -8]]);
  openCompressor();
  // At -18 dB the ratio's handle travels one over the ratio from 1 - 60/18 at the bottom to 1 at the top:
  // a tenth up from 1/4 is 1/4 + 0.333, a ratio of 1.71.
  expect(changes(act("Compressor ratio point", "drag", { dx: 40, dy: -tall / 10 }))).toEqual([["ratio", 1.71]]);
});

const delayOf = (sync: boolean): Partial<FilledStateOfTool<"delay">> => ({ sync, division: "1/8", feel: "straight", time_ms: 250, feedback: 0.4, ping_pong: false, low_cut_hz: 100, high_cut_hz: 8000, mix: 0.3 });

test("delay: the handle on the second repeat drags the time and the feedback as one step", () => {
  open(delay, "delay", delayOf(false));
  const { w, h: tall } = drawingOf(4, true);
  // The second repeat is two gaps along: the time's whole travel is 0.8 of the drawing; the feedback 0.88 of it.
  const ops = act("Delay time and feedback", "drag", { dx: w * 0.08, dy: -tall * 0.088 });
  expect(ops.map(([path]) => path.at(-1))).toEqual(["time_ms", "feedback"]);
  expect(Math.round(ops[0]![1] as number)).toBe(Math.round(250 * 4000 ** 0.1));
  expect(changes(ops)[1]).toEqual(["feedback", 0.5]);
  expect(find("Delay Feel")).toBeUndefined();
});

const utilityOf = (state: Partial<FilledStateOfTool<"utility">> = {}): Partial<FilledStateOfTool<"utility">> => ({ gain_db: 0, pan: 0, width: 1, bass_mono: false, bass_mono_hz: 120, channels: "stereo", invert_left: false, invert_right: false, mute: false, ...state });

test("utility: the handle drags gain and pan as one step; the channels read left to right", () => {
  open(utility, "utility", utilityOf());
  const { w, h: tall } = drawingOf(4, true);
  // The pan's travel is a sound twice as wide as the speakers each side, the gain's 72 dB over 0.64 of the drawing.
  const widest = Math.atan(2) / (Math.PI / 4);
  expect(changes(act("Utility gain and pan", "drag", { dx: (w * 0.5) / (2 * widest), dy: (-tall * 0.64) / 6 }))).toEqual([["gain_db", 12], ["pan", 0.5]]);
  expect((find("Utility Channels") as { children?: { label?: string }[] } | undefined)?.children?.map((option) => option.label)).toEqual(["Utility Channels Left", "Utility Channels Stereo", "Utility Channels Right", "Utility Channels Swap"]);
});
