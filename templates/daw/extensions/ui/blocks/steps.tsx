import { h, live } from "../../sdk";
import { lit, EDGE } from "../control";

export type Step = { on: boolean; velocity: number };
const [H, TRAVEL] = [36, 60];
/** How wide a step is. */
export const STEP = 28;

/**
 * A row of steps `ticks` apart: a press turns one on or off, a drag up or down sets how hard it
 * plays, and the step the piece plays is marked green while it plays.
 */
export const StepRow = ({ id, label, steps, ticks = 240, onToggle, onVelocity }: { id: string; label: string; steps: readonly Step[]; ticks?: number; onToggle: (step: number) => void; onVelocity: (step: number, velocity: number) => void }) => {
  const now = live.playhead.over(ticks).floor().mod(steps.length);
  return (
    <row gap={4}>
      {steps.map((step, i) => {
        const key = `${id}-${i}`;
        const velocity = live.drag(key).dy.over(-TRAVEL).plus(step.velocity).clamp(0, 1);
        return (
          <box key={key} label={`${label} step ${i + 1}`} role="gridcell" value={step.on} w={STEP} h={H} radius="sm" fill={step.on ? "ink" : "raised"} hover={lit(step.on ? "on-ink" : "text")} border={i % 4 === 0 ? EDGE : undefined} clip
            onPress={() => onToggle(i)} actions={{ toggle: () => onToggle(i), set: (to) => onVelocity(i, Math.min(Math.max(to, 0), 1)) }}
            drag={{ y: [-(1 - step.velocity) * TRAVEL, step.velocity * TRAVEL], value: true }} onDragEnd={({ dy }) => onVelocity(i, Math.min(Math.max(step.velocity - dy / TRAVEL, 0), 1))}>
            {step.on && <box at={[4, velocity.times(-(H - 8)).plus(H - 6)]} w={STEP - 8} h={2} radius="full" fill="on-ink" />}
            <box at={[0, H - 2]} w={STEP} h={2} fill="sound" opacity={now.eq(i).times(live.playing)} inert />
          </box>
        );
      })}
    </row>
  );
};

/** Rows of steps, such as the drums of a kit: one stop of Tab, the arrow keys move between the steps. */
export const StepGrid = ({ id, label, rows, ticks, onToggle, onVelocity }: { id: string; label: string; rows: readonly { name: string; steps: readonly Step[] }[]; ticks?: number; onToggle: (row: number, step: number) => void; onVelocity: (row: number, step: number, velocity: number) => void }) => (
  <col key={id} label={label} role="grid" group gap={4}>
    {rows.map((row, r) => (
      <row gap={8} align="center">
        <text style="caption" color="text-secondary" w={64} truncate>{row.name}</text>
        <StepRow id={`${id}-${r}`} label={row.name} steps={row.steps} ticks={ticks} onToggle={(step) => onToggle(r, step)} onVelocity={(step, velocity) => onVelocity(r, step, velocity)} />
      </row>
    ))}
  </col>
);
