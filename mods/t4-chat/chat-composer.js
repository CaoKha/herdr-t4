// The composer, after T3 Code's (docs/internals/specs/chat.md): the queued messages over it, the panel of an open question
// or choice on its top edge, the message box, and its footer with the model and mode pickers, the context used and the
// send or stop button.
import { div, svg } from "gpui-kit";
import { v_flex, h_flex, Textarea, TextView } from "gpui-base";
import { alpha } from "./color.js";
import { button, ghostButton } from "./button.js";
import { inlineMenu } from "./inline-menu.js";
import { menuRow } from "./menu-row.js";
import { glow, tip } from "./tip.js";
import { ui } from "./layout-settings.js";
import { COLUMN, icon } from "./timeline.js";

export const inputAsk = (chat) => chat.items.find((x) => x.kind === "ask" && x.ask === "input") ?? null;
/** The open question or choice, which has its panel on the composer. */
export const panelAsk = (chat) => chat.items.find((x) => x.kind === "ask" && (x.ask === "question" || x.ask === "choose")) ?? null;

/**
 * One question's answer, as T3's: what was typed (where the question takes it) goes in place of the pick where only one
 * goes, beside the picks where several do; nothing picked or typed is no answer yet (null), which the host refuses.
 * @param {{ multiple: boolean, other: boolean }} q @param {Set<number>} picks @param {string} typed
 */
export function answerOf(q, picks, typed) {
  const other = q.other ? typed.trim() : "";
  const options = other && !q.multiple ? [] : [...picks].sort((a, b) => a - b);
  if (!other && !options.length) return null;
  return other ? { options, other } : { options };
}

/** The commands a message typed so far as `/query` can become, at most `max`: names that start with the query, then
 *  names that have it. None once anything follows the name. */
export function slashMatches(text, commands, max = 8) {
  const m = /^\/(\S*)$/.exec(text);
  if (!m || !commands?.length) return [];
  const q = m[1].toLowerCase(), name = (c) => c.name.toLowerCase();
  return [...commands.filter((c) => name(c).startsWith(q)), ...commands.filter((c) => !name(c).startsWith(q) && name(c).includes(q))].slice(0, max);
}

/** "42%" of the context window, one decimal under 10. */
export function contextUsed(usage) {
  if (!usage?.context_tokens || !usage.context_window) return null;
  const p = (100 * usage.context_tokens) / usage.context_window;
  return `${p < 10 ? p.toFixed(1) : Math.round(p)}%`;
}

const tokens = (n) => (n < 1000 ? String(n) : n < 10000 ? `${(n / 1000).toFixed(1)}k` : `${Math.round(n / 1000)}k`);

function queued(view, t, m) {
  const id = `queued-${m.id}`;
  return v_flex().id(id).items_end().gap(2)
    .child(div().max_w("80%").px(12).py(8).rounded(16).border_1().border_dashed().border_color(alpha(t.muted, "66")).text_color(t.muted).child(m.text))
    .child(dismiss(view, t, `${id}-cancel`, "Remove from the queue", () => view.send({ t: "cancel", id: m.id })));
}

function dismiss(view, t, id, label, act) {
  return tip(view, t, id, label, ghostButton(view, t, id, { icon: icon("x"), label, act }));
}

function option(view, t, id, { label, description, picked, several, act }) {
  const box = div().size(16).flex_none().mt(3).border_1().border_color(picked ? t.solid : t.input).bg(picked ? t.solid : t.background)
    .when(several, (b) => b.rounded(4).when(picked, (c) => c.flex().items_center().justify_center().child(svg(icon("check")).size(12).text_color(t.solid_foreground))))
    .when(!several, (b) => b.rounded_full().when(picked, (c) => c.flex().items_center().justify_center().child(div().size(6).rounded_full().bg(t.solid_foreground))));
  return h_flex().id(id).gap(10).items_start().py(6).pl(6).pr(6).rounded(6).cursor_pointer().text_color(picked ? t.foreground : alpha(t.foreground, "b3"))
    .hover((s) => s.bg(alpha(t.foreground, "0a"))).on_click((_e, cx) => act(cx))
    .child(box)
    .child(v_flex().flex_1().min_w(0).child(div().text_size(ui(14)).font_medium().child(label))
      .when(Boolean(description), (v) => v.child(div().text_size(ui(11)).text_color(t.dim).child(description))));
}

function panel(view, t, ask) {
  const id = `ask-${ask.id}`, choose = ask.ask === "choose", state = choose ? null : view.asking(ask);
  const questions = choose ? null : ask.questions, q = choose ? null : questions[state.at];
  const head = choose ? ask.title : q.header ?? `Question ${state.at + 1}`;
  const text = choose ? ask.message : q.text;
  const options = choose ? ask.options.map((label) => ({ label, description: null })) : q.options;
  const last = choose || state.at === questions.length - 1;
  // Typed text takes the pick's place where only one goes.
  const typedOver = Boolean(q?.other && !q.multiple && view.other.value().trim());
  return v_flex().id(id).mx(22).mb(-1).rounded_t(16).border_1().border_color(t.border).bg(t.popover).text_size(ui(12))
    .child(h_flex().px(16).pt(6).gap(8).items_center().text_color(t.dim)
      .child(div().flex_1().min_w(0).truncate().child(head))
      .when(!choose && questions.length > 1, (h) => h.child(div().child(`${state.at + 1}/${questions.length}`)))
      .child(dismiss(view, t, `${id}-dismiss`, "Dismiss", () => view.answer(ask.id, "dismiss"))))
    .child(v_flex().id(`${id}-body`).max_h(384).overflow_y_scroll().pl(22).pr(16).pb(4)
      .when(Boolean(text), (v) => v.child(div().pt(8).text_color(alpha(t.foreground, "d9")).child(TextView.markdown(`${id}-text`, text).selectable(true).scrollable(false).text_size(ui(14)).on_selection_change((selection) => view.selected(`${id}-text`, selection)).on_mouse_down("right", (_e, cx) => view.openContextMenu(cx)))))
      .child(v_flex().mt(6).children(options.map((o, i) => option(view, t, `${id}-option-${i}`, {
        label: o.label, description: o.description, several: Boolean(q?.multiple), picked: !choose && !typedOver && state.picks[state.at].has(i),
        act: (cx) => (choose ? view.answer(ask.id, { pick: i }) : view.pick(ask, i, cx)),
      }))))
      // Its own field, so a message being written in the box below stays apart from the answer.
      // While a model or mode menu is open its keys are the menu's here too.
      .when(Boolean(q?.other), (v) => v.child(div().id(`${id}-other`).mt(6).px(6).when(!view.menu, (d) => d.key_context("T4ChatAnswer"))
        .child(Textarea.new(view.other).w_full().text_size(ui(14)).accessibility_label("Your own answer")))))
    .when(!choose, (v) => v.child(h_flex().px(16).pb(8).gap(8).justify_end()
      .when(state.at > 0, (h) => h.child(button(t, `${id}-back`, { variant: "outline", size: "xs", surface: "card", text: "Previous", act: (cx) => view.step(ask, -1, cx) })))
      .child(button(t, `${id}-next`, { variant: "primary", size: "xs", surface: "card", disabled: !answerOf(q, state.picks[state.at], view.other.value()),
        text: last ? (questions.length > 1 ? "Submit answers" : "Submit answer") : "Next question", act: (cx) => view.step(ask, 1, cx) }))));
}

function primary(view, t, { busy, typed, linked, answers }) {
  const stop = busy && !typed && !answers, id = stop ? "t4-chat-stop" : "t4-chat-send";
  const label = stop ? "Stop" : answers ? "Answer" : busy ? "Queue the message" : "Send";
  const off = !linked || (!stop && !typed);
  const el = div().id(id).size(32).flex_none().rounded_full().flex().items_center().justify_center()
    .bg(off ? alpha(t.foreground, "1f") : t.solid).text_color(off ? t.dim : t.solid_foreground)
    .when(!off, (b) => b.cursor_pointer().hover((s) => s.opacity(0.9)).on_click((_e, cx) => (stop ? view.send({ t: "stop" }) : view.submit("send", cx))))
    .role("button").accessibility_label(label)
    .child(stop ? div().size(8).rounded(2).bg(t.solid_foreground) : svg(icon("arrow-up")).size(14));
  return tip(view, t, id, label, el.on_hover(glow(view, id)), { hint: stop ? "Esc" : null });
}

function modelLabel(agent, { id, name }) {
  // Pi's host qualifies every model ID as provider/id, and the model ID can contain slashes itself.
  const slash = agent === "pi" ? id.indexOf("/") : -1;
  return slash > 0 ? `${id.slice(0, slash)}/${name || id.slice(slash + 1)}` : name ?? id;
}

function footer(view, t, chat) {
  const state = chat.state, busy = chat.status.phase === "busy", typed = Boolean(view.input.value().trim());
  const models = state?.models ?? [], modes = state?.modes ?? [];
  const model = models.find((m) => m.id === state?.model);
  const used = contextUsed(state?.usage);
  const set = (setting, value) => view.send({ t: "set", setting, value });
  return h_flex().px(8).pb(8).gap(8).items_center()
    .child(div().flex_1())
    .child(h_flex().gap(2).items_center()
      .when(models.length > 0, (h) => h.child(inlineMenu(view, t, "t4-chat-model", { label: "Model", text: model?.name ?? state.model ?? "Model", wide: true, up: true,
        maxWidth: 360,
        scroll: { rows: 10, handle: view.modelMenuScroll },
        items: models.map((m) => ({ label: modelLabel(view.agent, m), trail: m.id === state.model ? svg(icon("check")).size(14).text_color(t.muted) : null, pick: () => set("model", m.id) })) })))
      .when(modes.length > 0, (h) => h.child(inlineMenu(view, t, "t4-chat-mode", { label: "Mode", text: modes.find((m) => m.id === state.mode)?.label ?? "Mode", wide: true, up: true,
        items: modes.map((m) => ({ label: m.label, trail: m.id === state.mode ? svg(icon("check")).size(14).text_color(t.muted) : null, pick: () => set("mode", m.id) })) }))))
    .when(Boolean(used), (h) => h.child(tip(view, t, "t4-chat-context", `Context window: ${used} · ${tokens(state.usage.context_tokens)}/${tokens(state.usage.context_window)}`,
      div().id("t4-chat-context").h(28).px(6).flex().items_center().rounded(8).text_size(ui(12)).text_color(t.dim).child(used).on_hover(glow(view, "t4-chat-context")))))
    .child(primary(view, t, { busy, typed, linked: Boolean(view.link) && !view.clearing, answers: Boolean(inputAsk(chat)) }));
}

// The commands for the `/` being typed, on the box's top edge as a question's panel, in menu rows.
function slashPanel(view, t, items) {
  return v_flex().id("t4-chat-slash").mx(22).mb(-1).p(4).rounded_t(16).border_1().border_color(t.border).bg(t.popover)
    .children(items.map((c, i) => menuRow(view, t, `t4-chat-slash-${i}`, {
      at: [view.slash, "at", i],
      label: h_flex().gap(8).min_w(0).child(div().flex_none().child(`/${c.name}`))
        .when(Boolean(c.description), (h) => h.child(div().flex_1().min_w(0).truncate().text_size(ui(12)).text_color(t.dim).child(c.description))),
      pick: (cx) => { view.pickSlash(c); cx.notify(); },
      also: (row) => row.accessibility_label(`/${c.name}`),
    })));
}

export function composer(view, t, chat) {
  const ask = panelAsk(chat), input = inputAsk(chat), slash = view.slashItems();
  // Inside it, while commands show, the keys that pick one win over sending and stopping.
  return h_flex().when(slash.length > 0, (h) => h.key_context("T4ChatSlash")).flex_none().w_full().px(16).pt(8).pb(16).justify_center().child(v_flex().w_full().max_w(COLUMN)
    .when(chat.queue.length > 0, (v) => v.child(v_flex().pb(16).gap(12).children(chat.queue.map((m) => queued(view, t, m)))))
    .when(Boolean(ask), (v) => v.child(panel(view, t, ask)))
    .when(slash.length > 0, (v) => v.child(slashPanel(view, t, slash)))
    .child(v_flex().rounded(16).border_1().border_color(t.border).bg(t.raised).shadow_xs()
      .child(div().px(16).pt(16).pb(8).child(Textarea.new(view.input).w_full().text_size(ui(14)).accessibility_label(input ? input.title : "Message")))
      .when(Boolean(input), (v) => v.child(h_flex().px(16).pb(4).gap(8).items_center().text_size(ui(12)).text_color(t.dim)
        .child(div().flex_1().min_w(0).truncate().child(input.title)).child(dismiss(view, t, `ask-${input.id}-dismiss`, "Dismiss", () => view.answer(input.id, "dismiss")))))
      .child(footer(view, t, chat))));
}
