import { h, type Space } from "../sdk";
import { EDGE, height, LABEL, lit, wordsOf, type Size } from "./control";

export type Option<T> = { value: T; text: string };

/** How far the choices sit inside the well, and apart; the room of a pill of each size less that, so the words stand where a button's would. */
const INSET = 2;
const ROOM = { sm: 4, md: 8, lg: 12 } as const satisfies Record<Size, Space>;

/** Two to five choices side by side in a well, the chosen one raised: one stop of Tab, the arrow keys choose. */
export const Segmented = <T extends string | number>({ id, label, options, value, size = "sm", onChange }: { id: string; label: string; options: readonly Option<T>[]; value: T; size?: Size; onChange: (value: T) => void }) => (
  <row key={id} label={label} role="radiogroup" group h={height(size)} pad={INSET} gap={INSET} align="center" radius="full" fill="well" border={EDGE}>
    {options.map((option) => {
      const chosen = option.value === value;
      return (
        <row key={`${id}-${option.value}`} label={`${label} ${option.text}`} role="radio" value={chosen} h={height(size) - 2 * INSET} pad={[ROOM[size], 0]} align="center" justify="center" radius="full" fill={chosen ? "raised" : undefined} hover={chosen ? undefined : lit("text")} onPress={() => onChange(option.value)}>
          <row pad={[LABEL, 0]}><text style={wordsOf(size)} color={chosen ? "text" : "text-secondary"}>{option.text}</text></row>
        </row>
      );
    })}
  </row>
);
