import { h, live, type Live, type Pointer } from "../sdk";
import { Tooltip } from "./tooltip";
import { fitted, liveTravelled, liveValueAt, stepped, travelled, valueAt, type Range } from "./value";

/** The rail; the grip along it and across it; the line across the grip. */
const [RAIL, GRIP, ACROSS, MARK] = [2, 12, 24, 12];

/**
 * A value along a rail `w` points long, for a page rather than a card: drag the grip (with
 * Shift, ten times finer), arrows step it; the sound of `path` follows the drag. The rail is ink
 * up to the value. While a lane plays into it, `held`, it shows that, and a tip says why.
 */
export const Slider = ({ id, path, label, value, w, held, onChange, ...range }: Range & { id: string; path?: string; label: string; value: number; w: number; held?: Live; onChange: (value: number) => void }) => {
  const travel = w - GRIP;
  const at = travelled(value, range);
  const x = at * travel;
  const slid = live.drag(id).dx.plus(x);
  const dragged = held ? liveTravelled(held, range).times(travel) : slid;
  const plays = path === undefined ? {} : { plays: { [path]: liveValueAt(slid.over(travel), range) } };
  const set = (to: number) => onChange(fitted(to, range));
  const rail = (ACROSS - RAIL) / 2;
  return (
    <box w={w} h={ACROSS}>
      <box at={[GRIP / 2, rail]} w={travel} h={RAIL} radius="full" fill="border" />
      <box at={[GRIP / 2, rail]} w={dragged} h={RAIL} radius="full" fill="ink" />
      <row key={id} label={label} role="slider" value={held ?? value} at={[dragged, 0]} w={GRIP} h={ACROSS} align="center" justify="center" radius="full" fill="raised"
        drag={{ x: [-x, travel - x], ...plays }} onDragEnd={({ dx }: Pointer) => onChange(valueAt((x + dx) / travel, range))} actions={{ set, increment: (by) => onChange(stepped(value, by, range)), decrement: (by) => onChange(stepped(value, -by, range)) }}>
        <box w={RAIL} h={MARK} radius="full" fill={held ? "text-secondary" : "ink"} />
        {held && <Tooltip text="A lane of the track plays this value" />}
      </row>
    </box>
  );
};
