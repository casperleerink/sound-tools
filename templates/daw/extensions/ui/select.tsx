import { h, type IconName } from "../sdk";
import { iconOf } from "./control";
import { FieldBox, type FieldSize } from "./text-field";
import { Float, Search, Row } from "./menu";
import type { Option } from "./segmented";

/**
 * One option of many, in the box of a field that opens the list of them; `search` adds a line
 * that keeps the options it names. An option's `detail` shows under it, its `icon` before it;
 * with every option's `icon`, `iconOnly` shows the chosen one's icon alone, for a narrow cell that
 * says its name.
 */
export const Select = <T extends string | number>({ id, label, options, value, size = "md", w = 160, menuW = w, search = false, iconOnly = false, onChange }: { id: string; label: string; options: readonly (Option<T> & { detail?: string; icon?: IconName })[]; value: T; size?: FieldSize; w?: number; menuW?: number; search?: boolean; iconOnly?: boolean; onChange: (value: T) => void }) => {
  const chosen = options.find((option) => option.value === value);
  const icons = options.some((option) => option.icon !== undefined);
  return (
    <FieldBox id={id} label={label} role="button" value={chosen?.text ?? ""} size={size} w={w} justify="between">
      {iconOnly && chosen?.icon !== undefined
        ? <icon name={chosen.icon} size={iconOf(size)} color="text" />
        : <row gap={4} align="center" shrink>
          {chosen?.icon !== undefined && <icon name={chosen.icon} size={iconOf(size)} color="text" />}
          <text style="body" truncate>{chosen?.text ?? ""}</text>
        </row>}
      <icon name="chevron-down" size={iconOf(size)} color="text-secondary" />
      <Float open="press" role="listbox" label={label} w={menuW}>
        {search && <Search id={id} label={label} w={menuW} />}
        {options.map((option) => (
          <Row id={id} item={{ text: option.text, key: String(option.value), icon: option.icon, detail: option.detail, checked: option.value === value, onPress: () => onChange(option.value) }} icons={icons} role="option" />
        ))}
      </Float>
    </FieldBox>
  );
};
