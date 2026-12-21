import { expect, test } from "bun:test";
import { act, defaultStates, find, h, press, render, type Card, type FilledStateOfTool } from "../../sdk";
import { card } from "./cards/wavetable";

/** A group the record gives is all the card sees of it, as in the window: these fill the rest. */
const NEW = defaultStates.wavetable as FilledStateOfTool<"wavetable">;
const open = (state: Partial<FilledStateOfTool<"wavetable">> = {}, held: string[] = []) => {
  render((() => <box />) as Card, { name: "other", state: {}, children: [] });
  return render(card, { tool: "wavetable", state }, { facts: { tables: [] }, held });
};
const marked = (page: string) => JSON.stringify(find(`Wavetable ${page}`)).includes('"w":4');
const named = (ops: [readonly (string | number)[], unknown][]) => ops.map(([path, value]) => [path.slice(1).join("."), typeof value === "number" ? Math.round(value * 100) / 100 : value]);

test("wavetable: a page is marked by what it shows, not by what the folded card shows", () => {
  open({ osc_1: { ...NEW.osc_1, position: 0.9, table: "vowels" }, filter_1: { ...NEW.filter_1, cutoff_hz: 400 } });
  press("More of Wavetable");
  expect(["Osc", "Voice", "Filter", "Env", "LFO", "Matrix"].map(marked)).toEqual([false, false, false, false, false, false]);
  open({ osc_1: { ...NEW.osc_1, gain: 0.4 }, lfo_2: { ...NEW.lfo_2, sync: true } });
  press("More of Wavetable");
  expect(["Osc", "Voice", "Filter", "Env", "LFO", "Matrix"].map(marked)).toEqual([true, false, false, false, true, false]);
});

test("wavetable: routes are added, changed and taken out, one step each", () => {
  open();
  press("More of Wavetable");
  press("Wavetable Matrix");
  const routes = (ops: [readonly (string | number)[], unknown][]) => ops.map(([path, value]) => [path.slice(1).join("."), (value as unknown[]).length, (value as unknown[]).at(-1)]);
  expect(routes(press("Wavetable add route"))).toEqual([["matrix", 5, { source: "lfo_1", destination: "osc_1_position", amount: 0 }]]);
  expect(named(act("Wavetable Route 5 amount", "set", -0.25))).toEqual([["matrix.4.amount", -0.25]]);
  expect(routes(press("Wavetable remove route 1"))).toEqual([["matrix", 4, { source: "lfo_1", destination: "osc_1_position", amount: -0.25 }]]);
  expect(find("Wavetable Route 5 amount")).toBeUndefined();
});
