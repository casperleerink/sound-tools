import { h, live, memo, type Offer, type Pointer } from "../../../sdk";
import { colourOf, lanesOf, muted, PALETTE, titleOf } from "../../../song/model";
import { cannotRender } from "../../../song/tracks";
import { chosenTrack, deviceName, HEAD, laneGroups, LOW_ROW, PLANE, RETURNS, ROW, type Page, type Row, type Strip, type Track } from "../../../song/view";
import { Button } from "../../button";
import { Dot } from "../../dot";
import { MenuList, type Item } from "../../menu";
import { Quiet } from "../../quiet";
import { Meter } from "../../meter";
import { TextField } from "../../text-field";
import { Toggle } from "../../toggle";
import { LaneHeads } from "./lanes";
import { InputLevel } from "./takes";
import { lit } from "../../control";

export type HeadsProps = { page: Page };

/** How much of a muted track shows: its colour, its name and its clips. */
export const DIM = 0.4;

/**
 * The column left of the timeline: a head for each track and its lanes, which scroll with it, the
 * row that adds a track, and under them the returns and the master, which stay.
 */
export const Heads = ({ page }: HeadsProps) => {
  const { song, rows, returns, tracks, height } = page;
  const { memory } = song;
  return (
    <col w={HEAD} h="full" border="border" borderSides={[0, 1, 0, 0]}>
      <box key="heads" label="Tracks" grow={1} w="full" plane={{ y: PLANE }}>
        {rows.map((row) => (row.kind === "track" ? <Head page={page} row={row} /> : null))}
        {rows.map((row) => row.kind === "notes" && (
          <row key={`note-head-${row.track.name}`} label={`Notes on ${titleOf(row.track)}`} role="button" place={[0, row.top, HEAD - 1, 1]} align="center" gap={8} pad={[24, 0]} hover={lit("text")}
            border="border" borderSides={[0, 0, 1, 0]} onPress={() => page.edits.tracks.openPanel(row.track.name)}>
            <icon name="piano" size={16} color={colourOf(row.track)} />
            <text style="caption" color="text-secondary">Notes</text>
          </row>
        ))}
        {laneGroups(rows).map((lanes) => <LaneHeads page={page} rows={lanes} />)}
        {tracks.length > 0 && (
          <row place={[0, height, HEAD - 1, 1]} pad={[4, 0]} align="center">
            <Button id="add-track" label="Add track" text="Add track" icon="plus" variant="ghost" size="sm" onPress={() => page.edits.tracks.add("instrument")} />
            <Button id="add-track-kind" label="Add a track of a kind" icon="chevron-down" variant="ghost" size="sm" tip="Add an instrument, audio or return track">
              <MenuList id="add-track-kind" label="Add a track of a kind" items={kinds(page)} w={240} />
            </Button>
          </row>
        )}
      </box>
      {returns.length > 0 && (
        <col w="full" border="border" borderSides={[1, 0, 0, 0]}>
          <row w="full" h={LOW_ROW} pad={8} gap={4} align="center">
            <row key="returns-header" label={memory.returnsOpen ? "Fold the returns" : "Show the returns"} role="button" grow={1} h={LOW_ROW - 8} pad={[4, 0]} gap={4} align="center" radius="sm" hover={lit("text")} onPress={() => (memory.returnsOpen = !memory.returnsOpen)}>
              <icon name={memory.returnsOpen ? "chevron-down" : "chevron-right"} size={12} color="text-muted" />
              <text style="caption" color="text">Returns</text>
              <text style="caption" color="text-muted">{returns.length}</text>
            </row>
            <Button id="add-return" label="Add a return" icon="plus" variant="ghost" size="sm" tip="Add a return" onPress={() => page.edits.tracks.add("return")} />
          </row>
          {memory.returnsOpen && (
            <col key="returns-list" label="Returns" w="full" maxH={RETURNS * LOW_ROW} scroll="y">
              {returns.map((each) => <Low page={page} each={each} />)}
            </col>
          )}
        </col>
      )}
      <MasterRow page={page} />
    </col>
  );
};

/** The tracks the chevron of "Add track" offers: its instrument is picked on the track, in its panel. */
const kinds = (page: Page): Item[] => [
  { text: "Instrument track", icon: "piano", onPress: () => page.edits.tracks.add("instrument") },
  { text: "Audio track", icon: "audio-lines", onPress: () => page.edits.tracks.add("audio") },
  { text: "Return track", icon: "send", onPress: () => page.edits.tracks.add("return") },
];

function kindOf(each: Track, catalog: readonly Offer[]): string {
  if (each.tool === "tape") return "";
  const synth = each.children.find((child) => child.name === "synth");
  return synth ? deviceName(catalog, synth) : "";
}

/** The keyed element under the pointer at the end of a drag, as the track it is in. */
const trackUnder = (page: Page, over: string | undefined) => page.tracks.find((each) => over === `track-${each.name}` || over?.endsWith(`-${each.name}`))?.name;

/** A press on the head of a track or a return shows its panel, a double press names it; a right press is its menu's. */
const pressHead = (page: Page, name: string) => (p: Pointer) => {
  if (p.right) return;
  if (p.clicks === 2) page.song.memory.renaming = name;
  else page.edits.tracks.openPanel(name);
};

/** The menu of a track's or a return's name: rename, its lanes, render it, delete it. */
function trackMenu(page: Page, each: Strip): Item[] {
  const { song } = page;
  const items: Item[] = [{ text: "Rename", icon: "pencil", keys: song.shortcut("rename_track"), onPress: () => (page.song.memory.renaming = each.name) }];
  const locked = song.memory.keyboard === each.name;
  items.push({ text: locked ? "Unlock keyboard" : "Lock keyboard to this track", icon: "keyboard-music", onPress: () => page.edits.tracks.lockKeyboard(each.name) });
  if (each.tool !== "bus") {
    const shown = song.memory.lanes.includes(each.name);
    items.push({ text: shown ? "Hide automation" : "Show automation", icon: "automation", onPress: () => page.edits.lanes.show(each.name, !shown) });
    const keys = each.children.flatMap((child) => (child.tool === "timeline" || child.tool === "region" ? [`${each.name}/${child.name}`] : []));
    items.push(...renders(page, each.name, () => keys, keys.length === 0 ? "The track has no clips" : cannotRender(each)));
  }
  items.push({ text: "Delete", icon: "trash-2", danger: true, keys: song.shortcut("delete_track"), onPress: () => void page.edits.tracks.askToRemove(each.name) });
  return items;
}

/** Render to audio track, with what rings out after the end or without: of the clips `keys` gives of `track`, or why it cannot. */
export const renders = (page: Page, track: string, keys: () => string[], why: string | undefined): Item[] =>
  [true, false].map((tail) => ({
    text: tail ? "Render to audio track" : "Render without the tail",
    detail: tail ? "Reverbs and releases ring out after the end" : "It stops where the clips end",
    icon: "audio-lines",
    ...(why === undefined ? {} : { disabled: why }),
    onPress: () => void page.edits.tracks.render(track, keys(), tail),
  }));

/** The colours a track can have, its own ticked. */
const colours = (page: Page, each: Strip): Item[] =>
  PALETTE.map(({ name, colour }) => ({ text: name, checked: colourOf(each) === colour, onPress: () => page.edits.tracks.colour(each.name, colour) }));

/** A track's name, or the field that renames it in place. */
const Name = ({ page, each, title }: { page: Page; each: Strip; title: string }) =>
  page.song.memory.renaming === each.name ? (
    <TextField id={`rename-${each.name}`} label={`Name of ${title}`} value={title} focus w={120} onCommit={(text) => page.edits.tracks.rename(each.name, text)} />
  ) : (
    <text style="heading" color="text" opacity={muted(each) ? DIM : 1} truncate>{title}</text>
  );

/**
 * A track's head: its colour, which picks another, its name, what plays it, and of its toggles
 * those that are on, all of them while it is pointed at or chosen. A press shows its panel, a
 * double click names it, a right press opens its menu, a drag onto another head puts it there.
 */
const Head = ({ page, row }: { page: Page; row: Row }) => {
  const { song, tracks } = page;
  const { memory } = song;
  const each: Track = row.track;
  const title = titleOf(each);
  const kind = kindOf(each, song.catalog);
  const chosen = chosenTrack(memory) === each.name;
  const rec = each.tool === "tape" ? each.children.find((child) => child.tool === "recorder") : undefined;
  const mic = rec?.tool === "recorder" && rec.state.channels.length > 0;
  const monitoring = mic && rec.facts.monitoring;
  const locked = memory.keyboard === each.name;
  const notes = page.rows.some((row) => row.kind === "notes" && row.track === each);
  const [isMuted, soloed, armed, colour] = [muted(each), song.state.solo.includes(each.name), memory.armed.includes(each.name), colourOf(each)];
  const [lanes, shown, renaming] = [lanesOf(each).length, memory.lanes.includes(each.name), memory.renaming === each.name];
  const keys = [song.shortcut("rename_track"), song.shortcut("delete_track")];
  const order = tracks.map((track) => track.name).join(" ");
  const key = `track-${each.name}`;
  return memo(`head-${each.name}`, [title, kind, chosen, isMuted, soloed, armed, monitoring, locked, notes, colour, row.top, lanes, shown, renaming, order, ...keys, each.children], () => (
    <row key={key} label={`Choose ${title}`} role="tab" value={chosen} hoverGroup place={[0, live.drag(key).dy.plus(row.top), HEAD - 1, 1]} opacity={live.drag(key).active.times(-0.4).plus(1)}
      pad={[8, 0]} gap={8} align="center" fill={chosen ? "raised" : undefined} hover={lit("text")} border="border" borderSides={[0, 0, 1, 0]}
      drag={{ y: true }} onDragEnd={(p) => { const before = trackUnder(page, p.over); if (before) page.edits.tracks.moveBefore(each.name, before); }}
      onPress={pressHead(page, each.name)}>
      <row key={`colour-${each.name}`} label={`Colour of ${title}`} role="button" w={12} h={ROW - 16} align="center" justify="center" radius="sm" hover={lit("text")}>
        <col align="center" gap={4}>
          {monitoring && <icon name="mic" size={12} color="ink" />}
          <box w={4} h={ROW - (monitoring ? 32 : 16)} radius="full" fill={colour} opacity={isMuted ? DIM : 1} />
        </col>
        <MenuList id={`colour-${each.name}`} label={`Colour of ${title}`} items={colours(page, each)} w={180} />
      </row>
      <col grow={1} gap={4}>
        <row h={24} gap={4} align="center">
          <row grow={1} gap={4} align="center"><Name page={page} each={each} title={title} />{(armed || monitoring) && mic && <InputLevel path={`${each.name}/rec`} title={title} />}</row>
          <Quiet shown={locked || chosen}><Toggle id={`keyboard-${each.name}`} label={`Lock keyboard to ${title}`} icon="keyboard-music" on={locked}
            tip={locked ? "Unlock keyboard" : "Lock keyboard to this track"} onToggle={() => page.edits.tracks.lockKeyboard(each.name)} /></Quiet>
          {each.tool === "tape" && <Quiet shown={armed || chosen}><Toggle id={`arm-${each.name}`} label={`Arm ${title}`} on={armed} dot tip="Arm for recording" onToggle={() => page.edits.tracks.arm(each.name)} /></Quiet>}
        </row>
        <row h={24} gap={4} align="center">
          {each.tool === "tape" ? (
            <row key={`notes-${each.name}`} label={`Notes lane of ${title}`} role="switch" value={notes} grow={1} h={24} align="center" radius="md" hover={lit("text")}
              onPress={() => page.edits.tracks.showNotes(each.name, !notes)} actions={{ toggle: () => page.edits.tracks.showNotes(each.name, !notes) }}>
              <icon name={notes ? "chevron-down" : "chevron-right"} size={12} color={notes ? colour : "text-muted"} />
              <text style="caption" color={notes ? "text" : "text-secondary"}>Notes</text>
            </row>
          ) : (
            <row grow={1} align="center"><text style="caption" color="text-muted" opacity={isMuted ? DIM : 1} truncate>{kind}</text></row>
          )}
          <Quiet shown={shown || chosen}><Toggle id={`lanes-${each.name}`} label={`Automation of ${title}`} icon="automation" on={shown} tip={lanes > 0 ? `Automation: ${lanes}` : "Automation"} onToggle={() => page.edits.lanes.show(each.name, !shown)} /></Quiet>
          <Quiet shown={isMuted || chosen}><Toggle id={`mute-${each.name}`} label={`Mute ${title}`} text="M" on={isMuted} tip="Mute" onToggle={() => page.edits.tracks.mute(each.name)} /></Quiet>
          <Quiet shown={soloed || chosen}><Toggle id={`solo-${each.name}`} label={`Solo ${title}`} text="S" on={soloed} tip="Solo" onToggle={() => page.edits.tracks.solo(each.name)} /></Quiet>
        </row>
      </col>
      <Meter id={`meter-head-${each.name}`} label={`Level ${title}`} path={`${each.name}/mix`} w={4} h={ROW - 16} quiet />
      <MenuList id={`menu-${each.name}`} label={`Menu of ${title}`} items={trackMenu(page, each)} open="menu" />
    </row>
  ));
};

/** The row of a return under the heads: a press shows its panel, a double click names it, a right press opens its menu. */
const Low = ({ page, each }: { page: Page; each: Strip }) => {
  const title = titleOf(each);
  const isMuted = muted(each);
  const chosen = chosenTrack(page.song.memory) === each.name;
  return (
    <row key={`track-${each.name}`} label={`Choose ${title}`} role="tab" value={chosen} w={HEAD - 1} h={LOW_ROW} pad={[12, 0]} gap={8} align="center" fill={chosen ? "raised" : undefined} hover={lit("text")}
      onPress={pressHead(page, each.name)}>
      <box opacity={isMuted ? DIM : 1}><Dot color={colourOf(each)} /></box>
      <row grow={1}><Name page={page} each={each} title={title} /></row>
      <Toggle id={`mute-${each.name}`} label={`Mute ${title}`} text="M" on={isMuted} tip="Mute" onToggle={() => page.edits.tracks.mute(each.name)} />
      <MenuList id={`menu-${each.name}`} label={`Menu of ${title}`} items={trackMenu(page, each)} open="menu" />
    </row>
  );
};

/** The master's row: a press shows its panel; the toggle at its end shows the mixer. */
const MasterRow = ({ page }: { page: Page }) => {
  const { memory } = page.song;
  const [chosen, mixer] = [memory.below?.kind === "master", memory.below?.kind === "mixer"];
  return (
    <row key="master" label="Master" role="tab" value={chosen} w={HEAD - 1} h={LOW_ROW} pad={[12, 0]} gap={8} align="center" fill={chosen ? "raised" : undefined} hover={lit("text")} border="border" borderSides={[1, 0, 0, 0]}
      onPress={() => page.edits.tracks.openMaster()}>
      <Dot />
      <row grow={1}><text style="heading" color="text">Master</text></row>
      <Toggle id="mixer-toggle" label={mixer ? "Hide the mixer" : "Show the mixer"} icon="sliders-horizontal" on={mixer} tip={mixer ? "Hide the mixer" : "Show the mixer"} keys={page.song.shortcut("mixer")} onToggle={() => page.edits.tracks.toggleMixer()} />
    </row>
  );
};
