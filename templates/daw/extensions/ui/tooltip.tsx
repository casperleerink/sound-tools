import { h } from "../sdk";
import { EDGE } from "./control";

/** A tip on the element it is in, which needs a `key`: shown while the pointer or the keys are on it, with the key that does the same, quieter. */
export const Tooltip = ({ text, keys, side = "top" }: { text: string; keys?: string | null; side?: "top" | "bottom" }) => (
  <row overlay={{ open: "hover", side, align: "center", gap: 6 }} role="tooltip" pad={[10, 4]} gap={6} align="center" radius="lg" fill="surface" border={EDGE} shadow="float">
    <text style="value">{text}</text>
    {keys && <text style="value" color="text-secondary">{keys}</text>}
  </row>
);
