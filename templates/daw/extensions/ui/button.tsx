import { h, type Child, type ColorToken, type IconName } from "../sdk";
import { height, iconOf, LABEL, lit, roomOf, wordsOf, type Size } from "./control";
import { Tooltip } from "./tooltip";

/** `primary` is what the composer most likely wants, one in a group; `secondary` most buttons; `ghost` a quiet one, as in a toolbar; `danger` what cannot be undone. */
export type Variant = "primary" | "secondary" | "ghost" | "danger";

export const looks = {
  primary: { fill: "ink", ink: "on-ink" },
  secondary: { fill: "raised", ink: "text" },
  ghost: { fill: undefined, ink: "text" },
  danger: { fill: undefined, ink: "danger" },
} as const satisfies Record<Variant, { fill: ColorToken | undefined; ink: ColorToken }>;

/**
 * A pill with words, an icon of `ui/icons/`, or both; with an icon alone it is round. `label`
 * says what it does for an agent, `tip` for the composer. `children` go inside, such as what it opens.
 */
export const Button = ({ id, label, text, icon, variant = "secondary", size = "md", w, tip, keys, onPress, children }: { id: string; label: string; text?: string; icon?: IconName; variant?: Variant; size?: Size; w?: number; tip?: string; keys?: string | null; onPress?: () => void; children?: Child }) => {
  const look = looks[variant];
  const round = text === undefined;
  const { pad, gap } = roomOf(size);
  return (
    <row key={id} label={label} role="button" h={height(size)} {...(round ? { w: height(size) } : { w, pad: [pad, 0] as const })} gap={gap} align="center" justify="center" radius="full" fill={look.fill} hover={lit(look.ink)} onPress={onPress}>
      {icon !== undefined && <icon name={icon} size={iconOf(size)} color={look.ink} />}
      {text !== undefined && <row pad={[LABEL, 0]}><text style={wordsOf(size)} color={look.ink} truncate>{text}</text></row>}
      {tip !== undefined && <Tooltip text={tip} keys={keys} />}
      {children}
    </row>
  );
};
