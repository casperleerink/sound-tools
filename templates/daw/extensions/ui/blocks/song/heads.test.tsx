import { expect, test } from "bun:test";
import { act, apply, find, h, press, render, type Self } from "../../../sdk";
import { song } from "../../../song";
import { tapeOf, trackOf } from "../../../song/fake";

type Song = Self<typeof song>;
const songOf = (children: unknown[], order: string[]) => ({ name: "song", state: { order, solo: [], sidechains: [], limit_off: false, sections: [] }, children }) as unknown as Song;
const three = () => songOf([trackOf("t00"), trackOf("t01"), tapeOf("audio-1")], ["t00", "t01", "audio-1"]);

/** Renders the song as it opens: its memory new, as another view ran before. */
function opened(self: Song) {
  const other = (_self: { name: string; children: never[] }) => <box />;
  render(other, { name: "other", children: [] });
  return render(song, self);
}

test("a double click on a head names its track in place: one step, and escape keeps the name", () => {
  const self = three();
  opened(self);
  act("Choose Track 2", "press", { clicks: 2 });
  expect(find("rename-t01")).toMatchObject({ label: "Name of Track 2", value: "Track 2" });
  expect(act("rename-t01", "commit", null)).toEqual([]);
  expect(find("rename-t01")).toBeUndefined();
  act("Choose Track 2", "press", { clicks: 2 });
  const ops = act("rename-t01", "commit", " Bass ");
  expect(ops).toEqual([[["children", 1, "state", "title"], "Bass"]]);
  render(song, apply(self, ops));
  expect(find("Choose Bass")).toMatchObject({ key: "track-t01" });
});

test("a head dragged onto another goes before it", () => {
  const self = three();
  opened(self);
  expect(apply(self, act("track-audio-1", "drag", { dy: -2, over: "track-t00" })).state.order).toEqual(["audio-1", "t00", "t01"]);
  expect(act("track-t00", "drag", { dy: 1, over: "mute-t01" })).toEqual([]);
});

test("a right press opens a track's menu with the key of each; delete asks first", async () => {
  opened(three());
  expect(find("menu-t00-Delete")).toBeUndefined();
  press("track-t00", { right: true });
  expect(JSON.stringify(find("menu-t00-Delete"))).toContain("⌫");
  expect(find("menu-t00-Render to audio track")).toMatchObject({ label: "Render to audio track" });
  // Cancel: the track stays.
  expect(press("menu-t00-Delete")).toEqual([]);
});

test("the master's toggle shows the mixer in place of the panel, and hides it", () => {
  opened(three());
  press("mixer-toggle");
  expect([find("strip-master"), find("close-panel"), find("Hide the mixer")]).toMatchObject([{ key: "strip-master" }, undefined, { value: true }]);
  press("mixer-toggle");
  expect(find("strip-master")).toBeUndefined();
});
