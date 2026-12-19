// t4-chat: a chat with an agent, drawn from what its host (chat-host/) sends, and the person's messages and answers sent
// back. The host owns the chat; this pane draws its copy (records.js) and starts the host when none runs.
//
// As a pane (props {chat, agent, cwd}): the chat. As the layout's empty floating block (props {role: "commands"}), the
// commands another mod or a key runs while no chat is open: `t4-chat.dev-new:<agent>` (claude or pi) opens a chat in a
// new tab, for the focused terminal's folder, else the space's. Nothing points the person here yet.
import { View, div } from "gpui-kit";
import { v_flex, h_flex, ScrollHandle, TextareaState, Textarea } from "gpui-base";
import { focused, nextCommand, notify, props, run, spaces, theme } from "herdr";
import { randomUUID } from "crypto";
import { apply, emptyChat } from "./records.js";
import { connect } from "./link.js";
import { nextStep, registry, runsHost, start } from "./host.js";
import { button } from "./button.js";
import { ui } from "./layout-settings.js";

const AGENTS = { claude: "Claude Code", pi: "Pi" };
// How often the pane looks for its host while it starts.
const POLL = 200;
const KEYS = [
  { keystroke: "enter", action: "t4chat_send", context: "T4Chat > Input" },
  { keystroke: "alt-enter", action: "t4chat_steer", context: "T4Chat > Input" },
  { keystroke: "escape", action: "t4chat_stop", context: "T4Chat" },
  { keystroke: "escape", action: "t4chat_stop", context: "T4Chat > Input" },
];
let keysBound = false;

/** A chat with `agent` in a new tab, in the focused terminal's folder, else the space's. */
function openChat(agent) {
  if (!AGENTS[agent]) throw new Error(`no chat for ${agent}: claude or pi`);
  const f = focused();
  const space = spaces().find((s) => s.id === f?.space);
  if (space?.machine) throw new Error(`This space is on ${space.machine}: chats run on this computer only.`);
  const cwd = f?.cwd || space?.folder;
  if (!cwd) throw new Error("No folder for the chat: focus a terminal or a space with a folder.");
  const chat = `c-${randomUUID().replace(/-/g, "").slice(0, 12)}`;
  run("tab.new", { name: AGENTS[agent], mod: "t4-chat", props: { chat, agent, cwd } });
}

async function commands() {
  for (;;) {
    const c = await nextCommand();
    try {
      if (c.startsWith("dev-new:")) openChat(c.slice(8));
    } catch (e) {
      notify({ title: "New chat", body: String(e?.message ?? e), level: "error" });
    }
  }
}

export default class Chat extends View {
  init(_props, cx) {
    const p = props() ?? {};
    if (p.role === "commands") {
      this.commandsOnly = true;
      cx.spawn(commands);
      return;
    }
    if (!keysBound) keysBound = cx.bind_keys(KEYS) > 0;
    this.id = p.chat;
    this.agent = p.agent;
    this.cwd = p.cwd;
    this.chat = emptyChat();
    this.link = null;
    this.closed = false;
    /** @type {import("./host.js").Stand} */
    this.stand = { phase: "new" };
    /** A Start again that waits for the host to end first. */
    this.restart = false;
    /** The person sent: the chat follows to its end even when they had scrolled up. */
    this.toEnd = false;
    this.input = TextareaState.new({ placeholder: "Message" });
    this.input.set_auto_grow(1, 10);
    this.input.on("change", (_e, cx) => cx.notify());
    this.scroll = ScrollHandle.new();
    cx.spawn((cx) => this.reach(cx));
    cx.spawn(async () => {
      for (;;) if ((await nextCommand()) === "focus") this.input.focus();
    });
  }

  /** Reaches the chat's host, and while linked applies what it sends, until the pane closes, the host ends or its start fails. */
  async reach(cx) {
    const open = () => !this.closed;
    while (open()) {
      const entry = await registry(this.id);
      if (!open()) return;
      const step = nextStep(entry, this.stand, { now: Date.now(), hostAt: (a) => runsHost(a, this.id) });
      if (step === "connect") await this.linked(entry, open, cx);
      else if (step === "start") await this.start(entry, cx);
      else if (step === "failed") this.set({ phase: "failed", error: "The chat's host didn't start." }, cx);
      else if (step === "ended" && this.restart) {
        this.restart = false;
        this.set({ phase: "new" }, cx);
      } else if (step === "ended") this.set({ phase: "ended" }, cx);
      if (this.stand.phase === "ended" || this.stand.phase === "failed") return;
      await cx.sleep(POLL);
    }
  }

  async start(entry, cx) {
    try {
      const address = await start({ chat: this.id, agent: this.agent, cwd: this.cwd, session: entry?.session ?? null });
      this.set({ phase: "starting", address, at: Date.now() }, cx);
    } catch (e) {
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
      for (let records; (records = await link.next()) !== null && open(); ) {
        if (this.stand.phase !== "linked") this.set({ phase: "linked" }, cx);
        const follow = this.toEnd || this.atEnd();
        this.toEnd = false;
        for (const r of records) apply(this.chat, r);
        const count = this.chat.items.length + this.chat.queue.length;
        if (follow && count) this.scroll.scroll_to_item(count - 1);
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

  /** The open ask the composer answers: an input. */
  inputAsk() {
    return this.chat.items.find((x) => x.kind === "ask" && x.ask === "input") ?? null;
  }

  submit(how, cx) {
    const text = this.input.value().trim();
    if (!text || !this.link) return;
    const ask = this.inputAsk();
    this.send(ask ? { t: "answer", id: ask.id, answer: { text } } : { t: "send", text, how });
    this.input.set_value("");
    this.toEnd = true;
    cx.notify();
  }

  close() {
    this.closed = true;
    this.link?.close();
  }

  render() {
    if (this.commandsOnly) return div();
    const t = theme();
    return v_flex().id("t4-chat").key_context("T4Chat").size_full().min_h(0).bg(t.background).text_color(t.foreground).text_size(ui(13))
      .on_action("t4chat_send", (_e, cx) => this.submit("send", cx))
      .on_action("t4chat_steer", (_e, cx) => this.submit("steer", cx))
      .on_action("t4chat_stop", () => this.send({ t: "stop" }))
      .child(this.header(t))
      .child(v_flex().id("t4-chat-items").flex_1().min_h(0).overflow_y_scroll().track_scroll(this.scroll).px(16).py(12).gap(12)
        .children(this.chat.items.map((item) => this.item(t, item)))
        .children(this.chat.queue.map((m) => this.queued(t, m))))
      .child(this.composer(t));
  }

  header(t) {
    const s = this.chat.status, state = this.chat.state, stand = this.stand;
    const linked = stand.phase === "linked", exited = linked && s.phase === "exited";
    const what = stand.phase === "failed" ? stand.error
      : { new: "Starting…", starting: "Starting…", dropped: "Connecting…", ended: "The chat's host ended" }[stand.phase]
      ?? { starting: "Starting…", waiting: "Waiting for the terminal UI to close…", idle: "Ready", busy: "Working…" }[s.phase]
      ?? (s.why ? `Exited: ${s.why}` : `Exited (${s.code ?? "signal"})`);
    const usage = state?.usage?.context_tokens && state.usage.context_window
      ? `${Math.round((100 * state.usage.context_tokens) / state.usage.context_window)}% context` : null;
    return h_flex().h(40).flex_none().px(12).gap(8).items_center().border_b_1().border_color(t.border)
      .child(div().font_medium().child(this.chat.agent ?? AGENTS[this.agent] ?? "Chat"))
      .child(div().flex_1().min_w(0).truncate().text_color(stand.phase === "failed" || exited ? t.ansi1 : t.dim).child(what))
      .when(Boolean(state?.model), (h) => h.child(div().text_color(t.dim).child(state.model)))
      .when(Boolean(usage), (h) => h.child(div().text_color(t.dim).child(usage)))
      .when(stand.phase === "ended" || stand.phase === "failed" || exited, (h) => h.child(button(t, "t4-chat-again", { variant: "outline", size: "xs", text: "Start again", disabled: this.restart, act: (cx) => this.again(cx) })))
      .when(linked && s.phase === "busy", (h) => h.child(button(t, "t4-chat-stop", { variant: "outline", size: "xs", text: "Stop", act: () => this.send({ t: "stop" }) })));
  }

  item(t, it) {
    const id = `item-${it.id}`;
    switch (it.kind) {
      case "user":
        return v_flex().id(id).items_end().gap(2)
          .when(Boolean(it.from), (v) => v.child(div().text_size(ui(11)).text_color(t.dim).child(`from ${it.from}`)))
          .child(div().max_w("80%").px(12).py(8).rounded(8).bg(t.raised).child(it.text));
      case "text":
        return div().id(id).when(it.thinking, (d) => d.text_color(t.dim).italic()).when(it.parent != null, (d) => d.pl(16)).child(it.text);
      case "tool":
        return this.tool(t, id, it);
      case "ask":
        return this.ask(t, id, it);
      case "notice":
        return div().id(id).text_size(ui(12)).text_color(it.level === "info" ? t.dim : t.ansi1).child(it.text);
      default:
        return div().id(id);
    }
  }

  tool(t, id, it) {
    const mark = { running: "…", ok: "✓", failed: "✗", stopped: "■" }[it.status];
    const name = typeof it.call === "string" ? it.call : it.call ? it.call.title ?? it.call.name : "Tool";
    return v_flex().id(id).gap(4).when(it.parent != null, (v) => v.pl(16))
      .child(h_flex().gap(8).items_center().text_color(t.dim)
        .child(div().w(12).flex_none().text_color(it.status === "failed" ? t.ansi1 : t.dim).child(mark))
        .child(div().min_w(0).truncate().child(name)))
      .when(Boolean(it.output), (v) => v.child(div().ml(20).px(8).py(6).rounded(6).bg(t.raised).text_size(ui(12)).text_color(t.dim)
        .child(it.output.split("\n").slice(-6).join("\n"))));
  }

  ask(t, id, it) {
    const answer = (a) => this.send({ t: "answer", id: it.id, answer: a });
    const pick = (label, i) => button(t, `${id}-${i}`, { variant: "outline", size: "xs", surface: "card", text: label, act: () => answer({ pick: i }) });
    const q = it.ask === "question" && it.questions.length === 1 && !it.questions[0].multiple ? it.questions[0] : null;
    const [title, buttons] = it.ask === "permission" ? [it.title, it.choices.map((c, i) => pick(c.label, i))]
      : it.ask === "choose" ? [it.message ? `${it.title}\n${it.message}` : it.title, it.options.map(pick)]
      : it.ask === "input" ? [`${it.title}\nAnswer in the message box.`, []]
      : q ? [q.text, q.options.map((o, i) => button(t, `${id}-${i}`, { variant: "outline", size: "xs", surface: "card", text: o.label, act: () => answer({ answers: [{ options: [i] }] }) }))]
      : [it.questions.map((x) => x.text).join("\n"), []];
    return v_flex().id(id).p(12).gap(8).rounded(8).border_1().border_color(t.border).bg(t.popover)
      .child(div().child(title))
      .child(h_flex().flex_wrap().gap(8).children(buttons)
        .child(button(t, `${id}-dismiss`, { variant: "ghost", size: "xs", surface: "card", text: "Dismiss", act: () => answer("dismiss") })));
  }

  queued(t, m) {
    return h_flex().id(`queued-${m.id}`).gap(8).items_center().justify_end().text_color(t.dim)
      .child(div().text_size(ui(11)).child("Queued"))
      .child(div().max_w("70%").truncate().child(m.text))
      .child(button(t, `queued-${m.id}-cancel`, { variant: "ghost", size: "xs", surface: "card", text: "Cancel", act: () => this.send({ t: "cancel", id: m.id }) }));
  }

  composer(t) {
    const ask = this.inputAsk();
    return v_flex().flex_none().p(12).gap(6).border_t_1().border_color(t.border)
      .child(Textarea.new(this.input).w_full().px(11).py(7).rounded(8).border_1().border_color(t.input).accessibility_label(ask ? ask.title : "Message"))
      .child(div().text_size(ui(11)).text_color(t.dim).child(ask ? "Enter answers" : "Enter sends · ⌥Enter steers into the run · Esc stops"));
  }
}
