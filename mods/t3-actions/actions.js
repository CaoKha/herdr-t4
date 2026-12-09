// Actions, as T3 Code's run button: the bar's control "▶ Dev | ▾", its menu, and running one.
// The editor and the confirm dialog are main.js's.
import { div, svg } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { theme, run, openOverlay, closeOverlay, props, shared, setShared, home, focused, panes, spaces } from "herdr";
import { tip, glow } from "./tip.js";
import { nameText, measuredTooltip } from "./measured-text.js";
import { stopsInit, stop, focusRoot, onStop, within } from "./focus.js";
import { menuKeys, scrollList, litProp, propsLit } from "./list.js";
import { MENU_ROW, MENU_W, menuRow } from "./menu-row.js";
import { KEY, closedKey } from "./store.js";
import { button, radiusOf, split, tint, keepPress } from "./button.js";
import { opener, popupOpen, hang } from "./trigger.js";
import { ui } from "./layout-settings.js";

export const MOD = "t3-actions";
export const ICONS = ["play", "test", "lint", "configure", "build", "debug"];
export const icon = (name) => svg(`mods/${MOD}/icons/action-${ICONS.includes(name) ? name : "play"}.svg`);

export const MENU_CLOSED = closedKey(MOD, "menu");
export const lit = (view, id, color = theme().dim) => (view.hot === id ? theme().foreground : color);

// { list: [{ id, name, command, icon, place, cwd }], last: id }
export const state = () => shared(KEY.actions) ?? { list: [] };
const primary = ({ list, last }) => list.find(a => a.id === last) ?? list[0];
// The menu: a popup's height is only a maximum, so its list sets its own. menuRest: its padding and Add action.
// The menu as wide as the layout's other menus (t3-menu's, T3's); a longer name is cut short.
const MENU_MAX = 420;
const menuRest = () => 8 + ui(MENU_ROW);
const actionsHeight = (count) => Math.min(MENU_MAX, menuRest() + count * ui(MENU_ROW));
export const editor = (id) => openOverlay({ mod: MOD, kind: "dialog", frame: "none", width: 512, props: { actions: "edit", id } });
// The half of the split under the pointer or the keyboard (T3's group-focus-within), for split()'s `hot`.
const splitHot = (view, main, more) => view.hot === main || within(view, [main]) ? "main" : view.hot === more || within(view, [more]) ? "more" : null;

// Hung 4 under the control, right edges together (its outline 1 past ▾, and 1 under it), as T3's (align end) and the layout's
// other menus from a right-side button: `b` is ▾'s bounds from the press or the demo's synthetic bounds.
export function openBarMenu(b) {
  return openOverlay({ mod: MOD, kind: "popup", ...hang(b, MENU_W, { gap: 5, nudge: 1 }), width: MENU_W,
    height: actionsHeight(state().list.length), props: { actions: "menu", ...litProp(!b) } });
}

function runAction(a) {
  setShared(KEY.actions, { ...state(), last: a.id });
  // A mod pane (a review beside its agent) has no folder: use a terminal's in the same tab, else the space's.
  const f = focused();
  const folder = a.cwd?.startsWith("~") ? home() + a.cwd.slice(1)
    : a.cwd || f?.cwd || panes().find(p => p.tab === f?.tab && p.cwd)?.cwd || spaces().find(s => s.active)?.folder;
  // shortcut: sh -c skips your shell's aliases and functions and needs sh (not plain Windows); `zsh -ic` in the command gets them.
  run("terminal.open", { argv: ["sh", "-c", a.command], name: a.name, place: a.place ?? "tab", ...(folder ? { folder } : {}) });
}

// The bar's control: "▶ Dev | ⌄", shared/button.js's xs split (T3's ProjectScriptsControl in its header), or "Add action"
// before there is one. Outlined, not filled: a fill would read as an active tab.
export function barControl(view, t) {
  // A narrow bar's layout sets it (Herdr T3's bar-measure): the icon alone, the name left to the hover label. Unset, the full control.
  const s = state(), main = primary(s), compact = shared(KEY.compact), menuOn = popupOpen(view, "action-more", MENU_CLOSED);
  // T3's xs outline button: its svg hangs 2px into each side, its label sits 4 on, and with the icon alone it's 24 square. The
  // split's outline (`input`) and, hovered, the bar's 4% (button.js tint), as the split's halves.
  const ends = (el, wide) => wide ? el.pl(5).pr(7).gap(4) : el.justify_center();
  const box = (id) => h_flex().id(id).h(compact ? 24 : ui(24)).flex_none().items_center().rounded(8).border(1).border_color(t.input).text_size(ui(12)).on_mouse_down("left", keepPress);
  if (!main) return measuredTooltip(view, t, "action-add", "Add action", stop(view, t, "action-add", ends(box("action-add"), !compact).when(Boolean(compact), el => el.w(24)).text_color(lit(view, "action-add")).hover(st => st.bg(tint(t, "chrome", false))).on_hover(glow(view, "action-add"))
    // The dialog covers it, before the pointer can report leaving it.
    .role("button").accessibility_label("Add action").on_click((_e, cx) => { view.hot = null; editor(null); cx.notify(); })
    .child(svg("mods/t3-actions/icons/plus.svg").size(14)).when(!compact, el => el.child("Add action")), 8), { shown: !compact, below: true });
  return split(t, { id: "actions", mainId: "action-run", moreId: "action-more", chevron: "mods/t3-actions/icons/chevron-down.svg", surface: "chrome",
    wide: !compact, hot: splitHot(view, "action-run", "action-more"), on: menuOn, label: `Run ${main.name}`, moreLabel: "Actions" },
    run => measuredTooltip(view, t, "action-run", `Run ${main.name}`, stop(view, t, "action-run", run.text_color(lit(view, "action-run")).on_hover(glow(view, "action-run"))
      .on_click(() => runAction(main))
      .child(icon(main.icon).size(14)).when(!compact, el => el.child(nameText(view, "action-run", main.name).max_w(140))), 8), { shown: !compact, below: true }),
    more => stop(view, t, "action-more", opener(view, { id: "action-more", closed: MENU_CLOSED, onOpen: openBarMenu })(
      more.on_hover(glow(view, "action-more"))), 8))
    .text_size(ui(12)).text_color(t.dim).on_mouse_down("left", keepPress);
}

// The menu takes the keyboard, as the shipped menu does. As T3's, nothing is lit until a key or the pointer gets there.
export function initMenu(view, cx) {
  view.at = propsLit();
  view.keys = cx.focus_handle();
  view.keys.focus();
  stopsInit(view, cx, "modal");
}

/** The Actions menu, from the bar's ⌄, as T3's ProjectScriptsControl: its actions, each with its Edit, shown only
 *  while its row is lit or Edit has the keyboard, then Add action, no rule between. */
export function actionsMenu(view) {
  const t = theme(), { list } = state(), done = () => closeOverlay(props().overlay);
  const picks = [...list.map(a => () => runAction(a)), () => editor(null)];
  const labels = [...list.map(a => a.name), "Add action"];
  const row = (id, at, icon, label, trail = null) => menuRow(view, t, id, { at: [view, "at", at], label, icon, trail, pick: () => { done(); picks[at](); } });
  return focusRoot(view, v_flex().id("actions-menu").size_full().min_h(0).p(4).bg(t.popover).text_size(ui(14))
    // On a row's Edit, Enter is Edit's.
    .track_focus(view.keys).on_key_down(menuKeys(view, labels, (at) => { done(); picks[at](); }, { enter: () => !onStop(view) }))
    // Add action stays outside the list, always in view: with it lit, nothing here is.
    .child(scrollList(view, "actions-list", { count: list.length, row: ui(MENU_ROW), height: actionsHeight(list.length) - menuRest(), at: view.at < list.length ? view.at : -1, wheeled: (keep) => { if (keep >= 0) view.at = keep; }, draw: (at) => { const a = list[at]; return row(`action-${a.id}`, at, icon(a.icon).size(16).text_color(t.muted), a.name,
        div().size(24).flex_none().when(view.at === at || onStop(view) === `edit-${a.id}`, el => el.child(tip(view, t, `edit-${a.id}`, `Edit ${a.name}`, stop(view, t, `edit-${a.id}`, button(t, `edit-${a.id}`, { icon: "mods/t3-actions/icons/settings.svg", label: `Edit ${a.name}`, surface: "card", hot: view.hot === `edit-${a.id}` })
          .on_hover(glow(view, `edit-${a.id}`)).on_click((_e, cx) => { cx.stop_propagation(); done(); editor(a.id); }), radiusOf()), { below: true })))); } }))
    .child(row("action-new", list.length, "mods/t3-actions/icons/plus.svg", "Add action")));
}

