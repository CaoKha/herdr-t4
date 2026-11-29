// The navigation column's width, as T3's FileExplorerPane: 256 to start, 160 at least, 560 at most, the content kept 256.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const store = new Map();
const src = ["tip.js", "color.js", "nav-column.js"].map((f) => fs.readFileSync(path.join(__dirname, f), "utf8")).join("\n")
  .replace(/^import [^;]*;\r?\n/gm, "").replace(/^export (function|const) /gm, "$1 ")
  + "\nglobalThis.nav = { NAV_NARROW, navRange, navWidth, navOpen, setNavOpen, navShown, withNav, holdWidth };";
// Elements that keep their handlers and widths: a fake page to drag the column's edge in.
const made = [];
const element = () => {
  const el = { on: {}, ids: [], style: {} };
  made.push(el);
  return new Proxy(el, { get: (target, key) => key in target ? target[key] : (...args) => {
    if (key === "id") target.ids.push(args[0]);
    if (key === "w") target.w = args[0];
    if (["text_color", "opacity", "bg"].includes(key)) target.style[key] = args[0];
    if (key === "on_mouse_move" || key === "on_hover" || key === "on_click") target.on[key] = args[0];
    if (key === "on_key_down") target.on[key] = args[0];
    if (key === "on_mouse_down" || key === "on_mouse_up") target.on[key] = args[1];
    if (key === "when") return args[0] ? args[1](proxy(target)) : proxy(target);
    return proxy(target);
  } });
};
const proxies = new Map();
const proxy = (target) => proxies.get(target);
const make = () => { const p = element(); proxies.set(made.at(-1), p); return p; };
const sets = [];
let win = { active: true };
const context = vm.createContext({ KEY: { navWidth: "t3.navWidth" }, shared: (k) => store.get(k) ?? null, keys: () => [], window: () => win, Popup: { new: () => make() },
  setShared: (k, v) => { sets.push([k, v]); store.set(k, v); }, zoom: () => 2,
  div: make, h_flex: make, v_flex: make, svg: make, ghostButton: make,
  localStorage: { getItem: (k) => store.get(`local:${k}`) ?? null, setItem: (k, v) => { sets.push([k, String(v)]); store.set(`local:${k}`, String(v)); } } });
vm.runInContext(src, context);
const { NAV_NARROW, navRange, navWidth, navOpen, setNavOpen, navShown, withNav, holdWidth } = context.nav;


assert.deepEqual([...navRange(1200)], [160, 560], "wide: 560 at most");
assert.deepEqual([...navRange(681)], [160, 425], "the content keeps 256");
assert.deepEqual([...navRange(300)], [160, 160], "narrower still, 160 holds");
assert.equal(navWidth(681), 256, "none kept: 256");
store.set("local:nav.width", "900");
assert.equal(navWidth(681), 425, "a kept width within what this page allows");
assert.equal(navWidth(1200), 560);
store.set("local:nav.width", "40");
assert.equal(navWidth(1200), 160);
store.set("local:nav.width", "300");
assert.equal(navWidth(681), 300, "this page's width");
assert.equal(navOpen(), true, "open to start");
setNavOpen(false);
assert.equal(navOpen(), false);
assert.equal(NAV_NARROW, 640);
assert.equal(navShown(500, true, undefined), true, "narrow before a file pick follows wide preference");
assert.equal(navShown(500, true, false), false, "narrow after a file pick collapses without changing wide preference");
assert.equal(navShown(500, false, true), true, "narrow toggle peeks even when wide preference is closed");
assert.equal(navShown(640, true, false), true, "at 640 and above, wide preference governs");

// Dragged by its left edge, the column follows the pointer (zoomed pixels: zoom 2 here) within its range, drawn by this page
// alone, and the width it lands at is written once, on release. Its width is this page's own, whatever the page's width:
// nothing is named after the page, so a page's resize can't scale it for a frame (Herdr's resizable groups did).
{
  const cx = { notified: 0, notify() { this.notified++; }, stop_propagation() {}, timer: { every: () => ({ cancel() {} }) } };
  const page = () => { made.length = 0; proxies.clear(); withNav({ border: "#333" }, "p", 1000, { content: make(), head: make(), list: make(), open: true }); return made; };
  const nav = (els) => els.find(e => e.ids.includes("p-nav")), edge = (els) => els.find(e => e.ids.includes("p-nav-edge")), root = (els) => els.find(e => e.on.on_mouse_move);
  store.set("local:nav.width", "300"); sets.length = 0;
  let els = page();
  assert.equal(nav(els).w, 300);
  assert.ok(!els.some(e => e.ids.some(id => /\d/.test(id))), "no id names a width");
  edge(els).on.on_mouse_down({ position: { x: 1000, y: 10 } }, cx);
  root(els).on.on_mouse_move({ position: { x: 900, y: 10 } }, cx);
  assert.equal(nav(page()).w, 350, "50 points left: 50 wider");
  root(page()).on.on_mouse_move({ position: { x: 2000, y: 10 } }, cx);
  assert.equal(nav(page()).w, 160, "no narrower than 160");
  root(page()).on.on_mouse_move({ position: { x: 0, y: 10 } }, cx);
  assert.equal(nav(page()).w, 560, "no wider than 560");
  assert.equal(sets.length, 0, "nothing saved while dragging");
  root(page()).on.on_mouse_up({ position: { x: 0, y: 10 } }, cx);
  assert.deepEqual(sets, [["nav.width", "560"]]);
  root(page()).on.on_mouse_move({ position: { x: 900, y: 10 } }, cx);
  assert.equal(nav(page()).w, 560, "released: the pointer moves nothing");
  // A pointer leaving the page ends the drag there.
  store.set("local:nav.width", "300"); sets.length = 0;
  edge(page()).on.on_mouse_down({ position: { x: 1000, y: 10 } }, cx);
  root(page()).on.on_mouse_move({ position: { x: 980, y: 10 } }, cx);
  root(page()).on.on_hover(false, cx);
  assert.deepEqual(sets, [["nav.width", "310"]]);
  // The window goes inactive mid-drag (a release outside it brings neither a release nor a leave): the drag ends there, as
  // the sidebar's do (tip.js dragGone), and the column stops following the pointer.
  store.set("local:nav.width", "300"); sets.length = 0;
  const watches = [], tcx = { ...cx, timer: { every: (_ms, fn) => { const w = { fn, cancel() { w.gone = true; } }; watches.push(w); return w; } } };
  edge(page()).on.on_mouse_down({ position: { x: 1000, y: 10 } }, tcx);
  root(page()).on.on_mouse_move({ position: { x: 980, y: 10 }, bounds: { x: 0, y: 0, width: 1000, height: 800 } }, tcx);
  assert.equal(nav(page()).w, 310);
  win = { active: false };
  watches.filter(w => !w.gone).forEach(w => w.fn(tcx));
  assert.deepEqual(sets, [["nav.width", "310"]], "let go where it was, saved");
  win = { active: true };
  root(page()).on.on_mouse_move({ position: { x: 950, y: 10 } }, tcx);
  assert.equal(nav(page()).w, 310, "back in the window, the pointer moves nothing");
  assert.ok(watches.every(w => w.gone), "and nothing is left watching");
  root(page()).on.on_mouse_up({ position: { x: 400, y: 400 } }, tcx);
  assert.deepEqual(sets, [["nav.width", "310"]], "a later click saves nothing more");
}

// The other page has its own localStorage even though the renderer and drag algorithm are the same.
const other = new Map([["nav.width", "220"]]), otherScope = vm.createContext({ ...context,
  localStorage: { getItem: (k) => other.get(k) ?? null, setItem: (k, v) => other.set(k, String(v)) } });
vm.runInContext(src, otherScope);
assert.equal(otherScope.nav.navWidth(681), 220);
assert.equal(navWidth(681), 310, "the pages retain different widths");

// A changing room keeps the old width, then applies only the latest one after a pause, independently on each page.
{
  const hold = {}, second = {}, timers = [], cx = { notified: 0, notify() { this.notified++; } };
  const after = (ms, run) => timers.push([ms, run]);
  holdWidth(hold, 600, after);
  assert.equal(hold.at, 600); assert.equal(timers.length, 0);
  holdWidth(hold, 610, after); holdWidth(hold, 640, after);
  assert.equal(hold.at, 600);
  assert.ok(timers.every(([ms]) => ms === 300));
  timers[0][1](cx); assert.equal(hold.at, 600, "an old timer cannot commit an intermediate width");
  holdWidth(second, 400, after); holdWidth(second, 420, after);
  timers[1][1](cx); assert.equal(hold.at, 640); assert.equal(second.at, 400);
  timers[2][1](cx); assert.equal(second.at, 420); assert.equal(cx.notified, 2);
  holdWidth(hold, 640, after); timers.at(-1)[1](cx);
  assert.equal(cx.notified, 2, "settling at the same width does not request another frame");
}

{
  const handle = { is_focused: () => true }, cx = { stop_propagation() {}, notify() {} };
  const key = value => {
    made.length = 0;
    withNav({}, "files", 900, { content: null, head: null, list: null, open: true, handle });
    made.find(el => el.ids.includes("files-nav-edge")).on.on_key_down({ key: value }, cx);
  };
  store.set("local:nav.width", "300");
  key("left"); assert.equal(navWidth(900), 316);
  key("right"); assert.equal(navWidth(900), 300);
  key("home"); assert.equal(navWidth(900), 160);
  key("end"); assert.equal(navWidth(900), 560);
}
// As T3's code surface (`--code-background`) beside its FileExplorerPane (`bg-background`): the content on the theme's
// `background`, the column on the page's chrome, and the column's own border/60 rule between them, as T3 keeps it.
{
  const t = { background: "BG", border: "#333" };
  const page = (open) => { made.length = 0; proxies.clear(); withNav(t, "p", 1000, { content: make(), head: make(), list: make(), open }); return made; };
  const byId = (els, id) => els.find(e => e.ids.includes(id));
  let els = page(true);
  assert.equal(byId(els, "p-main")?.style.bg, "BG", "the content on background");
  assert.equal(byId(els, "p-nav").style.bg, undefined, "the column stays on the page's chrome");
  assert.deepEqual([byId(els, "p-nav-rule").style.bg, byId(els, "p-nav-rule").style.opacity], ["#333", 0.6], "T3's border-l border/60 stays");
  els = page(false);
  assert.equal(byId(els, "p-solo").style.bg, "BG", "the column closed, the content keeps its ground");
}
console.log("ok: independent nav widths/open state, keyboard resize and width settling without stale cross-page timers.");
