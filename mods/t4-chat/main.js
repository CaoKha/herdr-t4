// t4-chat: a chat with an agent, drawn from what its host (packages/chat-host/) sends, and the person's messages and answers sent
// back. The host owns the chat; this pane draws its copy (records.js) and starts the host when none runs.
//
// As a pane (props {chat, agent, cwd, subagent?}): the chat, which also tells the layout what its agent does (place.js); a
// sub-agent's only reaches the host its parent started. As the layout's empty floating block (props {role: "commands"}),
// the commands another mod or a key runs while no chat is open: `t4-chat.new:<agent>[:<space>:<folder>]` (agy, claude, codex,
// devin, omp or pi; space and folder URI-encoded: a tab's + menu) opens a chat in a new tab, there, else in the focused
// terminal's space and folder; `t4-chat.open:<address>` opens a
// sub-agent's chat (the agent menu's Open as chat); and it ends the hosts whose chat pane closed.
import { View, div } from "gpui-kit";
import { v_flex, h_flex, ScrollHandle, TextareaState } from "gpui-base";
import { appHome, checking, closeOverlay, exec, focused, hc, home, knownAgents, nextCommand, notify, openOverlay, panes, props, run, spaces, terminals, theme, watchFolder, window } from "herdr";
import { randomUUID } from "crypto";
import { apply, emptyChat } from "./records.js";
import { connect } from "./link.js";
import { AFTER_HOST, hostProgram, nextStep, outputPath, registry, runsHost, start } from "./host.js";
import { linkTarget } from "./handoff.js";
import { button } from "./button.js";
import { ui } from "./layout-settings.js";
import { closeInlineMenu, inlineMenuKey } from "./inline-menu.js";
import { menuRow, menuRule, MENU_W, menuHeight } from "./menu-row.js";
import { menuKeys } from "./list.js";
import { COLUMN, icon, rows } from "./timeline.js";
import { answerOf, composer, inputAsk, panelAsk, slashMatches } from "./chat-composer.js";
import { chatPanes, chatWord, orphans, readDoc, report } from "./place.js";

/** Herdr's own keys for an agent, where they aren't its program's name. */
const HERDR_KEYS = { agy: ["antigravity", "agy"], claude: ["claude-code", "claude"], omp: ["omp", "oh-my-pi"] };
const AGENTS = { agy: "Antigravity", claude: "Claude Code", codex: "Codex", devin: "Devin", omp: "omp", pi: "Pi" };
// How often the pane looks for its host while it starts.
const POLL = 200;
// How long Continue as terminal and as chat wait for the pane they asked for; how long a terminal UI gets to quit, and its
// shell to be back at its prompt.
const SPLIT_WITHIN = 5000, QUIT_WITHIN = 10000, IDLE_WITHIN = 3000;
// How often the pane tells the layout what its agent does, and looks for itself in the layout document (after a few quick
// tries, slower: the document may never have it, as with no core to ask); how often the commands block looks for hosts
// whose chat closed.
const LOOK = 500;
const SWEEP = 5000;
const MENU_KEYS = ["up", "down", "home", "end", "enter", "escape"];
// Rows drawn at once; QuickJS interrupts a draw that builds too many elements.
const PAGE_ITEMS = 150;
const SLASH_KEYS = ["up", "down", "tab", "enter", "escape"];
const KEYS = [
  { keystroke: "enter", action: "t4chat_send", context: "T4Chat > Input" },
  { keystroke: "alt-enter", action: "t4chat_steer", context: "T4Chat > Input" },
  { keystroke: "escape", action: "t4chat_stop", context: "T4Chat" },
  { keystroke: "escape", action: "t4chat_stop", context: "T4Chat > Input" },
  { keystroke: "enter", action: "t4chat_next", context: "T4ChatAnswer > Input" },
  // While a model or mode menu is open the root is T4ChatMenu: these keys drive it, not the message box.
  ...MENU_KEYS.flatMap((k) => ["T4ChatMenu", "T4ChatMenu > Input"].map((context) => ({ keystroke: k, action: `t4chat_menu_${k}`, context }))),
  // While the box offers commands for the `/` being typed, these keys pick among them.
  ...SLASH_KEYS.map((k) => ({ keystroke: k, action: `t4chat_slash_${k}`, context: "T4ChatSlash > Input" })),
];
// Herdr rebuilds the app's keymap whenever keys.json is written (update.sh writes it on every run), and the rebuild drops
// the bindings mods added, unannounced: Enter would type a newline. Each copy puts them back when it starts and after each
// write: at once, once Herdr has likely rebuilt, and once more in case it was slow. A binding added twice changes nothing,
// but each one stays until the next rebuild, so nothing else rebinds.
const REBIND_AFTER = [0, 300, 1200];
const REWATCH = 5000;

async function keepKeys(cx) {
  let writes = 0;
  const rebind = () => {
    const at = ++writes;
    cx.spawn(async (cx) => {
      for (const ms of REBIND_AFTER) {
        if (ms) await cx.sleep(ms);
        if (at !== writes) return;
        cx.bind_keys(KEYS);
      }
    });
  };
  rebind();
  const dir = appHome().replace(/\/+$/, "");
  // The watch names a home reached through a link by its real path; the folder itself is a batch too big to list.
  const real = (await exec("sh", ["-c", "pwd -P"], { cwd: dir }).catch(() => null))?.stdout.trim() || dir;
  const keys = [`${dir}/keys.json`, `${real}/keys.json`, dir, real];
  let emptyAt = 0;
  for (;;) {
    let changed;
    try {
      changed = await watchFolder(dir);
    } catch {
      await cx.sleep(REWATCH); // refused (too many folders)
      continue;
    }
    if (changed.some((p) => keys.includes(p))) rebind();
    // []: reclaimed to make room. Watch again at once, slower when it keeps happening.
    if (!changed.length) {
      if (Date.now() - emptyAt < 1000) await cx.sleep(REWATCH);
      emptyAt = Date.now();
    }
  }
}

/** A chat with `agent` in a new tab of space `at.space`, in `at.cwd`, else in the focused terminal's space and folder; the
 *  space's own folder when neither has one. */
function openChat(agent, at = null) {
  if (!AGENTS[agent]) throw new Error(`no chat for ${agent}: agy, claude, codex, devin, omp or pi`);
  const f = focused();
  const space = spaces().find((s) => s.id === (at ? at.space : f?.space));
  if (at && !space) throw new Error("That space is closed.");
  if (space?.machine) throw new Error(`This space is on ${space.machine}: chats run on this computer only.`);
  const cwd = (at ? at.cwd : f?.cwd) || space?.folder;
  if (!cwd) throw new Error("No folder for the chat: focus a terminal or a space with a folder.");
  const chat = `c-${randomUUID().replace(/-/g, "").slice(0, 12)}`;
  run("tab.new", { ...(space ? { space: space.id } : {}), mod: "t4-chat", props: { chat, agent, cwd } });
}

/**
 * Continue as chat: the agent's terminal UI at `address` becomes a chat on its conversation, in its pane's place. The
 * chat opens beside it, its host waiting for the TUI's pid; once that host runs, the TUI gets SIGTERM, which saves its
 * conversation; its pane closes once its terminal is back at its prompt or ended, and stays, said so, when it runs
 * something else, as the command that started the TUI does once it quits.
 */
async function continueAsChat(agent, address, cx) {
  if (!AGENTS[agent]) throw new Error(`no chat for ${agent}: agy, claude, codex, omp or pi`);
  const at = panes().find((p) => p.terminal === address);
  // Another machine's terminal ("box/t7"): its pid isn't one of this computer's.
  if (!at || address.includes("/")) throw new Error("That terminal UI isn't in a tab on this computer.");
  const g = await hc(["get", address, "--json"]);
  if (g.code !== 0) throw new Error(g.stderr.trim() || `hc get ${address}: exit ${g.code}`);
  const cwd = JSON.parse(g.stdout).foreground?.cwd || terminals().find((t) => t.address === address)?.cwd || home();
  const r = await exec(hostProgram(), ["tui-session", "--agent", agent, "--terminal", g.stdout, "--cwd", cwd]).catch(() => ({ code: 2, stdout: "", stderr: "" }));
  // 2: a host older than tui-session, which gives its usage; none at all can't be run.
  if (r.code === 2) throw new Error("The chat's host is missing or older than Continue as chat: run update with Rust's cargo on PATH.");
  if (r.code !== 0) throw new Error(r.stderr.trim() || `The chat's host couldn't tell the conversation (exit ${r.code}).`);
  const { pid, session, in_command } = JSON.parse(r.stdout);
  const before = new Set(panes().map((p) => p.pane));
  const chat = `c-${randomUUID().replace(/-/g, "").slice(0, 12)}`;
  run("pane.split", { direction: "right", pane: at.pane, mod: "t4-chat", props: { chat, agent, cwd, session, afterPid: pid } });
  let mine = null;
  for (let i = 0; i < SPLIT_WITHIN / POLL && !mine; i++) {
    mine = panes().find((p) => !before.has(p.pane) && p.tab === at.tab && p.mod === "t4-chat");
    if (!mine) await cx.sleep(POLL);
  }
  const host = async () => {
    for (let i = 0; i < SPLIT_WITHIN / POLL; i++) {
      if (terminals().some((t) => t.state === "live" && t.labels?.["t4-chat.chat"] === chat)) return true;
      await cx.sleep(POLL);
    }
    return false;
  };
  if (!mine || !(await host())) throw new Error("The chat didn't start beside the terminal UI, which keeps running.");
  run("pane.focus", { pane: mine.pane });
  const kill = await exec("kill", ["-TERM", String(pid)]);
  if (kill.code !== 0) throw new Error(`The terminal UI (pid ${pid}) didn't take the signal to quit: ${kill.stderr.trim()}`);
  const alive = async () => (await exec("kill", ["-0", String(pid)])).code === 0;
  for (let i = 0; i < QUIT_WITHIN / POLL && (await alive()); i++) await cx.sleep(POLL);
  if (await alive()) {
    notify({ title: "Continue as chat", body: `${AGENTS[agent]} didn't quit in ${QUIT_WITHIN / 1000} s: the chat starts once it has.`, level: "warning" });
    return;
  }
  if (in_command) {
    notify({ title: "Continue as chat", body: "The command that started the terminal UI goes on: its pane stays.", level: "info" });
    return;
  }
  // A prompt's own commands (git status) come and go.
  let running = null;
  for (let i = 0; i < IDLE_WITHIN / POLL; i++) {
    const a = await hc(["get", address, "--json"]).then((x) => (x.code === 0 ? JSON.parse(x.stdout) : null));
    running = a?.state === "live" && a.foreground?.pid && a.foreground.pid !== a.pid ? (a.foreground.argv?.[0] ?? "something") : null;
    if (!running) break;
    await cx.sleep(POLL);
  }
  if (running) notify({ title: "Continue as chat", body: `The terminal UI's terminal now runs ${running}: its pane stays.`, level: "info" });
  else run("pane.close", { pane: at.pane });
}

/** A sub-agent's chat (chat-host `run`), by its terminal's labels: in a new tab of a space on this computer, reaching the
 *  host that runs it. */
function openSubAgent(address) {
  const k = terminals().find((t) => t.address === address);
  const chat = k?.labels?.["t4-chat.chat"], agent = k?.labels?.["t4-chat.agent"];
  if (!chat || !AGENTS[agent] || address.includes("/")) throw new Error(`${address} isn't a sub-agent's chat on this computer.`);
  const space = spaces().find((s) => s.id === focused()?.space);
  if (space?.machine) throw new Error(`This space is on ${space.machine}: chats run on this computer only.`);
  run("tab.new", { mod: "t4-chat", props: { chat, agent, cwd: k.cwd, subagent: true } });
}

/** Ends the hosts whose chat pane closed (place.js orphans). An app that quits leaves its panes: their hosts live on. */
async function sweep(cx) {
  const missing = new Map();
  for (;;) {
    const all = terminals(), doc = all.some((t) => t.labels?.["t4-chat.chat"]) ? await readDoc() : null;
    for (const address of orphans(doc, all, missing, Date.now())) await hc(["kill", address]);
    await cx.sleep(SWEEP);
  }
}

async function commands(cx) {
  for (;;) {
    const c = await nextCommand();
    if (c.startsWith("continue:")) {
      const [agent, address] = c.slice(9).split(":").map(decodeURIComponent);
      cx.spawn((cx) => continueAsChat(agent, address, cx).catch((e) => notify({ title: "Continue as chat", body: String(e?.message ?? e), level: "error" })));
      continue;
    }
    try {
      if (c.startsWith("new:")) {
        const [agent, space, folder] = c.slice(4).split(":").map(decodeURIComponent);
        openChat(agent, space ? { space, cwd: folder || null } : null);
      }
      else if (c.startsWith("open:")) openSubAgent(c.slice(5));
    } catch (e) {
      notify({ title: c.startsWith("open:") ? "Open as chat" : "New chat", body: String(e?.message ?? e), level: "error" });
    }
  }
}

export default class Chat extends View {
  init(_props, cx) {
    const p = props() ?? {};
    if (p.chatMenu) {
      this.chatMenu = true;
      this.menuText = p.text ?? "";
      this.menuChat = p.chat ?? null;
      this.menuClear = Boolean(p.clear);
      this.menuAt = -1;
      this.keys = cx.focus_handle();
      this.keys.focus();
      return;
    }
    if (checking()) cx.bind_keys(KEYS);
    else cx.spawn(keepKeys);
    if (p.role === "commands") {
      this.commandsOnly = true;
      cx.spawn(commands);
      if (!checking()) cx.spawn((cx) => sweep(cx));
      return;
    }
    this.id = p.chat;
    this.agent = p.agent;
    this.cwd = p.cwd;
    this.subagent = Boolean(p.subagent);
    /** Continue as chat's: the conversation the first host continues, once the terminal UI's pid has ended. */
    this.resume = p.session || p.afterPid ? { session: p.session ?? null, afterPid: p.afterPid ?? null } : null;
    this.chat = emptyChat();
    this.link = null;
    /** This chat's pane, once the layout document names it, and what the layout was last told of its agent. */
    this.pane = null;
    this.hostAddress = null;
    this.base = null;
    this.since = 0;
    /** A run ended while the person wasn't looking: its idle is a done until they look. */
    this.unseen = false;
    this.program = null;
    this.closed = false;
    /** @type {import("./host.js").Stand} */
    this.stand = { phase: "new" };
    /** Continue as terminal is under way: the chat takes nothing more. */
    this.leaving = false;
    /** A Start again that waits for the host to end first. */
    this.restart = false;
    /** Clear session closed the host: skip its records until a fresh host links, started without the old session. */
    this.fresh = false;
    this.clearing = false;
    /** The person sent: the chat follows to its end even when they had scrolled up. */
    this.toEnd = false;
    this.follow = false;
    /** The latest settled text selection in a chat TextView, by view id. */
    this.sel = new Map();
    this.scrolledUp = false;
    this.watchingEnd = false;
    /** The last item of the page shown (null: the newest page), and a pending scroll to its top. */
    this.pageEndId = null;
    this.toTop = false;
    // The rows opened and where the person is in each question ask, for the item ids of the host with this token.
    this.hostToken = null;
    this.open = new Set();
    /** @type {Map<number, { at: number, picks: Set<number>[], others: string[] }>} */
    this.questions = new Map();
    // What trigger.js, tip.js and inline-menu.js keep on the view.
    this.hot = null;
    this.menu = null;
    this.fs = null;
    this.input = TextareaState.new({ placeholder: "Ask anything" });
    this.input.set_auto_grow(2, 9);
    // The lit command (-1: none), and whether Escape closed the list; a change opens it again on the first.
    this.slash = { at: 0, closed: false };
    this.input.on("change", (_e, cx) => { this.slash = { at: 0, closed: false }; cx.notify(); });
    this.other = TextareaState.new({ placeholder: "Or type your own answer" });
    this.other.set_auto_grow(1, 5);
    this.other.on("change", (_e, cx) => cx.notify());
    this.scroll = ScrollHandle.new();
    this.modelMenuScroll = ScrollHandle.new();
    cx.spawn((cx) => this.reach(cx));
    if (!checking()) cx.spawn((cx) => this.watch(cx));
    knownAgents().then((list) => {
      const keys = HERDR_KEYS[this.agent] ?? [this.agent];
      const a = list.find((x) => keys.includes(x.key));
      if (a) this.program = { key: a.key, name: a.name, icon: a.icon, tint: a.tint, tile: a.tile, color: a.color, shell: false, agent: true };
    }, () => {});
    cx.spawn(async (cx) => {
      for (;;) {
        const c = await nextCommand();
        if (c === "focus") this.input.focus();
        else if (c.startsWith("quote:")) {
          const at = c.indexOf(":", 6);
          if (at > 6 && c.slice(6, at) === this.id) this.quote(decodeURIComponent(c.slice(at + 1)), cx);
        }
        // Continue as terminal (t4-menu): every copy hears it, this chat's own pane acts, once.
        else if (c === `clear:${this.id}`) this.clearSession(cx);
        else if (c === `to-terminal:${this.id}` && !this.leaving) cx.spawn((cx) => this.toTerminal(cx));
      }
    });
  }

  /** Reaches the chat's host, and while linked applies what it sends, until the pane closes, the host ends or its start fails. */
  async reach(cx) {
    const open = () => !this.closed;
    while (open()) {
      const entry = await registry(this.id);
      if (!open()) return;
      const step = nextStep(entry, this.stand, { now: Date.now(), hostAt: (a) => runsHost(a, this.id), own: !this.subagent });
      if (step === "connect") await this.linked(entry, open, cx);
      else if (step === "start") await this.start(entry, cx);
      else if (step === "failed") {
        this.clearing = false;
        this.set({ phase: "failed", error: "The chat's host didn't start." }, cx);
      } else if (step === "ended" && this.restart) {
        this.restart = false;
        this.set({ phase: "new" }, cx);
      } else if (step === "ended") {
        this.clearing = false;
        this.set({ phase: "ended" }, cx);
      }
      if (this.stand.phase === "ended" || this.stand.phase === "failed") return;
      await cx.sleep(POLL);
    }
  }

  async start(entry, cx) {
    try {
      const first = entry || this.fresh ? {} : this.resume ?? {};
      const session = this.fresh ? null : entry?.session ?? first.session ?? null;
      const address = await start({ chat: this.id, agent: this.agent, cwd: this.cwd, session, afterPid: first.afterPid });
      this.set({ phase: "starting", address, at: Date.now() }, cx);
    } catch (e) {
      this.clearing = false;
      this.set({ phase: "failed", error: `The chat's host didn't start: ${e?.message ?? e}` }, cx);
    }
  }

  async linked(entry, open, cx) {
    let link;
    try {
      link = await connect(entry);
    } catch {
      return;
    }
    try {
      if (!open()) return;
      this.link = link;
      this.hostAddress = entry.terminal ?? null;
      // Each host run has its own token, and numbers its items from 1 again; a reconnect to the same one keeps them.
      if (entry.token !== this.hostToken) {
        this.hostToken = entry.token;
        this.open.clear();
        this.questions.clear();
        this.pageEndId = null;
        this.sel.clear();
        this.clearing = false;
        this.fresh = false;
      }
      for (let records; (records = await link.next()) !== null && open(); ) {
        if (this.clearing) continue;
        if (this.stand.phase !== "linked") this.set({ phase: "linked" }, cx);
        this.follow ||= this.toEnd || (this.pageEndId == null && this.atEnd());
        this.toEnd = false;
        for (const r of records) apply(this.chat, r);
        const ask = this.chat.items.find((x) => x.kind === "ask" && x.ask === "question");
        if (ask && !this.questions.has(ask.id)) {
          this.questions.set(ask.id, { at: 0, picks: ask.questions.map(() => new Set()), others: [] });
          this.other.set_value("");
        }
        cx.notify();
      }
    } finally {
      if (this.link === link) this.link = null;
      link.close();
      if (open() && this.stand.phase === "linked") this.set({ phase: "dropped" }, cx);
    }
  }

  atEnd() {
    const s = this.scroll;
    return s.offset().y + s.viewport_size().height >= s.content_size().height - 1;
  }

  /** After layout, shows or hides Scroll to end if the scroll position puts it away from the end. */
  watchEnd(cx) {
    if (this.watchingEnd || !cx?.timer || checking()) return;
    this.watchingEnd = true;
    cx.timer.after(0, (cx) => {
      this.watchingEnd = false;
      if (this.closed) return;
      const s = this.scroll, up = this.pageEndId != null || (!this.atEnd() && s.content_size().height > s.viewport_size().height + 1);
      if (up !== this.scrolledUp) { this.scrolledUp = up; cx.notify(); }
    });
  }

  /** Scroll to the end mark and follow new records again. */
  jumpEnd(cx) {
    this.sel.clear();
    this.pageEndId = null;
    this.toTop = false;
    this.follow = true;
    this.scrolledUp = false;
    cx.notify();
  }

  /** The index just past the page's last item: the newest page, or the page ending at `pageEndId`. */
  pageEnd() {
    const items = this.chat.items;
    if (this.pageEndId == null) return items.length;
    const at = items.findIndex((x) => x.id === this.pageEndId);
    if (at >= 0) return at + 1;
    this.pageEndId = null;
    return items.length;
  }

  /** Show the page before this one, from its top. */
  pageEarlier(cx) {
    const start = Math.max(0, this.pageEnd() - PAGE_ITEMS);
    if (!start) return;
    this.sel.clear();
    this.pageEndId = this.chat.items[start - 1].id;
    this.toTop = true;
    this.follow = false;
    cx.notify();
  }

  /** Show the page after this one, from its top. */
  pageLater(cx) {
    const items = this.chat.items, next = Math.min(items.length, this.pageEnd() + PAGE_ITEMS);
    this.sel.clear();
    this.pageEndId = next >= items.length ? null : items[next - 1].id;
    this.toTop = true;
    this.follow = false;
    cx.notify();
  }

  /** Remember a settled selection in the TextView `id`; the latest one is what right-click Copy copies. */
  selected(id, selection) {
    if (selection?.text) {
      this.sel.delete(id);
      this.sel.set(id, selection.text);
    } else this.sel.delete(id);
  }

  selectionText() {
    return [...this.sel.values()].at(-1) ?? "";
  }

  /** A chat that can start over in this pane: not a sub-agent's, while leaving, already clearing, or without a host. */
  canClear() {
    const phase = this.stand.phase;
    return !this.subagent && !this.leaving && !this.clearing && (phase === "linked" || phase === "ended" || phase === "failed");
  }

  /** Drops the conversation and starts a fresh host: the next message opens a new session. */
  clearSession(cx) {
    if (!this.canClear()) return;
    this.resume = null;
    this.fresh = true;
    this.chat = emptyChat();
    this.pageEndId = null;
    this.toTop = false;
    this.follow = true;
    this.toEnd = false;
    this.scrolledUp = false;
    this.sel.clear();
    this.open.clear();
    this.questions.clear();
    this.other.set_value("");
    this.clearing = true;
    if (this.stand.phase === "linked") {
      this.restart = true;
      this.send({ t: "close" });
    } else {
      this.set({ phase: "new" }, cx);
      cx.spawn((cx) => this.reach(cx));
    }
    cx.notify();
  }

  /** Open the chat's context menu at the pointer: Copy and Quote for the selection, and Clear session when available. */
  openContextMenu(cx) {
    cx.stop_propagation();
    const clear = this.canClear();
    openOverlay({ mod: "t4-chat", kind: "popup", width: MENU_W, height: clear ? menuHeight(3) + 9 : menuHeight(2),
      props: { chatMenu: true, chat: this.id, text: this.selectionText(), clear } });
  }

  /** Put `text` as a Markdown blockquote at the end of the message box and focus it. */
  quote(text, cx) {
    const quoted = text.split("\n").map((line) => `> ${line}`).join("\n");
    const before = this.input.value().trimEnd();
    const next = before ? `${before}\n\n${quoted}\n` : `${quoted}\n`;
    this.input.set_value(next);
    this.input.set_selected_range({ start: next.length, end: next.length });
    this.input.focus();
    cx.notify();
  }

  pageButton(t, id, text, act) {
    return h_flex().id(`${id}-row`).w_full().max_w(COLUMN).flex_none().justify_center().py(4)
      .child(button(t, id, { variant: "outline", size: "xs", surface: "card", text, act }));
  }

  /** @param {import("./host.js").Stand} stand */
  set(stand, cx) {
    this.stand = stand;
    cx.notify();
  }

  /** Starts the chat's host again: at once once it ended or failed; one whose agent exited is closed first. */
  again(cx) {
    if (this.stand.phase === "linked") {
      this.restart = true;
      this.send({ t: "close" });
      return;
    }
    this.set({ phase: "new" }, cx);
    cx.spawn((cx) => this.reach(cx));
  }

  send(record) {
    const link = this.link;
    link?.send(record).catch(() => link.close());
  }

  submit(how, cx) {
    const text = this.input.value().trim();
    if (!text || !this.link || this.leaving || this.clearing) return;
    const ask = inputAsk(this.chat);
    this.send(ask ? { t: "answer", id: ask.id, answer: { text } } : { t: "send", text, how });
    this.input.set_value("");
    this.toEnd = true;
    this.pageEndId = null;
    this.follow = true;
    cx.notify();
  }

  answer(id, answer) {
    this.send({ t: "answer", id, answer });
  }

  /** The commands the box offers for what's typed: none while a menu or an ask's panel is open, or once Escape closed them. */
  slashItems() {
    if (this.menu || this.slash.closed || panelAsk(this.chat) || inputAsk(this.chat)) return [];
    return slashMatches(this.input.value(), this.chat.state?.commands);
  }

  /** With no row lit (the pointer left the list), ↓ lights the first, ↑ the last, and Enter sends what's typed. */
  slashKey(key, cx) {
    const items = this.slashItems(), n = items.length;
    if (!n) return;
    const at = this.slash.at < n ? this.slash.at : -1;
    if (key === "up") this.slash.at = (at <= 0 ? n : at) - 1;
    else if (key === "down") this.slash.at = (at + 1) % n;
    else if (key === "escape") this.slash.closed = true;
    else if (at >= 0) this.pickSlash(items[at]);
    else if (key === "tab") this.pickSlash(items[0]);
    else return this.submit("send", cx);
    cx.notify();
  }

  pickSlash(c) {
    const text = `/${c.name} `;
    this.input.set_value(text);
    this.input.set_selected_range({ start: text.length, end: text.length });
    this.input.focus();
  }

  toggle(id, cx) {
    if (!this.open.delete(id)) this.open.add(id);
    cx.notify();
  }

  /** A link in the agent's text: a web page in the browser, a file in Files; anything else says why it doesn't open. */
  openLink(url, cx) {
    const to = linkTarget(url, this.cwd, home());
    if (to.kind === "web") cx.open_url(to.url);
    else if (to.kind === "file") this.openFile(to.path, cx);
    else notify({ title: "Link not opened", body: `${to.url || "An empty link"}: only web pages and files open.`, level: "warning" });
  }

  // A hidden Files hears no command: t4-tabs shows it and hands it the path. The chat is in the space in view.
  openFile(path, _cx) {
    const space = spaces().find((s) => s.active);
    if (space) run(`t4-tabs.open-file:${encodeURIComponent(space.id)}:${encodeURIComponent(path)}`);
  }

  review(_cx) {
    run("t4-tabs.open-review");
  }

  /** Tool `item`'s whole output, read in a terminal under the chat. */
  showOutput(item, _cx) {
    run("pane.split", { direction: "down", ...(this.pane ? { pane: this.pane } : {}), argv: ["less", "-R", "+G", outputPath(this.id, item)] });
  }

  asking(ask) {
    return this.questions.get(ask.id);
  }

  pick(ask, i, cx) {
    const q = this.asking(ask), picks = q.picks[q.at];
    if (ask.questions[q.at].multiple) {
      if (!picks.delete(i)) picks.add(i);
    } else {
      picks.clear();
      picks.add(i);
    }
    cx.notify();
  }

  /** The next question (`by` 1), once this one is answered, or the one before (-1); past the last, the answers go. */
  step(ask, by, cx) {
    const q = this.asking(ask);
    q.others[q.at] = this.other.value();
    if (by > 0 && !answerOf(ask.questions[q.at], q.picks[q.at], q.others[q.at])) return;
    const at = q.at + by;
    if (at >= ask.questions.length) this.answer(ask.id, { answers: ask.questions.map((x, i) => answerOf(x, q.picks[i], q.others[i] ?? "")) });
    else if (at >= 0) {
      q.at = at;
      this.other.set_value(q.others[at] ?? "");
    }
    cx.notify();
  }

  /** Finds this chat's pane in the layout document, then keeps what the layout sees of its agent up to date; again if the
   *  pane goes from panes() while this view lives. */
  async watch(cx) {
    for (let tries = 0; !this.closed; ) {
      if (!this.pane) {
        const at = chatPanes(await readDoc()).find((c) => c.chat === this.id);
        if (at && panes().some((p) => p.pane === at.pane)) this.pane = at.pane;
        else await cx.sleep(tries++ < 10 ? LOOK : SWEEP);
        continue;
      }
      tries = 0;
      this.publish();
      await cx.sleep(LOOK);
    }
  }

  /** A run that ends while its tab isn't in view in the active window is done until the person looks; a dropped link
   *  keeps the word it had, so a run that ended while it reconnected still counts. */
  publish() {
    const ps = panes(), p = ps.find((x) => x.pane === this.pane);
    if (!p) {
      report(this.pane, null, ps);
      this.pane = null;
      return;
    }
    const dropped = this.stand.phase === "dropped", base = dropped ? this.base : chatWord(this.chat, this.stand);
    if (p.tab === focused()?.tab && window()?.active) this.unseen = false;
    else if ((this.base === "working" || this.base === "blocked") && base === "idle") this.unseen = true;
    if (base !== this.base) this.since = Date.now();
    this.base = base;
    const running = this.stand.phase === "linked" || dropped;
    report(this.pane, { tab: p.tab, host: running ? this.hostAddress : null, status: base === "idle" && this.unseen ? "done" : base, since: this.since,
      title: this.chat.state?.title ?? AGENTS[this.agent] ?? "Chat", agent: this.agent, program: this.program, cwd: this.cwd }, ps);
  }

  /** The agent's terminal UI, on the chat's conversation, takes the chat's pane for good: the host stops the agent, names
   *  its command and ends; the terminal UI starts beside the chat once it has. Says why when it can't. */
  async toTerminal(cx) {
    const say = (body) => notify({ title: "Continue as terminal", body, level: "error" });
    const entry = await registry(this.id), at = panes().find((p) => p.pane === this.pane);
    if (this.subagent || !this.link || !entry?.pid) return say("The chat's agent isn't running.");
    if (!at) return say("The chat's pane isn't in the layout yet: try again in a moment.");
    this.leaving = true;
    this.chat.handoff = null;
    cx.notify();
    this.send({ t: "handoff" });
    // The host answers, or ends without one.
    while (!this.chat.handoff && this.link) await cx.sleep(POLL);
    const argv = this.chat.handoff;
    if (!argv?.length) {
      this.leaving = false;
      cx.notify();
      return say("The chat's host ended without handing its agent over.");
    }
    const before = new Set(panes().map((p) => p.pane));
    run("pane.split", { direction: "right", pane: at.pane, argv: ["/bin/sh", "-c", AFTER_HOST, "sh", String(entry.pid), this.cwd, ...argv] });
    let mine = null;
    for (let i = 0; i < SPLIT_WITHIN / POLL && !mine; i++) {
      mine = panes().find((p) => !before.has(p.pane) && p.tab === at.tab && p.terminal);
      if (!mine) await cx.sleep(POLL);
    }
    if (!mine) {
      this.leaving = false;
      cx.notify();
      return say("The terminal UI didn't open beside the chat. Start again continues the conversation here.");
    }
    run("pane.focus", { pane: mine.pane });
    run("pane.close", { pane: at.pane });
  }

  close() {
    if (this.chatMenu) return;
    this.closed = true;
    this.link?.close();
    this.modelMenuScroll?.release();
    if (this.pane) report(this.pane, null, panes());
  }

  render(cx) {
    if (this.chatMenu) return this.contextMenu();
    if (this.commandsOnly) return div();
    const t = theme();
    const end = this.pageEnd(), start = Math.max(0, end - PAGE_ITEMS), earlier = start > 0, later = end < this.chat.items.length;
    const list = rows(this, t, this.chat, start, end);
    const endIndex = 1 + (earlier ? 1 : 0) + list.length + (later ? 1 : 0);
    // A plain scroll area reaches only its own children, so the rows are its children; the last is a mark at the end, as
    // revealing a row taller than the view would show its top.
    if (this.toTop) {
      this.scroll.scroll_to_item(0);
      this.toTop = false;
    } else if (this.follow) {
      this.scroll.scroll_to_item(endIndex);
      this.scrolledUp = false;
    }
    this.follow = false;
    const question = this.chat.items.find((x) => x.kind === "ask" && x.ask === "question");
    let root = v_flex().id("t4-chat").key_context(this.menu ? "T4ChatMenu" : "T4Chat").size_full().min_h(0).bg(t.background).text_color(t.foreground).text_size(ui(14))
      .on_action("t4chat_send", (_e, cx) => this.submit("send", cx))
      .on_action("t4chat_steer", (_e, cx) => this.submit("steer", cx))
      .on_action("t4chat_stop", () => this.send({ t: "stop" }))
      .on_action("t4chat_next", (_e, cx) => question && this.step(question, 1, cx))
      .on_key_down((e, cx) => inlineMenuKey(this, e, cx))
      .on_mouse_down("left", (_e, cx) => { if (closeInlineMenu(this)) cx.notify(); })
      .on_mouse_down("right", (_e, cx) => this.openContextMenu(cx))
      .child(this.standing(t) ?? div())
      .child(v_flex().id("t4-chat-timeline").relative().flex_1().min_h(0)
        .on_size_change((_size, cx) => this.watchEnd(cx))
        .child(v_flex().id("t4-chat-items").flex_1().min_h(0).w_full().overflow_y_scroll().track_scroll(this.scroll)
          .on_scroll_wheel((_e, cx) => this.watchEnd(cx)).items_center().px(16)
          .child(div().id("t4-chat-top").h(16).flex_none())
          .when(earlier, (el) => el.child(this.pageButton(t, "t4-chat-earlier", "Show earlier", (cx) => this.pageEarlier(cx))))
          .children(list.map((r) => r.w_full().max_w(COLUMN)))
          .when(later, (el) => el.child(this.pageButton(t, "t4-chat-later", "Show later", (cx) => this.pageLater(cx))))
          .child(div().id("t4-chat-end").h(0)))
        .when(this.scrolledUp, (el) => el.child(this.endPill(t))))
      .child(composer(this, t, this.chat));
    for (const key of MENU_KEYS) root = root.on_action(`t4chat_menu_${key}`, (_e, cx) => inlineMenuKey(this, { key }, cx));
    for (const key of SLASH_KEYS) root = root.on_action(`t4chat_slash_${key}`, (_e, cx) => this.slashKey(key, cx));
    this.watchEnd(cx);
    return root;
  }

  contextMenu() {
    const t = theme(), text = this.menuText ?? "", chat = this.menuChat, clear = this.menuClear;
    const copy = (cx) => {
      if (!text) return;
      cx.write_to_clipboard(text);
      closeOverlay(props().overlay);
    };
    const quote = (cx) => {
      if (!text || !chat) return;
      run(`t4-chat.quote:${chat}:${encodeURIComponent(text)}`);
      closeOverlay(props().overlay);
    };
    const clearSession = (cx) => {
      if (!clear || !chat) return;
      run(`t4-chat.clear:${chat}`);
      closeOverlay(props().overlay);
    };
    const labels = clear ? ["Copy", "Quote", "Clear session"] : ["Copy", "Quote"];
    const pick = [(cx) => copy(cx), (cx) => quote(cx), (cx) => clearSession(cx)];
    const enabled = (i) => (i < 2 ? Boolean(text) : Boolean(clear));
    return v_flex().id("t4-chat-menu").size_full().p(4).bg(t.popover).text_size(ui(14)).track_focus(this.keys)
      .on_key_down((e, cx) => menuKeys(this, labels, (at, cx) => enabled(at) && pick[at]?.(cx), { at: "menuAt", disabled: (i) => !enabled(i) })(e, cx))
      .child(menuRow(this, t, "t4-chat-copy", { at: [this, "menuAt", 0], label: "Copy", icon: icon("copy"), disabled: !text, pick: (cx) => copy(cx) }))
      .child(menuRow(this, t, "t4-chat-quote", { at: [this, "menuAt", 1], label: "Quote", icon: icon("quote"), disabled: !text, pick: (cx) => quote(cx) }))
      .when(clear, (el) => el.child(menuRule(t)).child(menuRow(this, t, "t4-chat-clear", { at: [this, "menuAt", 2], label: "Clear session", icon: icon("trash-2"), pick: (cx) => clearSession(cx) })));
  }

  /** T3's Scroll to end pill, 10 above the timeline's bottom; its glass is the outline solid. */
  endPill(t) {
    return div().absolute().bottom(10).left(0).right(0).h(ui(24)).flex().items_center().justify_center()
      .child(button(t, "t4-chat-to-end", { variant: "outline", size: "xs", surface: "card", icon: icon("chevron-down"), text: "Scroll to end",
        act: (cx) => this.jumpEnd(cx) }).rounded_full().shadow_xs());
  }

  /** Where the chat stands, while that's news: the pane's header names it. Start again once its host ended or failed, or
   *  its agent exited, but for a sub-agent's, which its parent started. */
  standing(t) {
    const s = this.chat.status, stand = this.stand;
    const linked = stand.phase === "linked", exited = linked && s.phase === "exited";
    const what = this.leaving ? "Opening the terminal UI…" : stand.phase === "failed" ? stand.error
      : { new: "Starting…", starting: "Starting…", dropped: "Connecting…", ended: this.subagent ? "The sub-agent ended" : "The chat's host ended" }[stand.phase]
      ?? { starting: "Starting…", waiting: "Waiting for the terminal UI to close…", idle: null, busy: null }[s.phase]
      ?? (s.phase === "exited" ? (s.why ? `Exited: ${s.why}` : `Exited (${s.code ?? "signal"})`) : null);
    const again = !this.subagent && !this.leaving && (stand.phase === "ended" || stand.phase === "failed" || exited);
    if (!what && !again) return null;
    return h_flex().h(40).flex_none().px(12).gap(8).items_center().border_b_1().border_color(t.border).text_size(ui(13))
      .child(div().flex_1().min_w(0).truncate().text_color(stand.phase === "failed" || exited ? t.ansi1 : t.dim).child(what ?? ""))
      .when(again, (h) => h.child(button(t, "t4-chat-again", { variant: "outline", size: "xs", text: "Start again", disabled: this.restart, act: (cx) => this.again(cx) })));
  }
}
