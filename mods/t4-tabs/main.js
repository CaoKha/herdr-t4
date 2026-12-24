import { View, div, image, svg } from "gpui-kit";
import { h_flex } from "gpui-base";
import { checking, spaces, panes, run, openOverlay, focused, notify, theme, window, layout, settings, props, shared, setShared, nextCommand } from "herdr";
import { modStatus, namer, programOf } from "./name.js";
import { ownStatus, subAgents, treeStatus } from "./tree.js";
import { statusMark } from "./status-mark.js";
import { tip, glow, undoLabel } from "./tip.js";
import { detailsFor } from "./details.js";
import { programIcon } from "./program.js";
import { focusPane } from "./zoom.js";
import { registerSpaceArrival } from "./space-arrival.js";
import { stopsInit, stopsEnd, stop, focusRoot, within } from "./focus.js";
import { hang, trigger } from "./trigger.js";
import { agentsOn, lookAgents } from "./known-agents.js";
import { litProp } from "./list.js";
import { sidebarRail, toggleLeft } from "./sidebar.js";
import { navigation, nameOf } from "./navigation.js";
import { KEY, LIVE_MS, closedKey } from "./store.js";
import { rememberNotice, undoNotice } from "./notice.js";
import { pinList, pin, unpin, putBack, repin } from "./pins.js";
import { openMenu } from "./menu.js";
import { panelState, togglePanel, showPage, syncPanel, restorePanel, reviewRepo, layoutNode } from "./panel.js";
import { rememberTerminal } from "./terminal-context.js";
import { stripAt, stripWheel, stripFades } from "./scroll-strip.js";
import { button as drawButton, radiusOf, tint as ghostTint, GROUP_GAP, keepPress } from "./button.js";
import { nameText } from "./measured-text.js";
import { tab } from "./tab.js";
import { ui, zoom, fitBlock } from "./layout-settings.js";
import { openUrl } from "./open-url.js";
import { MENU_W, menuHeight } from "./menu-row.js";

// The tab bar's row, as layouts/herdr-t4.json has it.
const ROW_PX = 40;

const TAB_GAP = 4;
// A tab's name gives way to T3's 144px at most, the active one's to 240px; past that the strip scrolls.
// Unlike T3's, a tab has a floor, so a short name (`Pi`) stays big enough to aim at.
const TAB_FLOOR = 144, TAB_ACTIVE = 240, TAB_MIN = 96;
// A tab around its name: padding, the icon's slot (× covers it hovered, tab.js), the gaps and the end slot its status mark keeps.
const TAB_CHROME = 51;
// A zoomed tab's pane segment around its name: a tab's padding, icon slot and gap, with no ×.
const SEG_CHROME = 32;

// The panes you were in, the one you're in first, for Go to's order (T3's recent threads): kept by the `keys` copy, as it
// always shows, so every way of moving counts. A closed pane leaves it.
const RECENT = 30;
function keepRecent(ps) {
  const here = focused()?.pane, open = new Set(ps.map(p => p.pane)), was = shared(KEY.recent) ?? [];
  const next = [...(here ? [here] : []), ...was.filter(p => p !== here)].filter(p => open.has(p)).slice(0, RECENT);
  if (next.length !== was.length || next.some((p, i) => p !== was[i])) setShared(KEY.recent, next);
}

// The widest a tab may be for `wants` to fill `room`: the shorter keep all they want, the longest share what's left.
function fairCap(wants, room) {
  const sorted = [...wants].sort((a, b) => a - b);
  for (let i = 0; i < sorted.length; i++) {
    const share = room / (sorted.length - i);
    if (sorted[i] > share) return share;
    room -= sorted[i];
  }
  return Infinity;
}

// One navigation for every copy (navigation.js), so what the strip draws and what the keys do can't disagree. The `keys` copy, a
// floating block that draws nothing and always shows, answers every t4-tabs command and lays the window out; the blocks need no
// draw order (check-navigation.cjs).
let brain = null;
const nav = () => brain ??= navigation();
// A file in the person's own app for it, as Herdr opens a path clicked in a terminal.
async function openOutside(space, path) {
  const far = spaces().find(s => s.id === space)?.machine, r = far ? null : await openUrl(path).catch(() => null);
  if (r?.code !== 0) notify({ title: "File not opened", body: far ? `${path} is on another machine.` : path, level: "warning" });
}

// A tab nobody named reads as its lead pane: the agent in it, else the focused one.
const leadOf = (mine) => mine.find(p => p.status != null) ?? mine.find(p => p.focused) ?? mine[0];

// Home's shown tab's pane when it is one mod's pane alone, the surface that can take the whole right side; else null.
function homeLone(home) {
  const tab = spaces().find((s) => s.id === home)?.tabs?.find((x) => x.active)?.id, here = panes().filter((p) => p.tab === tab);
  return tab && here.length === 1 && here[0].mod ? here[0] : null;
}
const homeWhole = (home) => Boolean(homeLone(home));


export default class Tabs extends View {
  /** @type {{ space?: string }} */
  panelPending = null; // Written by panel.js on this block only.

  init(_props, cx) {
    this.pressed = null;
    this.over = null;
    this.tabStrip = {};
    this.nameW = {};
    this.dragKeys = cx.focus_handle();
    const part = props()?.part;
    // What New tab's menu lists here, asked by the copy drawing + before it first opens, so it opens at its height.
    if (part === "end" && !checking()) cx.spawn(() => lookAgents(null));
    if (part !== "measure" && part !== "keys") stopsInit(this, cx);
    // A close may ask first: the dialog covers the strip, and nothing reports the pointer's leaving until it moves, so the
    // strip, which hears the commands too, clears its hover then. Herdr's own wait, so a reload ends it.
    if (!part) cx.spawn(async (cx) => {
      for (;;) {
        if (!(await nextCommand()).startsWith("close-")) continue;
        this.overTab = this.hot = null;
        detailsFor(this, null, cx);
        cx.notify();
      }
    });
    if (part !== "keys") return;
    this.releaseArrival = registerSpaceArrival(nav().arrive = (space) => {
      const source = spaces().find(s => s.active)?.id, pending = this.panelPending;
      this.fitRow(window(), space === shared(KEY.home), Boolean(pending));
      if (space !== source || pending?.space) restorePanel(this, space, source);
    });
    // Only this copy answers: every other copy would open its own dialog.
    cx.spawn(async (cx) => {
      for (;;) {
        const command = await nextCommand();
        // One at a time: a second press finds the first's pane gone.
        if (command === "toggle-sidebar") this.toggleSidebar();
        // The space panel (docs/adr/0017), keyed as VS Code's: a surface opens on it, or puts away the panel showing it; `panel` keeps it as it was.
        // `open-review` only opens it (a chat's Review link).
        else if (command === "review" || command === "open-review") {
          const p = panelState(), sp = spaces().find(s => s.active);
          if (!p.pages.includes("review")) { notify({ title: "Review unavailable", body: "Review is an extra: install extras/mods/review and pulls-review, then run update.sh.", level: "warning" }); continue; }
          if (p.open && p.active === "review") { if (command === "review") togglePanel("review"); continue; }
          const { problem } = await reviewRepo(sp?.id);
          if (spaces().find(s => s.active)?.id !== sp?.id) continue;
          if (!problem) togglePanel("review");
          else notify({ title: "Review unavailable", body: problem, level: "warning" });
        }
        // Any other of the panel's surfaces by its slot's name (`files`, `pulls`, `issues`, a page mod's own).
        else if (panelState().pages.includes(command)) togglePanel(command);
        else if (command === "panel") togglePanel();
        // `open-file:<space>:<absolute path>`: a chat's file link, shown in Files where the layout has it, else in the person's
        // own app for it.
        else if (command.startsWith("open-file:")) {
          const [space, path] = command.slice("open-file:".length).split(":").map(decodeURIComponent);
          if (!path) continue;
          if (panelState().pages.includes("files")) {
            setShared(KEY.openFile, { space, path, n: Date.now() });
            showPage("files");
          } else cx.spawn(() => openOutside(space, path));
        }
        // An agent's menu (t4-menu) and an Agents row's pin.
        else if (command.startsWith("unpin:")) this.unpin(command.slice("unpin:".length), cx);
        else if (command.startsWith("pin:")) pin(command.slice("pin:".length));
        // `repin:<from>:<to>`: the chat, when its agent changes terminal.
        else if (command.startsWith("repin:")) repin(...command.slice("repin:".length).split(":"));
        else if (command === "undo") await undoNotice(cx);
        else await this.navigation.handle(command, cx);
      }
    });
  }

  get navigation() { return nav(); }

  unpin(address, cx) {
    const pins = pinList();
    if (!pins.includes(address)) return;
    unpin([address]);
    rememberNotice("Unpinned", () => { putBack(pins, [address]); }, cx);
  }

  // Each tab's width: its whole name while the room allows, else the longest names give way first.
  tabWidths(shown, want) {
    const room = (this.room ?? 0) - TAB_GAP * (shown.length - 1), active = shown.find(c => c.active);
    let cap = fairCap(shown.map(want), room), held = active && want(active);
    if (active && held > cap) {
      held = Math.min(held, Math.max(cap, TAB_ACTIVE));
      cap = fairCap(shown.filter(c => c !== active).map(want), room - held);
    }
    return new Map(shown.map(c => [c.id, c === active ? held : Math.min(want(c), Math.max(cap, TAB_FLOOR))]));
  }

  // Where the tab strip sits (scroll-strip.js): the tab the keyboard's on, else the active one, in view.
  stripAt(shown, widths) {
    const walked = shown.findIndex(c => within(this, [`tab-${c.id}`, `tab-${c.id}-close`])), i = walked >= 0 ? walked : shown.findIndex(c => c.active);
    // A zoomed tab's panes has no name of its own to wait for.
    return stripAt(this.tabStrip, { widths: shown.map(c => widths.get(c.id)), gap: TAB_GAP, room: this.room ?? 0, focus: i, focusKey: shown[i]?.id ?? "",
      ready: shown.every(c => c.group || this.nameW[`tab-${c.id}`]) });
  }

  // With the sidebar hidden the row holds only its toggle, where the brand bar has it, as T3's collapsed sidebar leaves its trigger.
  // How agents are doing is the sidebar's and Herdr's notice's to show, so the row says none of it.
  sidebarToggle(t) {
    return tip(this, t, "sidebar-toggle", "Show sidebar", stop(this, t, "sidebar-toggle", drawButton(t, "sidebar-toggle", {
      size: "sm", icon: "mods/t4-tabs/icons/panel-left.svg", label: "Show sidebar", hot: this.hot === "sidebar-toggle" })
      .mr(4).on_hover(glow(this, "sidebar-toggle"))
      // It goes when the sidebar shows, before the pointer can report leaving it.
      .on_mouse_down("left", keepPress).on_click(() => { this.hot = null; run("t4-tabs.toggle-sidebar"); }), radiusOf("sm")), { action: "t4-tabs.toggle-sidebar", below: true });
  }

  // Home's row (`home-row` in `work-home`) wears Home's colour so the two are one surface; with the wallpaper as Home it draws the
  // same picture, offset by the row's height and cut to itself, from where Home reports it (KEY.homeShown). Another Home's value,
  // or Home now another mod or split, draws nothing. Sidebar hidden, the toggle floats here and the Undo notice gets a chrome pill.
  homeRow(t, w, windowButtons) {
    const home = shared(KEY.home), shown = shared(KEY.homeShown), lone = homeLone(home);
    const pic = shown?.path && shown.home === home && lone?.mod === "asciicn-wallpaper" ? shown : null;
    const root = layout(), hidden = Boolean(sidebarRail(root)?.hidden), notice = hidden && this.undoNotice(t);
    return focusRoot(this, h_flex().id("home-row").size_full().min_w(0).relative().overflow_hidden()
      .pl(hidden ? toggleLeft(w, root, settings().zoom) : 8).pr(4).gap(4).items_center().bg(t.background)
      .when(Boolean(pic), el => el.child(div().id("home-picture").absolute().right(pic.right).top(pic.top + ROW_PX).w(pic.w).h(pic.h)
        .opacity(pic.opacity).child(image(pic.path).size_full())))
      .when(hidden, el => el.child(this.sidebarToggle(t)))
      .when(Boolean(notice), el => el.child(h_flex().id("home-notice").flex_none().h(28).px(8).items_center().rounded(8).bg(t.chrome).child(notice)))
      .child(div().flex_1())
      // The panel open, its head has the window buttons, as away (`window-end`).
      .when(Boolean(w?.buttons) && !panelState().open, el => el.child(windowButtons())));
  }

  // At Home the bar has nothing to show, so its row folds to the panes' gap, unless the sidebar is hidden (it holds the toggle and the
  // macOS window buttons) or the bar has its own window buttons. Run on layout clicks, so it corrects the row whatever left it so.
  // Home's pane shows in `home-main`, a frame with no header, since a blank one still takes 28px; a Home of one mod's pane is the
  // whole right side, `work-home` (docs/adr/0021). `work-away` keeps its row and frame set for Home, so leaving changes only the branch.
  fitRow(w, atHome, force = false, hidden = null) {
    const root = layout(), row = layoutNode(root, "tabs-row"), work = layoutNode(root, "work-main"), stack = layoutNode(root, "work-view");
    const branch = atHome && homeWhole(shared(KEY.home)) ? "work-home" : "work-away";
    if (stack && (force || stack.active !== branch)) run("layout.select", { stack: "work-view", child: branch });
    const child = atHome ? "home-main" : "main";
    if (work && (force || work.active !== child)) run("layout.select", { stack: "work-main", child });
    if (!row) return;
    const px = atHome && !(hidden ?? sidebarRail(root)?.hidden) && !w?.buttons ? 8 : ROW_PX;
    if (force || row.size?.px !== px) run("layout.resize", { id: "tabs-row", px });
  }

  // ⌘B and both sidebar buttons: the row's height goes in the same layout change as the toggle, so the work area moves once.
  toggleSidebar() {
    const hidden = !sidebarRail(layout())?.hidden, space = spaces().find(s => s.active)?.id;
    run("layout.toggle", { id: "sidebar" });
    this.fitRow(window(), Boolean(space) && space === shared(KEY.home), false, hidden);
  }

  // Another layout's bar shouldn't stay compact because this one was narrow when it went.
  async close() {
    stopsEnd(this);
    if (props()?.part === "measure") setShared(KEY.compact, false);
    // Another layout starts its own memory.
    if (props()?.part === "keys") { this.releaseArrival?.(); brain = null; }
  }

  endDrag() {
    const moved = this.over !== null;
    this.pressed = this.over = null;
    const back = moved ? focused() : null;
    if (back?.pane) run("pane.focus", { pane: back.pane });
    else if (back?.terminal) run("pane.focus", { terminal: back.terminal });
  }

  render(cx) {
    const part = props()?.part;
    // The work column's width, in a strip the bar's controls can't change: measured in the bar, their collapsing would undo itself.
    // on_size_change reports zoomed pixels. Past T3's 768 for the same controls: here they share the row with the tabs.
    if (part === "measure") return div().id("bar-measure").size_full()
      .on_size_change((size) => {
        const next = size.width / zoom() < 1024;
        if (shared(KEY.compact) !== next) setShared(KEY.compact, next);
      });
    const t = theme(), w = window();
    if (part === "keys") {
      const { panes: ps } = this.navigation.advance();
      rememberTerminal(ps);
      const space = syncPanel(this);
      keepRecent(ps);
      this.fitRow(w, Boolean(space) && space === shared(KEY.home));
      return div();
    }
    // As T3's titlebar controls, with the brand bar's chrome hover.
    const button = (id, icon, label, action, key, glyph = undefined) => tip(this, t, id, label, stop(this, t, id,
      drawButton(t, id, { icon, label, size: "sm", surface: "chrome", hot: this.hot === id })
        .on_hover(glow(this, id)).on_mouse_down("left", keepPress).on_click(action)
        .when(Boolean(glyph), el => el.child(glyph)), radiusOf("sm")), { action: key, below: true });
    // The work header's end: Lists' terminal +, then the panel's toggle while no panel head owns it, then the window's buttons.
    // tabs-end-inset keeps the toggle where the open panel's head puts it (t4-tokens "Rules" P3, R1). At Home neither: its row
    // folds (fitRow); ⌥⌘B still opens the panel there.
    const windowButtons = () => h_flex().flex_none().ml(8).items_center()
      .child(button("minimize", w.platform === "windows" ? "mods/t4-tabs/icons/win-min.svg" : undefined, "Minimize", () => run("window.minimize"), undefined, w.platform === "windows" ? undefined : "−"))
      .child(button("maximize", w.platform === "windows" ? `mods/t4-tabs/icons/${w.maximized ? "win-restore" : "win-max"}.svg` : undefined, w.maximized ? "Restore" : "Maximize", () => run("window.maximize"), undefined, w.platform === "windows" ? undefined : "□"))
      .child(button("close-window", w.platform === "windows" ? "mods/t4-tabs/icons/win-close.svg" : "mods/t4-tabs/icons/x.svg", "Close window", () => run("window.close")));
    if (part === "end") {
      const newTabShown = !this.navigation.atHome;
      return focusRoot(this, h_flex().size_full().items_center().justify_end().bg(t.chrome)
        .child(h_flex().id("tabs-end").flex_none().items_center().on_size_change((size) => fitBlock(this, size))
          // One size with the panel toggle beside it ("Rules" R2).
          .when(newTabShown, el => el.child(this.newTabMenu(t)))));
    }
    if (part === "window") {
      const panel = panelState(), toggleShown = !this.navigation.atHome && panel.pages.length > 0 && !panel.open;
      return focusRoot(this, h_flex().size_full().items_center().justify_end().bg(t.chrome)
        .child(h_flex().id("window-end").flex_none().items_center().when(toggleShown, el => el.pl(GROUP_GAP)).on_size_change((size) => fitBlock(this, size))
          // The space panel's toggle, over where it opens: the sidebar's panel-left, mirrored. Only while closed: open, the panel's head has it.
          .when(toggleShown, el => el.child(button("panel-toggle", "mods/t4-tabs/icons/panel-right.svg",
            "Show panel", () => togglePanel(), "t4-tabs.panel")))
          .when(w?.buttons && !panel.open, el => el.child(windowButtons()))));
    }
    if (part === "home") return this.homeRow(t, w, windowButtons);
    const space = spaces().find(p => p.active);
    const root = layout(), sidebar = sidebarRail(root);
    // At Home, none: Home itself tells where this is.
    const { tabs: strip, every, all, panes: ps } = this.navigation.frame();
    // Each agent with its sub-agents (tree.js).
    const under = subAgents(every, all);
    const st = (a) => treeStatus(ownStatus(a.status, a.address, all), under(a.address));
    const tabName = namer({ terminals: all, agents: every });
    // The tab's most urgent agent, ranked as the app ranks tabs.
    const statusOf = (c) => {
      const words = [...every.filter(a => a.tab === c.id).map(st), ...ps.filter(p => p.tab === c.id && p.mod).map(p => modStatus(p))];
      return words.includes("blocked") ? "blocked"
        : words.includes("done") ? "done"
        : words.includes("working") ? "working" : null;
    };
    // The tab in view, zoomed with more than one pane, shows them, a segment each (paneGroup), keeping the tab's status mark.
    const zoomedIn = (tab) => {
      const mine = ps.filter(p => p.tab === tab), z = mine.find(p => p.zoomed);
      return mine.length > 1 && z ? { mine, z } : null;
    };
    /** @type {any[]} Tabs and zoomed tabs' panes. */
    const entries = strip.map(c => {
      const zi = c.active && zoomedIn(c.id);
      return { id: c.id, active: c.active, c, group: zi && { panes: zi.mine, z: zi.z, status: statusOf(c) } };
    });
    const segWant = (p, on) => Math.min(on ? TAB_ACTIVE : TAB_FLOOR, this.nameW[`seg-${p.pane}`] ? Math.ceil(this.nameW[`seg-${p.pane}`]) + SEG_CHROME : TAB_FLOOR);
    const want = (e) => e.group ? e.group.panes.reduce((sum, p) => sum + segWant(p, p === e.group.z), 2 + (e.group.status ? 16 : 0))
      : this.nameW[`tab-${e.id}`] ? Math.max(TAB_MIN, Math.ceil(this.nameW[`tab-${e.id}`]) + TAB_CHROME) : TAB_FLOOR;
    this.room = this.area ?? 0;
    const widths = this.tabWidths(entries, want), at = this.stripAt(entries, widths);
    // A press holds a tab's id: an agent starting or a tab closing can change the bar under it.
    const pressedAt = strip.findIndex(c => c.id === this.pressed);
    const item = (c, i) => {
      const lead = leadOf(ps.filter(p => p.tab === c.id));
      const program = lead && programOf(lead);
      const name = nameOf(c, lead, tabName);
      const status = statusOf(c);
      const glyph = programIcon(program, 12, t.muted) ?? svg("mods/t4-tabs/icons/terminal.svg").size(12).text_color(t.muted);
      // Shared with the panel's tabs (tab.js); the drag, double-click rename and the click that selects are the bar's own.
      // A tab keeps its end slot for its status, so its width doesn't move with it.
      return tab(this, t, `tab-${c.id}`, { mod: "mods/t4-tabs", label: name, icon: glyph, active: c.active, width: widths.get(c.id), mark: status && statusMark("mods/t4-tabs", t, status, 14),
        slot: true, closeLabel: "Close tab", closeAction: c.active ? "t4-tabs.close-tab" : undefined, quiet: this.pressed !== null,
        close: () => run(`t4-tabs.close-tab:${c.id}`), menu: (cx) => openMenu(this, "tab", { id: c.id, space: space.id }, cx), enter: () => run("tab.select", { id: c.id }),
        dragMove: (e, cx) => {
          if (this.pressed === null || this.over === c.id) return;
          if (!strip.some(x => x.id === this.pressed)) return;
          // As T3's tabs: a drag starts 6px from the press, so a click's wobble only selects.
          if (this.over === null && Math.hypot(e.position.x - this.dragFrom.x, e.position.y - this.dragFrom.y) < 6 * settings().zoom) return;
          if (this.over === null) this.dragKeys.focus();
          this.over = c.id;
          cx.notify();
        } }, el => el
        // Dragged as a space is: the source fades, a line shows where it lands. `over` is null until the drag starts.
        .when(pressedAt === i && this.over !== null && this.over !== c.id, el => el.opacity(0.5))
        .when(pressedAt >= 0 && this.over === c.id && pressedAt !== i, el => el.child(
          div().absolute().top(0).bottom(0).w(2).bg(t.accent)
            .when(pressedAt < i, line => line.right(0))
            .when(pressedAt > i, line => line.left(0)),
        ))
        .on_mouse_down("left", (e, cx) => { this.pressed = c.id; this.over = null; this.dragFrom = e.position; if (e.click_count === 2) run("tab.rename", { id: c.id }); cx.notify(); })
        .on_mouse_up("left", (_e, cx) => {
          const from = this.pressed, to = this.over;
          if (from === null) return;
          this.endDrag();
          if (from !== to && strip.some(x => x.id === from) && strip.some(x => x.id === to)) run("tab.move", { id: from, index: space.tabs.findIndex(x => x.id === to) + 1 });
          // Short of a drag it was a click on the pressed tab, wherever the release lands. A tab gone from the bar took its press along.
          else if (strip.some(x => x.id === from)) run("tab.select", { id: from });
          cx.notify();
        }));
    };
    // Old saved rails and a dragged-narrow sidebar can be smaller than the window buttons.
    // Hidden, leave room for the window controls before the sidebar toggle's padded 28px button.
    const lights = w?.platform === "macos" && w.titlebar === "none" && !w.fullscreen && root?.traffic_lights;
    // Hidden, the toggle stands where the brand bar has it (sidebar.js toggleLeft), as T3's stays put shown or hidden.
    const lightsPadding = sidebar?.hidden ? toggleLeft(w, root, settings().zoom)
      : lights ? Math.max(8, (root.traffic_lights[0] + 64) / settings().zoom - (sidebar?.size?.px ?? 0)) : 8;
    const notice = sidebar?.hidden && this.undoNotice(t);
    return focusRoot(this, h_flex().size_full().min_w(0).pl(lightsPadding).pr(4).gap(4).items_center().bg(t.chrome)
      .when(this.over !== null, el => el.track_focus(this.dragKeys).on_key_down((e, cx) => {
        if (e.keystroke !== "escape" || this.over === null) return;
        cx.stop_propagation();
        this.endDrag();
        cx.notify();
      }))
      .on_mouse_up("left", (_e, cx) => { this.endDrag(); cx.notify(); })
      // Herdr reports no release outside the bar, so leaving ends a drag.
      .on_hover((on, cx) => {
        if (on || this.pressed === null) return;
        this.endDrag();
        cx.notify();
      })
      // The wheel only scrolls the strip, either way; a click is what goes to a tab.
      .on_scroll_wheel((e, cx) => {
        stripWheel(this.tabStrip, e);
        cx.notify();
      })
      .when(Boolean(sidebar?.hidden), el => el.child(this.sidebarToggle(t)))
      .when(Boolean(notice), el => el.child(notice))
      // The tabs' row, measured whole.
      .child(h_flex().id("tab-area").flex_1().min_w(0).h_full().items_center().gap(8)
        .on_size_change((size, cx) => { this.area = size.width / settings().zoom; cx.notify(); })
        .child(h_flex().id("tab-scroll").relative().flex_1().min_w(0).h_full().items_center().overflow_hidden()
          .child(h_flex().id("tab-strip").flex_none().h_full().items_center().gap(TAB_GAP).ml(-at)
            .children(entries.map(e => e.group ? this.paneGroup(t, e, widths.get(e.id), { name: tabName })
              : item(e.c, strip.indexOf(e.c)))))
          // A cut end fades out: a tab cut short reads as cut, not as a narrow tab. 16px of the bar's own color in steps, there
          // being no gradient fill for an element.
          .children(stripFades(t.chrome, this.tabStrip)))));
  }

  // Lists' +: what the new tab runs, as Herdr's New menu, under it (t4-menu's "new-tab": Terminal, then each installed agent);
  // t4-tabs.new (its key) is still a terminal at once. The menu is as tall as its rows: the agents this machine last reported.
  newTabMenu(t) {
    const sp = spaces().find(p => p.active), agents = agentsOn(sp?.machine), agentRows = agents ? agents.length : 1, rows = 1 + (sp?.machine == null ? 1 : 0) + agentRows;
    return trigger(this, t, "tab-new", { icon: "mods/t4-tabs/icons/plus.svg", label: "New tab", action: "t4-tabs.new", below: true,
      closed: closedKey("t4-menu"), onOpen: (b) => sp && openOverlay({ mod: "t4-menu", kind: "popup", width: MENU_W, height: menuHeight(rows) + (agents && agents.length === 0 ? 0 : 9),
        ...hang(b, MENU_W, { align: "end" }), props: { tab: "new-tab", target: { space: sp.id }, ...litProp(!b) } }) });
  }

  // A zoomed tab's panes, a segment each with the zoomed one lit: a click moves the zoom there (zoom.js).
  // Dashed: what one tab holds, unlike the tabs beside it. shortcut: it doesn't drag as a tab does; upgrade if that's wanted.
  paneGroup(t, e, width, { name }) {
    const { panes: list, z, status } = e.group;
    const segment = (p) => {
      const on = p.pane === z.pane, id = `seg-${p.pane}`, label = name(p);
      const glyph = programIcon(programOf(p), 12, t.muted) ?? svg("mods/t4-tabs/icons/terminal.svg").size(12).text_color(t.muted);
      return stop(this, t, id, h_flex().id(id).relative().h_full().pl(6).pr(8).gap(2).rounded(6).items_center().min_w(0).flex_shrink(1)
        .max_w(on ? TAB_ACTIVE : TAB_FLOOR).text_size(ui(12)).text_color(on || this.hot === id ? t.foreground : t.muted)
        .when(on, el => el.bg(ghostTint(t, "chrome", true))).when(!on, el => el.hover(s => s.bg(ghostTint(t, "chrome", false)))).on_hover(glow(this, id))
        .role("button").accessibility_label(label)
        .on_mouse_down("left", keepPress).on_click(() => focusPane(p.pane))
        .on_mouse_down("right", (_e, cx) => openMenu(this, "pane", { pane: p.pane, terminal: p.terminal }, cx))
        .child(div().size(16).flex_none().flex().items_center().justify_center().child(glyph))
        .child(nameText(this, id, label).flex_1()), 6);
    };
    return h_flex().id(`group-${e.id}`).w(width).h(ui(24)).flex_none().rounded(6).border(1).border_dashed().border_color(t.border).items_center().overflow_hidden()
      .children(list.map(segment))
      .when(Boolean(status), el => el.child(div().w(16).flex_none().flex().items_center().justify_center().child(statusMark("mods/t4-tabs", t, status, 14))));
  }

  undoNotice(t) {
    const n = shared(KEY.notice);
    if (!n || Date.now() - n.at >= 6000) return null;
    const live = n.live && Date.now() - n.at < LIVE_MS;
    const button = h_flex().id("undo-notice-undo").flex_none().h(24).items_center().font_medium().text_color(t.foreground)
      .when(live, el => stop(this, t, "undo-notice-undo", el.hover(s => s.underline()).on_hover(glow(this, "undo-notice-undo"))
        .role("button").accessibility_label(`Undo: ${n.action} ${n.count} agent${n.count === 1 ? "" : "s"}`).on_click(() => run("t4-tabs.undo")), 4)).child(undoLabel("t4-tabs.undo"));
    return h_flex().id(`undo-notice-${n.gen}`).flex_none().h(24).gap(4).items_center().text_size(ui(11)).text_color(t.dim)
      .opacity(n.shown ? 1 : 0).transition("opacity", { duration: 200, easing: "ease-out" })
      .child(`${n.action}${n.count === 1 ? "" : ` ${n.count}`},`)
      .child(button);
  }
}
