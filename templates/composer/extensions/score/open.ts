// An open track of the score: its notes on staves, each on the line or space a score writes it
// on, as long as it plays. A step is a line to the space over it: C, D, E and on, a sharp on the
// step of its natural.
import type { Note } from "../sdk";
import { lengthOf } from "../song/clips";
import { ROW, type Track } from "../song/view";
import type { Clef, track } from "../track";

/** Points a step, the steps a staff keeps over and under its lines, the points between two staves, and over the first, for the button that closes the track. */
export const [STEP, ROOM, GAP, HEAD] = [7, 3, 12, 24];

const LETTER = [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6];
const NATURAL = [0, 2, 4, 5, 7, 9, 11];
/** The step `pitch` is written on, counted from C-1. */
export const stepOf = (pitch: number) => Math.floor(pitch / 12) * 7 + LETTER[pitch % 12]!;
/** The pitch of step `step` with no sharp. */
export const naturalOf = (step: number) => Math.floor(step / 7) * 12 + NATURAL[((step % 7) + 7) % 7]!;
/** Whether `pitch` is written with a sharp. */
export const isSharp = (pitch: number) => pitch !== naturalOf(stepOf(pitch));
/** The step of each clef's bottom line: E4, E3, F3, D3 and G2. */
const BOTTOM: Record<Clef, number> = { treble: stepOf(64), treble_8vb: stepOf(52), alto: stepOf(53), tenor: stepOf(50), bass: stepOf(43) };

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
/** An open track: its staves, the top first; how tall it is in rows; and from which pitch a note goes on the top staff of two. */
export type Layout = { staves: Staff[]; tall: number; split: number };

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
export function layoutOf(track: Instrument): Layout {
  const notes = notesOf(track);
  const pitches = notes.map((note) => note.pitch).sort((a, b) => a - b);
  const middle = pitches[Math.floor(pitches.length / 2)] ?? 60;
  const clefs: readonly Clef[] = track.state.staves.length > 0 ? track.state.staves : [middle >= 57 ? "treble" : "bass"];
  const split = track.state.split;
  let top = HEAD / ROW;
  const staves = clefs.map((clef, index) => {
    const steps = notes.filter((note) => staffOf(clefs.length, split, note.pitch) === index).map((note) => stepOf(note.pitch));
    const [bottom, sign] = [BOTTOM[clef], SIGNS[clef]];
    const high = Math.max(bottom + 8 + ROOM, Math.ceil(bottom + sign.line + sign.above), ...steps.map((step) => step + 2));
    const low = Math.min(bottom - ROOM, Math.floor(bottom + sign.line - sign.below), ...steps.map((step) => step - 2));
    const tall = ((high - low + 2) * STEP) / ROW;
    const staff = { index, clef, top, high, low, bottom, tall };
    top += tall + GAP / ROW;
    return staff;
  });
  return { staves, tall: top - GAP / ROW, split };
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
/** The note of an open track's `notes` at `x` and `y`: on the step there, of the staff there. */
export function noteAt(layout: Layout, notes: readonly Note[], x: number, y: number) {
  const [staff, step] = [staffAt(layout, y), stepAt(layout, y)];
  return notes.find((note) => stepOf(note.pitch) === step && staffOf(layout.staves.length, layout.split, note.pitch) === staff.index && note.start <= x && x < note.start + note.length);
}
