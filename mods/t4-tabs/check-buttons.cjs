// The real shared button, rendered at each bar site: clicks, children and platform glyphs.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const kit = require("./check-kit.js");
const element = kit.elements(), { find } = kit;
const t = { chrome: "#111111", background: "#222222", dim: "#555555", muted: "#777777", foreground: "#ffffff", hover: "#333333", selected: "#444444" };
const calls = [], space = { id: "s", active: true, tabs: [] }, tab = { id: "b", active: true, named: true, name: "Task" };
let part = { part: "end" }, platform = "windows", panelOpen = false, home = false;
const cx = { notify() {}, stop_propagation() {} };
// Host reads a draw makes: each copies what it returns.
const reads = { layout: 0, panel: 0, home: 0 };
let reportedAgents = [{ name: "Claude Code", run: ["claude"] }, { name: "Pi", run: ["pi"] }];
const env = {
  ui: (n) => n, keepPress: (_e, cx) => cx.stop_propagation(),
  View: class {}, div: element, svg: src => { const e = element(); e.src = src; return e; }, image: element, h_flex: element,
  Popup: { new: (_id, trigger) => element().child(trigger) },
  theme: () => t, props: () => part, settings: () => ({ zoom: 1 }), zoom: () => 1, window: () => ({ platform, buttons: true }),
  spaces: () => [space], agents: () => [], terminals: () => [], panes: () => [], layout: () => { reads.layout++; return {}; }, shared: () => null,
  sidebarRail: () => undefined, toggleLeft: () => 8, panelState: () => { reads.panel++; return { pages: ["files"], page: "files", tabs: [], open: panelOpen }; },
  tip: (_view, _t, _id, _label, el) => el, stop: (_view, _t, _id, el) => el, focusRoot: (_view, el) => el,
  glow: (view, id) => on => { view.hot = on ? id : null; }, within: () => false,
  tipCard: (_t, id) => element().id(id), FADE: {},
  run: (cmd, args) => calls.push([cmd, args]), newTab: s => calls.push(["new", s.id]), togglePanel: () => calls.push(["panel"]),
  toggleWide: () => calls.push(["wide"]), hidePanel: () => calls.push(["hide"]), updates: () => ({ app: {} }), KEY: {}, REVIEW_STATUS: "review.status",
  navigation: () => ({ get atHome() { reads.home++; return home; }, frame: () => ({ tabs: [tab], every: [], all: [], panes: [] }) }),
  subAgents: () => () => [], namer: () => p => p.title, programIcon: () => null,
  terminalByAddress: all => new Map(all.map(k => [k.address, k])),
  POINTER_WATCH: 100, pointerAt: () => null, pointerGone: () => false, pointerMoved() {}, pressed() {}, justClosed: () => false,
  openMenu: (_view, kind, target) => calls.push([kind, target]), openOverlay: value => calls.push(["overlay", value]),
  agentsOn: () => reportedAgents, lookAgents: async () => null, checking: () => true,
};
function load(dir) {
  const scope = vm.createContext({ ...env });
  const { strip } = kit;
  vm.runInContext(`(() => { ${strip(fs.readFileSync(path.join(__dirname, "../../shared/tip.js"), "utf8"))}; globalThis.keptHover = keptHover; })()`, scope);
  vm.runInContext(strip(fs.readFileSync(path.join(__dirname, "../../shared/measured-text.js"), "utf8")), scope);
  vm.runInContext(strip(fs.readFileSync(path.join(__dirname, "../../shared/details.js"), "utf8")), scope);
  vm.runInContext(strip(fs.readFileSync(path.join(__dirname, "../../shared/scroll-strip.js"), "utf8")), scope);
  vm.runInContext(strip(fs.readFileSync(path.join(__dirname, "../../shared/status-mark.js"), "utf8")), scope);
  vm.runInContext(strip(fs.readFileSync(path.join(__dirname, "../../shared/store.js"), "utf8")), scope);
  vm.runInContext(strip(fs.readFileSync(path.join(__dirname, "../../shared/list.js"), "utf8")), scope);
  vm.runInContext(strip(fs.readFileSync(path.join(__dirname, "../../shared/menu-row.js"), "utf8")), scope);
  // The brand bar's Home button, t4-chrome's alone.
  if (fs.existsSync(path.join(dir, "brand.js"))) vm.runInContext(strip(fs.readFileSync(path.join(dir, "brand.js"), "utf8")), scope);
  // The footer's Usage limits, t4-chrome's alone.
  if (fs.existsSync(path.join(dir, "usage.js"))) vm.runInContext("(() => {\n" + strip(fs.readFileSync(path.join(dir, "usage.js"), "utf8")) + "\nObject.assign(globalThis, { USAGE_CLOSED, openUsage, usageInit, usageView });\n})()", scope);
  vm.runInContext("(() => {\n" + strip(["color.js", "button.js", "trigger.js", "tab.js"].map(f => fs.readFileSync(path.join(dir, f), "utf8")).join("\n")) + "\nglobalThis.tab = tab; globalThis.drawButton = button; globalThis.radiusOf = radiusOf; globalThis.ghostTint = tint; globalThis.GROUP_GAP = GROUP_GAP; Object.assign(globalThis, { trigger, opener, popupOpen, hang });\n})();", scope);
  if (fs.existsSync(path.join(dir, "navigation.js"))) vm.runInContext("(() => {\n" + strip(fs.readFileSync(path.join(dir, "navigation.js"), "utf8")) + "\nglobalThis.nameOf = nameOf;\n})()", scope);
  vm.runInContext(fs.readFileSync(path.join(dir, "main.js"), "utf8").replace(/^import .*;\r?\n/gm, "").replace("export default class", "globalThis.Mod = class"), scope);
  return Object.assign(new scope.Mod(), { nameW: {}, tabStrip: {}, surfaceWidths: {}, surfaceStrip: {}, pressed: null, over: null, area: 600 });
}
const click = (root, id) => { const el = find(root, id); assert.ok(el, id); el.handlers.on_click({}, cx); return el; };
const tabs = load(__dirname);
let root = tabs.render();
click(root, "tab-new");
part = { part: "window" };
root = tabs.render();
click(root, "panel-toggle");
for (const id of ["minimize", "maximize", "close-window"]) {
  const el = click(root, id);
  assert.equal(el.style.h, 28); assert.equal(el.style.w, 28); assert.equal(el.items[0].style.size, 16);
}
const opened = calls.shift();
assert.deepEqual(JSON.parse(JSON.stringify([opened[0], opened[1].mod, opened[1].props.tab, opened[1].props.target, opened[1].width, opened[1].height])), ["overlay", "t4-menu", "new-tab", { space: "s" }, 220, 8 + 4 * 28 + 9]);
assert.deepEqual(calls.splice(0), [["panel"], ["window.minimize", undefined], ["window.maximize", undefined], ["window.close", undefined]]);
reportedAgents = [];
{
  part = { part: "end" };
  const empty = load(__dirname), rootEmpty = empty.render();
  calls.length = 0;
  click(rootEmpty, "tab-new");
  const first = calls.shift();
  assert.equal(first[1].height, 8 + 2 * 28, "a local space with no agents draws no divider row");
}
reportedAgents = [{ name: "Claude Code", run: ["claude"] }, { name: "Pi", run: ["pi"] }];
part = { part: "window" };
panelOpen = true;
assert.equal(find(tabs.render(), "close-window"), null, "platform buttons move to the panel head");
assert.equal(find(tabs.render(), "panel-toggle"), null, "open panel owns its rightmost toggle");
panelOpen = false;
// Each part reads only what it draws, once: these are host reads, made again on every draw.
{
  const view = load(__dirname);
  const drawn = (props) => { part = props; for (const k in reads) reads[k] = 0; view.render(); return { ...reads }; };
  assert.deepEqual(drawn({}), { layout: 1, panel: 0, home: 0 }, "the strip: the layout once, nothing of the panel or Home");
  assert.deepEqual(drawn({ part: "end" }), { layout: 0, panel: 0, home: 1 }, "the tab bar's +");
  assert.deepEqual(drawn({ part: "window" }), { layout: 0, panel: 1, home: 1 }, "the panel's toggle and the window's buttons");
}

// On a Mac the tab bar's +, then the closed panel's toggle 4 on, then the layout's 12 ("Rules" P3, R1).
{
  const row = JSON.parse(fs.readFileSync(path.join(__dirname, "../../layouts/herdr-t4.json"), "utf8"));
  const walk = n => n?.id === "tabs-row" ? n : (n?.children ?? []).map(walk).find(Boolean);
  const drawn = ["tab-new", "panel-toggle", "minimize", "maximize", "close-window"];
  const wasWindow = env.window;
  for (const open of [false, true]) {
    env.window = () => ({ platform: "macos", buttons: false }); panelOpen = open;
    const view = load(__dirname), state = `panel ${open ? "open" : "closed"}`;
    const ids = walk(row).children.flatMap(b => b.content ? (part = b.content.props, drawn.filter(id => find(view.render(), id))) : []);
    assert.deepEqual(ids, open ? ["tab-new"] : ["tab-new", "panel-toggle"], `the +, then the closed panel's toggle (${state})`);
    const lead = (part = { part: "window" }, find(view.render(), "window-end").style.pl ?? 0), trail = (part = { part: "end" }, find(view.render(), "tabs-end").style.pr ?? 0);
    assert.deepEqual([lead, trail], [open ? 0 : 4, 0], `4 between the + and the toggle (${state})`);
  }
  env.window = wasWindow; panelOpen = false; part = { part: "window" };
}
// The closed panel's toggle ends 12 from the window edge, where the open panel's head puts it (t4-chrome check-surfaces), on
// rows as high, so the 28 buttons share a centre too.
{
  const root = JSON.parse(fs.readFileSync(path.join(__dirname, "../../layouts/herdr-t4.json"), "utf8"));
  const node = (n, id) => n?.id === id ? n : (n?.children ?? []).map(c => node(c, id)).find(Boolean);
  const row = node(root, "tabs-row").children, closed = row.slice(row.findIndex(b => b.id === "window-end") + 1).reduce((sum, b) => sum + b.size.px, 0);
  assert.equal(closed, 12, "the closed panel's toggle, 12 from the window edge");
  assert.equal(node(root, "panel-head").size.px, node(root, "tabs-row").size.px, "the panel head and the tab bar share a centre line");
}
// panel.js sizes the window part as it shows or hides the panel (so that frame has the toggle where it ends up): the width it
// gives is the width this part draws, each platform, panel open or closed.
{
  const scope = vm.createContext({ layout: () => ({ id: "root", children: [{ id: "panel-body", children: [{ id: "files" }] }] }), window: () => env.window(), GROUP_GAP: 4,
    KEY: { home: "t4-tabs.home" }, shared: k => k === "t4-tabs.home" ? "h" : null, spaces: () => [{ id: home ? "h" : "s", active: true }] });
  vm.runInContext(fs.readFileSync(path.join(__dirname, "../../shared/panel.js"), "utf8").replace(/^import [^;]*;\r?\n/gm, "").replace(/^export /gm, "") + "\nglobalThis.windowEndPx = windowEndPx;", scope);
  part = { part: "window" };
  const was = env.window;
  for (const atHome of [false, true]) for (const p of ["windows", "macos"]) for (const open of [false, true]) {
    env.window = () => ({ platform: p, buttons: p !== "macos" }); panelOpen = open; home = atHome;
    const el = load(__dirname).render(), drawn = (find(el, "panel-toggle") ? 4 + 28 : 0) + (find(el, "minimize") ? 8 + 3 * 28 : 0);
    assert.equal(scope.windowEndPx(open), drawn, `${p}, panel ${open ? "open" : "closed"}${atHome ? ", at Home" : ""}`);
  }
  // At Home the panel's toggle isn't drawn, as +: the row folds there, too short for it. ⌥⌘B still opens the panel. Window
  // buttons stay, the row not folding while they show.
  panelOpen = false; home = true;
  for (const p of ["macos", "windows"]) {
    env.window = () => ({ platform: p, buttons: p !== "macos" });
    const el = load(__dirname).render();
    assert.equal(find(el, "panel-toggle"), null, `${p}: no panel toggle at Home`);
    assert.equal(Boolean(find(el, "minimize")), p !== "macos", `${p}: window buttons as anywhere`);
  }
  home = false;
  env.window = was;
  panelOpen = false;
}
platform = "linux";
root = tabs.render();
assert.equal(find(root, "minimize").items[0], "−"); assert.equal(find(root, "maximize").items[0], "□");
const toggle = tabs.sidebarToggle(t);
assert.equal(toggle.style.h, 28); assert.equal(toggle.style.w, 28, "the 28px square, its icon alone"); assert.equal(toggle.items.length, 1);
click(toggle, "sidebar-toggle");
assert.equal(calls.pop()[0], "t4-tabs.toggle-sidebar");
part = {};
tabs.overTab = "tab-b";
root = tabs.render();
const close = click(root, "tab-b-close");
assert.equal(close.style.h, 16); assert.equal(close.items.length, 1); assert.equal(close.items[0].style.size, 12);
assert.equal(close.hoverStyle.bg, t.raised, "as T3's tab close, bg-muted"); assert.equal(calls.pop()[0], "t4-tabs.close-tab:b");
assert.equal(find(root, "tab-b").style.bg, "#ffffff12", "the tab shown: the text color at 7%, as the panel's tabs");
tabs.overTab = null;
assert.notEqual(find(tabs.render(), "tab-b-close").items[0]?.src, "mods/t4-tabs/icons/x.svg", "× shows only while the tab is hovered");
// Move from the name to the icon, rest through the hover watch, then leave without a host leave event.
{
  const bounds = { x: 400, y: 8, width: 150, height: 24 };
  let position = { x: 465, y: 20 }, watch;
  env.window.mouse_position = () => position;
  env.window.viewport_size = () => ({ width: 1000, height: 700 });
  const eventCx = { ...cx, timer: { every(_ms, tick) { watch = tick; return { cancel() {} }; } } };
  const row = () => find(tabs.render(), "tab-b");
  const glyph = () => find(tabs.render(), "tab-b-close").items[0].src;
  row().handlers.on_hover(true, eventCx);
  row().handlers.on_mouse_move({ bounds, position }, eventCx);
  position = { x: 413, y: 20 };
  row().handlers.on_mouse_move({ bounds, position }, eventCx);
  watch(eventCx);
  assert.equal(glyph(), "mods/t4-tabs/icons/x.svg", "moving within a draggable tab keeps × after the watch ticks");
  for (const y of [30, 10]) {
    position = { x: 413, y };
    row().handlers.on_mouse_move({ bounds, position }, eventCx);
  }
  watch(eventCx);
  assert.equal(glyph(), "mods/t4-tabs/icons/x.svg", "stopping near the window edge still inside the tab keeps ×");
  position = { x: 413, y: 40 };
  watch(eventCx);
  assert.notEqual(glyph(), "mods/t4-tabs/icons/x.svg", "leaving restores the glyph even if the host missed leave");
}
// A middle press closes the tab through the same close-tab path as ×, so a running agent still asks first.
root = tabs.render();
[].concat(find(root, "tab-b").handlers["on_mouse_down:middle"]).forEach(f => f({}, cx));
assert.equal(calls.pop()[0], "t4-tabs.close-tab:b", "a middle press closes the tab");

const chrome = load(path.join(__dirname, "../t4-chrome"));
part = { footer: true };
root = chrome.render();
for (const id of ["settings", "t4-settings"]) assert.equal(click(root, id).style.h, 32);
assert.deepEqual(calls.splice(0).map(c => c[0]), ["app.settings", "t4-tabs.settings"]);
part = {};
root = chrome.render();
assert.equal(click(root, "sidebar-toggle").style.h, 28);
assert.deepEqual(calls.splice(0).map(c => c[0]), ["t4-tabs.toggle-sidebar"]);
part = { part: "panel" };
root = chrome.render();
for (const id of ["panel-wide", "panel-close"]) assert.equal(click(root, id).style.h, 28);
assert.deepEqual(calls.splice(0), [["wide"], ["hide"]]);

// bar-measure only writes KEY.compact when the boolean value actually changes.
{
  const wasShared = env.shared, wasSetShared = env.setShared, wasSettings = env.settings, wasZoom = env.zoom, wasPart = part;
  let compactValue = undefined, writes = 0, zoom = 1;
  env.shared = (k) => k === "t4-tabs.compact" ? compactValue : null;
  env.setShared = (k, v) => { if (k === "t4-tabs.compact") { compactValue = v; writes++; } };
  env.settings = () => ({ zoom });
  env.zoom = () => zoom;
  part = { part: "measure" };
  const measure = load(__dirname);
  const el = find(measure.render(), "bar-measure");
  el.handlers.on_size_change({ width: 900 });
  assert.deepEqual([compactValue, writes], [true, 1], "initial narrow width writes compact=true once");
  el.handlers.on_size_change({ width: 800 });
  assert.deepEqual([compactValue, writes], [true, 1], "still narrow: does not rewrite KEY.compact");
  el.handlers.on_size_change({ width: 1200 });
  assert.deepEqual([compactValue, writes], [false, 2], "crossing >= 1024 writes compact=false once");
  el.handlers.on_size_change({ width: 1300 });
  assert.deepEqual([compactValue, writes], [false, 2], "still wide: does not rewrite KEY.compact");
  zoom = 2;
  el.handlers.on_size_change({ width: 2048 });
  assert.deepEqual([compactValue, writes], [false, 2], "zoomed 2048/2 = 1024 stays false without rewriting");
  el.handlers.on_size_change({ width: 2046 });
  assert.deepEqual([compactValue, writes], [true, 3], "zoomed 2046/2 = 1023 crosses to true");
  env.shared = wasShared; env.setShared = wasSetShared; env.settings = wasSettings; env.zoom = wasZoom; part = wasPart;
}

console.log("ok: tab/window/sidebar and chrome buttons use the real helper and preserve their clicks, counts and platform glyphs.");
