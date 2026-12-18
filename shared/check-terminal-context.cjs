const assert = require('node:assert/strict'), fs = require('node:fs'), vm = require('node:vm');
let f = { space: 's', tab: 'b', terminal: 't1', cwd: '/source' }, all = [{ tab: 'b', terminal: 't1' }];
let space = { id: 's', active: true, folder: '/space', tabs: [{ id: 'b', active: true }] };
const reads = { panes: 0 };
const c = vm.createContext({ focused: () => f, panes: () => { reads.panes++; return all; }, spaces: () => [space], Map });
vm.runInContext(fs.readFileSync(__dirname + '/terminal-context.js', 'utf8').replace(/^import .*;\n/gm, '').replace(/^export /gm, '') + '\nglobalThis.api = { rememberTerminal, terminalFor, workFolder, spaceFolder };', c);
assert.equal(c.api.terminalFor().terminal, 't1');
f = { space: 's', tab: 'b', terminal: null, cwd: null };
assert.equal(c.api.terminalFor().cwd, '/source', 'mod focus keeps the source terminal and cwd');
assert.equal(c.api.terminalFor('s', 'other'), null, 'never fall back to another tab');
all = []; assert.equal(c.api.terminalFor(), null, 'closed terminals are not paste targets');
// The folder a tab works in: its last terminal's cwd as it is now, else another of its terminals', else the space's.
f = { space: 's', tab: 'b', terminal: 't2', cwd: '/old' }; all = [{ tab: 'b', terminal: 't2', cwd: '/repo/sub' }];
assert.equal(c.api.workFolder(), '/repo/sub', 'the terminal cwd now, not when it was focused');
f = null; all = [{ tab: 'b', terminal: 't2', cwd: '/repo/sub' }, { tab: 'b', terminal: 't3', cwd: '/elsewhere' }];
assert.equal(c.api.workFolder(), '/repo/sub', 'focus gone to a mod: the last terminal still counts');
all = [{ tab: 'b', terminal: 't4', cwd: '/beside' }];
assert.equal(c.api.workFolder(), '/beside');
all = [];
assert.equal(c.api.workFolder(), '/space', 'no terminal: the space folder');
// A panel head asks on every draw (t4-chrome's probeReview): one read of the panes answers it, each read copying every pane.
f = { space: 's', tab: 'b', terminal: 't2', cwd: '/old' }; all = [{ tab: 'b', terminal: 't2', cwd: '/repo/sub' }];
reads.panes = 0;
assert.equal(c.api.workFolder(), '/repo/sub');
assert.equal(reads.panes, 1, `${reads.panes} reads of panes() for one work folder`);
reads.panes = 0;
assert.equal(c.api.terminalFor().terminal, 't2');
assert.equal(reads.panes, 1, `${reads.panes} reads of panes() for one terminal`);
reads.panes = 0;
assert.equal(c.api.workFolder('s', 'b', all), '/repo/sub');
assert.equal(reads.panes, 0, 'handed the caller\'s panes, none');
// Space-level live folder: first pane in panes() order belonging to any of the space's tabs with a non-empty cwd.
{
  const sp = { id: 's', folder: '/wrong', tabs: [{ id: 't-term', active: false }, { id: 't-mod', active: true }, { id: 't-new', active: false }] };
  const ps = [
    { tab: 'other-space', terminal: 't0', cwd: '/other' },
    { tab: 't-new', terminal: 't2', cwd: '' },
    { tab: 't-term', terminal: 't1', cwd: '/real' },
    { tab: 't-new', terminal: 't3', cwd: '/later' },
  ];
  reads.panes = 0;
  assert.equal(c.api.spaceFolder(sp, ps), '/real', 'picks the first non-empty cwd among the space\'s tabs, even when another tab is active');
  assert.equal(reads.panes, 0, 'handed panes, does not call panes()');
  assert.equal(c.api.spaceFolder({ id: 'empty', tabs: [{ id: 't-mod', active: true }] }, ps), null, 'null when no pane in the space has a cwd');
  all = ps;
  assert.equal(c.api.spaceFolder(sp), '/real', 'defaults to panes() when omitted');
  assert.equal(reads.panes, 1);
}
console.log('ok: last active terminal stays per tab and is removed when closed; a tab works in its last terminal\'s folder');
