// The Undo notice, one at a time: a same-action one within LIVE_MS joins it. Only t3-tabs' keys copy keeps one, so it lives
// in this module; shared(KEY.notice) carries what the bars draw.
import { shared, setShared } from "herdr";
import { KEY, LIVE_MS } from "./store.js";

const FADE_IN_MS = 16;
const FADE_OUT_MS = 250;

let current = null, gen = 0;
const publish = (n) => setShared(KEY.notice, n && { action: n.action, count: n.count, gen: n.gen, shown: n.shown, live: n.live, at: n.at });
const stopTimers = (n) => { for (const t of Object.values(n.timers)) t?.cancel?.(); };

// Expired: it fades out, inert, then goes.
function fade(n, cx) {
  stopTimers(n);
  n.live = n.shown = false;
  publish(n);
  n.timers = { out: cx.timer.after(FADE_OUT_MS, (cx) => { if (current !== n) return; current = null; publish(null); cx.notify(); }) };
  cx.notify();
}

/** Records an undoable change; `undo` puts it back. */
export function rememberNotice(action, undo, cx) {
  const now = Date.now();
  let n = current;
  if (n?.live && n.action === action && now - n.at < LIVE_MS) {
    n.count++;
    n.at = now;
    n.undos.push(undo);
  } else {
    if (n) stopTimers(n);
    // Past a reload's: a reused id would replay the old one's fade.
    gen = Math.max(gen, shared(KEY.notice)?.gen ?? 0) + 1;
    n = current = { action, count: 1, gen, shown: false, live: true, at: now, undos: [undo], timers: {} };
    n.timers.in = cx.timer.after(FADE_IN_MS, (cx) => { if (current !== n || !n.live) return; n.shown = true; publish(n); cx.notify(); });
  }
  n.timers.expire?.cancel?.();
  n.timers.expire = cx.timer.after(LIVE_MS, (cx) => { if (current === n && n.live) fade(n, cx); });
  publish(n);
}

/** Undoes the live notice's changes, newest first; nothing once it has expired. */
export async function undoNotice(cx) {
  const n = current;
  if (!n?.live || Date.now() - n.at >= LIVE_MS) return;
  current = null;
  stopTimers(n);
  publish(null);
  cx.notify();
  for (const undo of [...n.undos].reverse()) await undo(cx);
}
