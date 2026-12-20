// A menu drawn in the page under its trigger: trigger.js's kind for a menu drawn in the view (t4-tokens P6), the panel and rows
// of a popup menu (t4-tokens "Menu rows"), 220 wide by default, right edges together, 4 below (4 above with `up`, for a trigger at the
// page's foot). One is open at a time per view (`view.menu`);
// a pick, Escape, the trigger again or a press elsewhere in the page closes it (the page calls closeInlineMenu from its
// root's press and inlineMenuKey from its root's keys).
import { v_flex, Popup, Scrollbar } from "gpui-base";
import { trigger } from "./trigger.js";
import { menuRow, MENU_ROW, MENU_W } from "./menu-row.js";
import { menuKeys } from "./list.js";
import { ui, zoom } from "./layout-settings.js";
import { keepPress } from "./button.js";

/**
 * The trigger and, while it's open, its menu. `items`: `{ label, icon?, trail?, disabled?, hint?, pick(cx) }`. Opened by keys,
 * its first row is lit; by the pointer, none until a key or the pointer lights one. `wide`: the trigger has words (`extra`);
 * `text`: the trigger's own words; `maxWidth`: lets the rows size the panel up to this width;
 * `scroll`: the visible row limit and the handle for revealing keyboard choices.
 * @param {any} view @param {any} t @param {string} id
 * @param {{ label: string, icon?: string, text?: string, wide?: boolean, maxWidth?: number, up?: boolean, disabled?: boolean, items: any[], scroll?: { rows: number, handle: import("gpui-base").ScrollHandle } }} o
 * @param {(el: any) => any} [extra] what follows the trigger's icon
 */
export function inlineMenu(view, t, id, { label, icon, text, wide, maxWidth, up = false, disabled, items, scroll }, extra) {
  const open = view.menu?.id === id;
  const overflow = scroll && items.length > scroll.rows ? scroll : null;
  if (open) {
    view.menu.items = items;
    view.menu.scroll = overflow?.handle;
  }
  const button = trigger(view, t, id, { label, icon, text, wide, size: "xs", open, disabled, onOpen: (b) => {
    view.menu = open ? null : { id, at: b ? -1 : 0, items, scroll: overflow?.handle };
    if (!open) overflow?.handle.scroll_to_item(0);
  } }, extra);
  return menuPopup(view, t, id, button, items, open, up, overflow, maxWidth);
}

/** The in-view menu `id` under `trigger`'s right edge (4 below, 4 above with `up`), as inlineMenu draws it: for a split whose
 *  arrow toggles `view.menu` itself. */
export function menuPopup(view, t, id, trigger, items, open, up = false, scroll = null, maxWidth = undefined) {
  return Popup.new(`${id}-popup`, trigger).anchor(up ? "bottom_right" : "top_right").when(open, (el) => {
    const rows = items.map((it, i) => menuRow(view, t, `${id}-item-${i}`, { at: [view.menu, "at", i], label: it.label, icon: it.icon, trail: it.trail,
      disabled: it.disabled, hint: it.hint, pick: (cx) => { view.menu = null; it.pick(cx); cx.notify(); } }));
    const panel = v_flex().id(`${id}-menu`).when(up, (m) => m.mb(4)).when(!up, (m) => m.mt(4)).p(4).rounded(8)
      .bg(t.popover).border_1().border_color(t.border).shadow_lg().text_size(ui(14))
      // A press here isn't a press elsewhere in the page.
      .on_mouse_down("left", keepPress);
    if (maxWidth === undefined) panel.w(MENU_W);
    else panel.max_w(Math.min(maxWidth, Math.max(1, globalThis.window.viewport_size().width / zoom() - 16)));
    if (scroll) {
      const scrollId = `${id}-scroll`;
      panel.child(v_flex().relative().h(scroll.rows * ui(MENU_ROW))
        .child(v_flex().id(scrollId).h_full().pr(8).overflow_y_scroll().track_scroll(scroll.handle).children(rows))
        .child(Scrollbar.vertical(scrollId).mode("always").absolute().inset_0()));
    } else panel.children(rows);
    return el.content(panel);
  });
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
  const at = menu.at;
  menuKeys(menu, items.map((it) => typeof it.label === "string" ? it.label : ""), (at, cx) => {
    const it = items[at];
    if (!it || it.disabled) return;
    view.menu = null;
    it.pick(cx);
  }, { close: () => { view.menu = null; }, disabled: (i) => Boolean(items[i]?.disabled) })(e, cx);
  if (menu.at >= 0 && (menu.at !== at || e.key === "home" || e.key === "end")) menu.scroll?.scroll_to_item(menu.at);
}
