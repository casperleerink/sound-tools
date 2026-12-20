import { h, type Child } from "../../sdk";
import { EDGE } from "../control";

/** A surface of its own with a title, such as the devices of a track; `end` sits at the right of the title. */
export const Panel = ({ title, end, children }: { title: string; end?: Child; children?: Child }) => (
  <col pad={16} gap={12} radius="lg" fill="surface" border={EDGE}>
    <row h={24} gap={8} align="center" justify="between">
      <text style="title" color="text">{title}</text>
      {end}
    </row>
    {children}
  </col>
);

/** A part of a page under a quiet heading, with no surface of its own. */
export const Section = ({ title, children }: { title: string; children?: Child }) => (
  <col gap={8} align="start">
    <text style="heading" color="text-secondary">{title}</text>
    {children}
  </col>
);
