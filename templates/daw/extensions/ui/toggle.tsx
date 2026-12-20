import { h, type IconName } from "../sdk";
import { looks } from "./button";
import { height, iconOf, LABEL, lit, roomOf, wordsOf, type Size } from "./control";
import { Tooltip } from "./tooltip";

/**
 * A button that stays pressed while it is on, such as M for mute or Freeze: off it is one of the
 * quiet buttons, `secondary` or `ghost`; on it is ink. Its face is `icon`, else `text`, else
 * `label`; `dot` makes it a round one with a dot, as the arm of a track.
 */
export const Toggle = ({ id, label, text, icon, on, dot = false, variant = "secondary", size = "sm", w, tip, keys, onToggle }: { id: string; label: string; text?: string; icon?: IconName; on: boolean; dot?: boolean; variant?: "secondary" | "ghost"; size?: Size; w?: number; tip?: string; keys?: string | null; onToggle: () => void }) => {
  const face = text ?? label;
  const tall = height(size);
  const width = dot || icon !== undefined || face.length === 1 ? tall : w;
  const look = on ? looks.primary : looks[variant];
  return (
    <row key={id} label={label} role="switch" value={on} h={tall} {...(width === undefined ? { pad: [roomOf(size).pad, 0] as const } : { w: width })} align="center" justify="center" radius="full" fill={look.fill} hover={lit(look.ink)} onPress={onToggle} actions={{ toggle: onToggle }}>
      {dot ? <box w={8} h={8} radius="full" fill={look.ink} /> : icon !== undefined ? <icon name={icon} size={iconOf(size)} color={look.ink} /> : <row pad={[LABEL, 0]}><text style={wordsOf(size)} color={look.ink} truncate>{face}</text></row>}
      {tip !== undefined && <Tooltip text={tip} keys={keys} />}
    </row>
  );
};
