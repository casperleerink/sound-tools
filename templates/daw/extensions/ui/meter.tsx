import { h, live, type Live } from "../sdk";
import { liveLevel, travelled, VOLUME } from "./value";

/** How fast a bar falls, in its height a second; how long the peak line stays before it falls. */
const [FALL, HOLD] = [0.6, 1.5];
/** Where a level turns hot, and where it is too loud, on the fader's scale. */
const [HOT, LOUD] = [travelled(-12, VOLUME), travelled(0, VOLUME)];
/** How wide a bar is, how far apart two are, and how thick the line of the most is. */
const [BAR, GAP, PEAK] = [4, 2, 2];
/** How wide the bars of two channels are together. */
export const BARS = 2 * BAR + GAP;
/** As long as a held peak stays: until a click lets go of it. */
const KEPT = 1e9;
/** The tallest clip light, and the room under it. */
export const CLIP = 4;

/** How often the meter `id` was clicked: a click lets go of its held peak and clip light. */
const clears = new Map<string, number>();
export const clearsOf = (id: string) => clears.get(id) ?? 0;
const clear = (id: string) => clears.set(id, clearsOf(id) + 1);

/** The loudest of `path` since the meter `id` was last clicked: a new value each click, so the window holds it anew. */
const kept = (id: string, path: string): Live => live.feed("peak", path).max(-clearsOf(id)).hold(KEPT);

export type MeterOf = { id: string; label: string; path: string };

/** What makes a box the meter `id`, for an agent, a screen reader and the keys: the level of `path`, which a click clears. */
export const meterOf = ({ id, label, path }: MeterOf) =>
  ({ key: id, label, role: "meter", value: live.feed("peak", path).decibels(), onPress: () => clear(id) }) as const;

/** The red light of the meter `id`, `w` × `h`, lit once `path` clipped, until a click. */
export const ClipLight = ({ id, path, at = [0, 0], w, h: tall }: { id: string; path: string; at?: [number, number]; w: number; h: number }) => (
  <box at={at} w={w} h={tall} radius="full" fill="danger" opacity={kept(id, path).gt(1)} />
);

/**
 * The level of `path`, a pill a channel, `BAR` wide, standing in the middle of `w` × `h` from the
 * bottom, on the fader's scale: sound, hot from -12 dB and danger past 0 dB, and a line of the
 * most that holds and falls. `quiet`, its track does not show: in silence it is not there.
 */
export const Bars = ({ path, at, w, h: tall, quiet = false }: { path: string; at: [number, number]; w: number; h: number; quiet?: boolean }) => {
  const bar = Math.min(BAR, (w - GAP) / 2);
  const left = (w - 2 * bar - GAP) / 2;
  const channel = (side: "peak_left" | "peak_right", x: number) => {
    const level = liveLevel(live.feed(side, path));
    const filled = level.fall(FALL).times(tall);
    const peak = level.hold(HOLD).fall(FALL).times(tall);
    const safe = filled.min(HOT * tall);
    const hot = filled.min(LOUD * tall);
    return (
      <box at={[x, 0]} w={bar} h={tall} radius="full" fill={quiet ? undefined : "border"} clip>
        <box at={[0, safe.negate().plus(tall)]} w={bar} h={safe} fill="sound" />
        <box at={[0, hot.negate().plus(tall)]} w={bar} h={hot.minus(safe).max(0)} fill="hot" />
        <box at={[0, filled.negate().plus(tall)]} w={bar} h={filled.minus(hot).max(0)} fill="danger" />
        <box at={[0, peak.negate().plus(tall - PEAK)]} w={bar} h={PEAK} fill="ink" opacity={peak.gt(1)} />
      </box>
    );
  };
  return (
    <box at={at} w={w} h={tall}>
      {channel("peak_left", left)}
      {channel("peak_right", left + bar + GAP)}
    </box>
  );
};

/**
 * The level of the instance at `path` as {@link Bars}, under a red light once it clipped, until a
 * click. A meter is the one place colour fills an area.
 */
export const Meter = ({ id, label, path, w, h: height, quiet = false }: MeterOf & { w: number; h: number; quiet?: boolean }) => {
  const [clip, light] = [Math.min(w, CLIP), Math.min(w, BARS)];
  return (
    <box {...meterOf({ id, label, path })} w={w} h={height}>
      <Bars path={path} at={[0, clip + 1]} w={w} h={height - clip - 1} quiet={quiet} />
      <ClipLight id={id} path={path} at={[(w - light) / 2, 0]} w={light} h={clip} />
    </box>
  );
};

/** The loudest the meter `id` heard since it was clicked, in dB: red once it clipped, none in silence. A click lets go of it. */
export const Peak = ({ id, label, path, w }: MeterOf & { w: number }) => {
  const loudest = kept(id, path);
  return (
    <row key={`${id}-peak`} label={label} role="button" w={w} justify="end" onPress={() => clear(id)}>
      <text style="value" color="text-secondary" live={loudest.decibels()} digits={1} opacity={loudest.gt(0.001).times(loudest.le(1))} />
      <text at={[0, 0]} style="value" color="danger" w={w} align="end" live={loudest.decibels()} digits={1} opacity={loudest.gt(1)} />
    </row>
  );
};
