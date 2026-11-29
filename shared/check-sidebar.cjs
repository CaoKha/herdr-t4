const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "sidebar.js"), "utf8").replace(/^import [^;]*;\n/gm, "").replace(/^export /gm, "");
const { sidebarRail, toggleLeft } = vm.runInNewContext(source + "\n({ sidebarRail, toggleLeft });");

for (const hidden of [false, true]) {
  const rail = { id: "sidebar", hidden, children: [{ id: "lists", children: [] }] };
  const root = { children: [{ id: "other" }, { children: [rail] }] };
  assert.equal(sidebarRail(root), rail, "found nested, whether shown or hidden");
}
for (const root of [undefined, null, {}, { children: [{ id: "lists" }] }]) assert.equal(sidebarRail(root), undefined);

// The sidebar's toggle stands in one place, shown or hidden, as T3's: past the macOS window buttons when the layout draws
// them (traffic lights 16 in: the last ends at 68, unzoomed), else 8 in.
const mac = { platform: "macos", titlebar: "none" }, lit = { traffic_lights: [16, 12] };
assert.equal(toggleLeft(mac, lit, 1), 78);
assert.equal(toggleLeft(mac, lit, 2), 37, "the buttons are screen points; the inset is logical");
for (const [w, root] of [[{ ...mac, fullscreen: true }, lit], [{ platform: "macos" }, lit], [mac, {}], [{ platform: "linux", titlebar: "none" }, lit], [undefined, undefined]])
  assert.equal(toggleLeft(w, root, 1), 8, "no window buttons of the layout's: 8 in");

console.log("ok: sidebar rail found shown or hidden, or missing; the toggle's one place.");
