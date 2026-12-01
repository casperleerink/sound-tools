// An open track of the score: its notes on staves, each on the line or space a score writes it
// on in the key at its time, as long as it plays. A step is a line to the space over it.
import type { Note } from "../sdk";
import { lengthOf } from "../song/clips";
import { BAR } from "../song/time";
import { ROW, type Track } from "../song/view";
import type { Clef, track } from "../track";
import { lettersOf, pitchOf, spell, type Sign } from "./key";

/** Points a step, the steps a staff keeps over and under its lines, the points between two staves, and over the first, for the button that closes the track. */
export const [STEP, ROOM, GAP, HEAD] = [7, 3, 12, 24];

/** The step of a natural pitch: C, D, E and on from C-1. */
const stepOf = (pitch: number) => spell(pitch, 0).step;
/** The step of each clef's bottom line: E4, E3, F3, D3 and G2. */
export const BOTTOM: Record<Clef, number> = { treble: stepOf(64), treble_8vb: stepOf(52), alto: stepOf(53), tenor: stepOf(50), bass: stepOf(43) };

/**
 * The sign of each clef, a glyph of Leland: its icon, the line it marks counted in steps from the
 * bottom line, how far it reaches over and under that line in steps, and the steps its square
 * icon spans. A staff keeps room for its whole sign.
 */
export const SIGNS: Record<Clef, { icon: "treble-clef" | "treble-8vb-clef" | "c-clef" | "bass-clef"; line: number; above: number; below: number; side: number }> = {
  treble: { icon: "treble-clef", line: 2, above: 8.9, below: 5.3, side: 17.8 },
  treble_8vb: { icon: "treble-8vb-clef", line: 2, above: 8.9, below: 7.2, side: 17.8 },
  alto: { icon: "c-clef", line: 4, above: 3.9, below: 3.9, side: 7.7 },
  tenor: { icon: "c-clef", line: 6, above: 3.9, below: 3.9, side: 7.7 },
  bass: { icon: "bass-clef", line: 6, above: 2, below: 4.9, side: 9.9 },
};

/** One staff of an open track: its clef, its top in rows down the track, its highest and lowest step, its bottom line, and how tall it is in rows. */
export type Staff = { index: number; clef: Clef; top: number; high: number; low: number; bottom: number; tall: number };
/**
 * An open track: its staves, the top first; how tall it is in rows; from which pitch a note goes
 * on the top staff of two; and the key signature at a tick, which spells its notes.
 */
export type Layout = { staves: Staff[]; tall: number; split: number; fifthsAt: (tick: number) => number };

/** The notes of a track as they sound: from the start of the piece, as long as their clip lets them. */
export function notesOf(track: Track): Note[] {
  return track.children.flatMap((child) => {
    if (child.tool !== "timeline") return [];
    const end = lengthOf(child.state);
    return child.state.notes.filter((note) => note.start < end).map((note) => ({ ...note, start: child.state.start + note.start, length: Math.min(note.length, end - note.start) }));
  });
}

/** A track of notes, which a score draws on staves. */
export type Instrument = Extract<Track, { tool: typeof track }>;
export const isInstrument = (each: Track): each is Instrument => each.tool === "track";

/** The staves of an instrument's track: its clefs, or one picked from its notes, as tall as its notes and lines need. */
export function layoutOf(track: Instrument, fifthsAt: (tick: number) => number): Layout {
  const notes = notesOf(track);
  const pitches = notes.map((note) => note.pitch).sort((a, b) => a - b);
  const middle = pitches[Math.floor(pitches.length / 2)] ?? 60;
  const clefs: readonly Clef[] = track.state.staves.length > 0 ? track.state.staves : [middle >= 57 ? "treble" : "bass"];
  const split = track.state.split;
  let top = HEAD / ROW;
  const staves = clefs.map((clef, index) => {
    const steps = notes.filter((note) => staffOf(clefs.length, split, note.pitch) === index).map((note) => spell(note.pitch, fifthsAt(note.start)).step);
    const [bottom, sign] = [BOTTOM[clef], SIGNS[clef]];
    const high = Math.max(bottom + 8 + ROOM, Math.ceil(bottom + sign.line + sign.above), ...steps.map((step) => step + 2));
    const low = Math.min(bottom - ROOM, Math.floor(bottom + sign.line - sign.below), ...steps.map((step) => step - 2));
    const tall = ((high - low + 2) * STEP) / ROW;
    const staff = { index, clef, top, high, low, bottom, tall };
    top += tall + GAP / ROW;
    return staff;
  });
  return { staves, tall: top - GAP / ROW, split, fifthsAt };
}

/** Which staff of `count` a note of `pitch` goes on: the top one from `split` up. */
export const staffOf = (count: number, split: number, pitch: number) => (count === 2 && pitch < split ? 1 : 0);
/** Where step `step` is down an open track, in rows from its top. */
export const yOf = (staff: Staff, step: number) => staff.top + ((staff.high - step + 1) * STEP) / ROW;
/** The staff at `y` rows down an open track: the one it is in, or the nearest. */
export const staffAt = ({ staves }: Layout, y: number) => staves.findLast((staff) => staff.top <= y) ?? staves[0]!;
/** The step at `y` rows down an open track, on the staff there. */
export function stepAt(layout: Layout, y: number) {
  const staff = staffAt(layout, y);
  return Math.min(Math.max(staff.high - Math.round((y - staff.top) * (ROW / STEP) - 1), staff.low), staff.high);
}
/** How an open track spells `note`: its step and sign in the key at its start, and its staff. */
export const spelled = (layout: Layout, note: Note) => ({ ...spell(note.pitch, layout.fifthsAt(note.start)), staff: layout.staves[staffOf(layout.staves.length, layout.split, note.pitch)]! });
/** The note of an open track's `notes` at `x` and `y`: on the step there, of the staff there. */
export function noteAt(layout: Layout, notes: readonly Note[], x: number, y: number) {
  const [staff, step] = [staffAt(layout, y), stepAt(layout, y)];
  return notes.find((note) => note.start <= x && x < note.start + note.length && ((each) => each.step === step && each.staff === staff)(spelled(layout, note)));
}

/** The sharps (above 0) or flats of a key signature on a staff of `clef`, in the order a score writes them: each one's step from the bottom line, in the shape it has on a treble staff. */
export function signatureSteps(clef: Clef, fifths: number): number[] {
  const treble = fifths > 0 ? [8, 5, 9, 6, 3, 7, 4] : [4, 7, 3, 6, 2, 5, 1];
  return treble.slice(0, Math.abs(fifths)).map((step) => {
    const absolute = BOTTOM.treble + step;
    const shift = Math.round((BOTTOM[clef] + step - absolute) / 7) * 7;
    return absolute + shift - BOTTOM[clef];
  });
}

/** The sign a score writes before a note of an open track, in a column from the note leftwards, and the zoom, in points a tick, it needs to have room at the size given. */
export type Signed = { note: Note; staff: Staff; step: number; sign: NonNullable<Sign>; column: number; needs: number };

/**
 * The signs of an open track's notes, a column of them `column` points wide. A sign holds on its
 * step to the end of its bar, so a note needs one only where it differs from what holds. It has
 * room after the start of the last note before it within two steps; up to a bar back.
 */
export function signsOf(layout: Layout, notes: readonly Note[], barOf: (tick: number) => number, column: number): Signed[] {
  return layout.staves.flatMap((staff) => {
    const mine = notes
      .filter((note) => staffOf(layout.staves.length, layout.split, note.pitch) === staff.index)
      .map((note) => ({ note, fifths: layout.fifthsAt(note.start) }))
      .map(({ note, fifths }) => ({ note, fifths, step: spell(note.pitch, fifths).step }))
      .sort((a, b) => a.note.start - b.note.start || a.step - b.step);
    const held = new Map<number, number>();
    let bar = 0;
    const signs: (Signed & { room: number })[] = [];
    mine.forEach(({ note, fifths, step }, index) => {
      if (barOf(note.start) !== bar) {
        bar = barOf(note.start);
        held.clear();
      }
      const by = note.pitch - pitchOf(step, 0);
      if (by === (held.get(step) ?? lettersOf(fifths)[((step % 7) + 7) % 7])) return;
      held.set(step, by);
      const before = mine.slice(0, index).findLast((each) => each.note.start < note.start && Math.abs(each.step - step) <= 2);
      signs.push({ note, staff, step, sign: by as NonNullable<Sign>, column: 0, needs: 0, room: Math.min(note.start - (before?.note.start ?? -BAR), BAR) });
    });
    // A chord's signs from its top note down, each in the first column with none close to it; they
    // show together, as a chord with some of its signs reads as another chord.
    for (const start of new Set(signs.map((each) => each.note.start))) {
      const chord = signs.filter((each) => each.note.start === start).reverse();
      chord.forEach((each, index) => {
        while (chord.slice(0, index).some((other) => other.column === each.column && Math.abs(other.step - each.step) < 6)) each.column++;
      });
      const needs = Math.max(...chord.map((each) => ((each.column + 1) * column + 2) / each.room));
      for (const each of chord) each.needs = needs;
    }
    return signs.map(({ room: _, ...sign }) => sign);
  });
}
