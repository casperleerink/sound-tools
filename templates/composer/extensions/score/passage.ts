// A passage of the score: the notes of some staves over some bars, taken out to copy and put back
// in place of what was there. Clips stay out of sight: the notes go into the clips there, and
// where a staff has none, into new ones.
import type { Child, Draft, Memory } from "../song/model";
import { lengthOf } from "../song/clips";
import { freeName } from "../track";
import { clearNotes } from "./bars";

type Notes = NonNullable<Memory["copiedPassage"]>["staves"][number];
type Staff = Extract<Draft["children"][number], { tool: "track" }>;

/** The notes of `staff` that start from `from` to before `to`, from `from`, each as long as it sounds there at most. */
export function notesIn(staff: Child, from: number, to: number): Notes {
  if (staff.tool !== "track") return [];
  return staff.children.flatMap((child) => {
    if (child.tool !== "timeline") return [];
    const { start, notes } = child.state;
    const end = Math.min(start + lengthOf(child.state), to);
    return notes.flatMap((note) => {
      const at = start + note.start;
      return at >= from && at < end ? [{ ...note, start: at - from, length: Math.min(note.length, end - at) }] : [];
    });
  });
}

/** `notes`, from `from`, on `staff` for `length` ticks in place of what was there. */
export function putNotes(staff: Staff, from: number, length: number, notes: Notes) {
  const to = from + length;
  clearNotes([staff], from, to);
  const clips = staff.children.flatMap((child) => (child.tool === "timeline" ? [child] : [])).sort((a, b) => a.state.start - b.state.start);
  // Where the staff has no clip, one fills the gap; a clip as long as its notes keeps its end.
  let gap = from;
  const fill = (end: number) => {
    if (end > gap) staff.children.push({ name: freeName(staff.children.map((child) => child.name), "music"), tool: "timeline", state: { start: gap, length: end - gap, notes: [] } });
  };
  for (const clip of clips) {
    const end = clip.state.start + lengthOf(clip.state);
    if (end <= gap || clip.state.start >= to) continue;
    clip.state.length ??= end - clip.state.start;
    fill(clip.state.start);
    gap = Math.max(gap, end);
  }
  fill(to);
  const filled = new Set<Notes>();
  for (const note of notes) {
    const at = from + note.start;
    const clip = staff.children.find((child) => child.tool === "timeline" && child.state.start <= at && at < child.state.start + lengthOf(child.state));
    if (clip?.tool !== "timeline") continue;
    clip.state.notes.push({ ...note, start: at - clip.state.start });
    filled.add(clip.state.notes);
  }
  for (const list of filled) list.sort((a, b) => a.start - b.start || a.pitch - b.pitch);
}
