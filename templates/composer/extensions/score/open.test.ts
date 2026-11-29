import { expect, test } from "bun:test";
import { clipOf, trackOf } from "../song/fake";
import { BEAT } from "../song/time";
import { isSharp, layoutOf, naturalOf, noteAt, notesOf, stepOf, yOf, type Instrument } from "./open";

const note = (start: number, pitch: number) => ({ start, length: BEAT, pitch, velocity: 100 });
const instrument = (notes: ReturnType<typeof note>[], state: object = {}) => {
  const track = trackOf("t00", [clipOf("music", 0, 4 * BEAT, notes)]);
  return { ...track, state: { ...track.state, staves: [], split: 60, ...state } } as unknown as Instrument;
};

test("a step up goes to the next note name, and a sharp sits on the step of its natural", () => {
  expect([64, 65, 71].map((pitch) => naturalOf(stepOf(pitch) + 1))).toEqual([65, 67, 72]);
  expect([stepOf(66) === stepOf(65), isSharp(66), isSharp(65)]).toEqual([true, true, false]);
});

test("a low track gets a bass clef, and on two staves a note from the split up goes on the top one", () => {
  expect(layoutOf(instrument([note(0, 40), note(BEAT, 45)])).staves.map((staff) => staff.clef)).toEqual(["bass"]);
  const track = instrument([note(0, 72), note(BEAT, 48)], { staves: ["treble", "bass"], split: 60 });
  const layout = layoutOf(track);
  const [top, bottom] = [layout.staves[0]!, layout.staves[1]!];
  const at = (x: number, staff: typeof top, pitch: number) => noteAt(layout, notesOf(track), x, yOf(staff, stepOf(pitch)))?.pitch;
  expect([at(10, top, 72), at(BEAT + 10, bottom, 48), at(BEAT + 10, top, 48)]).toEqual([72, 48, undefined]);
});
