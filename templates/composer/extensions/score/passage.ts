// A passage of the score: what some staves play over some bars, their notes, pedal and lanes, taken
// out to copy and put back in place of what was there. Clips stay out of sight: what is put goes
// into the clips there, and where a staff has none, into new ones.
import type { Frozen } from "../sdk";
import { lengthOf } from "../song/clips";
import { laneAt } from "../song/lanes";
import type { Child, Draft, Music } from "../song/model";
import { freeName } from "../track";

type Staff = Extract<Draft["children"][number], { tool: "track" }>;
type Point = { tick: number; value: number };
type Change = Music["pedal"][number];

const silence = (): Music => ({ notes: [], pedal: [], bend: [], mod_wheel: [], pressure: [], controllers: {} });
const valueAt = (points: readonly Point[], tick: number) => Math.round(laneAt(points, tick, "linear"));
const pedalAt = (pedal: readonly Change[], tick: number) => pedal.findLast((change) => change.start <= tick)?.value ?? 0;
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
 * `inner` in place of what `music`, `end` long, plays from `from` to before `to`; what plays
 * around it stays. A wheel, the pressure and the pedal rest where `inner` has none; a controller
 * it has none of stays as it was, as no value of one is at rest.
 */
function putInto(music: Music, end: number, from: number, to: number, inner: Music) {
  const lane = (old: readonly Point[], put: readonly Point[], rests: boolean): Point[] => {
    if (!rests && put.length === 0) return [...old];
    const [head, tail] = [old.filter(({ tick }) => tick < from), old.filter(({ tick }) => tick >= to)];
    const edge = (tick: number) => ({ tick, value: old.length > 0 ? valueAt(old, tick) : 0 });
    const inside = put.length > 0 ? put.map(({ tick, value }) => ({ tick: tick + from, value })) : [{ tick: from, value: 0 }, { tick: to - 1, value: 0 }];
    const before = from > 0 && (rests || head.length > 0) ? [edge(from - 1)] : [];
    const after = to < end && (rests || tail.length > 0) ? [edge(to)] : [];
    const points = tidy([...head, ...before, ...inside, ...after, ...tail]);
    return rests && points.every(({ value }) => value === 0) ? [] : points;
  };
  const kept = music.notes.flatMap((note) => (note.start >= from && note.start < to ? [] : [{ ...note, length: note.start < from ? Math.min(note.length, from - note.start) : note.length }]));
  music.notes = [...kept, ...inner.notes.map((note) => ({ ...note, start: note.start + from }))].sort((a, b) => a.start - b.start || a.length - b.length || a.pitch - b.pitch || a.velocity - b.velocity);
  const around = (start: number) => ({ start, value: pedalAt(music.pedal, start) });
  music.pedal = stepped([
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

type Clip = { readonly start: number; readonly length: number | null; readonly notes: readonly { start: number; length: number }[] };
/** The clips over `from` to before `to` in order, each from where the one before ends, and the gaps without one. */
function walk<C extends Clip>(clips: readonly C[], from: number, to: number, gap: (from: number, to: number) => void, each: (clip: C, from: number, to: number) => void) {
  let at = from;
  for (const clip of [...clips].sort((a, b) => a.start - b.start)) {
    const end = Math.min(clip.start + lengthOf(clip), to);
    if (end <= at || clip.start >= to) continue;
    if (clip.start > at) gap(at, clip.start);
    each(clip, Math.max(at, clip.start), end);
    at = end;
  }
  if (at < to) gap(at, to);
}

/** What `staff` plays from `from` to before `to`, from `from`. */
export function playedIn(staff: Child, from: number, to: number): Music {
  const music = silence();
  if (staff.tool !== "track") return music;
  const clips = staff.children.flatMap((child) => (child.tool === "timeline" ? [child.state] : []));
  const put = (at: number, until: number, inner: Music) => putInto(music, to - from, at - from, until - from, inner);
  walk(clips, from, to, (at, until) => put(at, until, silence()), (clip, at, until) => put(at, until, windowOf(clip, at - clip.start, until - clip.start)));
  return music;
}

/** `music` on `staff` from `from` for `length` ticks in place of what was there, in new clips where it has none; without `music`, nothing. */
export function putIn(staff: Staff, from: number, length: number, music: Music | null) {
  const inner = (at: number, until: number) => (music ? windowOf(music, at - from, until - from) : silence());
  const clips = staff.children.flatMap((child) => (child.tool === "timeline" ? [child.state] : []));
  walk(
    clips,
    from,
    from + length,
    (at, until) => {
      if (music) staff.children.push({ name: freeName(staff.children.map((child) => child.name), "music"), tool: "timeline", state: { start: at, length: until - at, ...inner(at, until) } });
    },
    (clip, at, until) => {
      // A clip as long as its notes keeps its end, and the piece its end line.
      const end = lengthOf(clip);
      clip.length ??= end;
      putInto(clip, end, at - clip.start, until - clip.start, inner(at, until));
    },
  );
}
