// The space panel's head and its surface menus, on inert elements: what a press, a key or the panel's cmd-t does.
const assert = require('node:assert/strict'), fs = require('node:fs'), vm = require('node:vm');
const kit = require('./check-kit.js'), element = kit.elements(), { find } = kit;
const order = (n, ids) => { const seen = []; const walk = x => { if (!x || typeof x !== 'object') return; if (ids.includes(x.key)) seen.push(x.key); x.items.forEach(walk); }; walk(n); return seen; };
const calls = [], tips = [], commands = [];
let props = { part: 'surface-empty' }, s = { pages: ['files', 'review', 'panel-empty'], tabs: [], active: null, open: true }, problem = '', folder = '/space';
const win = () => ({ platform: 'macos' }); win.viewport_size = () => ({ width: 1800, height: 1000 });
const glyph = src => { const el = element(); el.src = src; return el; };
const c = vm.createContext({ ui: (n) => n, checking: () => false, View: class {}, div: element, h_flex: element, v_flex: element, svg: glyph, image: glyph,
  props: () => props, panelState: () => s, spaces: () => [{ id: 's', active: true, folder: '/space' }], panes: () => [], zoom: () => 2, window: win, shared: () => null,
  layout: () => ({ id: 'root', children: [{ id: 'panel', children: [{ id: 'panel-head', size: { px: 40 }, padding: [0, 12] }] }] }),
  showPage: id => calls.push(['add', id]), closeSurface: (id, mode) => calls.push(['close', id, mode]), activateSurface: id => calls.push(['select', id]),
  hidePanel() {}, toggleWide() {}, updates: () => ({ app: {} }), openOverlay: p => calls.push(['overlay', p]), closeOverlay: () => calls.push(['dismiss']), run() {},
  reviewRepo: async () => ({ root: problem ? null : '/repo', problem }), workFolder: () => folder,
  REVIEW_STATUS: 'review.status', layoutNode: (n, id) => n?.id === id ? n : (n?.children ?? []).reduce((hit, x) => hit ?? c.layoutNode(x, id), null),
  nextCommand: () => new Promise(r => commands.push(r)),
  stopsInit() {}, stopsEnd() {}, setShared() {}, pressed() {}, justClosed: () => false, DISABLED: 0.64,
  tip: (_v, _t, id, label, el) => { tips.push([id, label]); return el; }, stop: (_v, _t, _i, el) => el, focusRoot: (_v, el) => el, within: () => false,
  glow: () => () => {}, litOnHover: () => () => {}, keptHover: () => ({ hover() {}, move() {} }),
});
const load = f => vm.runInContext(kit.strip(fs.readFileSync(__dirname + '/' + f, 'utf8')), c);
['color.js', 'list.js', 'pierre-icons-data.js', 'pierre-icons.js', 'measured-text.js', 'scroll-strip.js', 'status-mark.js', 'store.js', 'palette.js'].forEach(load);
vm.runInContext('(() => {\n' + ['button.js', 'trigger.js', 'tab.js'].map(f => fs.readFileSync(__dirname + '/' + f, 'utf8')).join('\n').replace(/^import [^;]*;\n/gm, '').replace(/^export /gm, '') + '\nglobalThis.drawButton = button; globalThis.radiusOf = radiusOf; globalThis.tint = tint; globalThis.GROUP_GAP = GROUP_GAP; globalThis.DISABLED = DISABLED; globalThis.trigger = trigger; globalThis.hang = hang; globalThis.closableTab = tab; globalThis.ghostTint = tint; globalThis.keepPress = keepPress;\n})();', c);
load('menu-row.js');
vm.runInContext(fs.readFileSync(__dirname + '/main.js', 'utf8').replace(/^import [^;]*;\n/gm, '').replace('export default class', 'globalThis.Mod = class'), c);
const t = { foreground: '#ffffff', muted: '#888888', dim: '#777777', selected: '#333333', chrome: '#111111', hover: '#222222', popover: '#000000', border: '#444444', raised: '#555555' };
c.theme = () => t;
const cx = { notify() {}, stop_propagation() {}, spawn: f => f(cx), timer: { every() {}, after() {} }, focus_handle: () => ({ focus() {} }),
  write_to_clipboard: path => calls.push(['copy', path]) };
const flush = () => new Promise(setImmediate);
const mod = (p) => { props = p; const v = new c.Mod(); v.init({}, cx); return v; };

(async () => {
  // Open a surface: a row's letter, arrows and Enter pick; modified letters don't; Review greyed while it can't read here.
  problem = 'This tab\'s folder is not in a Git repository.';
  let view = mod({ part: 'surface-empty' }); await flush();
  const key = stroke => view.surfaceView(t).handlers.on_key_down({ key: stroke.split('-').at(-1), keystroke: stroke }, cx);
  key('cmd-f'); key('r'); assert.equal(calls.length, 0, 'modified letters and a greyed Review do nothing');
  assert.equal(find(view.surfaceView(t), 'surface-option-1').style.opacity, 0.64);
  assert.ok(tips.some(([, label]) => label === problem), 'a greyed Review says why');
  key('down'); key('enter'); assert.deepEqual(calls.pop(), ['add', 'files']);
  // Its tab's terminal moves into a repository: Review is offered, read where that terminal works, though the space folder isn't one.
  // Asked as it draws (Herdr draws again when a terminal's folder or focus moves), never on a clock that runs while the window idles.
  problem = ''; folder = '/repo/sub'; view.render(cx); await flush();
  key('r'); assert.deepEqual(calls.pop(), ['add', 'review']);
  s.pages = ['files', 'panel-empty']; assert.equal(find(view.surfaceView(t), 'surface-option-1'), null, 'uninstalled Review is absent');
  s.pages = ['files', 'review', 'panel-empty'];
  for (const part of ['surface-empty', 'surface-menu']) {
    props = { part }; const clocks = [];
    new c.Mod().init({}, { ...cx, timer: { every: (ms) => clocks.push(ms), after() {} } });
    assert.deepEqual(clocks, [], `${part} keeps no clock`);
  }
  // The docked empty page doesn't take the keyboard from the terminal; a popup menu does.
  for (const [part, takes] of [['surface-empty', false], ['surface-menu', true]]) {
    props = { part }; let took = false; const v = new c.Mod();
    v.init({}, { ...cx, focus_handle: () => ({ focus() { took = true; } }) });
    assert.equal(took, takes, `${part} ${takes ? 'takes' : 'leaves'} the keyboard`);
  }

  // The head: many tabs overflow. T3's arrows sit together after the tabs, before the panel's buttons; at the start only › works.
  s.tabs = Array.from({ length: 12 }, (_, i) => ({ id: `file:f${i}.js`, path: `f${i}.js`, born: i + 1 })); s.active = s.tabs[0].id;
  const head = mod({ part: 'panel' });
  const measure = (root) => {
    for (const tab of s.tabs) find(root, `surface-${tab.id}`).handlers.on_size_change({ width: 200 }, cx);
    find(root, 'surface-scroll').handlers.on_size_change({ width: 600 }, cx);
    find(root, 'panel-head').handlers.on_size_change({ width: 900 }, cx);
  };
  let root = head.panelHead(t); measure(root); root = head.panelHead(t);
  {
    // One edge (t4-tokens R1): the head's first and last boxes 12 inside the panel column, so the toggle stands where the closed
    // panel's does (t4-tabs check-buttons); the pages start at the column's edge, on the head's colour, down to the window's bottom.
    const real = JSON.parse(require('node:fs').readFileSync(__dirname + '/../../layouts/herdr-t4.json', 'utf8'));
    const node = (n, id) => n?.id === id ? n : (n?.children ?? []).map(k => node(k, id)).find(Boolean), side = n => [].concat(n?.padding ?? 0).at(-1);
    const panel = node(real, 'panel'), body = node(real, 'panel-body'), paint = n => n.background ?? panel.background;
    assert.equal(side(panel) + side(node(real, 'panel-head')) + (root.style.px ?? 0), 12, "the panel head's ends, 12 inside the panel");
    assert.equal(side(panel) + side(body), 0, 'the pages start at the panel column edge');
    assert.deepEqual([paint(body), body.radius ?? 0, panel.children.at(-1).id], [paint(node(real, 'panel-head')), 0, 'panel-body'], 'one surface, head to bottom');
  }
  {
    // Tabs and buttons light as T3's: the text color at 7% for the one shown or on, 4% hovered, not the theme's selected.
    const hovered = (n) => n.hoverStyle.bg;
    assert.equal(find(root, 'surface-file:f0.js').style.bg, '#ffffff12', 'the tab shown: 7%');
    assert.equal(hovered(find(root, 'surface-file:f1.js')), '#ffffff0a', 'another, hovered: 4%');
    assert.equal(find(root, 'panel-close').style.bg, '#ffffff12', 'the panel toggle, on while the panel shows: 7%');
  }
  // Buttons of one group stand 4 apart, as T3's PanelLayoutControls (t4-tokens P3): each fill its own rounded square.
  assert.deepEqual([find(root, 'surface-arrows').style.gap, find(root, 'panel-controls').style.gap], [4, 4], '‹ › and ⤢ with the toggle, 4 apart');
  {
    // The window's buttons stand here while the panel is open: named as the tab bar names them, and maximized, the middle one restores.
    const names = () => ['minimize', 'maximize', 'close'].map(cmd => find(head.panelHead(t), `panel-window-${cmd}`).style.accessibility_label);
    const was = c.window; let maximized = false;
    c.window = () => ({ platform: 'windows', buttons: true, maximized });
    assert.deepEqual(names(), ['Minimize', 'Maximize', 'Close window']);
    maximized = true;
    assert.deepEqual(names(), ['Minimize', 'Restore', 'Close window']);
    c.window = was;
  }
  assert.deepEqual(order(root, ['surface-scroll', 'surface-back', 'surface-next', 'panel-wide']), ['surface-scroll', 'surface-back', 'surface-next', 'panel-wide']);
  assert.equal(find(root, 'surface-back').style.opacity, 0.64, '‹ disabled at the start');
  assert.notEqual(find(root, 'surface-next').style.opacity, 0.64);
  for (let i = 0; i < 20; i++) find(head.panelHead(t), 'surface-next').handlers.on_click?.({}, cx);
  root = head.panelHead(t);
  assert.equal(find(root, 'surface-next').style.opacity, 0.64, '› disabled at the end');
  assert.notEqual(find(root, 'surface-back').style.opacity, 0.64);
  // The panel's cmd-t (keys.json → t4-chrome.surface-menu) opens + 's menu under +, where its press would.
  s.tabs = s.tabs.slice(0, 2); s.active = s.tabs[0].id; root = head.panelHead(t); root = head.panelHead(t);
  calls.length = 0; commands.shift()('surface-menu'); await flush();
  const menu = calls.find(([k]) => k === 'overlay')[1];
  // 1800 px wide, zoom 2: the head's mod (900 px, 450 logical) ends its padding's 12 in from the right; its strip starts there, + after two 100 tabs and their 4px gaps.
  assert.equal(menu.props.part, 'surface-menu');
  assert.deepEqual({ ...menu.at }, { x: 1800 - (12 + 450) * 2 + 2 * 104 * 2, y: (32 + 6) * 2 });
  assert.equal(menu.height, 2 * 28 + 8, 'as tall as its rows');
  assert.deepEqual([...head.pageItems({ pages: ['panel-empty', 'issues', 'files', 'notes', 'review', 'pulls'] }).map(i => i.label)], ['Files', 'Review', 'Pull requests', 'Issues', 'notes'],
    'every page slot, named ones in their order, another mod\'s by its id');
  assert.deepEqual([...head.pageItems({ pages: ['panel-empty', 'issues', 'pulls'] }).map(i => i.label)], ['Pull requests', 'Issues'], 'no Files where the layout has no slot for it');
  // A press on + : under its box.
  calls.length = 0; const add = find(root, 'surface-add');
  add.handlers["on_mouse_down:left"]({ bounds: { x: 500, y: 10, width: 48, height: 48 } }, cx); add.handlers.on_click({}, cx);
  assert.deepEqual({ ...calls.find(([k]) => k === 'overlay')[1].at }, { x: 500, y: 70 });
  // A middle press closes its tab; a right press opens its menu, as tall as its rows: a file's has Copy path, Review's not.
  find(root, 'surface-file:f0.js').handlers["on_mouse_down:middle"]({}, cx); assert.deepEqual(calls.at(-1), ['close', 'file:f0.js', undefined]);
  s.tabs.push({ id: 'review', born: 13 });
  const openTabMenu = id => {
    props = { part: 'panel' }; calls.length = 0;
    find(head.render(cx), `surface-${id}`).handlers['on_mouse_down:right']({}, cx);
    return calls.find(([k]) => k === 'overlay')[1];
  };
  for (const [id, rows] of [['file:f0.js', 5], ['review', 4]]) {
    assert.equal(openTabMenu(id).height, rows * 28 + 8, `${id}: ${rows} rows`);
  }
  // Its menu: the rightmost can't close to its right; Close others closes the rest.
  const tabMenu = id => mod({ ...openTabMenu(id).props, overlay: 'context' });
  const option = (root, label) => kit.walk(root).find(n => n.style.accessibility_label === label);
  view = tabMenu('review');
  assert.equal(option(view.render(cx), 'Close to the right').style.opacity, 0.64);
  option(view.render(cx), 'Close others').handlers.on_click({}, cx); assert.deepEqual(calls.at(-1), ['close', 'review', 'others']);

  // Pick an old row with the pointer before repaint, or press Enter after repaint. Neither opens a new target by path.
  const stale = {};
  for (const how of ['click', 'enter', 'copy']) {
    view = tabMenu('file:f0.js');
    const before = view.render(cx), type = (root, key) => root.handlers.on_key_down({ key, keystroke: key }, cx);
    if (how === 'enter') for (let i = 0; i < 3; i++) type(view.render(cx), 'down'); // Copy path, Close, Close others
    const old = s.tabs[0];
    s.tabs = s.tabs.slice(1); // close, then open the same file in this space
    s.tabs = [{ ...old, born: old.born + 20 }, ...s.tabs];
    calls.length = 0;
    if (how === 'enter') type(view.render(cx), 'enter');
    else option(before, how === 'copy' ? 'Copy path' : 'Close others').handlers.on_click({}, cx);
    stale[how] = calls.splice(0);
  }
  assert.deepEqual(stale, { click: [['dismiss']], enter: [['dismiss']], copy: [['dismiss']] }, 'a closed tab instance only dismisses its old menu');

  // The same instance has moved, so Close to the right now applies to the tabs in the current order.
  view = tabMenu('review');
  assert.equal(option(view.render(cx), 'Close to the right').style.opacity, 0.64);
  s.tabs = [s.tabs.at(-1), ...s.tabs.slice(0, -1)];
  option(view.render(cx), 'Close to the right').handlers.on_click({}, cx);
  assert.deepEqual(calls.at(-1), ['close', 'review', 'right']);
  // A tab's name: a tooltip only when cut, and then its name, as T3's file tabs don't tell same names apart.
  s.tabs = [{ id: 'file:src/app.js', path: 'src/app.js' }]; s.active = s.tabs[0].id; props = { part: 'panel' };
  const named = (width) => { tips.length = 0; let r = head.panelHead(t); find(r, 'text-name-surface-file:src/app.js').handlers.on_size_change({ width }, cx); find(r, 'text-measure-surface-file:src/app.js').handlers.on_size_change({ width: 72 }, cx); tips.length = 0; head.panelHead(t); return tips.find(([id]) => id === 'surface-file:src/app.js'); };
  assert.equal(named(72), undefined, 'a whole name has no tooltip');
  assert.deepEqual(named(40), ['surface-file:src/app.js', 'app.js'], 'cut, its name');
  console.log('ok: panel head arrows, + and cmd-t menus under +, tab instance menus, Review offered where the tab works');
})().catch(e => { console.error(e); process.exit(1); });
