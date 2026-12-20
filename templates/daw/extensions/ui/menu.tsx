import { h, type Child, type IconName, type Role } from "../sdk";
import { Button, type Variant } from "./button";
import { DISABLED, EDGE, height, lit, type Size } from "./control";

/**
 * A thing to do in a menu: `keys` is its key as the composer presses it, `detail` a quiet line
 * under it, `disabled` why it cannot be done now (said in that line), `line` a line over it.
 * `key` and `label` default to `text`.
 */
export type Item = { text: string; onPress: () => void; key?: string; label?: string; icon?: IconName; keys?: string | null; detail?: string | null; danger?: boolean; checked?: boolean; disabled?: string | null; line?: boolean };
/** Items under a quiet heading; a heading alone says what the groups under it do. */
export type Group = { heading: string; items: readonly Item[] };

/** How far the rows stand inside their float; from a row's edge to an icon, and to words. */
const [PAD, ICON_ROOM, WORDS_ROOM] = [4, 8, 10] as const;

/**
 * What hangs over the page from what opened it, which needs a `key` and a `label`: a surface with
 * a line around it and a shadow under it, its rows `PAD` in. `"press"` opens it on a press, `"menu"`
 * on a right press, the menu key or Shift-F10, at the pointer.
 */
export const Float = ({ open, role, label, w, children }: { open: "press" | "menu"; role: Role; label: string; w: number; children?: Child }) => (
  <col overlay={{ open, side: "bottom", align: "start", gap: 4 }} role={role} group label={label} w={w} maxH={420} scroll="y" pad={PAD} radius="lg" fill="surface" border={EDGE} shadow="float">
    {children}
  </col>
);

/** The line at the top of a list that keeps the items whose name holds what is typed. */
export const Search = ({ id, label, w }: { id: string; label: string; w: number }) => (
  <row h={height("md")} pad={[ICON_ROOM, 0]} gap={4} align="center">
    <icon name="search" size={16} color="text-secondary" />
    <field key={`${id}-search`} label={`Search ${label}`} value="" placeholder="Search" focus style="body" w={w - 2 * PAD - 2 * ICON_ROOM - 20} onCommit={() => {}} />
  </row>
);

/** A row of a menu or a list to pick from: its name, what it says more, and its key, which stay quiet. A chosen option has a check at its end. */
export const Row = ({ id, item, icons, role = "menuitem" }: { id: string; item: Item; icons: boolean; role?: "menuitem" | "option" }) => {
  const off = item.disabled !== undefined && item.disabled !== null;
  const detail = off ? item.disabled : item.detail;
  const ink = item.danger ? "danger" : "text";
  const option = role === "option";
  return (
    <row key={`${id}-${item.key ?? item.text}`} label={item.label ?? item.text} role={role} value={item.checked} w="full" {...(detail ? {} : { h: height("md") })} pad={[ICON_ROOM, detail ? 6 : 0]} gap={4} align="center" radius="md" hover={off ? undefined : lit(ink)} onPress={off ? undefined : item.onPress}>
      {!option && item.checked !== undefined && <box w={16} opacity={item.checked ? 1 : 0}><icon name="check" size={16} color={ink} /></box>}
      {item.icon !== undefined ? <box opacity={off ? DISABLED : 1}><icon name={item.icon} size={16} color={ink} /></box> : icons && <box w={16} />}
      <col grow={1} pad={[2, 0]}>
        <text style="body" color={ink} truncate opacity={off ? DISABLED : 1}>{item.text}</text>
        {detail ? <text style="note" truncate>{detail}</text> : null}
      </col>
      {item.keys && <row pad={[12, 0]}><text style="note">{item.keys}</text></row>}
      {option && item.checked && <icon name="check" size={16} color={ink} />}
    </row>
  );
};

/**
 * The list of a menu, inside the element that opens it (which needs a `key` and a `label`): on a
 * press, or with `"menu"` on a right press, the menu key or Shift-F10, at the pointer. A press on
 * an item closes it. `search` adds a line that keeps the items it names, and the groups that hold one.
 */
export const MenuList = ({ id, label, items, open = "press", w = 220, search = false, notes = [] }: { id: string; label: string; items: readonly (Item | Group)[]; open?: "press" | "menu"; w?: number; search?: boolean; notes?: readonly string[] }) => {
  const all = items.flatMap((each) => ("heading" in each ? each.items : [each]));
  // Words line up when some items have an icon and others none.
  const icons = all.some((item) => item.icon !== undefined);
  const row = (item: Item) => {
    const shown = <Row id={id} item={item} icons={icons} />;
    return item.line ? [<col w="full" pad={[0, PAD]}><box w="full" h={1} fill="border" /></col>, shown] : shown;
  };
  return (
    <Float open={open} role="menu" label={label} w={w}>
      {search && <Search id={id} label={label} w={w} />}
      {items.map((each) => ("heading" in each
        ? (
          <col key={`${id}-group-${each.heading}`} w="full">
            <row h={height("sm")} pad={[WORDS_ROOM, 0]} align="end"><text style="caption">{each.heading}</text></row>
            {each.items.map(row)}
          </col>
        )
        : row(each)))}
      {notes.map((note) => <row pad={[WORDS_ROOM, 6]}><text style="note">{note}</text></row>)}
    </Float>
  );
};

/** A button that opens a list of things to do: quiet, as an icon alone. */
export const Menu = ({ id, label, text, icon = "ellipsis", variant = "ghost", size = "md", tip, keys, w = 200, items }: { id: string; label: string; text?: string; icon?: IconName; variant?: Variant; size?: Size; tip?: string; keys?: string; w?: number; items: readonly (Item | Group)[] }) => (
  <Button id={id} label={label} text={text} icon={text === undefined ? icon : undefined} variant={variant} size={size} tip={tip} keys={keys}>
    <MenuList id={id} label={label} items={items} w={w} />
  </Button>
);
