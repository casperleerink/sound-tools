import { h, type Color } from "../sdk";

const tones = { quiet: "text-secondary", warning: "hot", danger: "danger" } as const satisfies Record<string, Color>;

/** A quiet line that says what happened, such as a file that did not load; it blocks nothing. Its tone is on the dot, never on the words. */
export const Notice = ({ text, tone = "quiet" }: { text: string; tone?: keyof typeof tones }) => (
  <row gap={8} align="center">
    <box w={6} h={6} radius="full" fill={tones[tone]} />
    <text style="note">{text}</text>
  </row>
);
