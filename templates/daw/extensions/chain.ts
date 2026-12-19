import { list, text, tool, type Connection, type Declaration } from "./sdk";

export const chain = tool({
  name: "chain",
  title: "Chain",
  when: "You want a sound through any children, in an order a record names, each one on or off",
  doc: "Plays what it hears through the children `order` names, in that order. A child named in `off` is passed by, and a child `order` does not name does not play. With nothing to play through, it passes what it hears on as it is.",
  state: { order: list(text()), off: list(text()) },
  behaviour: ({ state: { order, off }, children }): Declaration => {
    const connections: Connection[] = [];
    let from: { port: "audio" } | { child: string } = { port: "audio" };
    for (const name of order) {
      const device = children.find((child) => child.name === name);
      if (!device || off.includes(name)) continue;
      connections.push({ from, to: { child: name } });
      if (device.tool === "plugin") connections.push({ from: { notes: "notes" }, to: { child: name, notes: "notes" } });
      from = { child: name };
    }
    connections.push({ from, to: { port: "audio" } });
    return { connections };
  },
});
