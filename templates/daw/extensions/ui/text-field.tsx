import { h, type Child, type Color, type Role, type Space } from "../sdk";
import { EDGE, height } from "./control";

/** A field is `md` or `lg`: never as small as a toolbar's controls. */
export type FieldSize = "md" | "lg";
/** From the edge of a field to its words. */
const ROOM = { md: 10, lg: 14 } as const satisfies Record<FieldSize, Space>;

/** The box of a field: sunk into a well with a line around it. A select's box is one too. */
export const FieldBox = ({ id, label, role, value, size = "md", w, justify, hover, children }: { id?: string; label?: string; role?: Role; value?: string; size?: FieldSize; w: number; justify?: "between"; hover?: Color; children?: Child }) => (
  <row key={id} label={label} role={role} value={value} w={w} h={height(size)} pad={[ROOM[size], 0]} gap={4} align="center" justify={justify} radius="md" fill="well" border={EDGE} hover={hover}>
    {children}
  </row>
);

/**
 * A box to type a name or a number in: Enter or a press elsewhere gives `onCommit` what it says,
 * Escape gives it `null`. With `focus` it takes the keys as it appears, its text chosen: a
 * rename in place shows it on a press and hides it in `onCommit`.
 */
export const TextField = ({ id, label, value, placeholder, focus, w = 160, size = "md", onCommit }: { id: string; label: string; value: string; placeholder?: string; focus?: true; w?: number; size?: FieldSize; onCommit: (text: string | null) => void }) => (
  <FieldBox size={size} w={w}>
    <field key={id} label={label} value={value} placeholder={placeholder} focus={focus} style="body" w={w - 2 * ROOM[size]} onCommit={onCommit} />
  </FieldBox>
);
