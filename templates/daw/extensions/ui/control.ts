// What the controls share: their three heights, the words and the room on one, how it lights
// under the pointer, and the line around what is sunk in.
import theme from "../theme.json";
import type { Color, ColorToken, Space, TextStyle } from "../sdk";

/** 24, 32 or 40 points high: `sm` in a toolbar or the head of a card, `md` the usual, `lg` the one thing a page is about. */
export type Size = "sm" | "md" | "lg";

export const height = (size: Size): number => theme.size[size];
/** The words on a control. */
export const wordsOf = (size: Size): TextStyle => (size === "sm" ? "value" : "heading");
/** The icon on a control. */
export const iconOf = (size: Size): number => (size === "sm" ? 14 : 16);
/** From the edge of a pill to an icon, and between an icon and the words. Words keep {@link LABEL} more of their own. */
export const roomOf = (size: Size): { pad: Space; gap: Space } => ({ sm: { pad: 6, gap: 2 }, md: { pad: 10, gap: 4 }, lg: { pad: 14, gap: 6 } } as const)[size];
export const LABEL: Space = 2;

/** What a control lays of its own colour over itself under the pointer. While held, the window shows more of the same. */
export const lit = (ink: ColorToken): Color => `${ink}/${theme.state.hover}`;
/** The line around what is sunk in: a field, the track of a segmented control, a switch that is off. */
export const EDGE: Color = `ink/${theme.edge.rest}`;
/** The line around a field while it takes typing. */
export const TYPING: Color = `ink/${theme.edge.focus}`;
/** How faint a control is that takes no change now. */
export const DISABLED = theme.state.disabled / 100;
