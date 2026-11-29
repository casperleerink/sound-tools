// What the score does on a key while a passage is chosen, tried before the song's own keys. With
// notes chosen in the editor, the keys are theirs.
import type { Action, ActionKey } from "../sdk";
import { actions as songActions } from "../song/keys";
import type { Song } from "../song/model";
import { chosenPassage, scoreEdits, type Passage } from "./edits";

const onPassage = (keys: readonly ActionKey[], title: string, run: (song: Song, chosen: Passage) => boolean | void): Action<Song> => ({
  title,
  keys,
  run: (song) => {
    const chosen = chosenPassage(song);
    if (!chosen || song.memory.notes.length > 0) return false;
    return run(song, chosen);
  },
});

// The score draws no clips, and its tempo and time signature changes go by bars.
const unseen = new Set(["add_tempo", "add_signature", "repeat", "show_chosen", "next_clip", "previous_clip", "add_clip", "delete_clips", "cut_clips", "copy_clips", "duplicate_clips", "open_clip", "select_all_clips", "paste_clips", "clips_left", "clips_right", "clips_up", "clips_down"]);

export const actions: Record<string, Action<Song>> = {
  clear_passage: onPassage(["backspace", "delete"], "Clear the notes of the chosen passage", (song, chosen) => scoreEdits(song).clearNotes(chosen)),
  remove_bars: onPassage(["cmd-backspace", "cmd-delete"], "Remove the chosen bars and close the gap", (song, { first, last }) => void scoreEdits(song).removeBars(first, last)),
  copy_passage: onPassage(["cmd-c"], "Copy the chosen passage", (song, chosen) => scoreEdits(song).copy(chosen)),
  cut_passage: onPassage(["cmd-x"], "Cut the chosen passage", (song, chosen) => scoreEdits(song).cut(chosen)),
  paste_passage: onPassage(["cmd-v"], "Paste at the chosen passage", (song, chosen) => scoreEdits(song).paste(chosen)),
  duplicate_passage: onPassage(["cmd-d"], "Duplicate the chosen passage", (song, chosen) => scoreEdits(song).duplicate(chosen)),
  open_passage: onPassage(["enter"], "Edit the notes of the chosen passage", (song, chosen) => scoreEdits(song).open(chosen)),
  passage_up: onPassage(["up"], "Move the chosen notes up a semitone", (song, chosen) => scoreEdits(song).move(chosen, 0, 0, (pitch) => pitch + 1, false)),
  passage_down: onPassage(["down"], "Move the chosen notes down a semitone", (song, chosen) => scoreEdits(song).move(chosen, 0, 0, (pitch) => pitch - 1, false)),
  passage_up_octave: onPassage(["shift-up"], "Move the chosen notes up an octave", (song, chosen) => scoreEdits(song).move(chosen, 0, 0, (pitch) => pitch + 12, false)),
  passage_down_octave: onPassage(["shift-down"], "Move the chosen notes down an octave", (song, chosen) => scoreEdits(song).move(chosen, 0, 0, (pitch) => pitch - 12, false)),
  passage_to_track_above: onPassage(["alt-up"], "Move the chosen notes to the track above", (song, chosen) => scoreEdits(song).move(chosen, 0, -1, (pitch) => pitch, false)),
  passage_to_track_below: onPassage(["alt-down"], "Move the chosen notes to the track below", (song, chosen) => scoreEdits(song).move(chosen, 0, 1, (pitch) => pitch, false)),
  let_go_of_passage: onPassage(["escape"], "Let go of the chosen passage", ({ memory }) => void (memory.passage = null)),
  ...Object.fromEntries(Object.entries(songActions).filter(([name]) => !unseen.has(name))),
};
