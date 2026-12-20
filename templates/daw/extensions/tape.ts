import { chain } from "./chain";
import { lfo } from "./lfo";
import { text, tool, type Connection, type Declaration } from "./sdk";
import { automation, freeName, laneConnections } from "./track";

const parts = { rec: "recorder", chain, mix: "fader", "send-*": "fader", "lane-*": "lane", "lfo-*": lfo, "notes-*": "timeline", "*": "region" } as const;

export const noteName = (names: readonly string[], wanted: string) =>
  freeName(names, wanted.startsWith("notes-") ? wanted : `notes-${wanted}`) as `notes-${string}`;

export const tape = tool({
  name: "tape",
  title: "Tape",
  when: "You change what an audio track of the song is made of or how it is wired",
  doc: "An audio track's regions and monitored input play through the effects of its `chain` into its fader `mix`, which sets `gain_db`, `pan` and `mute` and shows the level. Each of `automation` moves a number of a child over the song, as a track's does, by a lane or an LFO. Each fader `send-<return>` is how loud it sends into that return of the song, which wires it. Its recorder `rec` keeps the dry input in regions and keyboard notes in `notes-*` clips. `colour` is how the song draws its regions, `title` what it calls the track.",
  state: { colour: text({ default: "teal" }), title: text(), automation },
  children: parts,
  behaviour: ({ state, children }): Declaration<typeof parts> => {
    const sources: Connection<typeof parts>[] = children
      .filter((child) => child.tool === "region" || (child.tool === "recorder" && child.state.channels.length > 0))
      .map((source) => ({ from: { child: source.name }, to: { child: "chain" } }));
    return {
      connections: [
        ...sources,
        ...laneConnections<typeof parts>(state.automation, children),
        { from: { notes: "notes" }, to: { child: "rec", notes: "notes" } },
        { from: { notes: "notes" }, to: { notes: "keyboard" } },
        { from: { child: "chain" }, to: { child: "mix" } },
        { from: { child: "mix" }, to: { port: "audio" } },
      ],
    };
  },
  onTake: ({ update }, take) => {
    update("Record", ({ children }) => {
      const names = children.map((child) => child.name);
      if (take.tool === "timeline") children.push({ name: noteName(names, take.name), tool: "timeline", state: take.state });
      else children.push({ name: freeName(names, take.name), tool: "region", state: take.state });
    });
  },
});

