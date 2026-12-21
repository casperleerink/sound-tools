import { expect, test } from "bun:test";
import { act, find, h, live, press, render, type Card, type FieldInfo } from "../sdk";
import { Choice } from "./choice";
import { binder } from "./field";
import { Clip } from "./blocks/time";
import { Handle } from "./handle";
import { Knob } from "./knob";

const number = (name: string, label: string, min: number, max: number, more: object = {}) =>
  ({ name, label, kind: "number", min, max, scale: "linear", integer: false, unit: null, default: min, ...more }) as FieldInfo;
const band = { name: "", label: "Band", kind: "group", fields: [
  number("frequency_hz", "Frequency", 20, 20000, { scale: "log", unit: "hz", default: 1000 }),
  number("gain_db", "Gain", -15, 15, { unit: "db", default: 0 }),
  { name: "on", label: "On", kind: "switch", default: true },
  { name: "shape", label: "Shape", kind: "choice", options: [{ value: "bell", text: "Bell" }, { value: "notch", text: "Notch" }], default: "bell" },
] } as FieldInfo;
const FIELDS = [{ name: "bands", label: "Band", kind: "list", item: band, maxItems: 4 } as FieldInfo];
const STATE = { bands: [{ frequency_hz: 1000, gain_db: 0, on: true, shape: "bell" }] };
const [W, H] = [400, 100];

/** A handle on band 1's frequency and gain, as a card binds it. */
const draw = (held: string[] = [], props: { onChange?: boolean } = {}) =>
  render(((self, ctx) => {
    const field = binder(self, ctx);
    const [x, y] = [field.number("bands[0].frequency_hz"), { ...field.number("bands[0].gain_db"), travel: { min: -18, max: 18 } }];
    return <Handle id="band-1" label="Band 1" w={W} h={H} x={x} y={y} number="1"
      onChange={props.onChange ? (hz, db) => field.change("Change frequency and gain", { "bands[0].frequency_hz": hz, "bands[0].gain_db": db }) : undefined} />;
  }) as Card, { name: "eq", state: structuredClone(STATE), children: [] }, { facts: { title: "EQ", fields: FIELDS }, held });

test("a handle drags two numbers at once, as one change, and plays both while it moves", () => {
  draw([], { onChange: true });
  expect(find("Band 1")).toMatchObject({ role: "slider", value: "1 kHz · 0 dB" });
  expect(Object.keys((find("Band 1") as { drag: { plays: object } }).drag.plays)).toEqual(["bands[0].frequency_hz", "bands[0].gain_db"]);
  // A tenth of the way right on 20 Hz to 20 kHz is a third of a decade up; a sixth of the height up is 6 dB on ±18.
  const ops = act("Band 1", "drag", { dx: W / 10, dy: -H / 6 });
  expect(ops.length).toBe(2);
  expect(Math.round(ops[0]![1] as number)).toBe(Math.round(1000 * 10 ** 0.3));
  expect(ops[1]).toEqual([["state", "bands", 0, "gain_db"], 6]);
});

test("a number a lane holds does not drag, and the other one still does", () => {
  draw(["bands[0].gain_db"]);
  const drag = (find("Band 1") as { drag: { x?: unknown; y?: unknown } }).drag;
  expect([drag.x !== undefined, drag.y !== undefined]).toEqual([true, false]);
  expect(() => act("Band 1", "drag", { dy: -10 })).not.toThrow();
});

test("a card's binder reads and writes inside lists, names its steps and refuses what a lane holds", () => {
  render(((self, ctx) => {
    const field = binder(self, ctx);
    const on = field.toggle("bands[0].on");
    const shape = field.choice("bands[0].shape", "Shape");
    return <col><Choice {...shape} /><box key={on.id} label={on.label} role="switch" value={on.on} onPress={on.onToggle} /></col>;
  }) as Card, { name: "eq", state: structuredClone(STATE), children: [] }, { facts: { title: "EQ", fields: FIELDS } });
  expect(find("EQ Shape")).toMatchObject({ role: "radiogroup" });
  expect(press("EQ Shape Notch")).toEqual([[["state", "bands", 0, "shape"], "notch"]]);
  expect(press("EQ On")).toEqual([[["state", "bands", 0, "on"], false]]);
});

test("a knob says words for its value at rest; a disabled one takes no change", () => {
  const knob = (disabled: boolean) => (() => <Knob id="ratio" label="Ratio" value={4} min={1} max={100} said="4:1" disabled={disabled} onChange={() => {}} />) as Card;
  render(knob(false), { name: "k", state: {}, children: [] });
  expect(JSON.stringify(find("Ratio"))).toContain('"text":"4:1"');
  expect(() => act("Ratio", "set", 8)).not.toThrow();
  render(knob(true), { name: "k", state: {}, children: [] });
  expect(find("Ratio")).toMatchObject({ role: "slider", value: "4:1" });
  expect(() => act("Ratio", "set", 8)).toThrow("has no set");
  render((() => <Knob id="ratio" label="Ratio" value={4} min={1} max={100} said="4:1" held={live.field("ratio")} onChange={() => {}} />) as Card, { name: "k", state: {}, children: [] });
  expect(JSON.stringify(find("Ratio"))).not.toContain('"text":"4:1"');
});

test("a clip lands on its snap when dragged, and the arrows move it a step within its bounds", () => {
  const moved: number[] = [];
  render((() => (
    <box key="time" label="Time" w={400} h={64} plane={{ x: 0.1, y: 64 }}>
      <Clip id="clip" label="Clip Verse" place={[480, 0, 960, 1]} drag={{ x: [-480, null], snap: [240, 1] }} onMove={(p) => moved.push(p.dx)} />
    </box>
  )) as Card, { name: "t", state: {}, children: [] });
  act("Clip Verse", "drag", { dx: 130 });
  act("Clip Verse", "increment", 1);
  act("Clip Verse", "decrement", 10);
  expect(moved).toEqual([240, 240, -480]);
});
