import { h, live, Live, memo, type Color, type Note } from "../../../sdk";
import { lengthAt, lengthOf } from "../../../song/clips";
import { colourOf, muted, titleOf } from "../../../song/model";
import { BAR, barAt, barStarts, tickOfBar } from "../../../song/time";
import { GUTTER, laneGroups, PLANE, ROW, TIME, trackAt, type Page, type Row, type Track } from "../../../song/view";
import { Button } from "../../button";
import { EmptyState } from "../empty-state";
import { DIM } from "../song/heads";
import { LaneTimes } from "../song/lanes";
import { RegionWave, shownLength, tint } from "../song/regions";
import { INSET, Playhead } from "../time";
import { AFTER } from "../../../score/bars";
import { beatAt, chosenPassage, type Passage } from "../../../score/edits";
import { isInstrument, layoutOf, noteAt, notesOf, signatureSteps, headsOf, SIGNS, spelled, staffOf, STEP, stepAt, yOf, type Layout, type Staff as Lines5 } from "../../../score/open";
import { fifthsAtOf, keyAt, fifthsOf, pitchOf, spell, type Sign } from "../../../score/key";
import { CLEFS, type Clef } from "../../../track";
import { MenuList, type Item } from "../../menu";
import { BarMenu, type Score } from "./bar-menu";

/** How much further out than the DAW's tracks the score zooms, so a long piece shows whole: 256 bars of 4/4 in 250 points. */
const ZOOM_OUT = 10;
/** How far apart the two lines of a double bar line are, and how thick the end line is, in points. */
const [DOUBLE, THICK] = [3, 3];

/** The music in time, one line an instrument, with the lines a score has. */
export const Staves = ({ page, score }: { page: Page; score: Score }) => {
  const { song, rows, tracks, height, low } = page;
  const { memory } = song;
  const end = score.end;
  const runs = song.clock.tempo_map.time_signatures;
  const chosen = chosenPassage(song);
  const trackRows = rows.filter((row) => row.kind === "track");
  const barOf = (x: number) => barAt(runs, Math.min(Math.max(x, 0), end - 1)).bar;
  /** The track row at `y`, the nearest one past the first or the last. */
  const rowAt = (y: number) => trackRows.findLast((row) => row.top <= y) ?? trackRows[0];
  /** The staves of an open instrument's row; null when it is closed. */
  const fifthsAt = fifthsAtOf(song.state.keys, runs);
  const openOf = (row: Row) => (isInstrument(row.track) && memory.open.includes(row.track.name) ? layoutOf(row.track, fifthsAt) : null);
  const drag = live.drag(PLANE);
  const [top, bottom] = chosen ? spanOf(chosen, trackRows, openOf) : [0, 0];
  // A drag that starts in the chosen passage moves it; one elsewhere chooses.
  const inside = drag.x.ge(chosen?.from ?? 0).times(drag.x.lt(chosen?.to ?? -1)).times(drag.y.ge(top)).times(drag.y.lt(bottom));
  const isInside = (x: number, y: number) => chosen !== null && x >= chosen.from && x < chosen.to && y >= top && y < bottom;
  /** The nearest beat line to `tick`, or bar line for whole bars. */
  const nearest = (tick: number, whole: boolean) => {
    const { start, end: next } = (whole ? barAt : beatAt)(runs, Math.min(Math.max(tick, 0), end));
    return tick - start < (next - start) / 2 ? start : next;
  };
  const instruments = trackRows.filter((row) => row.track.tool === "track");
  return (
    <col grow={1} h="full">
      <row grow={1} w="full">
        <Clefs page={page} score={score} openOf={openOf} />
        <box key={PLANE} label="Score" grow={1} h="full" plane={{ x: [0, end + AFTER], y: TIME.y, zoom: [TIME.zoom[0] / ZOOM_OUT, TIME.zoom[1]], follow: live.playhead }}
          drag={{ x: true, y: true }}
          onPress={(p) => {
            const row = rows.find((each) => p.y >= each.top && p.y < each.top + each.height);
            const track = row?.kind === "track" ? row.track.name : null;
            if (p.right) return score.edits.chooseForMenu(barOf(p.x), track);
            if (row === undefined || track === null) return;
            const open = openOf(row);
            if (open) {
              const note = noteAt(open, notesOf(row.track), p.x, p.y - row.top);
              if (p.clicks === 2) return note ? score.edits.removeNote(track, note) : score.edits.addNote(track, p.x, pitchOf(stepAt(open, p.y - row.top), fifthsAt(p.x)));
              if (note) return score.edits.chooseNote(track, note, p.shift);
            } else if (p.clicks === 2) return score.edits.toggleOpen(track);
            score.edits.choose(barOf(p.x), p.shift, track);
            // While it plays, a press on the music only chooses: the bars track moves the playhead.
            if (!song.clock.playing) song.clock.jump(tickOfBar(runs, barOf(p.x)));
          }}
          onDragEnd={(p) => {
            const [from, to] = [rowAt(p.y), rowAt(p.y + p.dy)];
            if (!from || !to) return;
            const open = openOf(from);
            if (chosen && isInside(p.x, p.y)) {
              const tracks = instruments.indexOf(to) < 0 || instruments.indexOf(from) < 0 ? 0 : instruments.indexOf(to) - instruments.indexOf(from);
              // In its own open track a drag goes up and down the steps of the staves in the key; to another track, the notes keep their pitches.
              const steps = open && from === to ? stepAt(open, p.y + p.dy - from.top) - stepAt(open, p.y - from.top) : 0;
              const fifths = fifthsAt(chosen.from);
              const pitch = (each: number) => (steps === 0 ? each : pitchOf(spell(each, fifths).step + steps, fifths));
              return score.edits.move(chosen, nearest(chosen.from + p.dx, chosen.whole) - chosen.from, tracks, pitch, p.alt);
            }
            if (open && from === to) {
              const [high, low] = [stepAt(open, Math.min(p.y, p.y + p.dy) - from.top), stepAt(open, Math.max(p.y, p.y + p.dy) - from.top)];
              return score.edits.chooseAcross(p.x, p.x + p.dx, { from: from.track.name, to: from.track.name }, false, { low: pitchOf(low, fifthsAt(p.x)) - 1, high: pitchOf(high, fifthsAt(p.x)) + 1 });
            }
            score.edits.chooseAcross(p.x, p.x + p.dx, { from: from.track.name, to: to.track.name });
          }}
          onDrop={(d) => {
            const row = rows.find((each) => d.y >= each.top && d.y < each.top + each.height);
            score.edits.drop(d.parts, barOf(d.x), row?.kind === "track" ? row.track.name : null);
            if (d.audio.length > 0) page.edits.clips.dropAudio(d.audio, { x: d.x, y: trackAt(rows, tracks, d.y) });
          }}>
          <box place={[0, 0, end, height + 1]} />
          {chosen && <box place={[chosen.from, top, chosen.to - chosen.from, bottom - top]} fill="selected" inert />}
          <box place={[drag.x.min(drag.x.plus(drag.dx)), drag.y.min(drag.y.plus(drag.dy)), drag.dx.abs(), drag.dy.abs()]} fill="selected" opacity={drag.active.times(inside.negate().plus(1))} inert />
          {chosen && <box place={[drag.dx.plus(chosen.from), drag.dy.plus(top), chosen.to - chosen.from, bottom - top]} border="text" radius="sm" opacity={drag.active.times(inside)} inert />}
          {rows.map((row) => (row.kind === "track" ? <Staff page={page} score={score} row={row} end={end} open={openOf(row)} chosen={chosen} /> : null))}
          {laneGroups(rows).map((lanes) => <LaneTimes page={page} rows={lanes} />)}
          {memo("score-lines", [song.clock.tempo_map.time_signatures, song.state.sections, end, height], () => <Lines page={page} end={end} />)}
          <BarMenu page={page} score={score} id="score-menu" />
          <Playhead plane={PLANE} />
        </box>
      </row>
      <box key="score-foot" label="Under the music" w="full" h={low} border="border" borderSides={[1, 0, 0, 0]} />
      {tracks.length === 0 && (
        <box inset={[0, 0, 0, 0]}>
          <EmptyState title="An empty score" text="Add an instrument, or ask the agent for one.">
            <Button id="empty-instrument" label="Add an instrument" text="Instrument" icon="plus" onPress={() => page.edits.tracks.add("instrument")} />
          </EmptyState>
        </box>
      )}
    </col>
  );
};

/** The bar lines down every track: a double line before each section after the first bar, the end line at the end. */
const Lines = ({ page, end }: { page: Page; end: number }) => {
  const { song, height } = page;
  const starts = barStarts(song.clock.tempo_map.time_signatures, end).filter((tick) => tick < end);
  const sections = new Set(song.state.sections.map((section) => starts[section.bar - 1]).filter((tick) => tick !== undefined && tick > 0));
  // Zoomed out, every fourth bar line stays and the others show once bars are 12 points apart.
  const lines = (every: boolean) => starts.filter((tick, index) => !sections.has(tick) && (index % 4 === 0) !== every).flatMap((tick) => [tick, 0, tick, height]);
  const tall = height * ROW;
  const line = (x: number, color: Color, w = 1) => <box at={[x, 0]} w={w} h={tall} fill={color} />;
  return (
    <box>
      <shapes place={[0, 0, end, height]} lines={[{ color: "border-strong", width: 1, points: lines(false) }]} />
      <shapes place={[0, 0, end, height]} opacity={live.plane(PLANE).zoom.ge(12 / BAR)} lines={[{ color: "border-strong", width: 1, points: lines(true) }]} />
      {[...sections].map((tick) => (
        <box place={[tick, 0, 0, height]} inert>{line(-DOUBLE - 1, "text-muted")}{line(0, "text-muted")}</box>
      ))}
      <box place={[end, 0, 0, height]} inert>{line(-THICK - DOUBLE - 1, "text-muted")}{line(-THICK, "text-secondary", THICK)}</box>
    </box>
  );
};

/** Where the chosen passage is down the plane, in rows: its tracks' rows, or on its one open track the steps of its pitches. */
function spanOf(chosen: Passage, rows: readonly Row[], openOf: (row: Row) => Layout | null): [top: number, bottom: number] {
  const shown = rows.filter((row) => chosen.tracks.includes(row.track.name));
  const [first, last] = [shown[0], shown.at(-1)];
  if (!first || !last) return [0, 0];
  const open = shown.length === 1 && chosen.pitches ? openOf(first) : null;
  if (!open || !chosen.pitches) return [first.top, last.top + last.height];
  const { high, low } = chosen.pitches;
  const y = (pitch: number) => yOf(open.staves[staffOf(open.staves.length, open.split, pitch)]!, spell(pitch, open.fifthsAt(chosen.from)).step);
  return [first.top + y(high) - STEP / ROW, first.top + y(low) + STEP / ROW];
}

/**
 * One instrument's line: the line under it, and the notes of all its clips as a score's are, with
 * no clip around them, from its lowest to its highest pitch and at least an octave; or its audio,
 * the sound of each part as it plays. Open, a pitch is `PITCH` points high, a line on each C, and
 * the chosen notes stand out.
 */
const Staff = ({ page, score, row, end, open, chosen }: { page: Page; score: Score; row: Row; end: number; open: Layout | null; chosen: Passage | null }) => {
  const track: Track = row.track;
  const colour = colourOf(track);
  const dim = muted(track) ? DIM : 1;
  const { song } = page;
  const mine = chosen && chosen.tracks.includes(track.name) ? chosen : null;
  return memo(`track-${track.name}`, [track.children, song.clock.tempo_map, colour, dim, row.top, row.height, end, open, mine], () => {
    if (open) return <OpenStaff page={page} score={score} row={row} end={end} open={open} chosen={mine} colour={colour} dim={dim} />;
    const tall = ROW - 2 * INSET;
    const notes = notesOf(track);
    const pitches = notes.map((note) => note.pitch);
    const [lowest, highest] = [Math.min(...pitches), Math.max(...pitches)];
    const range = highest - lowest + 1;
    const shown = Math.max(range, 12);
    const step = (tall - 16) / shown;
    const thick = Math.min(Math.max(step, 2), 3);
    const bottom = tall - 8 - ((shown - range) / 2) * step;
    const rects = notes.flatMap((note) => [note.start, bottom - (note.pitch - lowest + 0.5) * step - thick / 2, note.length, thick]);
    return (
      <box>
        <box place={[0, row.top, end, 1]} border="border" borderSides={[0, 0, 1, 0]} inert />
        {rects.length > 0 && <shapes key={`notes-${track.name}`} place={[0, row.top, end, 1]} inset={[0, INSET, 0, INSET]} units={[end, tall]} opacity={dim} rects={[{ color: colour, rects }]} />}
        {track.children.map((child) => {
          if (child.tool !== "region") return null;
          const path = `${track.name}/${child.name}`;
          const [start, length] = [child.state.start, shownLength(child, lengthAt(song, path))];
          return (
            <box place={[start, row.top, length, 1]} inset={[0, INSET, 0, INSET]} radius="sm" fill={tint(colour, 12)} opacity={dim} clip inert>
              <RegionWave region={child} path={path} x={Live.of(start)} y={Live.of(row.top)} length={length} colour={colour} top={0} />
            </box>
          );
        })}
      </box>
    );
  });
};

/** What a clef is called. */
const CLEF_NAMES: Record<Clef, string> = { treble: "Treble", treble_8vb: "Treble, an octave down", alto: "Alto", tenor: "Tenor", bass: "Bass" };
/** The icon of each sign, at a score's size on these staves: its size and how wide its glyph is, in points. */
const ACCIDENTALS: Record<NonNullable<Sign>, { icon: "sharp" | "flat" | "natural"; size: number; width: number }> = {
  1: { icon: "sharp", size: 5.34 * STEP, width: 1.95 * STEP },
  [-1]: { icon: "flat", size: 7.25 * STEP, width: 1.62 * STEP },
  0: { icon: "natural", size: 5.2 * STEP, width: 1.37 * STEP },
};
/** How wide a note's head is at a score's size, and how thick the bar of its length, in points. */
const [HEAD, LENGTH] = [2.6 * STEP, STEP * 0.5];
/** The points a column of signs before a chord takes at a score's size: the widest sign and a gap. */
const COLUMN = ACCIDENTALS[1].width + 2;
/** How much smaller than a score's a key signature is drawn. */
const SIGNATURE = 0.85;
/**
 * How much smaller than a score's the heads and signs of notes are at a zoom, in points a tick:
 * small zoomed out, larger zoomed in, and slower than the zoom, so zooming in makes them room.
 */
const scaleAt = (zoom: Live) => zoom.times(1.5).plus(0.45).min(0.7);
/** Points of the column of clefs while a track is open: the brace, then the signs. */
const [BRACE, CLEF_W] = [12, 56];
/** Points from one sharp or flat of a key signature to the next. */
const KEY_STEP = 10;
/** A brace from top to bottom of a box: two curves that meet in a point at its middle left. */
const BRACE_POINTS = (() => {
  const curve = (p0: number[], p1: number[], p2: number[], p3: number[]) =>
    Array.from({ length: 17 }, (_, index) => {
      const t = index / 16;
      const at = (axis: number) => (1 - t) ** 3 * p0[axis]! + 3 * (1 - t) ** 2 * t * p1[axis]! + 3 * (1 - t) * t ** 2 * p2[axis]! + t ** 3 * p3[axis]!;
      return [at(0), at(1)];
    });
  const points = [...curve([1, 0], [0.1, 0.04], [0.75, 0.44], [0, 0.5]), ...curve([0, 0.5], [0.75, 0.56], [0.1, 0.96], [1, 1]).slice(1)];
  // Lines are drawn a pair of points at a time.
  return points.slice(1).flatMap((point, index) => [...points[index]!, ...point]);
})();

/**
 * The column left of the music while a track is open: each open track's brace, clefs and the
 * button that closes it, before its notes as a score's are, and still while the music scrolls
 * across. A clef opens the menu of the track's staves.
 */
const Clefs = ({ page, score, openOf }: { page: Page; score: Score; openOf: (row: Row) => Layout | null }) => {
  const { song } = page;
  const opened = page.rows.flatMap((row) => ((open) => (open ? [{ row, open }] : []))(row.kind === "track" ? openOf(row) : null));
  if (opened.length === 0) return <box w={GUTTER} h="full" />;
  const regions = keyRegions(song);
  const width = clefsWidth(page, regions);
  return (
    <box key="score-clefs" label="Clefs" w={width} h="full" plane={{ y: PLANE }}>
      {opened.map(({ row, open }) => <TrackClefs page={page} score={score} row={row} open={open} width={width} regions={regions} />)}
    </box>
  );
};

/** Where each key holds, in ticks, and its sharps (above 0) or flats. */
type KeyRegion = { from: number; to: number; fifths: number };
/** Each key from where it starts, the first from before the piece. */
function keyRegions(song: Page["song"]): KeyRegion[] {
  const runs = song.clock.tempo_map.time_signatures;
  const changes = song.state.keys.filter((each) => each.bar > 1);
  const keys = [{ from: -Infinity, fifths: fifthsOf(keyAt(song.state.keys, 1)) }, ...changes.map((each) => ({ from: tickOfBar(runs, each.bar), fifths: fifthsOf(each.key) }))];
  return keys.map((key, index) => ({ ...key, to: keys[index + 1]?.from ?? Infinity }));
}
/**
 * How wide the column left of the music is: a gutter, or while a track is open its clefs and the
 * key signature with most signs. The bars track leaves as wide a gap, so both are in one time.
 */
export function clefsWidth(page: Page, regions = keyRegions(page.song)) {
  if (!page.rows.some((row) => isInstrument(row.track) && page.song.memory.open.includes(row.track.name))) return GUTTER;
  const most = Math.max(...regions.map((region) => Math.abs(region.fifths)));
  return CLEF_W + (most > 0 ? most * KEY_STEP + 6 : 0);
}

const TrackClefs = ({ page, score, row, open, width, regions }: { page: Page; score: Score; row: Row; open: Layout; width: number; regions: readonly KeyRegion[] }) => {
  const { track } = row;
  const title = titleOf(track);
  const clefs = open.staves.map((staff) => staff.clef);
  const at = (staff: Lines5, step: number) => row.top + yOf(staff, step);
  const [first, second] = open.staves;
  return (
    <box>
      <box place={[0, row.top, 0, 0]}>
        <row key={`close-${track.name}`} label={`Close the notes of ${title}`} role="button" at={[4, 2]} w={20} h={20} align="center" justify="center" radius="sm" hover="fill" onPress={() => (page.song.memory.open = page.song.memory.open.filter((each) => each !== track.name))}>
          <icon name="chevron-up" size={14} color="text-secondary" />
        </row>
      </box>
      {open.staves.map((staff) => (
        <shapes place={[BRACE, at(staff, staff.bottom + 8), width - BRACE, at(staff, staff.bottom) - at(staff, staff.bottom + 8)]} units={[1, 4]} lines={[{ color: "text-muted", width: 1, points: [0, 1, 2, 3, 4].flatMap((line) => [0, line, 1, line]) }]} />
      ))}
      {open.staves.flatMap((staff) =>
        regions.flatMap((region) => {
          // The signature of the key that holds at the left edge of the view.
          const view = live.plane(PLANE);
          const shows = view.left.ge(region.from === -Infinity ? -1e9 : region.from).times(view.left.lt(region.to === Infinity ? 1e12 : region.to));
          const sign = ACCIDENTALS[region.fifths > 0 ? 1 : -1];
          const [size, width] = [sign.size * SIGNATURE, sign.width * SIGNATURE];
          return signatureSteps(staff.clef, region.fifths).map((step, index) => (
            <box place={[CLEF_W + index * KEY_STEP + width / 2, at(staff, staff.bottom + step), 0, 0]} opacity={shows} inert>
              <box at={[-size / 2, -size / 2]}><icon name={sign.icon} size={size} color="text" /></box>
            </box>
          ));
        }),
      )}
      {first && second && <shapes place={[3, at(first, first.bottom + 8), BRACE - 5, at(second, second.bottom) - at(first, first.bottom + 8)]} units={[1, 1]} lines={[{ color: "text-secondary", width: 2, points: BRACE_POINTS }]} />}
      {open.staves.map((staff) => {
        const sign = SIGNS[staff.clef];
        const size = sign.side * STEP;
        const id = `clef-${track.name}-${staff.index}`;
        const choose = (clef: Clef) => score.edits.setStaves(track.name, clefs.map((each, index) => (index === staff.index ? clef : each)));
        const items: Item[] = [
          ...CLEFS.map((clef) => ({ text: CLEF_NAMES[clef], checked: clef === staff.clef, onPress: () => choose(clef) })),
          clefs.length === 1
            ? { text: "Add a staff below", icon: "plus" as const, line: true, onPress: () => score.edits.setStaves(track.name, [staff.clef, "bass"]) }
            : { text: "Remove this staff", icon: "trash-2" as const, line: true, onPress: () => score.edits.setStaves(track.name, clefs.filter((_, index) => index !== staff.index)) },
          ...(clefs.length === 2 ? SPLITS.map((pitch, index) => ({ text: `Top staff from ${nameOf(pitch)}`, checked: pitch === open.split, ...(index === 0 ? { line: true } : {}), onPress: () => score.edits.setStaves(track.name, clefs, pitch) })) : []),
        ];
        const w = CLEF_W - BRACE;
        return (
          <box place={[0, at(staff, staff.bottom + sign.line), 0, 0]}>
            <box key={id} label={`${CLEF_NAMES[staff.clef]} clef of ${title}`} role="button" at={[BRACE, -sign.above * STEP]} w={w} h={(sign.above + sign.below) * STEP} radius="sm" hover="fill">
              <box at={[w / 2 - size / 2, sign.above * STEP - size / 2]} inert><icon name={sign.icon} size={size} color="text" /></box>
              <MenuList id={id} label={`Staves of ${title}`} items={items} open="press" w={240} />
            </box>
          </box>
        );
      })}
    </box>
  );
};

/** Where a second staff can split from: the pitch from which a note goes on the top staff. */
const SPLITS = [55, 57, 60, 62, 64];

/**
 * An open track: its notes on staves, each a head on its line or space in the key at its time and
 * a bar as long as it plays, with the signs a score writes before them and ledger lines past the
 * staff. Heads and signs grow a little as the music zooms in; zoomed out past the room one needs,
 * it fades and the bar stays.
 */
const OpenStaff = ({ page, score, row, end, open, chosen, colour, dim }: { page: Page; score: Score; row: Row; end: number; open: Layout; chosen: Passage | null; colour: Color; dim: number }) => {
  const track = row.track;
  const tall = row.height * ROW;
  const runs = page.song.clock.tempo_map.time_signatures;
  const notes = notesOf(track);
  const zoom = live.plane(PLANE).zoom;
  const scale = scaleAt(zoom);
  /** Whether what needs `needs` points a tick at a score's size has room at its size now. */
  const fits = (needs: number) => zoom.minus(scale.times(needs)).ge(0);
  const picked = (note: Note) => chosen !== null && note.start >= chosen.from && note.start < chosen.to && (!chosen.pitches || (note.pitch >= chosen.pitches.low && note.pitch <= chosen.pitches.high));
  const y = (staff: Lines5, step: number) => yOf(staff, step) * ROW;
  const bars = (each: Note[]) => each.flatMap((note) => ((at) => [note.start, y(at.staff, at.step) - LENGTH / 2, note.length, LENGTH])(spelled(open, note)));
  const lines = open.staves.flatMap((staff) => [0, 2, 4, 6, 8].flatMap((line) => [0, y(staff, staff.bottom + line), end, y(staff, staff.bottom + line)]));
  return (
    <box>
      <box place={[0, row.top, end, row.height]} fill="fill" opacity={0.25} inert />
      <shapes place={[0, row.top, end, row.height]} units={[end, tall]} lines={[{ color: "text-muted", width: 1, points: lines }]} />
      <shapes key={`notes-${track.name}`} place={[0, row.top, end, row.height]} units={[end, tall]} opacity={dim * 0.6} rects={[{ color: colour, rects: bars(notes.filter((note) => !picked(note))) }, { color: "text", rects: bars(notes.filter(picked)) }]} />
      {headsOf(open, notes, (tick) => barAt(runs, tick).bar, { head: HEAD, column: COLUMN }).map(({ note, staff, step, beside, needs, sign }) => {
        const left = beside ? HEAD - 1 : 0;
        const past = step < staff.bottom ? range(staff.bottom - 2, step, -2) : step > staff.bottom + 8 ? range(staff.bottom + 10, step, 2) : [];
        const glyph = sign && ACCIDENTALS[sign.sign];
        return (
          <box place={[note.start, row.top + yOf(staff, step), 0, 0]} inert>
            <box opacity={fits(needs).times(dim)}>
              {past.map((line) => <box at={[scale.times(left - 3), (step - line) * STEP - 0.5]} w={scale.times(HEAD + 6)} h={1} fill="text-muted" />)}
              <box at={[scale.times(left), scale.times(-HEAD / 2)]}><icon name="notehead" size={scale.times(HEAD)} color={picked(note) ? "text" : colour} /></box>
            </box>
            {sign && glyph && (
              <box at={[scale.times(-2 - sign.column * COLUMN - glyph.width / 2 - glyph.size / 2), scale.times(-glyph.size / 2)]} opacity={fits(sign.needs)}><icon name={glyph.icon} size={scale.times(glyph.size)} color="text" /></box>
            )}
          </box>
        );
      })}
      <box place={[0, row.top + row.height, end, 0]} border="border" borderSides={[1, 0, 0, 0]} inert />
    </box>
  );
};

/** From `from` to `to` by `by`, both in. */
const range = (from: number, to: number, by: number) => Array.from({ length: Math.floor((to - from) / by) + 1 }, (_, index) => from + index * by);
/** What a pitch is called: C4 is middle C. */
const nameOf = (pitch: number) => `${["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"][pitch % 12]}${Math.floor(pitch / 12) - 1}`;
