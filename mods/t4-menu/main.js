// Context menus, one per thing (docs/internals/specs/menus.md): props { tab, target } say which thing, not what it offers.
// Herdr's menu (mod.clone), a tab's and a pane's Close going through t4-tabs, which asks first while a program runs and leaves first, so Herdr's neighbour pick never shows.

import { View } from "gpui-kit";
import { v_flex } from "gpui-base";
import { checking, run, props, openOverlay, closeOverlay, theme, keys, terminals, agents, spaces, panes, machines, layout, setShared } from "herdr";
import { menuKeys, propsLit } from "./list.js";
import { menuRow, menuRule, menuHint } from "./menu-row.js";
import { isSubAgent } from "./name.js";
import { programIcon } from "./program.js";
import { agentsOn, lookAgents } from "./known-agents.js";
import { pinList } from "./pins.js";
import { closedKey } from "./store.js";
import { keyLabel } from "./tip.js";
import { ui } from "./layout-settings.js";
import { git } from "./git.js";
import { placeOf } from "./project.js";
import { CHAT_AGENT, chatInstalled, chatPaneOf, isChatHost, isSubAgentChat, shownPanes, withChats } from "./chat.js";

// A space's checkout: "main" (a repo's own), "linked" (a worktree), or null.
async function checkout(folder, on) {
  const rev = await git(folder, ["rev-parse", "--path-format=absolute", "--show-toplevel", "--git-common-dir"], on);
  const lines = (rev.stdout ?? "").trim().split(/\r?\n/).map((s) => s.trim());
  if (rev.code !== 0 || lines.length !== 2 || !lines[0] || !lines[1]) return null;
  const [top, common] = lines;
  return common === `${top}/.git` ? "main" : "linked";
}

// The nearest live agent with a pane above an address. Reuse the answer for intermediate shells and pane-less agents.
function paneAncestors(byAddress, byAgent) {
  const cache = new Map();
  return (address) => {
    const visited = new Set();
    let parent = byAddress.get(address)?.parent, found = null;
    while (byAddress.get(parent)?.state === "live" && !visited.has(parent)) {
      if (byAgent.has(parent)) { found = byAgent.get(parent); break; }
      if (cache.has(parent)) { found = cache.get(parent); break; }
      visited.add(parent);
      parent = byAddress.get(parent).parent;
    }
    for (const addr of visited) cache.set(addr, found);
    return found;
  };
}

// A chat's agent: its chat pane, not its host's hidden one.
const terminalPane = (address) => shownPanes(panes(), terminals()).find((p) => p.terminal === address);

// New tab goes through t4-tabs, which opens it where the space is now.
// The key acts on the space in view alone, so it shows only there.
const startTab = (sp) => run(`t4-tabs.new:${sp.id}`);
const newTabKey = (sp) => sp?.active ? shortcut("t4-tabs.new") : "";

// A top-level agent between turns, in the agent's menu and its pane's, so they're there with the sidebar hidden too. Continue
// on: a Claude Code one, to each other machine whose core answers (t4-tabs continue.js). Continue as chat (once the layout
// floats t4-chat's commands block, else herdr-chat's new-chat, which takes the command) and back as terminal (the chat's own pane does it): on this computer,
// where chats run; a chat hands an agent with a parent, even an ended one, to a dialog instead of its pane. A sub-agent
// started as a t4-chat opens as one, working or not, while it runs here.
function continueItems(address) {
  const all = terminals(), every = withChats(agents(), panes(), spaces(), null);
  const byAddress = new Map(all.map((k) => [k.address, k])), byAgent = new Map(every.map((x) => [x.address, x]));
  const a = byAgent.get(address), k = byAddress.get(address);
  if (isSubAgentChat(k)) return k.state === "live" && !address.includes("/") && !chatPaneOf(address, panes(), all) ? [["Open as chat", "open-chat", { address }]] : [];
  if (!a || a.status === "working" || a.status === "blocked" || paneAncestors(byAddress, byAgent)(address)) return [];
  const here = spaces().find((s) => s.id === a.space)?.machine ?? null;
  const local = !here && !k?.parent;
  // A t4-chat's own pane takes the command, else herdr-chat's.
  const t4 = k?.labels?.["t4-chat.chat"];
  if (isChatHost(k)) return local && chatPaneOf(address, panes(), all) ? [["Continue as terminal", "terminal", { command: t4 ? `t4-chat.to-terminal:${t4}` : `chat.to-terminal:${k.labels["herdr-chat.chat"]}` }]] : [];
  const there = a.app !== "claude-code" ? [] : machines().filter((m) => m.layout === "ready" && m.name !== here)
    .map((m) => [`Continue on ${m.name ?? "this computer"}`, "continue", { address, machine: m.name ?? "" }]);
  // A chat can take over any of its agents' terminal UIs but Devin's: t4-chat's, else herdr-chat's.
  const agent = [a.app, a.program?.key].map((key) => CHAT_AGENT[key]).find((x) => x && x !== "devin");
  const doc = layout(), command = !local || !agent ? null
    : chatInstalled(doc) ? `t4-chat.continue:${agent}:${address}` : chatInstalled(doc, "new-chat") ? `new-chat.continue:${address}` : null;
  return [...there, ...(command ? [["Continue as chat", "chat", { address, command }]] : [])];
}

// An agent's menu, wherever it's right-clicked (an Agents row, a pane's sub-agent list): what it can do now, as T3's thread actions.
function agentItems(address) {
  const all = terminals(), every = withChats(agents(), panes(), spaces(), null);
  const byAddress = new Map(all.map((k) => [k.address, k])), byAgent = new Map(every.map((a) => [a.address, a]));
  const k = byAddress.get(address), a = byAgent.get(address), above = paneAncestors(byAddress, byAgent);
  if (!k) return [];
  const pane = terminalPane(address);
  const parent = k.parent && byAddress.get(k.parent);
  const head = a && above(address);
  // Rename names the tab: aligned with name.js's top-level check, hidden while Pi's session names the agent.
  const tabLeads = a ? every.filter((x) => x.tab === a.tab && !isSubAgent(x.address, byAddress)).length : 0;
  const rename = a && !isSubAgent(address, byAddress) && !(a.program?.key === "pi" && k.labels?.["pi.session"]);
  const pinned = pinList().includes(address);
  return grouped(
    continueItems(address),
    // Pinning a t4-chat comes later.
    a && !head && !a.chat ? [[pinned ? "Unpin" : "Pin", `t4-tabs.${pinned ? "unpin" : "pin"}:${address}`, {}]] : [],
    [
      ...(rename ? [[tabLeads >= 2 ? "Rename tab" : "Rename", "tab.rename", { id: a.tab }]] : []),
      ["Copy address", "copy", { text: address }],
      ...(parent ? [[`Send back to ${parent.name || parent.address}`, "terminal.park", { terminal: address }]] : []),
    ],
    pane ? [["Close pane", "pane.close", { pane: pane.pane }]] : [],
  );
}

// Groups in T3's order (where to, state, names and copies, worktrees, ending), a rule between two that show. An item is
// [label, command, args, hint, group]; a hint of "" shows none.
const grouped = (...groups) => groups.flatMap((g, n) => g.map((it) => [it[0], it[1], it[2], it[3], n]));

// An intent includes the arguments and the displayed verb: e.g. Pin and Unpin are not interchangeable.
const itemId = (it) => JSON.stringify(it.slice(0, 3));

function items(p, git, agents = null) {
  p = p ?? {};
  const tg = p.target ?? {};
  switch (p.tab) {
    case "pane": {
      // A kept sub-agent can go back under its parent, still running.
      const all = terminals();
      const term = all.find((t) => t.address === tg.terminal);
      const parent = term?.parent && all.find((t) => t.address === term.parent);
      // Once they go to the program, Shift+right-click still opens this menu.
      const toProgram = term?.labels?.["herdr.right-click"] === "program";
      // A terminal shown outside a tab (a layout terminal block, a window) has
      // no pane to split, zoom or close: its pane is the block's id.
      const tabbed = shownPanes(panes(), all).find((pane) => pane.pane === tg.pane && (!tg.terminal || pane.terminal === tg.terminal));
      return grouped(
        tabbed
          ? [
              ...(term ? continueItems(term.address) : []),
              ["Split right", "pane.split", { direction: "right", pane: tg.pane }],
              ["Split down", "pane.split", { direction: "down", pane: tg.pane }],
              [tabbed.zoomed ? "Unzoom pane" : "Zoom pane", "pane.zoom", { pane: tg.pane }],
            ]
          : [],
        [
          ...(term ? [["Copy address", "copy", { text: term.address }]] : []),
          ...(term && !tabbed?.chat
            ? [
                toProgram
                  ? ["Use Herdr right-click menu", "terminal.right_click", { terminal: term.address, to: "menu" }]
                  : ["Send right-clicks to pane", "terminal.right_click", { terminal: term.address, to: "program" }],
              ]
            : []),
          ...(parent ? [[`Send back to ${parent.name || parent.address}`, "terminal.park", { terminal: term.address }]] : []),
        ],
        tabbed ? [["Close pane", "pane.close", { pane: tg.pane }]] : [],
      );
    }
    case "tab": {
      // With no space named, the one in view.
      const all = spaces();
      if (!all.some((s) => (!tg.space || s.id === tg.space) && s.tabs?.some((tab) => tab.id === tg.id))) return [];
      const sp = all.find((s) => (tg.space ? s.id === tg.space : s.active));
      return grouped(
        [["New tab", "tab.new", { space: tg.space }, newTabKey(sp)]],
        [["Rename", "tab.rename", { id: tg.id }]],
        [["Close", "tab.close", { id: tg.id }]],
      );
    }
    case "agent":
      return agentItems(tg.address);
    // New tab's menu (the tab bar's +): a terminal, then each agent installed where the space is, started there (t4-tabs).
    case "new-tab": {
      const sp = spaces().find((s) => s.id === tg.space);
      if (!sp) return [];
      return grouped([["Terminal", "tab.new", { space: sp.id }, newTabKey(sp)]],
        agents ? agents.map((a) => [a.name, "new-agent", { space: sp.id, program: a }]) : [["Checking installed agents…", "none", { disabled: true }]]);
    }
    case "space": {
      const s = spaces().find((s) => s.id === tg.id);
      if (!s) return [];
      const folder = placeOf(s, panes());
      return grouped(
        [["New tab", "tab.new", { space: tg.id }, newTabKey(s)]],
        [["Rename", "space.rename", { id: tg.id }], ...(folder ? [["Copy path", "copy", { text: folder }]] : [])],
        git ? [["New worktree", "worktree", { space: tg.id, action: "new" }], ["Open worktree", "worktree", { space: tg.id, action: "open" }]] : [],
        [...(git === "linked" ? [["Remove worktree", "worktree", { space: tg.id, action: "remove" }]] : []), ["Close", "space.close", { id: tg.id }]],
      );
    }
    // A repo's checkout with no space open: the dim row in Spaces, as T3's project folder (New thread, Copy path).
    case "checkout":
      return grouped([["Open", "space.new", { folder: tg.folder, machine: tg.machine ?? "" }]], [["Copy path", "copy", { text: tg.folder }]]);
    // A machine's heading in Spaces: its + and, when its core was rebuilt, its Connect.
    case "machine":
      return grouped([
        ...(tg.connected ? [["New space here", "space.new", { machine: tg.machine ?? "" }]] : []),
        ...(tg.connect ? [["Connect", `t4-spaces.reconnect:${tg.machine}`, {}]] : []),
      ]);
    default:
      return [];
  }
}

// Every icon is this mod's own, Lucide's at the layout's 1.75 (t4-tokens P4; check-menu.cjs reads each). Null: none.
function menuIcon(command, label, args) {
  if (command === "none") return null;
  if (command === "tab.new" && label === "Terminal") return "mods/t4-menu/icons/terminal.svg";
  const name = command === "copy" ? "copy" : command.startsWith("t4-tabs.pin:") ? "pin" : command.startsWith("t4-tabs.unpin:") ? "pin-off"
    : command.endsWith(".close") ? "x" : command.endsWith(".rename") ? "square-pen" : command === "space.new" && args?.folder ? "folder"
    : command.endsWith(".new") ? "plus" : command === "worktree" ? (args?.action === "remove" ? "x" : "git-branch") : command.startsWith("t4-spaces.reconnect:") || command === "continue" ? "server" : command === "chat" || command === "open-chat" ? "message-square"
    : command === "pane.split" ? (args?.direction === "down" ? "panel-bottom" : "panel-right") : command === "pane.zoom" ? "square" : "terminal";
  return `mods/t4-menu/icons/${name}.svg`;
}

// The key bound to a command, for the hint on the right, written as tooltips and New write keys (tip.js keyLabel): ⇧⌘D.
// `bound`: keys(), read once by a caller that asks for each row.
function shortcut(name, args, bound = keys()) {
  // `pane.split:right` binds pane.split with { direction: "right" }.
  const value = args && Object.values(args)[0];
  // A layout's own keys too: New tab's is the herdr-t4 layout's.
  const k = bound.find((b) => (b.section === "global" || b.section?.startsWith("layout:")) && (b.action === name || b.action === `${name}:${value}`));
  return k ? keyLabel(k.keys) : "";
}

// Not a popup (a bar's control): nothing to close. closeOverlay with no id would close the top one, whoever's it is.
const dismiss = () => { const id = props()?.overlay; if (id) closeOverlay(id); };

export default class Menu extends View {
  init(_props, cx) {
    // As T3's, nothing is lit until a key or the pointer gets there.
    const p = props();
    this.at = propsLit();
    this.typed = "";
    this.typedAt = -Infinity;
    this.git = null;
    // New tab's agents where its space is: as last reported at once, then asked again.
    const target = p?.tab === "new-tab" && spaces().find((s) => s.id === p.target?.space);
    this.agents = target ? agentsOn(target.machine) : null;
    if (target && !checking()) cx.spawn(async (cx) => { this.agents = await lookAgents(target.machine); cx.notify(); });
    this.keys = cx.focus_handle();
    this.keys.focus();
    const space = p?.tab === "space" && spaces().find((s) => s.id === p.target?.id);
    const folder = space && placeOf(space, panes());
    if (!checking() && folder)
      cx.spawn(async (cx) => {
        const kind = await checkout(folder, space.machine).catch(() => null);
        if (kind) this.git = { folder, machine: space.machine, kind };
        cx.notify();
      });
  }

  liveItems(p) {
    let git = null;
    if (this.git && p.tab === "space") {
      const space = spaces().find((s) => s.id === p.target?.id);
      if (space && space.machine === this.git.machine && placeOf(space, panes()) === this.git.folder) git = this.git.kind;
    }
    return items(p, git, this.agents);
  }

  // For the control that opened it: a press on it that closed this mustn't reopen it (justClosed in focus.js).
  async close() {
    this.emptied?.cancel();
    setShared(closedKey("t4-menu"), Date.now());
  }

  choose(id, cx) {
    if (id === undefined) return;
    const p = props() ?? {};
    const it = /** @type {any} */ (this.liveItems(p).find((candidate) => itemId(candidate) === id));
    if (!it || it[1] === "none") return;
    dismiss();
    if (it[1] === "worktree") openOverlay({ mod: "worktree", kind: "dialog", ...(it[2].action === "open" ? { width: 560, height: 480 } : { width: 440, height: 260 }), props: it[2] });
    // The item keeps Herdr's command, for its icon, its divider and its key; only where it goes changes.
    else if (it[1] === "tab.close") run(`t4-tabs.close-tab:${it[2].id}`);
    else if (it[1] === "pane.close") run(`t4-tabs.close-pane:${it[2].pane}`);
    else if (it[1] === "copy") cx.write_to_clipboard(it[2].text);
    else if (it[1] === "chat") run(it[2].command);
    else if (it[1] === "open-chat") run(`t4-chat.open:${it[2].address}`);
    else if (it[1] === "terminal") run(it[2].command);
    else if (it[1] === "continue") run(`t4-tabs.continue:${encodeURIComponent(it[2].address)}:${encodeURIComponent(it[2].machine)}`);
    else if (it[1] === "new-agent") run(`t4-tabs.new-agent:${encodeURIComponent(it[2].space)}:${encodeURIComponent(it[2].program.name)}`);
    else if (it[1] === "tab.new") { const sp = spaces().find((s) => it[2].space ? s.id === it[2].space : s.active); if (sp) startTab(sp); }
    else run(it[1], it[2]);
  }

  render(cx) {
    const t = theme(), p = props() ?? {};
    const list = this.liveItems(p), ids = list.map(itemId), bound = keys();
    // Its target went (a tab or space closed under it): nothing left to pick, so it goes, after this frame.
    if (!list.length && cx && !this.emptied) this.emptied = cx.timer.after(0, () => { if (!this.liveItems(props() ?? {}).length) dismiss(); });
    if (this.selected === undefined) this.selected = ids[this.at] ?? null;
    // The common list helpers walk positions in this frame; retain the highlight across frames by intent.
    const view = this;
    const selection = {
      get at() { return ids.indexOf(view.selected); },
      set at(i) { view.selected = ids[i] ?? null; },
      get typed() { return view.typed; },
      set typed(text) { view.typed = text; },
      get typedAt() { return view.typedAt; },
      set typedAt(at) { view.typedAt = at; },
    };
    return v_flex()
      .id("menu")
      .track_focus(this.keys)
      .w_full()
      .min_h(0)
      .p(4)
      .bg(t.popover)
      .text_size(ui(14))
      .on_key_down(menuKeys(selection, list.map((it) => it[0]), (at, cx) => this.choose(ids[at], cx), { disabled: (at) => Boolean(list[at]?.[2]?.disabled) }))
      .children(
        list.map((it, i) =>
          v_flex()
            .when(i > 0 && list[i - 1][4] !== it[4], el => el.child(menuRule(t)))
            .child(menuRow(this, t, `mi-${ids[i]}`, {
              at: [selection, "at", i], label: it[0], disabled: Boolean(it[2]?.disabled),
              icon: it[2]?.program ? programIcon(it[2].program, 16, t.muted) : menuIcon(it[1], it[0], it[2]) || null,
              // Only what deletes something is red, in words, as T3's destructive item: a Close asks first while a program runs.
              color: it[1] === "worktree" && it[2].action === "remove" ? t.ansi1 : null,
              trail: menuHint(t, it[3] ?? shortcut(it[1], it[2], bound)),
              pick: (cx) => this.choose(ids[i], cx),
            })),
        ),
      );
  }
}
