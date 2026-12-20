import { h, type Child, type IconName } from "../sdk";
import { Button, type Variant } from "./button";
import { EDGE, type Size } from "./control";

/** A button that opens a few controls of their own beside it; a press outside or Escape closes it. */
export const Popover = ({ id, label, text, icon, title, variant = "secondary", size = "md", children }: { id: string; label: string; text?: string; icon?: IconName; title?: string; variant?: Variant; size?: Size; children?: Child }) => (
  <Button id={id} label={label} text={text} icon={icon} variant={variant} size={size}>
    <col overlay={{ open: "press", side: "bottom", align: "start", gap: 4 }} role="dialog" label={title ?? label} pad={12} gap={12} radius="lg" fill="surface" border={EDGE} shadow="float">
      {title !== undefined && <text style="heading">{title}</text>}
      {children}
    </col>
  </Button>
);
