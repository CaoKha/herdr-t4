// The chat's rows, after T3 Code's timeline (docs/internals/specs/chat.md): the person's messages in bubbles at the end,
// the agent's text as Markdown, its thinking and tool calls as one-line rows that open on a click, asks for permission
// as a row waiting for an answer, notices, and after a turn the files it changed. Files, the changes and a long output
// open where the layout shows them (handoff.js).
import { div, svg } from "gpui-kit";
import { v_flex, h_flex, TextView } from "gpui-base";
import { settings } from "herdr";
import { alpha } from "./color.js";
import { ui } from "./layout-settings.js";
import { turnEdits } from "./handoff.js";

export const icon = (name) => `mods/t4-chat/icons/${name}.svg`;
/** The column rows and composer share, as T3's chat lane. */
export const COLUMN = 736;
const TEXT = 14;

/** What a tool row says: the call's title, else its name. A result that came before its call is a "Tool". */
export function toolLabel(call) {
  if (typeof call === "string") return call;
  return call ? call.title ?? call.name : "Tool";
}

export function toolIcon(call) {
  const name = (typeof call === "string" ? call : call?.name ?? "").toLowerCase();
  if (/bash|shell|command|exec/.test(name)) return "terminal";
  if ((typeof call === "object" && call?.edits) || /edit|write|patch/.test(name)) return "file-pen";
  if (/read|grep|glob|search|find|^ls$/.test(name)) return "eye";
  return "wrench";
}

export function thoughtLabel(text) {
  for (let at = 0; at < text.length; ) {
    const end = text.indexOf("\n", at), stop = end < 0 ? text.length : end;
    const line = text.slice(at, stop).replace(/[*_#`>]/g, "").trim();
    if (line) return line;
    if (end < 0) break;
    at = end + 1;
  }
  return "Thinking";
}

const thoughtLabels = new WeakMap();
function cachedThoughtLabel(item) {
  const cached = thoughtLabels.get(item);
  if (cached?.text === item.text) return cached.label;
  const label = thoughtLabel(item.text);
  thoughtLabels.set(item, { text: item.text, label });
  return label;
}

const mono = () => String(settings()?.font_family ?? "") || "Menlo";
const markdown = (view, id, text) => TextView.markdown(id, text).selectable(true).scrollable(false).text_size(ui(TEXT))
  .on_selection_change((selection) => view.selected(id, selection))
  .on_mouse_down("right", (_e, cx) => view.openContextMenu(cx))
  .on_link_click((url, cx) => view.openLink(url, cx));
const mark = (t, name, color = t.muted, size = 16) => svg(icon(name)).size(size).flex_none().text_color(color);

/**
 * The row of `id` that opens it: its icon in a 24 slot, its label, and the chevron when there's more to see.
 * @param {any} view @param {any} t @param {string} id
 * @param {{ name: string, color?: string, label: string, open: boolean, more: boolean, trail?: any }} o
 */
function foldRow(view, t, id, { name, color = t.muted, label, open, more, trail = null }) {
  return h_flex().id(`${id}-row`).min_h(ui(24)).px(2).gap(6).items_center().rounded(6).text_color(t.dim)
    .when(more, (r) => r.cursor_pointer().hover((s) => s.bg(alpha(t.foreground, "0a"))).on_click((_e, cx) => view.toggle(id, cx)))
    .child(mark(t, name, color).ml(4).mr(4))
    .child(div().flex_1().min_w(0).truncate().child(label))
    .when(Boolean(trail), (r) => r.child(trail))
    .when(more, (r) => r.child(mark(t, open ? "chevron-down" : "chevron-right", t.muted, 12).opacity(0.7)));
}

function user(view, t, id, it) {
  return v_flex().id(id).pb(16).items_end().gap(4)
    .when(Boolean(it.from), (v) => v.child(div().mr(4).text_size(ui(11)).text_color(alpha(t.dim, "b3")).child(`From ${it.from}`)))
    .child(div().max_w("80%").p(12).rounded(16).bg(alpha(t.foreground, "0d")).child(markdown(view, `${id}-text`, it.text)));
}

function thought(view, t, id, it, live) {
  const open = view.open.has(id);
  const row = foldRow(view, t, id, { name: "lightbulb", label: live ? "Thinking" : cachedThoughtLabel(it), open, more: Boolean(it.text) });
  if (!open) return row.mb(8);
  return v_flex().id(id).pb(8).child(row)
    .child(div().id(`${id}-body`).ml(28).py(4).max_h(384).overflow_y_scroll().text_color(t.dim).child(markdown(view, `${id}-text`, it.text)));
}

/** A path as the chat's folder names it. */
const shortPath = (view, path) => { const cwd = view.cwd.replace(/\/$/, ""); return path.startsWith(`${cwd}/`) ? path.slice(cwd.length + 1) : path; };

function fileLink(view, t, id, path) {
  return div().id(id).cursor_pointer().text_color(t.dim).hover((s) => s.underline().text_color(t.foreground))
    .on_click((_e, cx) => view.openFile(path, cx)).child(shortPath(view, path));
}

function tool(view, t, id, it) {
  const open = view.open.has(id), failed = it.status === "failed", paths = it.call?.paths ?? [];
  const trail = failed ? mark(t, "x", t.ansi1, 12) : it.status === "stopped" ? div().text_size(ui(12)).text_color(t.muted).child("Stopped") : null;
  const row = foldRow(view, t, id, { name: toolIcon(it.call), color: failed ? t.ansi1 : t.muted, label: toolLabel(it.call), open, more: Boolean(it.output || paths.length), trail });
  if (!open && it.parent == null) return row.mb(2);
  return v_flex().id(id).pb(2).when(it.parent != null, (v) => v.pl(28))
    .child(row)
    .when(open && paths.length > 0, (v) => v.child(v_flex().ml(28).mt(2).mb(4).font_family(mono()).text_size(ui(12))
      .children(paths.map((p, i) => fileLink(view, t, `${id}-path-${i}`, p)))))
    .when(open && Boolean(it.output), (v) => {
      const shown = it.output.split("\n").length;
      const shortened = it.shortened ?? it.lines > shown;
      const earlier = it.lines > shown ? `… ${it.lines - shown} earlier lines` : "… earlier output";
      // The whole output is the host's file, there while the host that wrote it runs.
      const whole = view.stand.phase === "linked";
      return v.child(v_flex().id(`${id}-output`).ml(28).mt(2).mb(6).pb(8).max_h(256).overflow_y_scroll()
        .font_family(mono()).text_size(ui(13)).text_color(t.dim)
        .when(shortened, (o) => o.child(!whole ? div().text_color(t.muted).child(earlier)
          : div().id(`${id}-whole`).cursor_pointer().text_color(t.muted).hover((s) => s.underline().text_color(t.foreground))
            .on_click((_e, cx) => view.showOutput(it.id, cx)).child(`${earlier} · Show all in a terminal`)))
        .child(div().child(it.output)));
    });
}

/** The files a turn changed, each opening as its link would, and its changes in Review. */
function changes(view, t, id, paths) {
  return v_flex().id(id).pb(8).px(2).gap(2).text_size(ui(12))
    .child(h_flex().gap(6).items_center()
      .child(div().w(24).h(24).flex_none().flex().items_center().justify_center().child(mark(t, "file-pen")))
      .child(div().text_color(t.dim).child(paths.length === 1 ? "Changed 1 file" : `Changed ${paths.length} files`))
      .child(div().text_color(t.muted).child("·"))
      .child(answerLink(t, `${id}-review`, "Review", true, (cx) => view.review(cx))))
    .child(h_flex().ml(30).gap(12).flex_wrap().font_family(mono()).children(paths.map((p, i) => fileLink(view, t, `${id}-file-${i}`, p))));
}

function answerLink(t, id, label, strong, act) {
  return div().id(id).cursor_pointer().text_color(strong ? t.foreground : t.dim).when(strong, (d) => d.font_medium())
    .hover((s) => s.underline()).on_click((_e, cx) => act(cx)).child(label);
}

function permission(view, t, id, it) {
  const links = it.choices.map((c, i) => answerLink(t, `${id}-choice-${i}`, c.label, c.kind !== "deny", () => view.answer(it.id, { pick: i })));
  return v_flex().id(id).pb(8)
    .child(h_flex().gap(6).items_start().px(2)
      .child(div().w(24).h(24).flex_none().flex().items_center().justify_center().child(mark(t, toolIcon(it.tool))))
      .child(div().id(`${id}-detail`).flex_1().min_w(0).py(2).max_h(160).overflow_y_scroll().font_family(mono()).text_size(ui(12)).line_height(ui(20)).child(it.title)))
    .child(h_flex().ml(30).gap(4).flex_wrap().items_center().text_size(ui(12))
      .child(mark(t, "shield", t.blocked, 12)).child(div().text_color(t.blocked).child("Waiting for approval")).child(div().text_color(t.muted).child("·"))
      .children(links.flatMap((l, i) => (i ? [div().text_color(t.muted).child("·"), l] : [l]))));
}

function notice(t, id, it) {
  if (it.level === "info") {
    const line = () => div().flex_1().h(1).bg(alpha(t.border, "b3"));
    return h_flex().id(id).pt(4).pb(8).gap(12).items_center().text_size(ui(12)).text_color(t.muted).child(line()).child(div().max_w("80%").child(it.text)).child(line());
  }
  const color = it.level === "error" ? t.ansi1 : t.blocked;
  return h_flex().id(id).pb(8).px(2).gap(6).items_start()
    .child(div().w(24).h(24).flex_none().flex().items_center().justify_center().child(mark(t, "circle-alert", color)))
    .child(div().flex_1().min_w(0).py(2).text_color(alpha(t.foreground, "cc")).child(it.text));
}

/**
 * The chat's rows, oldest first. `view`: `open` (the ids of the rows opened), `toggle(id, cx)`, `answer(id, answer)`, its
 * `cwd`, `stand` and the hand-offs (`openLink`, `openFile`, `review`, `showOutput`). A question or a choice is answered
 * in the composer's panel, an input in the composer, so neither has a row.
 */
export function rows(view, t, chat, from = 0, to = chat.items.length) {
  const busy = chat.status.phase === "busy", last = chat.items.at(-1);
  const out = [], edits = turnEdits(chat.items, busy);
  for (let i = Math.max(0, from); i < Math.min(to, chat.items.length); i++) {
    const it = chat.items[i], id = `item-${it.id}`;
    if (it.kind === "user") out.push(user(view, t, id, it));
    else if (it.kind === "text" && it.thinking) out.push(thought(view, t, id, it, busy && it === last));
    else if (it.kind === "text") out.push(div().id(id).px(4).pt(2).pb(8).when(it.parent != null, (d) => d.pl(32)).child(markdown(view, `${id}-text`, it.text)));
    else if (it.kind === "tool") out.push(tool(view, t, id, it));
    else if (it.kind === "ask" && it.ask === "permission") out.push(permission(view, t, id, it));
    else if (it.kind === "notice") out.push(notice(t, id, it));
    if (edits.has(i)) out.push(changes(view, t, `${id}-changes`, edits.get(i)));
  }
  if (busy && to >= chat.items.length) out.push(div().id("working").h(ui(24)).px(4).flex().items_center().text_color(t.muted).child("Working…"));
  return out;
}
