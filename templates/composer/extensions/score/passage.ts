// A passage of the score: what some tracks play over some beats, their notes, pedal and lanes,
// taken out to copy and put back in place of what was there. Clips stay out of sight: an
// instrument the score edits keeps one, from the start to the end of the piece.
import type { FilledStateOfTool, Frozen } from "../sdk";
import { lengthOf } from "../song/clips";
import { laneAt } from "../song/lanes";
import type { Child, Draft, Music, Pitches } from "../song/model";

type Track = Extract<Draft["children"][number], { tool: "track" }>;
type Point = { tick: number; value: number };
type Change = Music["pedal"][number];
/** How music is put: in place of what is there, or of only the notes of `pitches`, or with `adds` added to it. A pedal or lane it has none of stays unless it replaces all. */
export type How = { pitches: Pitches | null; adds: boolean };
const REPLACES: How = { pitches: null, adds: false };
const within = (pitches: Pitches | null, pitch: number) => !pitches || (pitch >= pitches.low && pitch <= pitches.high);

export const silence = (): Music => ({ notes: [], pedal: [], bend: [], mod_wheel: [], pressure: [], controllers: {} });
const valueAt = (points: readonly Point[], tick: number) => Math.round(laneAt(points, tick, "linear"));
const pedalAt = (pedal: readonly Change[], tick: number) => pedal.findLast((change) => change.start <= tick)?.value ?? 0;
/** The order notes are saved in. */
const inOrder = (a: Music["notes"][number], b: Music["notes"][number]) => a.start - b.start || a.length - b.length || a.pitch - b.pitch || a.velocity - b.velocity;
const tidy = (points: Point[]) => [...new Map(points.map((point) => [point.tick, point])).values()].sort((a, b) => a.tick - b.tick);
/** In order, one a tick, the last given winning, and each a change from the one before, the first from up. */
function stepped(changes: Change[]) {
  const sorted = [...new Map(changes.map((change) => [change.start, change])).values()].sort((a, b) => a.start - b.start);
  return sorted.filter((change, index) => change.value !== (sorted[index - 1]?.value ?? 0));
}

/**
 * What `music` plays from `from` to before `to`, from `from`: a note as long as it sounds there at
 * most, the pedal as it stands at `from`, a lane with a point on each edge. A wheel or the pressure
 * holds from the start; a controller plays from its first point.
 */
function windowOf(music: Frozen<Music>, from: number, to: number): Music {
  const lane = (points: readonly Point[], holds: boolean) => {
    const first = points[0];
    if (!first || (!holds && first.tick >= to)) return [];
    const inside = points.filter(({ tick }) => tick >= from && tick < to).map(({ tick, value }) => ({ tick: tick - from, value }));
    const start = holds || first.tick < from ? [{ tick: 0, value: valueAt(points, from) }] : [];
    return tidy([...start, ...inside, { tick: to - 1 - from, value: valueAt(points, to - 1) }]);
  };
  const inside = music.pedal.filter(({ start }) => start >= from && start < to).map(({ start, value }) => ({ start: start - from, value }));
  return {
    notes: music.notes.flatMap((note) => (note.start >= from && note.start < to ? [{ ...note, start: note.start - from, length: Math.min(note.length, to - note.start) }] : [])),
    pedal: stepped([{ start: 0, value: pedalAt(music.pedal, from) }, ...inside]),
    bend: lane(music.bend, true),
    mod_wheel: lane(music.mod_wheel, true),
    pressure: lane(music.pressure, true),
    controllers: Object.fromEntries(Object.entries(music.controllers).flatMap(([number, points]) => ((cut) => (cut.length > 0 ? [[number, cut]] : []))(lane(points, false)))),
  };
}

/**
 * `inner` put as `how` says from `from` to before `to` of `music`, `end` long; what plays around
 * it stays. Put in place of all, a wheel, the pressure and the pedal rest where `inner` has none;
 * a controller it has none of stays as it was, as no value of one is at rest.
 */
function putInto(music: Music, end: number, from: number, to: number, inner: Music, how: How = REPLACES) {
  const all = !how.adds && !how.pitches;
  const lane = (old: readonly Point[], put: readonly Point[], rests: boolean): Point[] => {
    if ((!rests || !all) && put.length === 0) return [...old];
    const [head, tail] = [old.filter(({ tick }) => tick < from), old.filter(({ tick }) => tick >= to)];
    const edge = (tick: number) => ({ tick, value: old.length > 0 ? valueAt(old, tick) : 0 });
    const inside = put.length > 0 ? put.map(({ tick, value }) => ({ tick: tick + from, value })) : [{ tick: from, value: 0 }, { tick: to - 1, value: 0 }];
    const before = from > 0 && (rests || head.length > 0) ? [edge(from - 1)] : [];
    const after = to < end && (rests || tail.length > 0) ? [edge(to)] : [];
    const points = tidy([...head, ...before, ...inside, ...after, ...tail]);
    return rests && points.every(({ value }) => value === 0) ? [] : points;
  };
  const gone = (note: Music["notes"][number]) => !how.adds && note.start >= from && note.start < to && within(how.pitches, note.pitch);
  const kept = music.notes.flatMap((note) => (gone(note) ? [] : [{ ...note, length: all && note.start < from ? Math.min(note.length, from - note.start) : note.length }]));
  music.notes = [...kept, ...inner.notes.map((note) => ({ ...note, start: note.start + from }))].sort(inOrder);
  const around = (start: number) => ({ start, value: pedalAt(music.pedal, start) });
  if (all || inner.pedal.length > 0) music.pedal = stepped([
    ...music.pedal.filter(({ start }) => start < from),
    { start: from, value: pedalAt(inner.pedal, 0) },
    ...inner.pedal.map(({ start, value }) => ({ start: start + from, value })),
    ...(to < end ? [around(to)] : []),
    ...music.pedal.filter(({ start }) => start >= to),
  ]);
  for (const name of ["bend", "mod_wheel", "pressure"] as const) music[name] = lane(music[name], inner[name], true);
  const numbers = new Set([...Object.keys(music.controllers), ...Object.keys(inner.controllers)]);
  music.controllers = Object.fromEntries([...numbers].flatMap((number) => ((points) => (points.length > 0 ? [[number, points]] : []))(lane(music.controllers[number] ?? [], inner.controllers[number] ?? [], false))));
}

type Clip = Frozen<FilledStateOfTool<"timeline">>;

/** Whether `clips` are one clip from the start, at least `end` long: the one clip of an instrument. */
export const isOneClip = (clips: readonly Clip[], end: number) => clips.length === 1 && clips[0]!.start === 0 && lengthOf(clips[0]!) >= end;

/** What `clips` play together, from the start and at least `end` long: every note as long as it sounded; where two overlap, the later one's pedal and lanes. */
function together(clips: readonly Clip[], end: number) {
  const length = Math.max(end, ...clips.map((clip) => clip.start + lengthOf(clip)));
  const music = silence();
  const notes: Music["notes"] = [];
  for (const clip of [...clips].sort((a, b) => a.start - b.start)) {
    const inner = windowOf(clip, 0, lengthOf(clip));
    putInto(music, length, clip.start, clip.start + lengthOf(clip), inner);
    notes.push(...inner.notes.map((note) => ({ ...note, start: note.start + clip.start })));
  }
  music.notes = notes.sort(inOrder);
  return { length, music };
}

/** The one clip of `track`, from the start and at least `end` long: its clips made one, or a new one where it has none. */
export function oneClip(track: Track, end: number): Music & { length: number | null } {
  const clips = track.children.flatMap((child) => (child.tool === "timeline" ? [child] : []));
  const only = clips[0];
  if (only && clips.length === 1 && only.state.start === 0) {
    const length = lengthOf(only.state);
    // A note sounds to its clip's end at most; a longer clip must not make it longer.
    if (length < end) only.state.notes = only.state.notes.map((note) => ({ ...note, length: Math.min(note.length, length - note.start) }));
    only.state.length = Math.max(length, end);
    return only.state;
  }
  const { length, music } = together(clips.map((clip) => clip.state), end);
  const name = only?.name ?? "music";
  track.children = [...track.children.filter((child) => child.tool !== "timeline"), { name, tool: "timeline", state: { start: 0, length, ...music } }];
  const made = track.children.find((child) => child.name === name);
  if (made?.tool !== "timeline") throw new Error(`the clip ${name} of ${track.name} was not made`);
  return made.state;
}

/** What `track` plays from `from` to before `to`, from `from`; of `pitches`, only their notes. */
export function playedIn(track: Child, from: number, to: number, pitches: Pitches | null = null): Music {
  if (track.tool !== "track") return silence();
  const music = windowOf(together(track.children.flatMap((child) => (child.tool === "timeline" ? [child.state] : [])), to).music, from, to);
  return pitches ? { ...silence(), notes: music.notes.filter((note) => within(pitches, note.pitch)) } : music;
}

/** `music` on `track` from `from` for `length` ticks as `how` says, in its one clip, which reaches `end` at least; without `music`, nothing. */
export function putIn(track: Track, from: number, length: number, music: Music | null, end: number, how: How = REPLACES) {
  if (!music && !track.children.some((child) => child.tool === "timeline")) return;
  const clip = oneClip(track, Math.max(end, from + length));
  putInto(clip, lengthOf(clip), from, from + length, music ?? silence(), how);
}
