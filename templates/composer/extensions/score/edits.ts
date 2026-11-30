// What the score does to the piece where the composer points at it: bars chosen, added, taken
// out and cleared, tempo marks, rit. and accel., fermatas and time signatures typed on the music,
// and an instrument's notes opened. Each is one undo step, the tempo map and the records together.
import { tempoSteps, type Dropped, type Frozen, type Note, type TempoMap } from "../sdk";
import { choose, lengthOf } from "../song/clips";
import { FASTEST, SLOWEST } from "../song/marks";
import { isRow, rowsOf, type Draft, type Memory, type Pitches, type Song } from "../song/model";
import { barAt, tickOfBar } from "../song/time";
import { freeName, type Clef } from "../track";
import { addInstrumentTrack } from "../song/tracks";
import { isOneClip, oneClip, playedIn, putIn, silence } from "./passage";
import { keyAt, keyFrom } from "./key";
import { beatOf, endLine, inSignature, moveMusic, movedMarks, pieceEnd, placesOf, retimed, signatureOf, ticksOfSignature, withBars } from "./bars";

type Changes = TempoMap["tempo_changes"];
type Read = Frozen<TempoMap>;
/** A mark being typed. */
export type Typing = NonNullable<Memory["typing"]>;

/** Where a new rit. is first offered to go: three quarters of the tempo, as scores mostly mean it. */
export const RIT = 0.75;
/** How many times as long a new fermata holds its beat, and the choices its menu offers. */
export const [HOLD, HOLDS] = [2, [1.5, 2, 3]] as const;

/** A tempo as the score says it, to a tenth. */
export const bpmOf = (bpm: number) => Math.round(Math.min(Math.max(bpm, SLOWEST), FASTEST) * 10) / 10;

/** What a tempo change says on the score, and what it moves to by the next change, if it moves. */
export type TempoMark = { tick: number; bpm: number; shows: boolean; glide: { to: number; end: number } | null };

/** The tempo marks: a change shows its tempo where it differs from what played before it. */
export function tempoMarks(changes: Read["tempo_changes"]): TempoMark[] {
  return changes.map((change, index) => {
    const [before, next] = [changes[index - 1], changes[index + 1]];
    const playing = before ? (before.to ?? before.bpm) : null;
    const glide = change.to !== undefined && next ? { to: change.to, end: next.tick } : null;
    return { tick: change.tick, bpm: change.bpm, shows: playing !== change.bpm, glide };
  });
}

/** The tempo that plays at `tick`, a rit. or an accel. as far as it got, a fermata left out. */
export const playingAt = (map: Read, tick: number) => bpmOf(tempoSteps({ ...map, fermatas: [] }).findLast((step) => step.tick <= tick)?.bpm ?? 120);

/** The changes without one that adds nothing: after tick 0, the tempo that already plays, with no move to start or end; the last moves to nothing. */
function needed(changes: Changes): Changes {
  const kept = changes.filter((change, index) => {
    const before = changes[index - 1];
    return !before || change.to !== undefined || before.to !== undefined || before.bpm !== change.bpm;
  });
  return kept.map((change, index) => (index === kept.length - 1 && change.to !== undefined ? { tick: change.tick, bpm: change.bpm } : change));
}

/** `changes` with `change` added: a rit. or an accel. it falls inside ends there, at the tempo `change` starts with. */
function inserted(changes: Changes, change: Changes[number]): Changes {
  const before = changes.findLast((each) => each.tick < change.tick);
  const ended = changes.map((each) => (each === before && each.to !== undefined ? { ...each, to: change.bpm } : each));
  return [...ended, change].sort((a, b) => a.tick - b.tick);
}

/** Whether two marks being typed are the same mark. */
const sameTyping = (one: Typing | null, other: Typing) =>
  one !== null && (one.kind === "signature" || one.kind === "key" ? other.kind === one.kind && one.bar === other.bar : other.kind === one.kind && one.tick === other.tick);

/** The beat `tick` is in: where it starts and ends. */
export function beatAt(runs: Read["time_signatures"], tick: number) {
  const bar = barAt(runs, tick);
  const beat = beatOf(runs, bar.bar);
  const start = bar.start + Math.floor((tick - bar.start) / beat) * beat;
  return { start, end: Math.min(start + beat, bar.end), number: (start - bar.start) / beat + 1 };
}

/** The chosen passage of the piece: from where to before where, in its piece; the bars it is in, from 1; whether it is whole bars; its tracks, the top first; and its pitches, if only some. */
export function chosenPassage({ memory: { passage }, children, clock: { tempo_map }, state }: Pick<Song, "memory" | "children" | "clock" | "state">) {
  const end = pieceEnd(children, tempo_map);
  if (!passage || passage.from >= end) return null;
  const runs = tempo_map.time_signatures;
  const [from, to] = [passage.from, Math.min(passage.to, end)];
  const [first, last] = [barAt(runs, from).bar, barAt(runs, to - 1).bar];
  const names = rowsOf(children, state.order).map((row) => row.name);
  const [top, bottom] = passage.tracks ? [names.indexOf(passage.tracks.from), names.indexOf(passage.tracks.to)] : [-1, -1];
  const tracks = top < 0 || bottom < 0 ? names : names.slice(Math.min(top, bottom), Math.max(top, bottom) + 1);
  return { from, to, first, last, whole: from === tickOfBar(runs, first) && to === tickOfBar(runs, last + 1), tracks, pitches: passage.pitches };
}
export type Passage = NonNullable<ReturnType<typeof chosenPassage>>;

/** A time signature as typed, `"3/4"`, when the clock takes it. */
export function signatureFrom(text: string): string | null {
  const match = /^\s*(\d+)\s*\/\s*(\d+)\s*$/.exec(text);
  if (!match) return null;
  const [count, unit] = [Number(match[1]), Number(match[2])];
  return count >= 1 && count <= 32 && [1, 2, 4, 8, 16, 32].includes(unit) ? `${count}/${unit}` : null;
}

export const scoreEdits = (song: Song) => {
  const { clock, memory } = song;
  const runs = () => clock.tempo_map.time_signatures;
  const end = () => pieceEnd(song.children, clock.tempo_map);
  const changesOf = (label: string, change: (changes: Changes) => Changes) =>
    clock.update(label, (piece) => (piece.tempo_map.tempo_changes = change(piece.tempo_map.tempo_changes.map((each) => ({ ...each })))));
  /**
   * Adds `count` bars of the time signature of `bar` before it, or after it when `after`, or takes
   * `-count` out from it, with all after them: one undo step.
   */
  const bars = (label: string, bar: number, count: number, after = false) => {
    const from = tickOfBar(runs(), after ? bar + 1 : bar);
    const by = count * ticksOfSignature(signatureOf(runs(), bar));
    const last = end();
    const tempo_map = withBars(clock.tempo_map, bar, count, after);
    // How long the audio plays, which what an update gets of a region does not say.
    const audio = placesOf(song.children, clock.tempo_map, ["region"]);
    // One label: the app keeps both updates as one undo step.
    clock.update(label, (draft) => (draft.tempo_map = tempo_map));
    song.update(label, ({ children, state }) => {
      moveMusic(children, from, by);
      state.sections = movedMarks(state.sections, after ? bar + 1 : bar, count);
      state.keys = movedMarks(state.keys, after ? bar + 1 : bar, count);
      // The end line moves by the bars too: each instrument's clip reaches it.
      const clips = children.filter(isRow).flatMap((row) => row.children.flatMap((child) => (child.tool === "timeline" ? [child.state] : [])));
      const ends = [...clips.map((clip) => clip.start + lengthOf(clip)), ...audio.map(({ start, length }) => (retimed(start, from, by) ?? from) + length)];
      if (ends.length > 0 && endLine(ends, tempo_map.time_signatures) >= last + by) return;
      children.forEach((child) => child.tool === "track" && oneClip(child, last + by));
    });
  };
  /** What the passage holds: its length, and what each of its instruments' tracks plays. */
  const take = (passage: Passage): NonNullable<Memory["copiedPassage"]> => {
    const { from, to, pitches } = passage;
    return { length: to - from, tracks: passage.tracks.flatMap((name) => song.children.filter((child) => child.name === name && child.tool === "track").map((track) => playedIn(track, from, to, pitches))), pitches };
  };
  /**
   * `copied` put from `from`, from the track `top` down over the instruments, in place of what was
   * there or with `adds` added, as one undo step with the passage `cleared` first, and chosen.
   */
  const put = (label: string, copied: NonNullable<Memory["copiedPassage"]>, from: number, top: string, adds = false, cleared: Passage | null = null) => {
    const last = end();
    const rows = rowsOf(song.children, song.state.order);
    const targets = rows.slice(Math.max(rows.findIndex((row) => row.name === top), 0)).filter((row) => row.tool === "track").slice(0, copied.tracks.length).map((row) => row.name);
    if (targets.length === 0) return;
    song.update(label, ({ children }) => {
      if (cleared) clearIn(children, cleared, last);
      targets.forEach((name, index) => {
        const track = children.find((child) => child.name === name);
        if (track?.tool === "track") putIn(track, from, copied.length, copied.tracks[index] ?? null, last, { pitches: copied.pitches, adds });
      });
    });
    memory.passage = { from, to: from + copied.length, tracks: { from: targets[0]!, to: targets.at(-1)! }, pitches: copied.pitches };
  };
  /** Nothing played in the passage's tracks of `children`, or of its pitches, and a note ringing into it cut short; the bars stay. */
  const clearIn = (children: Draft["children"], { from, to, pitches, tracks }: Passage, last: number) =>
    children.forEach((child) => child.tool === "track" && tracks.includes(child.name) && putIn(child, from, to - from, null, last, { pitches, adds: false }));
  const clear = (label: string, passage: Passage) => {
    const last = end();
    song.update(label, ({ children }) => clearIn(children, passage, last));
  };
  /** The instruments' tracks, the top first. */
  const instruments = () => rowsOf(song.children, song.state.order).filter((row) => row.tool === "track").map((row) => row.name);
  /** `edit` done to the one clip of the instrument `track`, as one undo step. */
  const onClip = (label: string, track: string, edit: (notes: Note[]) => Note[]) => {
    const last = end();
    song.update(label, ({ children }) =>
      children.forEach((child) => {
        if (child.tool !== "track" || child.name !== track) return;
        const clip = oneClip(child, last);
        clip.notes = edit(clip.notes);
      }));
  };
  return {
    /** Where the piece ends: the final bar line. */
    end,
    /** Bar `bar` alone chosen on `track`, or every track; with `extend`, the chosen passage grown over it. */
    choose(bar: number, extend = false, track: string | null = null) {
      const was = extend ? memory.passage : null;
      const [from, to] = [tickOfBar(runs(), bar), tickOfBar(runs(), bar + 1)];
      memory.passage = { from: Math.min(from, was?.from ?? from), to: Math.max(to, was?.to ?? to), tracks: track === null ? null : { from: was?.tracks ? was.tracks.from : track, to: track }, pitches: null };
      [memory.mark, memory.notes] = [null, []];
    },
    /** Bar `bar` on `track`, or every track, chosen for its menu, unless it is in the chosen passage. */
    chooseForMenu(bar: number, track: string | null = null) {
      const chosen = chosenPassage(song);
      if (!chosen || bar < chosen.first || bar > chosen.last || (track !== null && !chosen.tracks.includes(track))) this.choose(bar, false, track);
    },
    /** The parts of a MIDI file dropped in the bar `bar`: one onto the instrument `track`, playing with what it has, else each onto a new instrument named after it; chosen. */
    drop(parts: Dropped["parts"], bar: number, track: string | null) {
      if (parts.length === 0) return;
      const from = tickOfBar(runs(), bar);
      const clips = parts.map(({ name: _, ...part }) => ({ ...silence(), ...part, start: from }));
      const length = Math.max(...clips.map(lengthOf));
      const last = Math.max(end(), from + length);
      const names: string[] = [];
      song.update("Import notes", (draft) => {
        const owner = parts.length === 1 ? draft.children.find((child) => child.name === track) : undefined;
        if (owner?.tool === "track") {
          owner.children.push({ name: freeName(owner.children.map((child) => child.name), "clip"), tool: "timeline", state: clips[0]! });
          names.push(owner.name);
        } else parts.forEach((part, index) => names.push(addInstrumentTrack(draft, part.name || "Notes", [{ name: "clip", state: clips[index]! }])));
        draft.children.forEach((child) => child.tool === "track" && names.includes(child.name) && oneClip(child, last));
      });
      this.chooseAcross(from, from + length - 1, { from: names[0]!, to: names.at(-1)! });
    },
    /** The beats, or the bars with `bars`, from the one at `from` to the one at `to`, either way, chosen on the tracks `tracks`, or every track, of only `pitches` if given. */
    chooseAcross(from: number, to: number, tracks: { from: string; to: string } | null = null, bars = false, pitches: Pitches | null = null) {
      const span = (tick: number) => (bars ? barAt : beatAt)(runs(), Math.min(Math.max(tick, 0), end() - 1));
      const [one, other] = [span(from), span(to)];
      memory.passage = { from: Math.min(one.start, other.start), to: Math.max(one.end, other.end), tracks, pitches };
      [memory.mark, memory.notes] = [null, []];
    },
    /** The note `note` of `track` chosen, its beats at its pitch; with `extend`, the chosen notes of `track` grown over it. */
    chooseNote(track: string, note: Note, extend = false) {
      const was = memory.passage;
      const same = extend && was?.pitches && was.tracks?.from === track && was.tracks.to === track ? was : null;
      const [low, high] = same?.pitches ? [Math.min(same.pitches.low, note.pitch), Math.max(same.pitches.high, note.pitch)] : [note.pitch, note.pitch];
      this.chooseAcross(Math.min(note.start, same?.from ?? note.start), Math.max(note.start + note.length - 1, (same?.to ?? 0) - 1), { from: track, to: track }, false, { low, high });
    },
    /**
     * The passage moved `ticks` later and `tracks` instruments down, each note to the pitch `pitch`
     * gives it, or copied there with `copy`: added to what is there, as one undo step, and chosen.
     * A pitch no note can have moves none.
     */
    move(passage: Passage, ticks: number, tracks: number, pitch: (pitch: number) => number, copy: boolean) {
      const names = instruments();
      const index = names.findIndex((name) => passage.tracks.includes(name));
      const target = names[Math.min(Math.max(index + tracks, 0), names.length - 1)];
      if (index < 0 || target === undefined) return;
      const copied = take(passage);
      const notes = copied.tracks.flatMap((music) => music.notes);
      const to = notes.every((note) => pitch(note.pitch) >= 0 && pitch(note.pitch) <= 127) ? pitch : (each: number) => each;
      const from = Math.max(passage.from + ticks, 0);
      if (from === passage.from && target === names[index] && notes.every((note) => to(note.pitch) === note.pitch)) return;
      const moved = {
        ...copied,
        tracks: copied.tracks.map((music) => ({ ...music, notes: music.notes.map((note) => ({ ...note, pitch: to(note.pitch) })) })),
        pitches: copied.pitches && { low: to(copied.pitches.low), high: to(copied.pitches.high) },
      };
      put(copy ? "Copy notes" : "Move notes", moved, from, target, true, copy ? null : passage);
    },
    /**
     * The key from bar `bar` as `text` names it, as one undo step; nothing typed takes the change
     * out, and words that name no key change nothing. A key the bars before it are in adds none.
     */
    setKey(bar: number, text: string) {
      const key = text.trim() === "" ? null : keyFrom(text);
      if (key === null && text.trim() !== "") return;
      song.update("Change the key", ({ state }) => {
        const others = state.keys.filter((each) => each.bar !== bar);
        const added = key !== null && key !== keyAt(others, bar - 1) ? [{ bar, key }] : [];
        const all = [...others, ...added].sort((a, b) => a.bar - b.bar);
        // A change to the key already playing says nothing.
        state.keys = all.filter((each, index) => each.key !== keyAt(all.slice(0, index), each.bar - 1));
      });
    },
    /** The track `track`'s staves: their clefs, the top first, and from which pitch a note goes on the top one of two. */
    setStaves(track: string, staves: readonly Clef[], split?: number) {
      song.update(staves.length === 2 ? "Change the staves" : "Change the clef", ({ children }) =>
        children.forEach((child) => {
          if (child.tool !== "track" || child.name !== track) return;
          child.state.staves = [...staves];
          if (split !== undefined) child.state.split = split;
        }));
    },
    /** A note of the length new notes have at `pitch` on `track`, from the step of that length at `tick`, added and chosen. */
    addNote(track: string, tick: number, pitch: number) {
      const bar = barAt(runs(), tick);
      const length = memory.length;
      const start = bar.start + Math.floor((tick - bar.start) / length) * length;
      onClip("Add a note", track, (notes) => [...notes, { start, length, pitch, velocity: 100 }]);
      this.chooseNote(track, { start, length, pitch, velocity: 100 });
    },
    /** The note `note` of `track` taken out. */
    removeNote(track: string, note: Note) {
      onClip("Delete a note", track, (notes) => notes.filter((each) => each.start !== note.start || each.pitch !== note.pitch));
      memory.passage = null;
    },
    /** The track `track` opened in the score, to choose, add and move single notes, or closed. */
    toggleOpen(track: string) {
      memory.open = memory.open.includes(track) ? memory.open.filter((each) => each !== track) : [...memory.open, track];
    },
    /** What the passage plays, kept to paste. */
    copy(passage: Passage) {
      memory.copiedPassage = take(passage);
    },
    /** What the passage plays, kept to paste and taken out. */
    cut(passage: Passage) {
      memory.copiedPassage = take(passage);
      clear("Cut", passage);
    },
    /** What was copied, in place of what the passage's start and top track start; `false` with nothing copied. */
    paste(passage: Passage): boolean {
      if (!memory.copiedPassage) return false;
      put("Paste", memory.copiedPassage, passage.from, passage.tracks[0]!);
      return true;
    },
    /** The passage again right after it, in place of what was there. */
    duplicate(passage: Passage) {
      put("Duplicate", take(passage), passage.to, passage.tracks[0]!);
    },
    /** Nothing played in the passage, and a note ringing into it cut short; the bars stay. */
    clearNotes(passage: Passage) {
      clear("Clear the notes", passage);
    },
    /** The notes of the passage's top instrument open in the editor below, from its start. */
    open(passage: Passage) {
      const track = passage.tracks.find((name) => song.children.some((child) => child.name === name && child.tool === "track"));
      if (track !== undefined) this.openMusic(track, passage.from);
    },
    /** `count` bars of the time signature of bar `bar` added before it, or after it when `after`; all after them moves later, the chosen bars with them. */
    addBars(bar: number, count = 1, after = false) {
      const [at, was] = [tickOfBar(runs(), after ? bar + 1 : bar), end()];
      bars(count === 1 ? "Add a bar" : "Add bars", bar, count, after);
      const by = end() - was;
      if (memory.passage && memory.passage.from >= at) memory.passage = { ...memory.passage, from: memory.passage.from + by, to: memory.passage.to + by };
    },
    /** Bars `first` to `last` taken out with what is in them; all after them moves earlier. A bar stays. */
    removeBars(first: number, last: number): boolean {
      if (first === 1 && tickOfBar(runs(), last + 1) >= end()) return false;
      for (let bar = last; bar >= first; bar--) bars(first === last ? "Remove a bar" : "Remove bars", bar, -1);
      memory.passage = null;
      return true;
    },
    /** The tempo at `tick`, typed where it stands; nothing changes until it is. */
    addTempo(tick: number) {
      memory.typing = { kind: "tempo", tick };
    },
    /** A rit. or an accel. from `from` to `to`, to where it goes, typed where it stands; nothing changes until it is. */
    addGlide(from: number, to: number) {
      memory.typing = { kind: "target", tick: from, end: to };
    },
    /**
     * What was typed on the mark `typing` names, as one undo step: a tempo, where a rit. or an
     * accel. goes, or a time signature. Nothing typed takes the mark out; Escape, or words the
     * clock does not take, leave it as it was.
     */
    typed(typing: Typing, text: string | null) {
      if (sameTyping(memory.typing, typing)) memory.typing = null;
      if (text === null) return;
      if (typing.kind === "signature") return this.signature(typing.bar, typing.last, text);
      if (typing.kind === "key") return this.setKey(typing.bar, text);
      const { tick } = typing;
      const was = clock.tempo_map.tempo_changes.find((change) => change.tick === tick);
      if (text.trim() === "") {
        if (typing.kind === "target") {
          if (was?.to !== undefined) this.removeGlide(tick);
        } else if (was && tick > 0) changesOf("Remove a tempo mark", (changes) => needed(changes.filter((change) => change.tick !== tick)));
        return;
      }
      const number = Number(text.replace(",", "."));
      if (!Number.isFinite(number)) return;
      const bpm = bpmOf(number);
      if (typing.kind === "tempo") {
        changesOf(was ? "Change the tempo" : "Add a tempo mark", (changes) =>
          needed(was ? changes.map((change) => (change.tick === tick ? { ...change, bpm } : change)) : inserted(changes, { tick, bpm })));
        return;
      }
      const starts = was?.bpm ?? playingAt(clock.tempo_map, tick);
      changesOf(was?.to !== undefined ? "Change where the tempo goes" : bpm < starts ? "Add a rit." : "Add an accel.", (changes) => {
        const all = was ? changes : inserted(changes, { tick, bpm: starts });
        const at = all.find((change) => change.tick === tick)!;
        const next = all.find((change) => change.tick > tick);
        // The change that held where it went holds where it goes now; a new one goes to the end of its bars, or to the next change before it.
        if (next && next.to === undefined && at.to !== undefined && next.bpm === at.to) next.bpm = bpm;
        const stop = typing.end ?? barAt(runs(), tick).end;
        if (!was?.to && (!next || next.tick > stop)) all.push({ tick: stop, bpm });
        if (bpm === at.bpm) delete at.to;
        else at.to = bpm;
        return needed(all.sort((a, b) => a.tick - b.tick));
      });
    },
    /** The rit. or accel. from `tick` taken out: the tempo holds, and a change that only held where it went goes too. */
    removeGlide(tick: number) {
      changesOf("Remove a rit.", (changes) => {
        const index = changes.findIndex((change) => change.tick === tick);
        const [at, next] = [changes[index], changes[index + 1]];
        if (!at?.to) return changes;
        const kept = next && next.to === undefined && next.bpm === at.to ? changes.filter((change) => change !== next) : changes;
        delete at.to;
        return needed(kept);
      });
    },
    /** The fermata at `tick` taken out. */
    removeFermata(tick: number) {
      clock.update("Remove a fermata", (piece) => (piece.tempo_map.fermatas = (piece.tempo_map.fermatas ?? []).filter((each) => each.tick !== tick)));
    },
    /** The fermata over the beat at `tick`: added holding it twice as long, or taken out. */
    toggleFermata(tick: number) {
      const had = (clock.tempo_map.fermatas ?? []).some((each) => each.tick === tick);
      clock.update(had ? "Remove a fermata" : "Add a fermata", (piece) => {
        const rest = (piece.tempo_map.fermatas ?? []).filter((each) => each.tick !== tick);
        piece.tempo_map.fermatas = had ? rest : [...rest, { tick, hold: HOLD }].sort((a, b) => a.tick - b.tick);
      });
    },
    /** How many times as long the fermata at `tick` holds its beat. */
    hold(tick: number, hold: number) {
      clock.update("Change a fermata", (piece) => (piece.tempo_map.fermatas = (piece.tempo_map.fermatas ?? []).map((each) => (each.tick === tick ? { ...each, hold } : each))));
    },
    /**
     * Bars `first` to `last` in the time signature `text` says, or with nothing typed in the one of
     * the bar before them: each bar keeps its notes on their beats and gains silent beats at its
     * end or loses its last ones, everything after moving; the bar after them keeps its own.
     */
    signature(first: number, last: number, text: string | null) {
      if (text === null) return;
      const signature = text.trim() === "" ? (first > 1 ? signatureOf(runs(), first - 1) : null) : signatureFrom(text);
      if (signature === null) return;
      if (Array.from({ length: last - first + 1 }, (_, index) => signatureOf(runs(), first + index)).every((each) => each === signature)) return;
      const { tempo_map, moves } = inSignature(clock.tempo_map, first, last, signature, end());
      const [label, chosen] = ["Change the time signature", chosenPassage(song)];
      clock.update(label, (piece) => (piece.tempo_map = tempo_map));
      song.update(label, ({ children }) => moves.forEach(([from, by]) => moveMusic(children, from, by)));
      // The beats move; the chosen bars stay chosen, whole.
      if (chosen && memory.passage) memory.passage = { ...memory.passage, from: tickOfBar(runs(), chosen.first), to: tickOfBar(runs(), chosen.last + 1) };
    },
    /** The notes of `track` open in the editor below, when `tick` is in the piece: of its one clip, made first. */
    openMusic(track: string, tick: number) {
      const last = end();
      const clipsOf = () => song.children.flatMap((child) => (child.name === track && child.tool === "track" ? child.children.flatMap((each) => (each.tool === "timeline" ? [each] : [])) : []));
      if (tick >= last || !song.children.some((child) => child.name === track && child.tool === "track")) return;
      if (!isOneClip(clipsOf().map((clip) => clip.state), last)) song.update("Edit the notes", ({ children }) => children.forEach((child) => child.name === track && child.tool === "track" && oneClip(child, last)));
      const clip = clipsOf()[0];
      if (!clip) return;
      const key = `${track}/${clip.name}`;
      choose(song, [key]);
      memory.below = { kind: "editor", clip: key };
      memory.notes = [];
    },
  };
};
