import { h, live, type Dropped, type Live } from "../sdk";
import theme from "../theme.json";
import { EDGE, lit } from "./control";

export type PadProps = {
  id: string;
  label: string;
  text?: string;
  /** What it plays, under its name, such as the file of a sample. */
  detail?: string;
  pitch: number;
  path?: string;
  /** How loud it sounds, 0 to 1, such as one of a drum pad's `levels`: else whether its pitch sounds. */
  level?: Live;
  /** It plays a file: a wave sign. */
  sample?: boolean;
  /** Its file is not there: a warning sign. */
  missing?: boolean;
  chosen?: boolean;
  w?: number;
  h?: number;
  onPress: () => void;
  /** A file dropped on it from the system. */
  onDrop?: (dropped: Dropped) => void;
};

/**
 * A drum pad that plays `pitch` on a press and lights green while it sounds, whoever plays it.
 * `chosen` is the pad whose sound the card shows.
 */
export const Pad = ({ id, label, text, detail, pitch, path, level, sample = false, missing = false, chosen = false, w = theme.size.cell, h: tall = theme.size.cell, onPress, onDrop }: PadProps) => (
  <box key={id} label={label} role="button" w={w} h={tall} radius="sm" fill={chosen ? "raised" : "well"} border={chosen ? undefined : EDGE} hover={lit("text")} clip onPress={onPress} {...(onDrop ? { onDrop } : {})}>
    <box at={[0, 0]} w={w} h={tall} fill="sound/24" opacity={level ?? live.feed(`sounding.${pitch}`, path)} inert />
    <text at={[8, detail === undefined ? (tall - 16) / 2 : 6]} w={w - (missing || sample ? 28 : 16)} style="value" truncate>{text ?? label}</text>
    {detail !== undefined && <text at={[8, tall - 22]} w={w - (missing || sample ? 28 : 16)} style="note" truncate>{detail}</text>}
    {(missing || sample) && <box at={[w - 20, detail === undefined ? (tall - 12) / 2 : tall - 20]}>{missing ? <icon name="triangle-alert" size={12} color="hot" /> : <icon name="audio-lines" size={12} color="text-secondary" />}</box>}
  </box>
);
