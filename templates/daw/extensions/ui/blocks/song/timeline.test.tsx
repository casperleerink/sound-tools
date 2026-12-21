import { expect, test } from "bun:test";
import { act, apply, find, h, press, render, type Self } from "../../../sdk";
import { song } from "../../../song";
import { clipOf, regionOf, tapeOf, trackOf } from "../../../song/fake";
import { BAR, BEAT } from "../../../song/time";

type Song = Self<typeof song>;
const notes = [{ start: 0, length: 480, pitch: 60, velocity: 100 }];
const songOf = (children: unknown[], order: string[] = []) => ({ name: "song", state: { order, solo: [], sidechains: [], limit_off: false, sections: [] }, children }) as unknown as Song;
/** Two tracks, a clip each, and an audio track with a region. */
const two = () => songOf([trackOf("t00", [clipOf("a", 0, BAR, notes)]), trackOf("t01", [clipOf("b", BAR, BAR, notes)]), tapeOf("audio-1", [regionOf("r", 0, 2)])], ["t00", "t01", "audio-1"]);

/** Renders the song as it opens: its memory new, as another view ran before. */
function opened(self: Song) {
  const other = (_self: { name: string; children: never[] }) => <box />;
  render(other, { name: "other", children: [] });
  return render(song, self);
}
/** The value the changes `ops` set at the end of `path`, of the last that does. */
const setAt = (ops: ReturnType<typeof act>, ...path: (string | number)[]) => ops.findLast(([at]) => path.every((step, index) => at.at(index - path.length) === step))?.[1];
test("a clip moves on the snap: sixteenths, then bars, then to the tick with snap off, and off the grid with cmd", () => {
  opened(two());
  expect(setAt(act("clip-t00/a", "drag", { dx: 1000 }), "start")).toBe(960);
  expect(setAt(act("clip-t00/a", "drag", { dx: 1000, cmd: true }), "start")).toBe(1960);
  press(`snap-${BAR}`);
  expect(setAt(act("clip-t00/a", "drag", { dx: 100 }), "start")).toBe(BAR);
  press("snap-0");
  expect(setAt(act("clip-t00/a", "drag", { dx: 1001 }), "start")).toBe(BAR + 1001);
});

test("a double click on a clip opens its notes below; escape puts its track's panel back", () => {
  opened(two());
  act("clip-t01/b", "press", { clicks: 2 });
  expect(find("close-editor")).toBeDefined();
  act("song.back");
  expect([find("close-editor"), find("strip-t01")]).toMatchObject([undefined, { key: "strip-t01" }]);
});

test("a clip's menu opens on a right press, shows the keys, and renames the clip in place", () => {
  const self = two();
  opened(self);
  expect(find("menu-clip-t00/a-Cut")).toBeUndefined();
  press("clip-t00/a", { right: true });
  expect(find("Cut")).toMatchObject({ key: "menu-clip-t00/a-Cut" });
  expect(JSON.stringify(find("menu-clip-t00/a-Copy"))).toContain("⌘C");
  press("menu-clip-t00/a-Rename");
  const ops = act("clip-name-t00/a", "commit", "Verse");
  expect(setAt(ops, "title")).toBe("Verse");
  render(song, apply(self, ops));
  expect(find("Clip Verse")).toMatchObject({ key: "clip-t00/a" });
});

test("an edit of one clip draws its row again and no other", () => {
  const self = two();
  opened(self);
  const [a, b] = [find("clip-t00/a"), find("clip-t01/b")];
  render(song, apply(self, act("clip-t00/a", "drag", { dx: 960 })));
  expect(find("clip-t01/b")).toBe(b);
  expect(find("clip-t00/a")).not.toBe(a);
});

test("the vocal and notes have separate selection and editing on the same track", () => {
  const self = songOf([tapeOf("audio-1", [regionOf("voice", 0, 2), clipOf("notes-chords", 0, BAR, notes)])]);
  opened(self);
  const key = "clip-audio-1/notes-chords";
  press("notes-audio-1");
  expect(find(key)).toBeUndefined();
  expect(find("clip-audio-1/voice")).toBeDefined();
  press("notes-audio-1");
  act("song", "drag", { x: 0, y: 1.2, dx: BEAT, dy: 0.6 });
  expect(find(key)).toMatchObject({ value: true });
  expect(find("clip-audio-1/voice")).toMatchObject({ value: false });
  act(key, "press", { clicks: 2 });
  press("note-0");
  const changed = apply(self, act("song.notes_up"));
  const children = changed.children[0]!.children;
  expect(children.find((item) => item.tool === "timeline")?.state).toMatchObject({ notes: [{ pitch: 61 }] });
  expect(children.find((item) => item.tool === "region")?.state).toMatchObject({ asset: "voice.wav", start: 0 });
});
