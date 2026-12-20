import { h, live, Live, type Drag, type Pointer, type Unit } from "../sdk";
import theme from "../theme.json";
import { DISABLED } from "./control";
import { TypeIn } from "./type-in";
import { Tooltip } from "./tooltip";
import { fitted, liveShownAt, liveTravelled, liveValueAt, stepped, travelled, valueAt, type Range } from "./value";

const [DIAL, CELL, ROW] = [theme.size.knob, theme.size.cell, theme.size.row];
/** A small dial, as in a mixer's strip, and its value line. */
const [SMALL, LINE] = [24, 16];
/** Points of drag for the whole travel. */
const TRAVEL = 200;
/**
 * A dial is drawn on a square `GRID` and scaled to its size: a track that opens at the bottom,
 * the arc on it from the origin to the value, and a pointer on the grip.
 */
const [GRID, SWEEP, GRIP] = [48, 270, 14];
const ARC = { radius: 20, stroke: 2.5 };
const POINTER = { from: 6, to: 10, stroke: 2 };
const angleAt = (t: number) => ((135 + t * SWEEP) * Math.PI) / 180;
/** The arc of the whole travel of a dial `dial` points wide, as short segments from the bottom left round to the bottom right. */
const arcOf = (dial: number) => {
  const [middle, radius] = [dial / 2, (ARC.radius * dial) / GRID];
  const points: number[] = [];
  for (let i = 0; i < 48; i++) {
    const [a, b] = [angleAt(i / 48), angleAt((i + 1) / 48)];
    points.push(middle + Math.cos(a) * radius, middle + Math.sin(a) * radius, middle + Math.cos(b) * radius, middle + Math.sin(b) * radius);
  }
  return points;
};
const ARCS = { [DIAL]: arcOf(DIAL), [SMALL]: arcOf(SMALL) };

export type KnobProps = Range & {
  id: string;
  /** The number of the record it turns (`cutoff_hz`, `t01/mix.gain_db`): the sound follows a drag. */
  path?: string;
  /** What it is called, for an agent; also shown under the dial unless `text` says it shorter. */
  label: string;
  text?: string;
  value: number;
  /** What a double click or Backspace sets. */
  initial?: number;
  unit?: Unit;
  /** Its arc starts from the middle, as a pan's. */
  bipolar?: boolean;
  /** What a lane plays into it, when one does: it shows that, with a dot and a tip that say why. */
  held?: Live;
  /** A small dial without its name, as in a mixer's strip: its value under it, or `beside` it, `w` wide. */
  small?: { beside?: boolean; w: number; quiet?: boolean };
  /** Words for its value at rest, such as `"Off"`, `"4:1"` or a plugin's `"3.2 kHz"`: a drag or a lane shows the number. */
  said?: string;
  /** Shown dimmed, and it takes no change: what it sets is off. */
  disabled?: boolean;
  onChange: (value: number) => void;
};

/**
 * A knob in a cell of a card: the dial, its name and its value. Drag up or down (with Shift,
 * ten times finer), arrows step it, a double click or Backspace sets `initial`, and a click on
 * the value or Enter types one. The arc is the one bright line and follows the drag.
 */
export const Knob = ({ id, path, label, text, value, initial, unit, bipolar = false, held, small, said, disabled = false, onChange, ...range }: KnobProps) => {
  const at = travelled(value, range);
  const set = (next: number) => onChange(fitted(next, range));
  // A drag from the value line turns the knob too.
  const turned = live.drag(id).dy.plus(live.drag(`${id}-value`).dy).over(-TRAVEL).plus(at);
  // A number of a record shows what plays: its own drag, a handle on it, a lane. A fader's -inf plays as -100 dB, so it shows its drag.
  const playing = path !== undefined && range.scale !== "fader" ? live.field(path) : undefined;
  const dragged = held ? liveTravelled(held, range) : playing ? liveTravelled(playing, range) : turned;
  const drag: Drag = { y: [-(1 - at) * TRAVEL, at * TRAVEL], ...(path === undefined ? {} : { plays: { [path]: liveValueAt(turned, range) } }) };
  const dragEnd = ({ dy }: Pointer) => onChange(valueAt(at - dy / TRAVEL, range));
  const actions = { set, increment: (by: number) => onChange(stepped(value, by, range)), decrement: (by: number) => onChange(stepped(value, -by, range)), ...(initial === undefined ? {} : { reset: () => set(initial) }) };
  const readout = held ?? playing ?? liveShownAt(dragged, range);
  const shown = unit === undefined ? <text style="value" live={readout} /> : <text style="value" live={readout} unit={unit} />;
  const moving = live.drag(id).active.max(live.drag(`${id}-value`).active);
  const number = said === undefined || held ? shown : (
    <box>
      <text style="value" opacity={moving.negate().plus(1)} truncate>{said}</text>
      <box at={[0, 0]} opacity={moving}>{shown}</box>
    </box>
  );
  if (disabled) {
    return (
      <col key={id} label={label} role="slider" value={said ?? value} w={small ? small.w : CELL} h={small ? SMALL + LINE : ROW} align="center" opacity={DISABLED}>
        <Dial at={Live.of(at)} bipolar={bipolar} size={small ? SMALL : DIAL} />
        {!small && <text style="caption" w={CELL - 4} align="center" truncate>{text ?? label}</text>}
        {said === undefined ? shown : <text style="value">{said}</text>}
      </col>
    );
  }
  if (small) {
    const line = (
      <TypeIn id={id} label={label} value={value} unit={unit} range={range} w={small.w} h={LINE + 4} drag={drag} onDragEnd={dragEnd} onChange={set}>
        {number}
      </TypeIn>
    );
    const resting = small.quiet === true && value === initial && !held;
    return (
      <box key={id} label={label} role="slider" value={held ?? (value === -Infinity ? "-inf" : value)} radius="sm" drag={drag} onDragEnd={dragEnd} actions={actions}>
        {h(small.beside ? "row" : "col", { gap: small.beside ? 4 : 0, align: "center" },
          <Dial at={dragged} bipolar={bipolar} mark={held !== undefined} size={SMALL} />,
          resting ? <box reveal>{line}</box> : line)}
        {held && <Tooltip text="A lane of the track plays this value" side="bottom" />}
      </box>
    );
  }
  return (
    <col key={id} label={label} role="slider" value={held ?? value} w={CELL} h={ROW} gap={4} align="center" radius="sm" drag={drag} onDragEnd={dragEnd} actions={actions}>
      <Dial at={dragged} bipolar={bipolar} mark={held !== undefined} />
      <text style="caption" w={CELL - 4} align="center" truncate>{text ?? label}</text>
      <TypeIn id={id} label={label} value={value} unit={unit} range={range} w={CELL} h={ROW - DIAL - 4} drag={drag} onDragEnd={dragEnd} onChange={set}>
        {number}
      </TypeIn>
      {held && <Tooltip text="A lane of the track plays this value" side="bottom" />}
    </col>
  );
};

/** The dial at `at` of the travel: the track, the arc to there in ink, the raised grip and its pointer. */
const Dial = ({ at, bipolar, mark = false, size = DIAL }: { at: Live; bipolar: boolean; mark?: boolean; size?: typeof DIAL | typeof SMALL }) => {
  const [scale, middle] = [size / GRID, size / 2];
  const grip = GRIP * scale;
  const angle = at.times((SWEEP * Math.PI) / 180).plus((135 * Math.PI) / 180);
  const stroke = POINTER.stroke * scale;
  // Round dots a point apart along the radius draw the pointer: a line of live ends would build the view again as it turns.
  const dot = (out: number): [Live, Live] => [angle.cos().times(out * scale).plus(middle - stroke / 2), angle.sin().times(out * scale).plus(middle - stroke / 2)];
  const dots = Array.from({ length: POINTER.to - POINTER.from + 1 }, (_, i) => POINTER.from + i);
  return (
    <box w={size} h={size}>
      <box at={[middle - grip, middle - grip]} w={2 * grip} h={2 * grip} radius="full" fill="raised" />
      <shapes at={[0, 0]} w={size} h={size} lines={[{ color: "border", width: ARC.stroke * scale, points: ARCS[size]! }]} />
      <shapes at={[0, 0]} w={size} h={size} lines={[{ color: "ink", width: ARC.stroke * scale, points: ARCS[size]! }]} trim={bipolar ? [at.min(0.5), at.max(0.5)] : [0, at]} />
      {dots.map((out) => <box at={dot(out)} w={stroke} h={stroke} radius="full" fill="ink" />)}
      {mark && <box at={[size - 5, 1]} w={4} h={4} radius="full" fill="text-secondary" />}
    </box>
  );
};
