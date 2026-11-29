import { expect, test } from "bun:test";
import { clipOf, trackOf } from "../song/fake";
import { BEAT } from "../song/time";
import { fifthsOf, keyFrom, pitchOf, spell } from "./key";
import { layoutOf, noteAt, notesOf, signatureSteps, yOf, type Instrument } from "./open";

const note = (start: number, pitch: number) => ({ start, length: BEAT, pitch, velocity: 100 });
const instrument = (notes: ReturnType<typeof note>[], state: object = {}) => {
  const track = trackOf("t00", [clipOf("music", 0, 4 * BEAT, notes)]);
  return { ...track, state: { ...track.state, staves: [], split: 60, ...state } } as unknown as Instrument;
};
const C = () => 0;

test("a key spells its notes with no sign, others with the sign that keeps closest to it, and a step up goes along its scale", () => {
  const [g, f] = [fifthsOf("G major"), fifthsOf("F major")];
  expect([spell(66, g).sign, spell(65, g).sign, spell(70, f).sign, spell(71, f).sign, spell(61, 0).sign, spell(61, f).sign]).toEqual([null, 0, null, 0, 1, -1]);
  // E up a step is F♯ in G major, F in C major; B♭ up a step is C in F major.
  expect([pitchOf(spell(64, g).step + 1, g), pitchOf(spell(64, 0).step + 1, 0), pitchOf(spell(70, f).step + 1, f)]).toEqual([66, 65, 72]);
  expect(["G", "f#m", "Bb minor", "none", "H"].map(keyFrom)).toEqual(["G major", "f# minor", "bb minor", "none", null]);
});

test("a key signature sits where a score puts it, the same shape on a bass staff two steps lower", () => {
  expect([signatureSteps("treble", 2), signatureSteps("bass", 2), signatureSteps("treble", -2)]).toEqual([[8, 5], [6, 3], [4, 7]]);
});

test("a low track gets a bass clef, and on two staves a note from the split up goes on the top one", () => {
  expect(layoutOf(instrument([note(0, 40), note(BEAT, 45)]), C).staves.map((staff) => staff.clef)).toEqual(["bass"]);
  const track = instrument([note(0, 72), note(BEAT, 48)], { staves: ["treble", "bass"], split: 60 });
  const layout = layoutOf(track, C);
  const [top, bottom] = [layout.staves[0]!, layout.staves[1]!];
  const at = (x: number, staff: typeof top, pitch: number) => noteAt(layout, notesOf(track), x, yOf(staff, spell(pitch, 0).step))?.pitch;
  expect([at(10, top, 72), at(BEAT + 10, bottom, 48), at(BEAT + 10, top, 48)]).toEqual([72, 48, undefined]);
});
