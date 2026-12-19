// A menu drawn in the page under its trigger: trigger.js's kind for a menu drawn in the view (t4-tokens P6), the panel and rows
// of a popup menu (t4-tokens "Menu rows"), 220 wide, right edges together, 4 below (4 above with `up`, for a trigger at the
// page's foot). One is open at a time per view (`view.menu`);
// a pick, Escape, the trigger again or a press elsewhere in the page closes it (the page calls closeInlineMenu from its
// root's press and inlineMenuKey from its root's keys).
import { v_flex, Popup } from "gpui-base";
import { trigger } from "./trigger.js";
import { menuRow, MENU_W } from "./menu-row.js";
import { menuKeys } from "./list.js";
import { ui } from "./layout-settings.js";
import { keepPress } from "./button.js";

/**
 * The trigger and, while it's open, its menu. `items`: `{ label, icon?, trail?, disabled?, hint?, pick(cx) }`. Opened by keys,
 * its first row is lit; by the pointer, none until a key or the pointer lights one. `wide`: the trigger has words (`extra`);
 * `text`: the trigger's own words.
 * @param {any} view @param {any} t @param {string} id
 * @param {{ label: string, icon?: string, text?: string, wide?: boolean, up?: boolean, disabled?: boolean, items: any[] }} o
 * @param {(el: any) => any} [extra] what follows the trigger's icon
 */
export function inlineMenu(view, t, id, { label, icon, text, wide, up = false, disabled, items }, extra) {
  const open = view.menu?.id === id;
  if (open) view.menu.items = items;
  const button = trigger(view, t, id, { label, icon, text, wide, size: "xs", open, disabled, onOpen: (b) => { view.menu = open ? null : { id, at: b ? -1 : 0, items }; } }, extra);
  return menuPopup(view, t, id, button, items, open, up);
}

/** The in-view menu `id` under `trigger`'s right edge (4 below, 4 above with `up`), as inlineMenu draws it: for a split whose
 *  arrow toggles `view.menu` itself. */
export function menuPopup(view, t, id, trigger, items, open, up = false) {
  return Popup.new(`${id}-popup`, trigger).anchor(up ? "bottom_right" : "top_right").when(open, (el) => el.content(v_flex().id(`${id}-menu`).w(MENU_W).when(up, (m) => m.mb(4)).when(!up, (m) => m.mt(4)).p(4).rounded(8)
    .bg(t.popover).border_1().border_color(t.border).shadow_lg().text_size(ui(14))
    // A press here isn't a press elsewhere in the page.
    .on_mouse_down("left", keepPress)
    .children(items.map((it, i) => menuRow(view, t, `${id}-item-${i}`, { at: [view.menu, "at", i], label: it.label, icon: it.icon, trail: it.trail,
      disabled: it.disabled, hint: it.hint, pick: (cx) => { view.menu = null; it.pick(cx); cx.notify(); } })))));
}

/** Closes the open menu; whether one was. */
export function closeInlineMenu(view) {
  if (!view.menu) return false;
  view.menu = null;
  return true;
}

/** The open menu's keys, for the page root's on_key_down, as every menu's (list.js menuKeys): ↑/↓, Home, End, type-ahead past greyed rows, Enter or Space picks, Escape closes. */
export function inlineMenuKey(view, e, cx) {
  const menu = view.menu;
  if (!menu) return;
  const items = menu.items ?? [];
  menuKeys(menu, items.map((it) => typeof it.label === "string" ? it.label : ""), (at, cx) => {
    const it = items[at];
    if (!it || it.disabled) return;
    view.menu = null;
    it.pick(cx);
  }, { close: () => { view.menu = null; }, disabled: (i) => Boolean(items[i]?.disabled) })(e, cx);
}
