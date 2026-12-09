// node mods/t3-actions/check.cjs: main.js runs on inert elements, every view reached without a window.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const kit = require("./check-kit.js");
const element = kit.elements({ args: "auto" }), { find, plain } = kit;
// A hidden measuring copy (h 0) says nothing.
const strings = (node) => typeof node === "string" ? [node] : node && typeof node === "object" && node.style.h !== 0 ? node.items.flatMap(strings) : [];
// No event given: Herdr's own, an empty one and the frame's cx.
const fire = (node, event, ...args) => kit.fire(node, event, ...(args.length ? args : [{}, cx]));

const state = {}, calls = [], overlays = [], commands = [], jobs = [], notices = [], zoom = 1.1;
const theme = new Proxy({ foreground: "#f4f4f6", dim: "#77777f", border: "#2a2a30", hover: "#202024", input: "#3a3a40" }, { get: (t, k) => t[k] ?? "#a9a9b4" });
// Text fields, in the order the editor makes them.
const fields = [];
const env = {
  checking: () => false,
  View: class {}, div: () => element(), h_flex: () => element("h"), v_flex: () => element("v"),
  svg: (source) => element("svg", source), image: source => element("image", source), Input: { new: () => element("input") }, Popup: { new: (id, trigger) => element("popup").id(id).child(trigger) },
  InputState: { new: ({ value = "" }) => { const f = { text: value, on() {}, value: () => f.text, set_value: value => { f.text = value; }, focus() {} }; fields.push(f); return f; } },
  theme: () => theme, settings: () => ({ zoom }), home: () => "/home/me", keys: () => [], window: () => ({ platform: "macos" }),
  shared: (key) => state[key], setShared: (key, value) => { state[key] = value; },
  run: (name, args) => calls.push([name, plain(args)]), notify: (notice) => notices.push(notice),
  openOverlay: (spec) => overlays.push(spec), closeOverlay() {},
  focused: () => ({ tab: "b", cwd: "/repo" }), panes: () => [], spaces: () => [{ active: true, folder: "/space" }], agents: () => [], terminals: () => [], layout: () => ({}),
  nextCommand: () => commands.length ? Promise.resolve(commands.shift()) : new Promise(() => {}),
  // project.js stays out of the bundle (its tint() is button.js's name); Clean up only places its mark.
  projectMark: () => element("mark"),
};
const source = ["color.js", "store.js", "layout-settings.js", "button.js", "tip.js", "measured-text.js", "focus.js", "trigger.js", "list.js", "menu-row.js", "git.js", "actions.js", "program.js", "tree.js", "dialog.js", "motion.js", "shelf.js", "clean-up.js", "main.js"].map(file => fs.readFileSync(path.join(__dirname, file), "utf8")).join("\n").replace("const DISABLED = 0.64;", "const DISABLED = 0.64;\nconst drawButton = button;")
  .replace(/^import .*;\r?\n/gm, "").replace("export default class", "globalThis.Mod = class").replace(/^export (?=(?:async\s+)?function\b|const\b|class\b)/gm, "");
let held = null;
const cx = { notify() {}, stop_propagation() {}, spawn: (fn) => jobs.push(fn), focus_handle: () => { const h = { focus() { held = h; }, is_focused: () => held === h }; return h; }, timer: { every: () => ({ cancel() {} }), after: (_ms, f) => (f(cx), { cancel() {} }) } };
const load = (props = {}) => {
  const context = vm.createContext({ ...env, props: () => props });
  vm.runInContext(source, context, { filename: "main.js" });
  const mod = new context.Mod();
  mod.init?.(props, cx);
  mod.testScope = context;
  return mod;
};

// Every icon it names is on disk.
for (const name of JSON.parse(/const ICONS = (\[[^\]]+\])/.exec(source)[1])) assert.ok(fs.existsSync(path.join(__dirname, "icons", `action-${name}.svg`)), `icon on disk: ${name}`);

// Home has no project to run them in; the same bar elsewhere shows them.
state["t3-tabs.home"] = "home";
env.spaces = () => [{ id: "home", active: true }];
assert.equal(find(load({ block: "actions" }).render(), "actions-fit"), null);
env.spaces = () => [{ id: "home" }, { id: "s", active: true, folder: "/space" }];
assert.ok(find(load({ block: "actions" }).render(), "actions-fit"));
env.spaces = () => [{ active: true, folder: "/space" }];
delete state["t3-tabs.home"];

// None yet: "Add action", outlined, brightening with its icon on hover; it opens the editor.
const bar = load({ block: "actions" });
assert.ok(find(bar.render(), "action-add").style.border, "outlined, as a control on its own in any bar");
assert.equal(find(bar.render(), "action-add").hoverStyle.bg, theme.foreground + "0a", "hovered, the bar's 4%, as the split's halves");
assert.equal(find(bar.render(), "tip-action-add"), null, "visible Add action text needs no repeated tooltip");
assert.equal(find(bar.render(), "action-add").style.text_color, theme.dim);
fire(find(bar.render(), "action-add"), "on_hover", true, cx);
assert.equal(find(bar.render(), "action-add").style.text_color, theme.foreground, "its icon brightens with its text");
fire(find(bar.render(), "action-add"), "on_click", {}, cx);
assert.deepEqual(plain(overlays.at(-1)), { mod: "t3-actions", kind: "dialog", frame: "none", width: 512, props: { actions: "edit", id: null } }, "as T3's dialog, as tall as its fields");

// Some: "▶ Dev | ▾", shared/button.js's xs split: one `input` outline, a rule between, each half lit on its own.
state["t3-actions.actions"] = { list: [{ id: "a", name: "Dev", command: "bun dev" }, { id: "b", name: "Test", command: "bun test", place: "right", cwd: "~/x" }] };
const control = find(bar.render(), "actions");
assert.equal(control.style.border_color, theme.input, "the split's outline, not one of the bar's own");
assert.deepEqual(control.items.map(n => typeof n.key === "string" ? n.key : n.kind), ["action-run", "actions-rule", "action-more"]);
fire(find(control, "action-more"), "on_hover", true, cx);
assert.equal(find(bar.render(), "action-more").style.bg, theme.foreground + "0a", "the half under the pointer, chrome's 4%");
assert.equal(find(bar.render(), "action-run").style.bg, undefined, "the other half stays clear");
fire(find(bar.render(), "action-more"), "on_hover", false, cx);
assert.equal(find(control, "tip-action-more"), null, "a split arrow keeps its accessible label, not a tooltip");
fire(find(control, "text-name-action-run"), "on_size_change", { width: 140 * zoom }, cx);
fire(find(control, "text-measure-action-run"), "on_size_change", { width: 120 * zoom }, cx);
assert.equal(find(bar.render(), "tip-action-run"), null, "the actually fitting name is not repeated");
fire(find(control, "text-measure-action-run"), "on_size_change", { width: 200 * zoom }, cx);
assert.ok(find(bar.render(), "tip-action-run"), "the actually clipped name has its full Run label");
assert.equal(find(bar.render(), "tip-action-run").style.anchor, "top_center");
assert.deepEqual(strings(find(control, "text-name-action-run")), ["Dev"]);
fire(find(control, "action-run"), "on_click");
assert.deepEqual(calls.at(-1), ["terminal.open", { argv: ["sh", "-c", "bun dev"], name: "Dev", place: "tab", folder: "/repo" }]);
// The menu hangs 4 under the control, right edges together (its outline 1 past ▾), as T3's (align end) and the layout's
// other menus from a right-side button; with no press (assistive tech), at the pointer.
fire(find(bar.render(), "action-more"), "on_click", {}, cx);
assert.equal(overlays.at(-1).at, undefined);
fire(find(bar.render(), "action-more"), "on_mouse_down:left", { position: { x: 1000, y: 20 }, bounds: { x: 990 * zoom, y: 9 * zoom, width: 23 * zoom, height: 22 * zoom } }, cx);
fire(find(bar.render(), "action-more"), "on_click", {}, cx);
const hung = plain(overlays.at(-1).at);
assert.deepEqual([hung.x / zoom, hung.y / zoom].map(v => Math.round(v * 1000) / 1000), [990 + 23 + 1 - 220, 9 + 22 + 1 + 4], "right edges together, 4 under the outline");
assert.equal(overlays.at(-1).mod, "t3-actions");
assert.equal(overlays.at(-1).width, 220, "as wide as the layout's other menus (t3-menu's, T3's)");
// The button toggles: the press closed the open menu on its way in, so its click doesn't open another.
{
  const open = load({ actions: "menu" }), count = overlays.length;
  fire(find(bar.render(), "action-more"), "on_mouse_down:left", { position: { x: 1000, y: 20 } }, cx);
  open.close();
  fire(find(bar.render(), "action-more"), "on_click", {}, cx);
  assert.equal(overlays.length, count, "closed by its own button");
  fire(find(bar.render(), "action-more"), "on_click", {}, cx);
  assert.equal(overlays.length, count + 1, "the keyboard's click has no press: it opens");
  delete state["t3-actions.menuClosed"];
  load({ actions: "edit" }).close();
  assert.equal(state["t3-actions.menuClosed"], undefined, "the editor isn't the menu");
}

// The menu: a row runs its action and makes it the one ▶ runs; a gear edits it, shown only on the row lit, as T3's; no rule.
const menu = load({ actions: "menu" });
assert.ok(!find(menu.render(), "edit-a") && !find(menu.render(), "actions-menu").items.some(n => n?.style?.h === 1), "at rest no Edit, no rule over Add action");
fire(find(menu.render(), "action-b"), "on_click");
assert.deepEqual(calls.at(-1), ["terminal.open", { argv: ["sh", "-c", "bun test"], name: "Test", place: "right", folder: "/home/me/x" }]);
assert.deepEqual(strings(find(bar.render(), "action-run")), ["Test"]);
fire(find(menu.render(), "action-a"), "on_hover", true, cx);
fire(find(menu.render(), "edit-a"), "on_click", {}, cx);
assert.deepEqual(plain(overlays.at(-1).props), { actions: "edit", id: "a" });

// Past the rows that show, ↑/↓ keep the highlight in view; Add action stays outside the list.
{
  const saved = state["t3-actions.actions"];
  state["t3-actions.actions"] = { ...saved, list: Array.from({ length: 30 }, (_, i) => ({ id: `n${i}`, name: `N${i}`, command: "x", icon: "play" })) };
  const long = load({ actions: "menu" }), press = (k) => fire(find(long.render(), "actions-menu"), "on_key_down", { key: k }, cx);
  assert.equal(find(long.render(), "actions-list").style.h, 420 - 36, "the list sets its own height: a popup's is only a maximum, and a flexed list would have none");
  assert.ok(!find(long.render(), "action-n20"), "only the rows in view are drawn");
  for (let i = 0; i < 26; i++) press("down");
  assert.ok(find(long.render(), "action-n25"), "the highlight's row is");
  for (let i = 0; i < 5; i++) press("down");
  assert.ok(find(long.render(), "action-new") && find(long.render(), "action-n29"), "Add action lit, the list stays where it was");
  state["t3-actions.actions"] = saved;
}

// The editor saves an edit in place, and a new one at the end.
fields.length = 0;
const edit = load({ actions: "edit", id: "a" });
assert.equal(edit.render().style.opacity, undefined, "its contents are there from the first frame");
assert.equal(find(edit.render(), "action-delete").style.bg, theme.raised);
assert.equal(find(edit.render(), "action-close").hoverStyle.bg, theme.foreground + "12", "a dialog's ghost uses a card tint");
fields[1].text = "bun run dev";
fire(find(edit.render(), "action-save"), "on_click");
assert.equal(state["t3-actions.actions"].list[0].command, "bun run dev");
fields.length = 0;
const add = load({ actions: "edit", id: null });
const disabledSave = find(add.render(), "action-save");
assert.equal(disabledSave.handlers.on_click, undefined, "disabled Save has no click");
assert.equal(state["t3-actions.actions"].list.length, 2, "no name or command, nothing saved");
fields[0].text = "Lint"; fields[1].text = "bun lint";
fire(find(add.render(), "action-save"), "on_click");
assert.deepEqual(plain(state["t3-actions.actions"].list.map(a => a.name)), ["Dev", "Test", "Lint"]);

// It sizes its block to the control, in logical pixels, once per change; without a block it leaves the layout alone.
calls.length = 0;
const fit = find(bar.render(), "actions-fit");
assert.equal(fit.style.pr, 8, "its own gap to what follows it");
fire(fit, "on_size_change", { width: 110 });
fire(fit, "on_size_change", { width: 110 });
assert.deepEqual(calls, [["layout.resize", { id: "actions", px: 100 }]]);
fire(find(load().render(), "actions-fit"), "on_size_change", { width: 220 });
assert.equal(calls.length, 1);
assert.ok([bar.render(), find(bar.render(), "actions"), find(bar.render(), "action-run")].every(n => !n.style.bg), "no fill at rest: the bar's own background shows");

// In a narrow bar the icon stands alone; the hover label and the accessibility label keep the name.
state["t3-tabs.compact"] = true;
assert.deepEqual(strings(find(bar.render(), "action-run")), []);
assert.equal(find(bar.render(), "action-run").style.accessibility_label, "Run Test");
assert.ok(find(bar.render(), "action-more"), "the menu stays");
const added = state["t3-actions.actions"];
state["t3-actions.actions"] = { list: [] };
assert.deepEqual(strings(find(bar.render(), "action-add")), []);
assert.equal(find(bar.render(), "action-add").style.accessibility_label, "Add action");
state["t3-actions.actions"] = added;
delete state["t3-tabs.compact"];

(async () => {
  // What opens over its button drops its hover: nothing reports the leaving until the pointer moves.
  state["t3-actions.actions"] = { list: [{ id: "a1", name: "Dev", command: "x" }, { id: "a2", name: "Test", command: "y" }] };
  const view = load();
  fire(find(view.render(), "action-more"), "on_hover", true, cx);
  fire(find(view.render(), "action-more"), "on_click", {}, cx);
  assert.equal(view.hot, null, "the menu's button doesn't stay lit");
  fire(find(view.render(), "action-more"), "on_hover", true, cx);
  assert.equal(find(view.render(), "tip-action-more"), null, "hover does not restore the removed split-arrow tooltip");

  // The menu goes by arrows and Enter.
  const selected = (n) => find(n.render(), "action-a1").style.bg === theme.selected;
  const menu = load({ actions: "menu" }), key = (k) => fire(find(menu.render(), "actions-menu"), "on_key_down", { key: k }, cx);
  assert.ok(!selected(menu) && find(menu.render(), "action-new").style.bg !== theme.selected, "as T3's, nothing lit until a key or the pointer gets there");
  overlays.length = 0; calls.length = 0;
  key("enter");
  assert.equal(overlays.length + calls.length, 0, "so Enter runs nothing");
  // The pointer lights the row it's on, and leaving it puts the light out.
  fire(find(menu.render(), "action-a1"), "on_hover", true, cx);
  assert.ok(selected(menu));
  fire(find(menu.render(), "action-a1"), "on_hover", false, cx);
  assert.ok(!selected(menu), "leaving the row clears it");
  key("up");
  assert.equal(find(menu.render(), "action-new").style.bg, theme.selected, "up wraps to the last row");
  overlays.length = 0;
  key("enter");
  assert.equal(overlays.pop().props.actions, "edit");

  // Delete asks; only the dialog's answer, split as the app splits it, deletes. Only the bar's copy hears it.
  jobs.length = 0;
  load();
  const heard = jobs.length;
  const edit = load({ actions: "edit", id: "a1" });
  assert.equal(jobs.length, heard, "an overlay's copy doesn't listen");
  fire(find(edit.render(), "action-delete"), "on_click", {}, cx);
  const { mod, props } = overlays.pop();
  assert.deepEqual([mod, props.actions, props.title, props.yes], ["t3-actions", "confirm", "Delete Dev?", "Delete"]);
  assert.equal(state["t3-actions.actions"].list.length, 2, "the click only asks");
  const dot = props.command.name.indexOf(".");
  assert.equal(props.command.name.slice(0, dot), "t3-actions");
  commands.push(props.command.name.slice(dot + 1));
  jobs[0]();
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(plain(state["t3-actions.actions"].list.map((a) => a.id)), ["a2"]);

  // Clean up: an Idle shells shelf folded to its count, then a Left behind shelf of cards; quiet until hovered, the reason last.
  {
    const panesWere = env.panes, spacesWere = env.spaces, agentsWere = env.agents, termsWere = env.terminals;
    let live = [
      { pane: "p-agent", tab: "t-h1", terminal: "t-ag" },
      { pane: "p-dev", tab: "t-h2", terminal: "t-dev" },
      { pane: "p-zsh", tab: "t-p", terminal: "t-z" },
      { pane: "p-sh", tab: "t-a", terminal: "t-sh" },
    ];
    let liveAgents = [{ address: "t-ag", status: "idle", tab: "t-h1" }];
    let liveTerms = [{ address: "t-ag", state: "live", status: "idle", turn: 2, labels: {} }];
    env.panes = () => live;
    env.agents = () => liveAgents;
    env.terminals = () => liveTerms;
    env.spaces = () => [
      { id: "s-h", name: "herdling", tabs: [{ id: "t-h1" }, { id: "t-h2" }] },
      { id: "s-p", name: "pulls.review", tabs: [{ id: "t-p" }] },
      { id: "s-a", name: "api", tabs: [{ id: "t-a" }] },
    ];
    const open = (p) => load({ actions: "clean-up", overlay: "cu-main", command: { name: "t3-tabs.cleanup-now:1" },
      shells: [
        { pane: "p-zsh", terminal: "t-z", name: "zsh", space: "pulls.review", spaceId: "s-p", machine: null, program: null },
      ],
      cards: [
        { pane: "p-dev", name: "Dev server", space: "herdling", spaceId: "s-h", machine: null, process: "node", program: null },
        { pane: "p-sh", name: "lazygit", space: "api", spaceId: "s-a", machine: "vps", process: "lazygit", program: null },
        { pane: "p-gone", name: "Old", space: "api", spaceId: "s-a", machine: null, process: "vite", program: null },
      ], ...p });
    let view = open();
    const closedOverlays = [];
    view.testScope.closeOverlay = (id) => closedOverlays.push(id);
    let tree = view.render();
    assert.ok(strings(tree).includes("Clean up"), "the title is the act; counts are the shelves'");
    assert.ok(!strings(tree).some((w) => /idle terminals?\?/.test(w)), "no title repeating the shelf");
    const shellsShelf = find(tree, "clean-up-shells");
    assert.ok(["Idle shells", "1", "closes pulls.review"].every((w) => strings(shellsShelf).includes(w)), "Idle shells shelf, its count and the spaces it closes");
    assert.equal(find(tree, "clean-up-shell-p-zsh"), null, "Idle shells folded until opened");
    assert.equal(find(tree, "clean-up-close-shells"), null, "the footer's Close is the shelf's: no second one on it");
    assert.ok(strings(find(tree, "clean-up-yes")).includes("Close 1"), "footer says Close <n>");
    let ran = calls.length;
    const stopCx = { ...cx, stop_propagation: () => {} };

    // Expand the shelf and inspect a slim row: fixed columns [mark, icon, name, meta, Close] never shift on hover.
    const shapeOf = (el) => el.items.map((n) => (typeof n === "string" ? "text" : `${n.kind}:${n.key ?? ""}`));
    fire(shellsShelf, "on_click", {}, cx);
    tree = view.render();
    const shellRow = find(tree, "clean-up-shell-p-zsh");
    assert.ok(["zsh", "pulls.review", "Close"].every((w) => strings(shellRow).includes(w)), "opened shell row shows name, space and Close at rest");
    assert.equal(shellRow.items[0].items[0].kind, "mark", "column 1 is space mark");
    assert.ok(shellRow.items[1].items.some((c) => c?.kind === "svg" && c.source === "mods/t3-actions/icons/terminal.svg"), "column 2 is terminal icon");
    assert.deepEqual(strings(shellRow.items[2]), ["zsh"], "column 3 is pane name");
    assert.deepEqual(strings(shellRow.items[3]), ["pulls.review"], "column 4 is space metadata");
    assert.equal(shellRow.items[4].key, "clean-up-close-pane-p-zsh", "column 5 is always-visible Close button");
    assert.equal(shellRow.items[4].style.accessibility_label, "Close zsh");
    assert.equal(shellRow.items[4].style.text_color, theme.dim, "row Close is quiet dim at rest");
    assert.equal(shellRow.items[4].style.w, 54, "row Close uses fixed 54px width");

    // Per-row hover keeps identical child structure (zero reflow) and tracks overRow separately from hot; row Close and Ctrl+D execute immediately.
    const restRowShape = shapeOf(shellRow);
    const restRowStrings = strings(shellRow);
    assert.equal(shellRow.style.bg, undefined, "row has no fill at rest");
    fire(shellRow, "on_hover", true, cx);
    tree = view.render();
    const litRow = find(tree, "clean-up-shell-p-zsh");
    const rowCloseBtn = find(tree, "clean-up-close-pane-p-zsh");
    assert.equal(litRow.style.bg, theme.foreground + "12", "hover lights row fill");
    assert.deepEqual(shapeOf(litRow), restRowShape, "hovering row never adds, removes or reorders children");
    assert.deepEqual(strings(litRow), restRowStrings, "hovering row keeps space metadata visible alongside Close");
    assert.equal(rowCloseBtn.style.text_color, theme.dim, "row hover alone keeps Close dim");
    fire(rowCloseBtn, "on_hover", true, cx);
    tree = view.render();
    assert.equal(view.hot, "clean-up-close-pane-p-zsh");
    assert.equal(find(tree, "clean-up-close-pane-p-zsh").style.text_color, theme.foreground, "hovering Close brightens it");
    assert.deepEqual(shapeOf(find(tree, "clean-up-shell-p-zsh")), restRowShape, "hovering Close never changes row structure");
    fire(rowCloseBtn, "on_hover", false, cx);
    tree = view.render();
    assert.equal(view.hot, null, "leaving Close clears button hot");
    assert.equal(find(tree, "clean-up-shell-p-zsh").style.bg, theme.foreground + "12", "row stays lit while pointer is still on row");
    assert.equal(find(tree, "clean-up-close-pane-p-zsh").style.text_color, theme.dim, "leaving Close dims it back");
    ran = calls.length;
    fire(find(tree, "clean-up-close-pane-p-zsh"), "on_click", {}, stopCx);
    assert.equal(view.armed, undefined, "Clean up has no arming state");
    assert.deepEqual(calls.slice(ran), [["t3-tabs.cleanup-now:1:pane:p-zsh", {}]], "first click on row Close runs single-pane cleanup immediately");
    assert.equal(closedOverlays.length, 0, "row Close keeps Clean up open");
    // Ctrl+D on the lit row closes immediately on first press.
    ran = calls.length;
    fire(find(view.render(), "action-clean-up"), "on_key_down", { key: "d", modifiers: { control: true } }, cx);
    assert.deepEqual(calls.slice(ran), [["t3-tabs.cleanup-now:1:pane:p-zsh", {}]], "Ctrl+D closes the lit row immediately");
    // Folding the shelf prevents Ctrl+D from targeting a hidden row.
    fire(find(view.render(), "clean-up-shells"), "on_click", {}, cx);
    ran = calls.length;
    fire(find(view.render(), "action-clean-up"), "on_key_down", { key: "d", modifiers: { control: true } }, cx);
    assert.deepEqual(calls.slice(ran), [], "Ctrl+D ignores rows in a folded shelf");
    view.overRow = null;
    fire(find(view.render(), "clean-up-shells"), "on_click", {}, cx);
    tree = view.render();

    // A draw reads panes() and spaces() once, not again for each row's mark: each read copies the whole list.
    {
      const listPanes = env.panes, listSpaces = env.spaces, reads = { panes: 0, spaces: 0 };
      view.testScope.panes = () => { reads.panes++; return listPanes(); };
      view.testScope.spaces = () => { reads.spaces++; return listSpaces(); };
      view.render();
      assert.deepEqual(reads, { panes: 1, spaces: 1 });
      view.testScope.panes = listPanes; view.testScope.spaces = listSpaces;
    }
    assert.ok(["Left behind", "2", "no agent at work"].every((w) => strings(find(tree, "clean-up-left")).includes(w)), "Left behind counts the live cards and says why");
    const card = find(tree, "clean-up-card-p-dev");
    assert.ok(["Dev server", "herdling", "node", "Stop"].every((w) => strings(card).includes(w)), "a card: its space, process, Stop and name at rest");
    assert.equal(card.style.border, undefined, "quiet at rest: no outline, only a faint fill");
    const same = open({ cards: [{ pane: "p-dev", name: "sleep", space: "herdling", spaceId: "s-h", machine: null, process: "sleep", program: null }] }).render();
    assert.equal(strings(find(same, "clean-up-card-p-dev")).filter((w) => w === "sleep").length, 1, "a process its name already says isn't said twice");
    assert.ok(["vps", "api"].every((w) => strings(find(tree, "clean-up-card-p-sh")).includes(w)), "a remote one names its machine");
    assert.equal(find(tree, "clean-up-card-p-gone"), null, "a pane that's gone leaves Clean up");
    const restStopBtn = find(tree, "clean-up-stop-p-dev");
    assert.ok(restStopBtn && strings(restStopBtn).includes("Stop"), "Stop is rendered at rest alongside process");
    assert.equal(restStopBtn.style.accessibility_label, "Stop Dev server");
    assert.equal(restStopBtn.style.text_color, theme.dim, "Stop is quiet dim at rest");
    assert.equal(restStopBtn.style.w, 54, "Left behind Stop uses fixed 54px width");
    const restCardShapes = card.items.map(shapeOf);
    const restCardStrings = strings(card);
    view.hot = "clean-up-card-p-dev";
    tree = view.render();
    const litCard = find(tree, "clean-up-card-p-dev");
    const stopButton = find(tree, "clean-up-stop-p-dev");
    assert.ok(strings(stopButton).includes("Stop"), "a word, not the ×s that ask first elsewhere");
    assert.deepEqual(litCard.items.map(shapeOf), restCardShapes, "hovering card never adds, removes or reorders children");
    assert.deepEqual(strings(litCard), restCardStrings, "hovering card keeps process visible alongside Stop");
    // Left behind Stop executes immediately on first click without going there.
    ran = calls.length;
    fire(stopButton, "on_click", {}, cx);
    assert.deepEqual(calls.slice(ran), [["t3-tabs.stop-pane:p-dev", {}]], "first click on Stop runs stop-pane immediately and doesn't go there");
    assert.equal(closedOverlays.length, 0, "Stop keeps Clean up open");
    // Ctrl+D on lit Left behind card stops immediately on first press; with none lit, nothing.
    ran = calls.length;
    fire(find(view.render(), "action-clean-up"), "on_key_down", { key: "d", modifiers: { control: true } }, cx);
    view.hot = null;
    fire(find(view.render(), "action-clean-up"), "on_key_down", { key: "d", modifiers: { control: true } }, cx);
    assert.deepEqual(calls.slice(ran), [["t3-tabs.stop-pane:p-dev", {}]], "first Ctrl+D stops the lit card, and only that");
    // Counts follow what's live: zsh gone -> the empty Idle shells shelf goes, the footer offers no Close.
    live = live.filter((x) => x.pane !== "p-zsh");
    tree = view.render();
    assert.equal(find(tree, "clean-up-shells"), null, "empty Idle shells shelf disappears");
    assert.equal(find(tree, "clean-up-yes"), null, "nothing left to close: no Close");

    live = [
      { pane: "p-agent", tab: "t-h1", terminal: "t-ag" },
      { pane: "p-dev", tab: "t-h2", terminal: "t-dev" },
      { pane: "p-zsh", tab: "t-p", terminal: "t-z" },
      { pane: "p-sh", tab: "t-a", terminal: "t-sh" },
    ];
    tree = view.render();
    ran = calls.length;
    fire(find(tree, "clean-up-card-p-dev"), "on_click", {}, cx);
    fire(find(view.render(), "clean-up-shell-p-zsh"), "on_click", {}, cx);
    assert.deepEqual(calls.slice(ran), [["t3-tabs.go-pane:p-dev", {}], ["t3-tabs.go-pane:p-zsh", {}]], "a card or row goes there");
    const note = find(tree, "clean-up-note");
    assert.ok(strings(note).includes("Skips the tab you're on, and programs in the space you're in."), "both scopes, last");
    assert.equal(note.style.px, 24, "a line of its own, level with the title, not squeezed beside the buttons");
    assert.ok(!strings(find(tree, "clean-up-footer")).some((w) => w.startsWith("Skips")), "the footer holds only the buttons, as T3's alert");
    const yes = find(tree, "clean-up-yes");
    assert.ok(strings(yes).includes("Close 1"));
    ran = calls.length;
    closedOverlays.length = 0;
    fire(yes, "on_click", {}, cx);
    fire(find(tree, "action-clean-up"), "on_key_down", { key: "escape" }, cx);
    assert.deepEqual(closedOverlays, ["cu-main", "cu-main"], "Close and Esc close the dialog immediately");
    fire(find(tree, "action-clean-up"), "on_key_down", { key: "enter" }, cx);
    assert.deepEqual(calls.slice(ran), [["t3-tabs.cleanup-now:1", {}], ["t3-tabs.cleanup-now:1", {}]], "Close and Enter empty it; Esc doesn't");
    // Only programs left behind: no Idle shells shelf, nothing to empty, the cards still there.
    tree = open({ shells: [], command: null }).render();
    assert.deepEqual([find(tree, "clean-up-shells"), find(tree, "clean-up-yes")], [null, null]);
    assert.ok(strings(find(tree, "clean-up-no")).includes("Done"));
    assert.ok(find(tree, "clean-up-card-p-dev"));

    // Live-filter shell rows: a newly focused tab, a shell turned agent, a busy sub-agent or a replaced terminal drops it immediately.
    {
      const focusedWere = env.focused;
      let focusNow = { tab: "b" };
      let livePanes = [
        { pane: "p-agent", tab: "t-h1", terminal: "t-ag" },
        { pane: "p-zsh", tab: "t-p", terminal: "t-z" },
        { pane: "p-dev", tab: "t-h2", terminal: "t-dev" },
      ];
      let ags = [{ address: "t-ag", status: "idle", tab: "t-h1" }];
      let terms = [{ address: "t-ag", state: "live", status: "idle", turn: 2, labels: {} }];
      env.panes = () => livePanes;
      env.agents = () => ags;
      env.terminals = () => terms;
      env.focused = () => focusNow;
      const v = open({
        overlay: "cu-live",
        shells: [{ pane: "p-zsh", terminal: "t-z", name: "zsh", space: "pulls.review", spaceId: "s-p", machine: "vps", program: null }],
        cards: [{ pane: "p-dev", name: "Dev server", space: "herdling", spaceId: "s-h", machine: null, process: "node", program: null }],
      });
      let tr = v.render(cx);
      assert.ok(strings(find(tr, "clean-up-shells")).includes("1"), "the shelf is live while its shell is unfocused");
      // Shelf head right-side note truncates right-aligned instead of overflowing with flex_none.
      const shellsItems = find(tr, "clean-up-shells").items;
      const side = shellsItems.find((el) => el?.items?.includes?.("closes pulls.review"));
      assert.deepEqual([Boolean(side.style.flex_1), side.style.min_w, Boolean(side.style.truncate), Boolean(side.style.text_right), side.style.flex_none],
        [true, 0, true, true, undefined], "closes note shrinks and truncates cleanly inside 512px");
      // Shell row shows remote machine + server.svg and caps space width before the fixed Close button.
      fire(find(tr, "clean-up-shells"), "on_click", {}, cx);
      tr = v.render(cx);
      const remoteRow = find(tr, "clean-up-shell-p-zsh");
      assert.ok(strings(remoteRow).includes("vps"), "shell row names its remote machine");
      const meta = remoteRow.items.at(-2);
      assert.equal(remoteRow.items.at(-1).key, "clean-up-close-pane-p-zsh", "shell row Close button sits fixed at the right end");
      assert.equal(meta.style.max_w, 180, "shell row metadata capped so space cannot crush name");
      assert.ok(meta.items.some((el) => el?.kind === "svg" && el.source === "mods/t3-actions/icons/server.svg"), "shell row draws server.svg for remote machine");
      assert.deepEqual([meta.items[0].style.min_w, Boolean(meta.items[0].style.truncate)], [0, true], "shell row space truncates");
      // The shell now runs an agent -> dropped.
      ags = [{ address: "t-z", status: "working", tab: "t-p" }];
      tr = v.render(cx);
      assert.equal(find(tr, "clean-up-shells"), null, "a shell turned agent drops from Idle shells");
      // It started a busy sub-agent -> dropped.
      ags = [];
      terms = [{ address: "t-kid", parent: "t-z", state: "live", status: "blocked" }];
      tr = v.render(cx);
      assert.equal(find(tr, "clean-up-shells"), null, "a shell with a busy sub-agent drops from Idle shells");
      // Back to idle; its tab becomes focused -> dropped.
      terms = [];
      tr = v.render(cx);
      assert.ok(find(tr, "clean-up-shells"), "back to idle, the shell is back");
      focusNow = { tab: "t-p" };
      tr = v.render(cx);
      assert.equal(find(tr, "clean-up-shells"), null, "focused shell tab drops from Idle shells");
      // Terminal replaced in pane -> dropped too.
      focusNow = { tab: "b" };
      livePanes = [{ pane: "p-zsh", tab: "t-p", terminal: "t-new" }, { pane: "p-dev", tab: "t-h2", terminal: "t-dev" }];
      tr = v.render(cx);
      assert.equal(find(tr, "clean-up-shells"), null, "replaced terminal drops from Idle shells");
      env.focused = focusedWere;
    }

    // Card hover tracks view.overCard separately from Stop's view.hot: moving across card and Stop keeps card lit with zero structural change.
    {
      env.panes = () => live;
      env.agents = () => liveAgents;
      env.terminals = () => liveTerms;
      const v = open();
      let tr = v.render(cx);
      const restCard = find(tr, "clean-up-card-p-dev");
      const restShape = restCard.items.map(shapeOf);
      assert.ok(find(tr, "clean-up-stop-p-dev"), "Stop is already present at rest");
      assert.equal(restCard.style.bg, theme.foreground + "0a", "card has rest fill");
      fire(restCard, "on_hover", true, cx);
      tr = v.render(cx);
      assert.equal(find(tr, "clean-up-card-p-dev").style.bg, theme.foreground + "12", "entering card lights its fill");
      assert.deepEqual(find(tr, "clean-up-card-p-dev").items.map(shapeOf), restShape, "entering card keeps identical child structure");
      assert.ok(strings(find(tr, "clean-up-card-p-dev")).includes("node"), "entering card keeps process visible");
      fire(find(tr, "clean-up-stop-p-dev"), "on_hover", true, cx);
      tr = v.render(cx);
      assert.equal(v.hot, "clean-up-stop-p-dev");
      assert.equal(find(tr, "clean-up-stop-p-dev").style.text_color, theme.foreground, "hovering Stop brightens it");
      assert.equal(find(tr, "clean-up-card-p-dev").style.bg, theme.foreground + "12", "card stays lit while Stop is hovered");
      fire(find(tr, "clean-up-stop-p-dev"), "on_hover", false, cx);
      tr = v.render(cx);
      assert.equal(v.hot, null, "leaving Stop clears Stop's hot");
      assert.equal(find(tr, "clean-up-stop-p-dev").style.text_color, theme.dim, "leaving Stop dims it back");
      assert.equal(find(tr, "clean-up-card-p-dev").style.bg, theme.foreground + "12", "card stays lit while pointer is still on card");
      const before = calls.length;
      fire(find(tr, "action-clean-up"), "on_key_down", { key: "d", modifiers: { control: true } }, cx);
      assert.deepEqual(calls.slice(before), [["t3-tabs.stop-pane:p-dev", {}]], "Ctrl+D immediately targets the hovered card");
      fire(find(tr, "clean-up-card-p-dev"), "on_hover", false, cx);
      tr = v.render(cx);
      assert.equal(find(tr, "clean-up-card-p-dev").style.bg, theme.foreground + "0a", "leaving card restores rest fill");
      assert.ok(find(tr, "clean-up-stop-p-dev"), "leaving card keeps Stop rendered");
      assert.deepEqual(find(tr, "clean-up-card-p-dev").items.map(shapeOf), restShape, "leaving card keeps identical child structure");
    }

    // Auto-close when all items disappear (e.g. last Left behind card stopped): schedules closeOverlay once via cx.timer.after(0).
    {
      let remaining = [{ pane: "p-dev", tab: "t-h2" }];
      env.panes = () => remaining;
      const closed = [], scheduled = [];
      const deferCx = { ...cx, timer: { ...cx.timer, after: (ms, f) => { scheduled.push({ ms, f }); return { cancel() {} }; } } };
      const v = open({ overlay: "cu-auto", shells: [], command: null, cards: [{ pane: "p-dev", name: "Dev server", space: "herdling", spaceId: "s-h", machine: null, process: "node", program: null }] });
      v.testScope.closeOverlay = (id) => closed.push(id);
      v.render(deferCx);
      assert.deepEqual([scheduled.length, closed.length], [0, 0], "stays open while an item remains");
      remaining = [];
      v.render(deferCx);
      v.render(deferCx);
      assert.equal(scheduled.length, 1, "schedules auto-close once");
      assert.equal(scheduled[0].ms, 0);
      assert.equal(closed.length, 0, "doesn't close synchronously during render");
      scheduled[0].f(deferCx);
      assert.deepEqual(closed, ["cu-auto"], "auto-closes the overlay");
    }

    // Enter when total === 0 closes the dialog (matching the sole Done button) and never runs a stale cleanup command.
    {
      env.panes = () => [{ pane: "p-dev", tab: "t-h2" }];
      const closed = [];
      const v = open({ overlay: "cu-enter", shells: [{ pane: "p-gone-idle", name: "zsh", space: "api", spaceId: "s-a", machine: null, program: null }], command: { name: "t3-tabs.cleanup-now:9" },
        cards: [{ pane: "p-dev", name: "Dev server", space: "herdling", spaceId: "s-h", machine: null, process: "node", program: null }] });
      v.testScope.closeOverlay = (id) => closed.push(id);
      const tr = v.render(cx);
      const before = calls.length;
      fire(find(tr, "action-clean-up"), "on_key_down", { key: "enter" }, cx);
      assert.deepEqual([closed, calls.slice(before)], [["cu-enter"], []], "Enter closes when total === 0 and runs no command");
    }

    env.panes = panesWere; env.spaces = spacesWere; env.agents = agentsWere; env.terminals = termsWere;
  }

  // T3's alert dialog: its buttons run the command or only close, Enter runs it, Esc only closes.
  {
    const ask = (p) => load({ actions: "confirm", title: "Close?", detail: "It stops.", command: { name: "x.y", args: { a: 1 } }, ...p });
    let ran = calls.length;
    fire(find(ask().render(), "confirm-no"), "on_click", {}, cx);
    assert.equal(calls.length, ran, "Cancel runs nothing");
    // As the editor's Delete: the theme's red on the raised fill, no block of color; it says what it does. A bare footer, as the editor's.
    Object.assign(theme, { ansi1: "#f38ba8", raised: "#313244" });
    const yesButton = find(ask({ yes: "Close" }).render(), "confirm-yes");
    assert.deepEqual([yesButton.style.text_color, yesButton.style.bg, yesButton.items.at(-1)], ["#f38ba8", "#313244", "Close"]);
    assert.equal(find(ask().render(), "confirm-yes").items.at(-1), "Confirm", "with no word given, Confirm");
    assert.equal(find(ask().render(), "confirm-footer").style.border_t, undefined, "no rule over the buttons");
    delete theme.ansi1; delete theme.raised;
    fire(find(ask().render(), "confirm-yes"), "on_click", {}, cx);
    assert.deepEqual(calls.at(-1), ["x.y", { a: 1 }]);
    ran = calls.length;
    fire(find(ask().render(), "action-confirm"), "on_key_down", { key: "escape" }, cx);
    assert.equal(calls.length, ran, "Esc runs nothing");
    fire(find(ask().render(), "action-confirm"), "on_key_down", { key: "enter" }, cx);
    assert.deepEqual(calls.at(-1), ["x.y", { a: 1 }]);
    const copy = ask();
    delete state["t3-actions.menuClosed"];
    copy.close();
    assert.equal(state["t3-actions.menuClosed"], undefined, "the dialog isn't the menu");
  }

  {
  // Home, End, typing; Enter on a row's Edit is Edit's, not the row's; the bar's stops wait for keyboard mode.
  const menu = load({ actions: "menu" }), key = (e) => fire(find(menu.render(), "actions-menu"), "on_key_down", e, cx);
  key({ key: "end" });
  assert.equal(find(menu.render(), "action-new").style.bg, theme.selected);
  key({ key: "home" });
  assert.notEqual(find(menu.render(), "action-new").style.bg, theme.selected);
  key({ key: "a", key_char: "a", modifiers: {} });
  assert.equal(find(menu.render(), "action-new").style.bg, theme.selected, "typing finds Add action");
  assert.equal(find(menu.render(), "action-new").style.tab_index, undefined, "rows go by the arrows");
}
console.log("ok: Actions controls/editor");
})().catch((e) => { console.error(e); process.exit(1); });
