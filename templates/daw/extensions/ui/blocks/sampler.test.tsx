import { expect, test } from "bun:test";
import { act, h, press, render, type Card, type Facts, type FilledStateOfTool } from "../../sdk";
import { card } from "./cards/sampler";

const LIBRARY = [
  { id: "piano/grand", name: "Grand piano", category: "Piano", size: "1.0 GB", here: false },
  { id: "strings/violin-section", name: "Violin section", category: "Strings", size: "46 MB", here: true },
];
const open = (state: Partial<FilledStateOfTool<"sampler">>, facts: Partial<Facts<"sampler">> = {}, openFile: string | null = null) => {
  render((() => <box />) as Card, { name: "other", state: {}, children: [] });
  return render(card, { tool: "sampler", state }, { facts: { library: LIBRARY, ...facts }, answers: { openFile } });
};
const pluck: Partial<Facts<"sampler">> = { file: { name: "pluck.wav", state: "plays", seconds: 2 } };
const trimmed: Partial<FilledStateOfTool<"sampler">> = { sample: "pluck.wav", start_seconds: 0.1, end_seconds: 1.5, loop: true, loop_start_seconds: 0.4 };
/** What a step changed, by the name of each field. */
const changed = (ops: [readonly (string | number)[], unknown][]) => Object.fromEntries(ops.map(([path, value]) => [path.at(-1), value]));

test("sampler: a file dropped on the display becomes the sample from its start to its end, as one step", () => {
  open(trimmed, pluck);
  expect(changed(act("Sampler file", "drop", { audio: ["bell.wav"] }))).toEqual({ sample: "bell.wav", start_seconds: 0, end_seconds: undefined, loop_start_seconds: undefined });
  // The file the record names, back under its name: nothing to change.
  open(trimmed, pluck);
  expect(act("Sampler file", "drop", { audio: ["pluck.wav"] })).toEqual([]);
});

test("sampler: the start pushes the loop start along, the end stays after the start, and none at the end of the file", () => {
  open(trimmed, pluck);
  press("More of Sampler");
  expect(changed(act("Sampler Start", "set", 0.6))).toEqual({ loop_start_seconds: 0.6, start_seconds: 0.6 });
  open(trimmed, pluck);
  press("More of Sampler");
  expect(act("Sampler End", "set", 0.05).map(([path, value]) => [path.at(-1), Math.round((value as number) * 1000) / 1000])).toEqual([["end_seconds", 0.11], ["loop_start_seconds", 0.1]]);
  expect(act("Sampler End", "set", 2).map(([path, value]) => [path.at(-1), value])).toEqual([["end_seconds", undefined]]);
});
