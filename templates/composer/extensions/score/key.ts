// Keys and how a score spells a pitch in one. A key is its key signature: from seven flats (-7)
// to seven sharps (7), each a letter raised or lowered on every note of it. A step is a letter
// in an octave, counted from C-1: what a line or space of a staff stands for.
import type { Frozen, TempoMap } from "../sdk";
import { KEYS, type Key } from "../song/model";
import { barAt } from "../song/time";

/** The pitch of each letter, C to B, with nothing raised or lowered. */
const NATURAL = [0, 2, 4, 5, 7, 9, 11];
/** The letters a key signature raises, in the order it adds them: F C G D A E B; one that lowers takes them the other way. */
const SHARPS = [3, 0, 4, 1, 5, 2, 6];

/** How many sharps (above 0) or flats (below 0) `key` has; none has none. */
export const fifthsOf = (key: Key) => (key === "none" ? 0 : (KEYS.indexOf(key) % 15) - 7);
/** The letters of a key signature: -1 lowered, 1 raised, 0 neither, C to B. */
export function lettersOf(fifths: number): number[] {
  const letters = [0, 0, 0, 0, 0, 0, 0];
  for (const letter of fifths > 0 ? SHARPS.slice(0, fifths) : [...SHARPS].reverse().slice(0, -fifths)) letters[letter] = Math.sign(fifths);
  return letters;
}
/** The pitch of step `step` in a key: its letter as the key signature has it. */
export const pitchOf = (step: number, fifths: number) => Math.floor(step / 7) * 12 + NATURAL[((step % 7) + 7) % 7]! + lettersOf(fifths)[((step % 7) + 7) % 7]!;
/** What a score writes before a note: a sharp (1), a flat (-1), a natural (0), or nothing. */
export type Sign = -1 | 0 | 1 | null;

/**
 * How a score spells `pitch` in a key: its step, and the sign before it. A note of the key needs
 * none; another is a natural where it can be, else raised in a key of sharps or none, lowered in
 * a key of flats.
 */
export function spell(pitch: number, fifths: number): { step: number; sign: Sign } {
  const letters = lettersOf(fifths);
  const octave = Math.floor(pitch / 12);
  const ways = [-1, 0, 1].flatMap((up) =>
    NATURAL.flatMap((natural, letter) => {
      const step = (octave + up) * 7 + letter;
      const by = pitch - ((octave + up) * 12 + natural);
      return Math.abs(by) <= 1 ? [{ step, by, letter }] : [];
    }),
  );
  const inKey = ways.find((way) => way.by === letters[way.letter]);
  if (inKey) return { step: inKey.step, sign: null };
  const way = ways.find((each) => each.by === 0) ?? ways.find((each) => each.by === (fifths < 0 ? -1 : 1))!;
  return { step: way.step, sign: way.by as Sign };
}

/** The key at bar `bar` of `keys`, changes by bar: the last one from it back, else C major. */
export const keyAt = (keys: readonly { bar: number; key: Key }[], bar: number): Key => keys.filter((each) => each.bar <= bar).reduce<Key>((_, each) => each.key, "C major");

/** The key signature at a tick of a piece whose keys change at `keys`. */
export const fifthsAtOf = (keys: readonly { bar: number; key: Key }[], runs: Frozen<TempoMap>["time_signatures"]) => (tick: number) => fifthsOf(keyAt(keys, barAt(runs, Math.max(tick, 0)).bar));

/** A key as typed, `"G"`, `"g minor"`, `"Bb major"`, `"F#m"` or `"none"`, when it names one. */
export function keyFrom(text: string): Key | null {
  const match = /^\s*([a-g])\s*([#♯b♭]?)\s*(m|min|minor|maj|major)?\s*$/i.exec(text);
  if (/^\s*(none|no key)\s*$/i.test(text)) return "none";
  if (!match) return null;
  const tonic = match[1]!.toLowerCase() + (match[2] === "♯" ? "#" : match[2] === "♭" ? "b" : (match[2] ?? "").toLowerCase());
  const minor = /^m(in(or)?)?$/i.test(match[3] ?? "");
  const name = minor ? `${tonic} minor` : `${tonic[0]!.toUpperCase()}${tonic.slice(1)} major`;
  return KEYS.find((key) => key === name) ?? null;
}

/** What a score calls a key: `G major`, `F♯ minor`, or no key. */
export const keyName = (key: Key) => (key === "none" ? "No key" : `${key[0]!.toUpperCase()}${key.slice(1)}`.replace("#", "♯").replace(/(?<=^[A-G])b/, "♭"));
