import { h } from "../../../sdk";
import { tickOfBar } from "../../../song/time";
import type { Page } from "../../../song/view";
import { beatAt, chosenPassage, scoreEdits, type Passage } from "../../../score/edits";
import { MenuList, type Item } from "../../menu";

/** What the score's blocks share: where the piece ends and its edits. */
export type Score = { end: number; edits: ReturnType<typeof scoreEdits> };

/** Why the menu cannot do something there. */
const [HERE, ONLY] = ["There is one here already", "The piece needs a bar"];

/** What a passage is called: its bars, or its beats. */
export function passageName(runs: Page["song"]["clock"]["tempo_map"]["time_signatures"], { from, to, first, last, whole }: Omit<Passage, "tracks">) {
  if (whole) return first === last ? `Bar ${first}` : `Bars ${first} to ${last}`;
  const [one, other] = [beatAt(runs, from).number, beatAt(runs, to - 1).number];
  if (first !== last) return `Bar ${first} beat ${one} to bar ${last} beat ${other}`;
  return one === other ? `Bar ${first}, beat ${one}` : `Bar ${first}, beats ${one} to ${other}`;
}

/** The menu of the chosen bars. */
export const BarMenu = ({ page, score, id, open = "menu" }: { page: Page; score: Score; id: string; open?: "press" | "menu" }) => {
  const { song, edits } = page;
  const { clock, memory } = song;
  const runs = clock.tempo_map.time_signatures;
  // The right press that opens it chooses its bar first, so the menu is there before a bar is.
  const chosen = chosenPassage(song) ?? { from: 0, to: tickOfBar(runs, 2), first: 1, last: 1, whole: true, tracks: [], pitches: null };
  const { from, to, first, last, whole } = chosen;
  const held = beatAt(runs, to - 1).start;
  const fermata = (clock.tempo_map.fermatas ?? []).some((each) => each.tick === held);
  const all = first === 1 && tickOfBar(runs, last + 1) >= score.end;
  const one = first === last;
  const over = whole ? (one ? "the bar" : "the bars") : held === from ? "the beat" : "the beats";
  const name = passageName(runs, chosen);
  const items: Item[] = [
    { text: "Cut", keys: song.shortcut("cut_passage"), onPress: () => score.edits.cut(chosen) },
    { text: "Copy", icon: "copy", keys: song.shortcut("copy_passage"), onPress: () => score.edits.copy(chosen) },
    { text: "Paste", icon: "copy", keys: song.shortcut("paste_passage"), ...(memory.copiedPassage ? {} : { disabled: "Nothing is copied" }), onPress: () => void score.edits.paste(chosen) },
    { text: "Duplicate", icon: "copy", keys: song.shortcut("duplicate_passage"), onPress: () => score.edits.duplicate(chosen) },
    { text: "Clear the notes", icon: "eraser", keys: song.shortcut("clear_passage"), onPress: () => score.edits.clearNotes(chosen) },
    { text: "Add a bar before", icon: "plus", line: true, onPress: () => score.edits.addBars(first) },
    { text: "Add a bar after", icon: "plus", onPress: () => score.edits.addBars(last, 1, true) },
    { text: one ? "Remove the bar" : "Remove the bars", icon: "trash-2", danger: true, keys: song.shortcut("remove_bars"), ...(all ? { disabled: ONLY } : {}), onPress: () => score.edits.removeBars(first, last) },
    { text: "Start a section here", icon: "section", line: true, ...(song.state.sections.some((each) => each.bar === first) ? { disabled: HERE } : {}), onPress: () => edits.marks.addSection(tickOfBar(runs, first)) },
    { text: "Change the time signature", icon: "time-signature", onPress: () => (memory.typing = { kind: "signature", bar: first, last }) },
    { text: "Change the key", icon: "sharp", onPress: () => (memory.typing = { kind: "key", bar: first }) },
    { text: "Change the tempo here", icon: "tempo-change", onPress: () => score.edits.addTempo(from) },
    { text: `rit. or accel. over ${over}`, icon: "tempo-change", onPress: () => score.edits.addGlide(from, to) },
    { text: held === from ? "Fermata on the beat" : whole ? `Fermata at the end of ${over}` : "Fermata on the last beat", icon: "fermata", checked: fermata, onPress: () => score.edits.toggleFermata(held) },
  ];
  return <MenuList id={id} label={name} items={[{ heading: name, items }]} open={open} w={280} />;
};
