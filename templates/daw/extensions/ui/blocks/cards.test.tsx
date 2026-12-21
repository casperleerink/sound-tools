import { expect, test } from "bun:test";
import { act, find, h, render, type Card, type Facts, type FilledStateOfTool, type Tools } from "../../sdk";
import { drawingOf } from "../display";
import { card as eq } from "./cards/eq";
import { card as filter } from "./cards/filter";

type Drawn = { drag?: { x?: unknown; y?: unknown } };
const dragOf = (label: string) => (find(label) as Drawn | undefined)?.drag;
/** The card of `tool` on `state` again, as after an edit from outside: its memory stays, its facts are the tool's. */
const draw = <T extends keyof Tools>(card: Card<T, any>, tool: T, state: Partial<FilledStateOfTool<T>>, options: { held?: string[]; facts?: Partial<Facts<T>> } = {}) => render(card, { tool, state }, options);
/** The card opened anew: its memory as the window first gives it. */
const open: typeof draw = (card, tool, state, options) => {
  render((() => <box />) as Card, { name: "other", state: {}, children: [] });
  return draw(card, tool, state, options);
};

const bands = (): FilledStateOfTool<"eq">["bands"] => [
  { on: true, shape: "low_cut", frequency_hz: 60, gain_db: 0, q: 0.71 },
  { on: true, shape: "bell", frequency_hz: 400, gain_db: -4, q: 1.2 },
  { on: true, shape: "bell", frequency_hz: 2500, gain_db: 5, q: 1 },
  { on: false, shape: "high_shelf", frequency_hz: 9000, gain_db: 3, q: 0.71 },
];
const openEq = (held: string[] = []) => open(eq, "eq", { bands: bands() }, { held });

test("eq: a drag of a handle changes frequency and gain as one step, and chooses its band", () => {
  openEq();
  const { w, h: tall } = drawingOf(6, true);
  // A tenth across is a third of a decade up; a sixth up of ±18 dB is 6 dB.
  const ops = act("Eq point 3", "drag", { dx: w / 10, dy: -tall / 6 });
  expect(ops.map(([path]) => path.join("."))).toEqual(["state.bands.2.frequency_hz", "state.bands.2.gain_db"]);
  expect(Math.round(ops[0]![1] as number)).toBe(Math.round(2500 * 10 ** 0.3));
  expect(ops[1]![1]).toBe(11);
  expect(find("Eq Gain")).toMatchObject({ value: 11 });
});

test("eq: a cut or a notch has no gain, so its handle moves only sideways", () => {
  openEq();
  expect([dragOf("Eq point 1")?.x !== undefined, dragOf("Eq point 1")?.y]).toEqual([true, undefined]);
  expect(act("Eq point 1", "drag", { dx: 40, dy: -40 }).map(([path]) => path.at(-1))).toEqual(["frequency_hz"]);
});

const openFilter = (held: string[] = []) =>
  open(filter, "filter", { cutoff_hz: 1000, resonance: 0.2 }, { held, facts: { peak_db: [-3, 12] } });

test("filter: a drag of the handle changes cutoff and resonance as one step, its height the resonance on the peak", () => {
  openFilter();
  const { w, h: tall } = drawingOf(4, true);
  // The peak goes from -3 to 12 dB over the resonance, on a drawing of 18 to -36 dB: 3.6 resonances tall.
  const ops = act("Filter cutoff and resonance", "drag", { dx: w / 10, dy: (-tall * 0.3) / 3.6 });
  expect(ops.map(([path, value]) => [path.at(-1), Math.round((value as number) * 100) / 100])).toEqual([["cutoff_hz", 1995.26], ["resonance", 0.5]]);
});
