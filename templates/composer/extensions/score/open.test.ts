import { expect, test } from "bun:test";
import { clipOf, trackOf } from "../song/fake";
import { BEAT } from "../song/time";
import { fifthsOf, keyFrom, pitchOf, spell } from "./key";
import { BAR } from "../song/time";
import { headsOf, layoutOf, noteAt, notesOf, signatureSteps, yOf, type Instrument } from "./open";

const note = (start: number, pitch: number) => ({ start, length: BEAT, pitch, velocity: 100 });
const instrument = (notes: ReturnType<typeof note>[], state: object = {}) => {
  const track = trackOf("t00", [clipOf("music", 0, 2 * BAR, notes)]);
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

test("a sign holds to the end of its bar on its step, a chord's close signs stand in columns and its seconds side by side; each shows once it has room after the note before it, a chord's signs and their heads together", () => {
  const notes = [note(0, 77), note(BEAT, 78), note(2 * BEAT, 78), note(3 * BEAT, 77), note(BAR, 78), note(BAR + BEAT, 73), note(BAR + BEAT, 75)];
  const track = instrument(notes, { staves: ["treble"] });
  const heads = headsOf(layoutOf(track, () => fifthsOf("G major")), notesOf(track), (tick) => Math.floor(tick / BAR) + 1, { head: 10, column: 10 });
  // F♮, F♯ back, the F♯ after it none, F♮ again; the next bar's F♯ is the key's; C♯ and D♯ of one chord in two columns, D♯'s head beside C♯'s.
  expect(heads.flatMap(({ note, sign }) => (sign ? [[note.pitch, sign.sign, sign.column]] : []))).toEqual([[77, 0, 0], [78, 1, 0], [77, 0, 0], [73, 1, 1], [75, 1, 0]]);
  expect(heads.flatMap(({ sign }) => (sign ? [sign.needs] : []))).toEqual([24 / BAR, 24 / BEAT, 24 / BEAT, 34 / BEAT, 34 / BEAT]);
  expect(heads.map(({ beside, needs }) => [beside, needs])).toEqual([[false, 24 / BAR], [false, 24 / BEAT], [false, 12 / BEAT], [false, 24 / BEAT], [false, 12 / BEAT], [false, 34 / BEAT], [true, 34 / BEAT]]);
});
