// An open track of the score: tall enough to choose, add and move single notes, a row of the
// plane `PITCH` points a pitch over the pitches it holds.
import type { Note } from "../sdk";
import { lengthOf } from "../song/clips";
import type { Pitches } from "../song/model";
import { ROW, type Track } from "../song/view";

/** Points a pitch, the room over and under the pitches, and the fewest pitches an open track shows: two octaves. */
export const [PITCH, EDGE, FEWEST] = [8, 4, 25];
/** What an open track shows with no notes: C3 to C5. */
const EMPTY: Pitches = { low: 48, high: 72 };

/** The notes of a track as they sound: from the start of the piece, as long as their clip lets them. */
export function notesOf(track: Track): Note[] {
  return track.children.flatMap((child) => {
    if (child.tool !== "timeline") return [];
    const end = lengthOf(child.state);
    return child.state.notes.filter((note) => note.start < end).map((note) => ({ ...note, start: child.state.start + note.start, length: Math.min(note.length, end - note.start) }));
  });
}

/** The pitches an open track shows: its notes and two over and under them, at least two octaves. */
export function shownOf(notes: readonly Note[]): Pitches {
  if (notes.length === 0) return EMPTY;
  const [lowest, highest] = [Math.min(...notes.map((note) => note.pitch)) - 2, Math.max(...notes.map((note) => note.pitch)) + 2];
  const more = Math.max(FEWEST - (highest - lowest + 1), 0);
  const low = Math.max(lowest - Math.floor(more / 2), 0);
  return { low, high: Math.min(Math.max(highest + Math.ceil(more / 2), low + FEWEST - 1), 127) };
}

/** How tall an open track is, in rows of a track. */
export const tallOf = ({ low, high }: Pitches) => ((high - low + 1) * PITCH + 2 * EDGE) / ROW;
/** The pitch at `y` rows down an open track, from its top. */
export const pitchAt = ({ low, high }: Pitches, y: number) => Math.min(Math.max(high - Math.floor((y * ROW - EDGE) / PITCH), low), high);
/** Where pitch `pitch` starts down an open track, in rows from its top. */
export const yOf = ({ high }: Pitches, pitch: number) => ((high - pitch) * PITCH + EDGE) / ROW;
