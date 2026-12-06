// Usage limits: Claude Code's and Codex's plan windows, as T3 Code's thread details show them (chat/ThreadDetailsUsage.tsx),
// and Pi's, which are OpenCode Go's, the plan its key runs on. Each read with that program's own sign-in on this computer. A
// token lives only in the call that sends it: never kept, drawn, logged or put in a program's arguments.
import { div, image } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { exec, window, openOverlay } from "herdr";
import { closedKey } from "./store.js";
import { alpha } from "./color.js";
import { ui, zoom } from "./layout-settings.js";

export const USAGE_CLOSED = closedKey("t3-chrome", "usage");
// The Details card's width (docs/internals/specs/details.md), as T3 shows these rows in its thread details.
const CARD_W = 280;
const MINUTE = 60_000, HOUR = 60 * MINUTE, DAY = 24 * HOUR;
const PROGRAMS = [
  { key: "claude", name: "Claude Code", icon: "icons/claude.svg", rows: 2 },
  { key: "codex", name: "Codex", icon: "icons/codex.svg", rows: 2 },
  // Pi's key is to OpenCode Go, so its rows are that plan's, named above them.
  { key: "pi", name: "Pi", icon: "icons/pi.svg", rows: 3, plan: "OpenCode Go" },
];
// A section: 8 above and below, its name, its plan's name when the rows are another's, and its widest windows of two lines each.
const ROW_H = () => ui(20) + ui(16) + 4;
const sectionH = (p) => 16 + ui(24) + (p.plan ? ui(16) : 0) + p.rows * ROW_H();
const cardH = () => PROGRAMS.reduce((h, p) => h + sectionH(p), 0) + (PROGRAMS.length - 1) + 2;
// The last read of each, for this run in the JS context the mods share: an opening draws it at once and reads again.
// Per program: undefined not read yet, null not signed in, { note } unreadable, { windows, at }; either with `wait`, the
// time a refusal for asking too often lets it ask again.
const last = () => (globalThis.t3Usage ??= {});

/** What to keep once `got` is read at `now`: a refusal for asking too often keeps the last figures. */
function settle(prev, got, now) {
  if (got?.busy === undefined) return got?.windows ? { ...got, at: now } : got;
  const wait = now + got.busy;
  return prev?.windows ? { ...prev, wait } : { note: "Too many reads just now. Try again shortly.", wait };
}
// Each service limits how often one account asks, the program's own reads included (Claude Code's /usage).
const due = (prev, now) => !(prev?.wait > now) && !(prev?.windows && now - prev.at < MINUTE);

/** `used` percent of a window `mins` long that resets at `resetsAt` (ms), named for its length as T3 does. */
function limit(used, resetsAt, mins, fallback) {
  if (typeof used !== "number") return null;
  const label = mins >= 28 * 24 * 60 ? "Monthly" : mins >= 24 * 60 ? "Weekly" : mins > 0 ? "Session" : fallback;
  return { label, left: Math.round(100 - Math.max(0, Math.min(100, used))), resetsAt: Number.isFinite(resetsAt) ? resetsAt : null };
}

/** Anthropic's /api/oauth/usage: `utilization` 0–100 and an ISO `resets_at` per window. */
export const claudeWindows = (body) => [
  limit(body?.five_hour?.utilization, Date.parse(body?.five_hour?.resets_at), 5 * 60, "Session"),
  limit(body?.seven_day?.utilization, Date.parse(body?.seven_day?.resets_at), 7 * 24 * 60, "Weekly"),
].filter(Boolean);

/** ChatGPT's wham/usage: `used_percent` 0–100, `reset_at` in seconds, `limit_window_seconds` per window. */
export const codexWindows = (body) => [["primary_window", "Session"], ["secondary_window", "Weekly"]].map(([key, fallback]) => {
  const w = body?.rate_limit?.[key];
  return w && limit(w.used_percent, w.reset_at * 1000, (w.limit_window_seconds ?? 0) / 60, fallback);
}).filter(Boolean);

/** OpenCode Go's /inference/go/v1/usage: a meter per limit, `percent` 0–100 used and an ISO `resetsAt`. */
export const opencodeWindows = (body) => [["rolling", "Session"], ["weekly", "Weekly"], ["monthly", "Monthly"]].map(([key, label]) => {
  const w = body?.usage?.[key];
  return w && limit(w.percent, Date.parse(w.resetsAt), 0, label);
}).filter(Boolean);

/** As T3's formatDuration: `3d 8h`, `2h 14m`, `5m`. */
export function resetsIn(ms) {
  const left = Math.max(0, ms), d = Math.floor(left / DAY), h = Math.floor((left % DAY) / HOUR), m = Math.floor((left % HOUR) / MINUTE);
  return d > 0 ? `${d}d ${h}h` : h > 0 ? `${h}h ${m}m` : `${m}m`;
}

const json = (text) => { try { return JSON.parse(text); } catch { return null; } };
const cat = (path) => exec("sh", ["-c", `cat "${path}"`], { timeout: 5000 }).then((r) => (r.code === 0 ? json(r.stdout) : null), () => null);

async function ask(url, headers, program, windows, refused) {
  let res;
  try { res = await fetch(url, { headers }); } catch { return { note: "Couldn't reach the usage service." }; }
  // Claude Code and Codex renew their own sign-in while they run; renewing it here would sign them out.
  if (res.status === 401 || res.status === 403) return { note: refused ?? `Sign-in expired. Start ${program} to renew it.` };
  if (res.status === 429) return { busy: Number(res.headers.get("retry-after")) * 1000 || MINUTE };
  if (!res.ok) return { note: `Couldn't read limits (HTTP ${res.status}).` };
  const body = await res.json().catch(() => null), found = body && windows(body);
  return found?.length ? { windows: found } : { note: "This account has no plan limits." };
}

/** Claude Code's sign-in: the Keychain item it keeps on macOS, else its credentials file. */
export async function readClaude() {
  const kept = window()?.platform === "macos"
    ? await exec("security", ["find-generic-password", "-s", "Claude Code-credentials", "-w"], { timeout: 5000 }).then((r) => (r.code === 0 ? json(r.stdout) : null), () => null)
    : null;
  const login = (kept ?? await cat("${CLAUDE_CONFIG_DIR:-$HOME/.claude}/.credentials.json"))?.claudeAiOauth;
  if (!login?.accessToken) return null;
  if (login.expiresAt && login.expiresAt < Date.now()) return { note: "Sign-in expired. Start Claude Code to renew it." };
  return ask("https://api.anthropic.com/api/oauth/usage", { Authorization: `Bearer ${login.accessToken}`, "anthropic-beta": "oauth-2025-04-20" }, "Claude Code", claudeWindows);
}

/** Codex's ChatGPT sign-in; an API key has no plan limits, so it reads as not signed in. */
export async function readCodex() {
  const tokens = (await cat("${CODEX_HOME:-$HOME/.codex}/auth.json"))?.tokens;
  if (!tokens?.access_token) return null;
  return ask("https://chatgpt.com/backend-api/wham/usage",
    { Authorization: `Bearer ${tokens.access_token}`, ...(tokens.account_id ? { "ChatGPT-Account-Id": tokens.account_id } : {}) }, "Codex", codexWindows);
}

/** Pi's key to OpenCode Go (`$PI_CODING_AGENT_DIR`): a key, so no expiry to renew, but no other way back either. */
export async function readPi() {
  const key = (await cat("${PI_CODING_AGENT_DIR:-$HOME/.pi/agent}/auth.json"))?.["opencode-go"]?.key;
  if (!key) return null;
  return ask("https://opencode.ai/inference/go/v1/usage", { Authorization: `Bearer ${key}` }, "Pi", opencodeWindows,
    "OpenCode Go refuses Pi's key. Connect it again in Pi.");
}

/** The popup, above the footer's button `b` (zoomed px) with left edges together; its card sits at the bottom of its room. */
export function openUsage(b) {
  const z = zoom(), h = cardH();
  openOverlay({ mod: "t3-chrome", kind: "popup", frame: "none", width: CARD_W, height: h,
    ...(b ? { at: { x: b.x, y: b.y - (4 + h) * z } } : {}), props: { part: "usage" } });
}

/** Reads each again on an opening when due; the countdowns move with the minute. */
export function usageInit(view, cx) {
  view.usage = { ...last() };
  const now = Date.now();
  for (const { key, read } of [{ key: "claude", read: readClaude }, { key: "codex", read: readCodex }, { key: "pi", read: readPi }]) {
    if (due(last()[key], now)) cx.spawn(async (cx) => {
      const got = await read().catch(() => ({ note: "Couldn't read limits." }));
      last()[key] = view.usage[key] = settle(last()[key], got, Date.now());
      cx.notify();
    });
  }
  cx.timer.every(MINUTE, (cx) => cx.notify());
}

// As T3's limitTone: amber at 20% left, red at 10%.
const tone = (t, left) => (left <= 10 ? t.ansi1 : left <= 20 ? t.ansi3 : null);

const windowRow = (t, key, w, now) => {
  const hue = tone(t, w.left), reset = w.resetsAt && w.resetsAt > now ? `Resets in ${resetsIn(w.resetsAt - now)}` : "";
  return v_flex().id(`usage-${key}-${w.label}`).px(10).py(2)
    .role("meter").accessibility_label(`${w.label}: ${w.left}% left${reset ? `. ${reset}` : ""}`)
    .child(h_flex().h(ui(20)).gap(12).items_center()
      .child(div().w(56).flex_none().truncate().text_color(t.dim).child(w.label))
      // T3's hairline: a 3px groove, its fill the share left, never thinner than 6.
      .child(div().relative().flex_1().min_w(24).h(3).rounded_full().bg(alpha(t.dim, "40"))
        .when(w.left > 0, (el) => el.child(div().absolute().top(0).left(0).h(3).min_w(6).w(`${w.left}%`).rounded_full().bg(hue ?? alpha(t.foreground, "cc")))))
      // As wide as "100% left", so every bar ends on one edge.
      .child(div().w(ui(60)).flex_none().text_right().whitespace_nowrap().font_medium().text_color(hue ?? t.foreground).child(`${w.left}% left`)))
    .child(div().h(ui(16)).pl(68).whitespace_nowrap().text_color(t.dim).child(reset));
};

const note = (t, id, text) => div().id(id).min_h(ui(24)).px(10).py(4).text_color(t.dim).child(text);
// A program's rows are another plan's: its name, 16 high, above them.
const planName = (t, id, text) => div().id(id).h(ui(16)).pl(10).whitespace_nowrap().text_color(t.dim).child(text);

export function usageView(view, t) {
  const u = view.usage ?? {}, now = Date.now();
  const shown = PROGRAMS.filter((p) => u[p.key] !== null);
  const section = (p) => {
    const got = u[p.key];
    return v_flex().id(`usage-${p.key}`).py(8)
      .child(h_flex().h(ui(24)).px(10).gap(8).items_center().font_medium().text_color(t.dim)
        .child(image(p.icon).size(14).flex_none()).child(p.name))
      .children(got === undefined ? [note(t, `usage-${p.key}-reading`, "Reading…")]
        : got.note ? [note(t, `usage-${p.key}-note`, got.note)]
        : [...(p.plan ? [planName(t, `usage-${p.key}-plan`, p.plan)] : []),
          ...got.windows.map((w) => windowRow(t, p.key, w, now))]);
  };
  const card = v_flex().id("usage-card").w_full().rounded(16).border(1).border_color(t.border).bg(t.popover).overflow_hidden()
    .text_size(ui(12)).text_color(t.foreground)
    .when(!shown.length, (el) => el.child(div().py(8).child(note(t, "usage-none", "Sign in to Claude Code, Codex or Pi to see their limits."))))
    .children(shown.map((p, i) => (i ? section(p).border_t(1).border_color(t.border) : section(p))));
  return v_flex().id("usage").w_full().h(cardH()).justify_end().child(card);
}
