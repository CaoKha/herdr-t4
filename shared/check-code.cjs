// Code views (code.js): the language a file name or a fence's info string colours as, the style an editor is made from, a diff's
// block and a box's wheel.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const kit = require("./check-kit.js");
const element = kit.elements();
// A TextView keeps its source and every range it paints.
const textView = (key, source) => {
  const node = { kind: "textview", key, source, items: [], handlers: {}, style: {}, ranges: [] };
  const el = new Proxy(node, { get: (target, k) => k in target ? target[k]
    : (...a) => { if (k === "highlight_range") target.ranges.push(a); else target.style[k] = a[0]; return el; } });
  return el;
};
// An editor's state keeps what it was made with and where its cursor was put.
const editorState = (opts) => ({ opts, cursor: null, set_selected_range(r) { this.cursor = r; }, release() {} });
const load = (scale = 1, zoom = 1) => {
  const c = vm.createContext({ keepPress: (_e, cx) => cx.stop_propagation(), div: () => element(), TextView: { markdown: textView }, Editor: { new: () => element("editor") }, settings: () => ({ font_family: "Mono" }), alpha: (c, a) => `${c}${a}`,
    ui: (n) => scale === 1 ? n : Math.round(n * scale), zoom: () => zoom, EditorState: { new: editorState }, ScrollHandle: { new: () => ({ release() {} }) },
    theme: () => ({}), checking: () => false });
  vm.runInContext(fs.readFileSync(path.join(__dirname, "code.js"), "utf8").replace(/^import [^;]*;\r?\n/gm, "").replace(/^export /gm, "")
    + "\nglobalThis.code = { languageOf, fenceLanguage, fenceDiff, diffRows, diffRowsOf, codeStyle, codeSyntax, canScroll, initCode, diffView, codeView, drewCode, hunkView, syncCode };", c);
  return c.code;
};
const code = load();

for (const [name, lang] of [["a.tsx", "js"], ["a.jsonc", "json"], ["a.yml", "yaml"], ["a.rs", "rust"], ["Makefile", "makefile"], ["GNUmakefile", "makefile"],
  ["a.hpp", "cpp"], ["a.toml", undefined], ["a.md", undefined], ["Dockerfile", undefined], ["a.constructor", undefined]])
  assert.equal(code.languageOf(name), lang, name);

for (const [info, lang] of [["ts", "js"], ["tsx", "js"], ["jsx", "js"], ["TypeScript", "js"], ["py", "python"], ["python", "python"], ["rs", "rust"],
  ["go", "go"], ["sh", "sh"], ["bash", "bash"], ["zsh", "zsh"], ["shell", "sh"], ["json", "json"], ["yaml", "yaml"], ["yml", "yaml"], ["sql", "sql"],
  ["c++", "cpp"], ["md", "markdown"], ["rust,ignore", "rust"], ["ts title=\"a.ts\"", "js"], ["{.py}", "python"],
  ["toml", undefined], ["diff", undefined], ["text", undefined], ["", undefined], [undefined, undefined], ["constructor", undefined]])
  assert.equal(code.fenceLanguage(info), lang, `fence ${info}`);

const t = { ansi1: "#1", ansi2: "#2", ansi3: "#3", ansi4: "#4", ansi5: "#5", ansi6: "#6", dim: "#d" };
assert.equal(code.codeStyle(t, "Mono"), JSON.stringify(["#5", "#2", "#d", "#4", "#3", "#1", "#6", "Mono", 12]), "every syntax colour, the font and the size");
assert.equal(JSON.parse(load(16 / 13).codeStyle(t, "Mono")).at(-1), 15, "the size follows the text size: an editor is made again");
assert.notEqual(code.codeStyle({ ...t, ansi5: "#9" }, "Mono"), code.codeStyle(t, "Mono"));
for (const [info, diff] of [["diff", true], ["patch", true], ["Diff", true], ["{.diff}", true], ["diff title=\"x\"", true], ["diff-so-fancy", false],
  ["js", false], ["", false], [undefined, false]])
  assert.equal(code.fenceDiff(info), diff, `diff fence ${info}`);

const kinds = (text) => Array.from(code.diffRows(text), (r) => [r.kind, r.text]);
assert.deepEqual(kinds("diff --git a/x b/x\r\nindex 1..2 100644\r\n--- a/x\r\n+++ b/x\r\n@@ -1,3 +1,3 @@ f()\r\n a\r\n--- old\r\n+++ new\r\n\r\n\\ No newline at end of file\r\n"),
  [["head", "diff --git a/x b/x"], ["head", "index 1..2 100644"], ["head", "--- a/x"], ["head", "+++ b/x"], ["hunk", "@@ -1,3 +1,3 @@ f()"],
    ["", " a"], ["del", "--- old"], ["add", "+++ new"], ["", ""], ["head", "\\ No newline at end of file"]],
  "headers, a hunk by its counts (a removed `--`, an added `++`, an empty context line), CRLF off, the last newline no row");
assert.deepEqual(kinds("@@ -1 +1 @@\n-a\n+b\n--- a/y\n+++ b/y\n@@ -5,2 +5,2 @@\n\tx"),
  [["hunk", "@@ -1 +1 @@"], ["del", "-a"], ["add", "+b"], ["head", "--- a/y"], ["head", "+++ b/y"], ["hunk", "@@ -5,2 +5,2 @@"], ["", "    x"]],
  "a hunk ends with its counts: the next file's header; a tab as 4 spaces");
assert.deepEqual(kinds("-old\n+new\n same\n@@ step @@\n+more\n\nplain"),
  [["del", "-old"], ["add", "+new"], ["", " same"], ["hunk", "@@ step @@"], ["add", "+more"], ["", ""], ["", "plain"]], "a written diff without counts: by its first character");
const part = { text: "+a" }, rows = code.diffRowsOf(part, part.text);
assert.equal(code.diffRowsOf(part, "-changed"), rows, "made once per owner");
assert.notEqual(code.diffRowsOf({ text: "+a" }, "+a"), rows, "another owner, made again");

// A box's wheel: taken while it can still move that way, the page's at its ends and when nothing overflows.
const at = (y, view = 100, content = 300) => ({ offset: () => ({ y }), viewport_size: () => ({ height: view }), content_size: () => ({ height: content }) });
assert.ok(code.canScroll(at(50), 10) && code.canScroll(at(50), -10), "mid-way, both ways");
assert.ok(!code.canScroll(at(0), 10) && code.canScroll(at(0), -10), "at the top: up is the page's");
assert.ok(code.canScroll(at(199.5), 10) && !code.canScroll(at(199.5), -10), "at the bottom: down is the page's");
assert.ok(!code.canScroll(at(0, 100, 100), 10) && !code.canScroll(at(0, 100, 100), -10), "nothing to scroll: the page's");
assert.ok(!code.canScroll(at(50), 0), "a sideways wheel stays the page's");

// A diff is one selectable code block: each washed row's range is its own text in the source, a longer fence past any backticks.
const view = {};
code.initCode(view);
assert.deepEqual(Array.from(code.diffRows("@@ -10,3 +20,3 @@ f\n a\n-b\n+c\n d"), (r) => [r.oldLine ?? null, r.newLine ?? null]),
  [[null, null], [10, 20], [11, null], [null, 21], [12, 22]], "each row's line on the old side and on the new, where it has one");
const drows = code.diffRows("@@ -1,2 +1,2 @@\n-old ```x```\n+new\n same\n+");
const draw = (v, d) => kit.find(code.diffView(v, { ansi1: "R", ansi2: "G", foreground: "F", background: "B" }, "d", d), "d-text");
let block = draw(view, drows);
assert.equal(block.style.selectable, true);
assert.ok(block.source.startsWith("````diff\n") && block.source.endsWith("\n````"), "the fence outruns the text's backticks");
assert.deepEqual(block.ranges.map(([a, b, color]) => [block.source.slice(a, b), color]),
  [["@@ -1,2 +1,2 @@", "F0d"], ["-old ```x```", "R1c"], ["+new", "G1c"], ["+", "G1c"]], "context unwashed, the rest by kind");
// A scroll box lays a TextView out taller than it draws: a short diff gets a plain box, sized by its text, with no wheel of its own.
const T = { background: "B", foreground: "F", ansi1: "R", ansi2: "G" };
const short = code.diffView(view, T, "d", drows);
assert.equal(short.style.max_h, undefined, "a short diff isn't capped");
assert.equal(short.style.h, undefined, "a short diff is as tall as its text");
assert.ok(short.handlers["on_mouse_down:left"], "a press stays in the block");
assert.equal(code.drewCode(view), false, "a short diff asks for no scroll handle");
view.codeViews.scrolls.set("d", at(50));
assert.ok(!code.diffView(view, T, "d", drows).handlers.on_scroll_wheel, "a short diff leaves the wheel to the page");
// Past CODE_ROWS lines: a scroll box CODE_ROWS rows tall, fixed, since its content's measure can't be trusted.
const lview = {};
code.initCode(lview);
const lrows = code.diffRows(Array.from({ length: 16 }, (_, i) => `+line ${i}`).join("\n"));
const box = code.diffView(lview, T, "d", lrows);
assert.equal(box.style.h, 15 * 20 + 16, "CODE_ROWS rows, then scrolled inside");
assert.ok(!box.handlers.on_scroll_wheel, "no handle until syncCode makes it");
assert.ok(box.handlers["on_mouse_down:left"], "a press stays in the block");
assert.equal(code.drewCode(lview), true, "a box without its handle: syncCode runs");
lview.codeViews.scrolls.set("d", at(50));
const stopped = [];
const wheel = (dy) => kit.fire(code.diffView(lview, { background: "B" }, "d", lrows), "on_scroll_wheel", { delta: { y: dy } }, { stop_propagation: () => stopped.push(dy) });
wheel(10); wheel(-10);
lview.codeViews.scrolls.set("d", at(0)); wheel(5);
assert.deepEqual(stopped, [10, -10], "the block keeps the wheel only while it moves");
// A wheel stopped on the scrolling element never reaches its own scroll, so the box keeps the wheel from the page around it.
const held = code.diffView(lview, { background: "B" }, "d", lrows), scroller = kit.walk(held).find((n) => "track_scroll" in n.style);
assert.ok(scroller && scroller !== held && !scroller.handlers.on_scroll_wheel, "the wheel kept around the area that scrolls, not on it");
const big = load(16 / 13), bigView = {};
big.initCode(bigView);
assert.equal(big.diffView(bigView, T, "d", lrows).style.h, 15 * 25 + 16, "rows grow with the text");

// A code view is unwrapped, a row a line, so no row is guessed or cut; the box is CODE_ROWS of them at most and scrolls the rest.
const cv = {};
code.initCode(cv);
const lines = Array.from({ length: 30 }, (_, i) => `line ${i} ${"x".repeat(i * 9)}`).join("\n");
const plain = code.codeView(cv, {}, "c", lines, undefined);
assert.equal(plain.style.h, 15 * 19 + 16, "15 rows of the editor's line: 12 × 1.618 rounded");
assert.equal(cv.codeViews.drawn.get("c").wrap, false, "unwrapped: a long line scrolls sideways");
cv.codeViews.made.set("c", { ...cv.codeViews.drawn.get("c"), state: {} });
const clipped = (box) => {
  const nodes = kit.walk(box), ed = nodes.find((n) => n.kind === "editor"), clip = nodes.find((n) => n.items.includes(ed));
  return [clip?.style.h, ed?.style.h, Boolean(clip?.style.hasOwnProperty("overflow_hidden"))];
};
assert.deepEqual(clipped(code.codeView(cv, {}, "c", lines, undefined)), [30 * 19, 2 * (30 * 19 + 3 * 19), true], "the editor clipped to all its lines");
// A thread's hunk: its signs taken off into marks, the code unwrapped so each mark stays beside its line, the rows as tall as the
// Editor's: 1.618 of its zoomed font, rounded.
const hunk = (z = 1.1, scale = 1) => {
  const c = load(scale, z), v = {};
  c.initCode(v);
  const t = { ansi1: "R", ansi2: "G", foreground: "F", dim: "D", muted: "M", background: "B" };
  const rows = c.diffRows("@@ -1,3 +1,3 @@ f()\n a\n-b\n+c\n d");
  return { c, v, t, rows, box: c.hunkView(v, t, "h", rows, "js") };
};
let h = hunk();
assert.equal(h.v.codeViews.drawn.get("h").text, "@@ -1,3 +1,3 @@ f()\na\nb\nc\nd", "the code without its signs; the @@ row as it is");
assert.equal(h.v.codeViews.drawn.get("h").wrap, false);
assert.deepEqual([0, 1, 2, 3, 4].map((i) => { const m = kit.find(h.box, `h-mark-${i}`); return [kit.strings(m).join(""), m.style.bg ?? null]; }),
  [["", "F0d"], ["", null], ["-", "R1c"], ["+", "G1c"], ["", null]], "a mark and a wash by kind");
assert.equal(kit.find(h.box, "h-mark-0").style.h, 21 / 1.1, "a row: 12px zoomed to 13.2, × 1.618 rounded to 21");
assert.equal(kit.find(hunk(1.1, 16 / 13).box, "h-mark-0").style.h, 27 / 1.1, "at 15px: 16.5 × 1.618 rounded to 27");
h.c.drewCode(h.v);
h.c.syncCode(h.v, { notify() {} }, true);
const made = h.v.codeViews.made.get("h").state;
assert.equal(made.opts.soft_wrap, false, "made unwrapped");
assert.deepEqual(kit.plain(made.cursor), { start: 0, end: 0 }, "its cursor at the start, or an unwrapped editor scrolls to its last line");
assert.ok(kit.walk(h.c.hunkView(h.v, h.t, "h", h.rows, "js")).some((n) => n.kind === "editor"), "drawn in its editor once made");
assert.deepEqual(clipped(h.c.hunkView(h.v, h.t, "h", h.rows, "js")), [5 * 21 / 1.1, 2 * (5 * 21 / 1.1 + 3 * 21 / 1.1), true], "a hunk's editor clipped to its rows, so it can't scroll under its marks");
const two = h.c.diffRows("+a\n+b");
h.c.hunkView(h.v, h.t, "s", two, "js");
h.c.drewCode(h.v);
h.c.syncCode(h.v, { notify() {} }, true);
assert.deepEqual(clipped(h.c.hunkView(h.v, h.t, "s", two, "js")), [2 * 21 / 1.1, 2 * (2 * 21 / 1.1 + 3 * 21 / 1.1), true], "a short hunk too");
console.log("ok: code: languages by file name and fence, an editor's style and size, diff rows and block, a block's wheel, a hunk's marks");
