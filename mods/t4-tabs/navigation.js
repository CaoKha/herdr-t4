import { checking, exec, spaces, panes, agents, terminals, machines, run, openOverlay, closeOverlay, focused, hc, notify, shared, setShared, home, settings, layout } from "herdr";
import { namer, programOf, isSubAgent } from "./name.js";
import { subAgents, terminalByAddress } from "./tree.js";
import { focusAgent, focusPane } from "./zoom.js";
import { chatFor, isSubAgentChat, shownPanes, withChats } from "./chat.js";
import { agentStep } from "./agent-step.js";
import { newChat, newTab, placeOf } from "./project.js";
import { androidHost } from "./android.js";
import { lookAgents } from "./known-agents.js";
import { rememberProjects, shortFolder } from "./projects.js";
import { t4Settings } from "./layout-settings.js";
import { KEY } from "./store.js";
import { writeLabel } from "./labels.js";
import { continueAgent } from "./continue.js";

const moveAgent = (address, to) => continueAgent({ exec, hc, run, notify, spaces, agents, settings, projects: () => shared(KEY.projects) }, address, to);

// Checks a local directory via `sh` (`fs/promises` is sandboxed to manifest read roots and has no stat); fails open on shell errors.
async function folderExists(folder) {
  try {
    const r = await exec("sh", ["-c", '[ -d "$1" ]', "sh", folder]);
    return r.code !== 1;
  } catch {
    return true;
  }
}

export const nameOf = (c, lead, name) => c.named ? c.name : lead ? name(lead) : "Terminal";

// One instance per Tabs view; the Herdr operations also admit the check's fake core.
export function navigation(core = { checking: () => checking(), spaces, panes, agents, terminals, machines: () => machines(), run, openOverlay, closeOverlay, focused, hc, notify, shared, setShared, home: () => home(), namer, programOf, focusAgent, focusPane, writeLabel, folderExists, moveAgent, androidHost }) {
  const { checking, spaces, panes, agents, terminals, machines, run, openOverlay, closeOverlay, focused, hc, notify, shared, setShared, home, namer, programOf, focusAgent, focusPane, writeLabel, folderExists: checkFolder = folderExists, moveAgent: move = moveAgent, androidHost: locateHost = androidHost } = core;
  const trail = {}, owed = new Map();
  // Spaces that were Home until an agent started there: their rename may not have shown yet.
  const released = new Set();
  let renaming = false, going, inView, wasHome, unread, focusWas, zoomOff, asking, settingsOpen;
  let tabAnswer, tabAskSerial = 0, cleanupAnswer, cleanupSerial = 0, cleanupScanSerial = 0;

  // Home: one place to land, a space of its own on this computer, known by its id so whatever someone arranges there is theirs.
  // The layout's lists leave it out and the keys that walk spaces go around it, so it takes no number. This mod answers for it
  // because the tab bar always shows; the sidebar, with its brand bar, can be hidden.
  const homeId = () => shared(KEY.home);
  // Reads "Home", with a zero-width space nobody types: a space someone else calls Home is never taken for it, and being wrong would hide theirs.
  const HOME_NAME = "Home\u200b";
  const local = (s) => s.machine === null;
  const namedHome = (s) => local(s) && s.named && s.name === HOME_NAME && !released.has(s.id);
  const knownHome = (all = spaces()) => all.find(s => s.id === homeId() && local(s));

  // The id is this computer's (shared.json) and the space the core's, so another window on that core finds Home by its name.
  function knowHome(all = spaces()) {
    const known = knownHome(all);
    // A Home made before it had a name of its own.
    if (known?.name === "Home" && !renaming) { renaming = true; run("space.rename", { id: known.id, name: HOME_NAME }); }
    if (known) return;
    const found = all.find(namedHome);
    if (found) setShared(KEY.home, found.id);
  }
  const atHome = (all = spaces()) => Boolean(knownHome(all)?.active);
  // The one mod Home is (t4.settings, docs/adr/0005); null: a shell in the home folder.
  const homeMod = () => t4Settings().homeMod;
  const fill = () => homeMod() ? { mod: homeMod() } : {};
  // spaces() catches up a frame or so after a command, so each step waits to see the one before.
  async function seen(cx, look) {
    // 10s: past this a slow core's Home would be there with nothing knowing it's Home, an orphan in the lists.
    for (let i = 0; i < 400; i++) {
      const found = look();
      if (found) return found;
      await new Promise(resolve => cx.timer.after(25, () => resolve(undefined)));
    }
    return null;
  }
  async function goHome(cx) {
    // Before this computer's layout is read, a Home that exists reads as missing.
    const here = machines().find(m => m.name === null);
    if (here && here.layout !== "ready") return;
    const all = spaces();
    knowHome(all);
    if (knownHome(all)) return refitHome(true);
    const before = new Set(all.map(s => s.id)), from = all.find(s => s.active)?.id;
    // `space.new` can't start with a mod. Keep the current space showing while Home gets its page.
    run("space.new", { name: HOME_NAME, machine: "", folder: home(), focus: false });
    const found = await seen(cx, () => spaces().find(s => !before.has(s.id) && namedHome(s))?.id);
    const made = spaces().find(s => s.id === found && namedHome(s));
    if (!made) return;
    setShared(KEY.home, made.id);
    const sameHome = () => spaces().find(s => s.id === made.id && namedHome(s));
    const shell = made.tabs[0]?.id, mod = homeMod();
    let page = shell;
    if (mod) {
      const oldTabs = new Set(made.tabs.map(c => c.id));
      run("tab.new", { space: made.id, name: "Home", mod, focus: false });
      page = await seen(cx, () => {
        const pages = sameHome()?.tabs.filter(c => !oldTabs.has(c.id) && c.named && c.name === "Home");
        if (!pages?.length) return;
        const ps = panes();
        return pages.find(c => ps.some(p => p.tab === c.id && p.mod === mod))?.id;
      });
    }
    const tabs = sameHome()?.tabs ?? [];
    if (!tabs.some(c => c.id === page)) return;
    const shown = spaces().find(s => s.active)?.id;
    // The person may have selected another space while the page was being prepared.
    if (shown === from || shown === made.id) {
      api.arrive?.(made.id);
      run("tab.select", { id: page });
    }
    if (mod && tabs.some(c => c.id === shell)) run("tab.close", { id: shell, confirmed: true });
  }
  // The Agents list's rows, shown or hidden, stopping at either end.
  function step(command) {
    const to = agentStep(shared, spaces(), command === "next" ? 1 : -1);
    if (to?.startsWith("pane:")) focusPane(to.slice(5));
    else if (to) focusAgent(to);
  }
  // A space by the keys. Out of view Herdr may have moved its active tab to a closed one's neighbour, and being shown costs an
  // agent its unread done: return to the tab last shown there. tab.select brings the space along, so its active tab never shows.
  function showSpace(s) {
    const back = trail[s.id]?.find(id => s.tabs.some(c => c.id === id));
    api.arrive?.(s.id);
    run(back ? "tab.select" : "space.select", { id: back ?? s.id });
  }
  // The spaces the keys count and walk: all but Home, wrapping as space.next does.
  function selectSpace(index) {
    const s = spaces().filter(s => s.id !== homeId())[index - 1];
    if (s) showSpace(s);
  }
  function walkSpaces(by) {
    const list = spaces().filter(s => s.id !== homeId());
    if (!list.length) return;
    const i = list.findIndex(s => s.active);
    // From Home, the first going forward, the last going back.
    showSpace(list[i < 0 ? (by > 0 ? 0 : list.length - 1) : (i + by + list.length) % list.length]);
  }

  // A pane is empty when its own shell holds the foreground. No answer counts as busy: better to ask.
  // shortcut: a shell's background jobs read as empty, upgrade if Herdr ever reports them.
  const SHELL = /^-?(zsh|bash|fish|sh|dash|ksh|tcsh|nu)$/;
  // What holds a terminal's foreground: `prompt` when it's its own shell; `process` its name, null without an answer.
  async function foreground(terminal) {
    try {
      const { code, stdout } = await hc(["get", terminal, "--json"]);
      if (code !== 0) return { prompt: false, process: null };
      const k = JSON.parse(stdout), name = k.foreground?.name ?? null;
      return { prompt: k.foreground?.pid === k.pid && SHELL.test(name ?? ""), process: name };
    } catch { return { prompt: false, process: null }; }
  }
  const atPrompt = async (terminal) => (await foreground(terminal)).prompt;

  // t4-actions draws T3's alert dialog and Clean up: the shipped confirm mod's measures are its own.
  function openDialog(props) {
    if (asking) closeOverlay(asking);
    tabAnswer = cleanupAnswer = null;
    asking = openOverlay({ mod: "t4-actions", kind: "dialog", frame: "none", width: 512, props });
  }

  // As T3's confirmTerminalClose: `Close terminal "Pi"?` or `Close 2 terminals?`, then what that ends.
  function ask(names, more, command, cx) {
    const [title, detail] = names.length === 1
      ? [`Close terminal "${names[0]}"?`, "This stops the running process and clears its history."]
      : [`Close ${names.length} terminals?`, `This stops their running processes and clears their histories: ${names.map(n => `"${n}"`).join(", ")}.`];
    openDialog({ actions: "confirm", title, detail: detail + more, yes: "Close", command: { name: command } });
  }

  // Idle shells: terminals with no agent, at their own prompt, outside the tab you're on (scanCleanup asks each).
  function cleanupScope() {
    const sp = spaces(), ps = panes(), ags = withChats(agents(), ps, sp, null), all = terminals();
    const tabNow = focused()?.tab ?? sp.find(s => s.active)?.tabs.find(c => c.active)?.id;
    const id = homeId(), openSpaces = sp.filter(s => s.id !== id && !namedHome(s));
    const tabs = new Set(openSpaces.flatMap(s => s.tabs.map(c => c.id)));
    const byAddr = new Map(all.map(k => [k.address, k]));
    const byAgent = new Map(ags.map(a => [a.address, a]));
    const kids = subAgents(ags, all);
    const candidates = new Map();
    for (const p of ps) {
      const terminal = p.terminal;
      if (!terminal || p.tab === tabNow || !tabs.has(p.tab) || byAgent.has(terminal)) continue;
      if (!programOf(p)?.agent && byAddr.get(terminal)?.status == null && !kids(terminal).length) candidates.set(p.pane, terminal);
    }
    // Spaces still at work: the one you're in, and any with a top-level agent. Their programs are in use; only another space's
    // are left behind.
    const working = new Set(openSpaces.filter(s => s.tabs.some(c => c.id === tabNow)).map(s => s.id));
    const spaceOfTab = new Map(openSpaces.flatMap(s => s.tabs.map(c => [c.id, s.id])));
    for (const a of ags) {
      const space = spaceOfTab.get(a.tab);
      if (space && !isSubAgent(a.address, byAddr)) working.add(space);
    }
    for (const p of ps) {
      const terminal = p.terminal;
      if (!terminal || byAgent.has(terminal)) continue;
      const space = spaceOfTab.get(p.tab);
      if (!space || working.has(space) || isSubAgent(terminal, byAddr)) continue;
      if (programOf(p)?.agent || byAddr.get(terminal)?.status != null) working.add(space);
    }
    return { openSpaces, ps, candidates, working };
  }

  // `kept`: the non-agent terminals in scope still running a program (pane → its process); cleanup keeps those left behind.
  async function scanCleanup(targets) {
    const { candidates } = cleanupScope();
    const eligible = new Map(), busy = new Map(), procs = new Map();
    await Promise.all([...candidates].map(async ([pane, terminal]) => {
      if (targets && targets.get(pane) !== terminal) return;
      const fg = await foreground(terminal);
      if (fg.process) procs.set(pane, fg.process);
      if (fg.prompt) eligible.set(pane, terminal);
      else busy.set(pane, fg.process);
    }));
    // A prompt probe can take long enough for focus, pane contents or an agent's state to change.
    const current = cleanupScope();
    const confirmed = new Map([...eligible].filter(([pane, terminal]) => current.candidates.get(pane) === terminal));
    const kept = new Map([...busy].filter(([pane]) => current.candidates.has(pane) && current.candidates.get(pane) === candidates.get(pane)));
    return { openSpaces: current.openSpaces, ps: current.ps, confirmed, kept, working: current.working, procs };
  }

  // Clean up (t4-actions draws it): what closes, by space, and a card for each program left behind. Nothing in it, a toast.
  async function cleanup(cx) {
    const scan = ++cleanupScanSerial;
    const { openSpaces, ps, confirmed, kept: running, working, procs } = await scanCleanup(null);
    if (scan !== cleanupScanSerial) return;
    const n = confirmed.size;
    // Left behind: a program running where no agent is at work any more. Elsewhere it's in use, and not Clean up's.
    const tabSpace = new Map(openSpaces.flatMap(s => s.tabs.map(c => [c.id, s.id])));
    const kept = new Map([...running].filter(([pane]) => !working.has(tabSpace.get(ps.find(p => p.pane === pane)?.tab))));
    if (!n && !kept.size) {
      notify({ title: "Nothing to clean up", body: "No idle or left-behind terminals outside this tab.", level: "info" });
      return;
    }
    const name = namer(), mine = s => { const tabs = new Set(s.tabs.map(c => c.id)); return ps.filter(p => tabs.has(p.tab)); };
    const tabOf = new Map(openSpaces.flatMap(s => s.tabs.map(c => [c.id, c])));
    const inTab = new Map();
    for (const p of ps) inTab.set(p.tab, (inTab.get(p.tab) ?? 0) + 1);
    const rowName = (p) => {
      const tab = tabOf.get(p.tab);
      if (tab?.named && tab.name && inTab.get(p.tab) === 1) return tab.name;
      const label = name(p);
      const proc = procs.get(p.pane);
      return label === p.terminal && proc ? proc : label;
    };
    // Each row as Clean up draws it: the pane's own name and program, under its space's mark.
    const rows = (has) => openSpaces.flatMap(s => mine(s).filter(p => has(p.pane)).map(p => ({
      pane: p.pane, name: rowName(p), space: s.name, spaceId: s.id, machine: s.machine ?? null, program: programOf(p) ?? null,
    })));
    const shells = rows(pane => confirmed.has(pane)).map(r => ({ ...r, terminal: confirmed.get(r.pane) }));
    const cards = rows(pane => kept.has(pane)).map(c => ({ ...c, process: kept.get(c.pane) }));
    const serial = n ? ++cleanupSerial : null;
    const command = serial ? `cleanup-now:${serial}` : null;
    openDialog({ actions: "clean-up", shells, cards, command: command && { name: `t4-tabs.${command}` } });
    cleanupAnswer = serial ? { serial, shells: confirmed } : null;
  }

  // A card's ×: Clean up already asked, so the program stops now; alone in its tab, the tab goes too, as cleanup closes.
  function stopPane(pane) {
    const p = panes().find(x => x.pane === pane);
    if (!p) return;
    const mine = panes().filter(x => x.tab === p.tab);
    if (mine.length === 1) run("tab.close", { id: p.tab, confirmed: true });
    else run("pane.close", { pane });
  }

  async function cleanupNow(targets) {
    const { openSpaces, ps, confirmed } = await scanCleanup(targets);
    if (!confirmed.size) return;
    for (const s of openSpaces) {
      for (const c of s.tabs) {
        const mine = ps.filter(p => p.tab === c.id);
        if (mine.length && mine.every(p => confirmed.has(p.pane))) run("tab.close", { id: c.id, confirmed: true });
        else for (const p of mine) if (confirmed.has(p.pane)) run("pane.close", { pane: p.pane });
      }
    }
  }

  function tabCloseScope(id) {
    const space = spaces().find(s => s.tabs.some(c => c.id === id));
    // A key pressed out of habit doesn't take Home and what's there with it.
    if (!space || space.id === homeId()) return null;
    const tab = space.tabs.find(c => c.id === id), mine = onScreen().filter(p => p.tab === id), all = terminals();
    const live = mine.filter(p => runsHere(p, all)), ends = new Set(live.map(p => p.terminal));
    return { space: space.id, tab, mine, live, terminals: ends, closesSpace: space.tabs.length === 1 };
  }

  function askTabClose(scope, idle, cx) {
    const busy = scope.live.filter(p => !idle.has(p.terminal));
    if (!busy.length) return false;
    // A lone pane goes by its tab's name, as the tab shows it.
    const name = namer();
    const names = busy.map(p => scope.mine.length === 1 ? nameOf(scope.tab, p, name) : name(p));
    const command = `close-tab-now:${++tabAskSerial}`;
    ask(names, scope.closesSpace ? " It's the space's last tab, so the space closes too." : "", `t4-tabs.${command}`, cx);
    tabAnswer = { command, id: scope.tab.id, space: scope.space, closesSpace: scope.closesSpace, terminals: scope.terminals, idle };
    return true;
  }

  // Ending a program asks first. Empty panes have none to lose, and an unconfirmed close leaves the space question to Herdr.
  async function closeTab(id, cx, answer = null) {
    const start = tabCloseScope(id);
    if (!start || (answer && start.space !== answer.space)) return;
    const covers = (scope) => answer && (answer.closesSpace || !scope.closesSpace) &&
      [...scope.terminals].every(address => answer.terminals.has(address));
    const idle = answer?.idle ?? new Set();
    if (!answer) {
      await Promise.all([...start.terminals].map(async address => {
        if (await atPrompt(address)) idle.add(address);
      }));
    }
    const before = tabCloseScope(id);
    if (!before || before.space !== start.space) return;
    if (!covers(before) && askTabClose(before, idle, cx)) return;
    await leave(id);
    // Home can take several frames to arrive. Recheck in the same turn as the destructive command.
    const now = tabCloseScope(id);
    if (!now || now.space !== start.space) return;
    if (covers(now)) {
      run("tab.close", { id, confirmed: true });
      endChats(now.mine);
    } else if (!askTabClose(now, idle, cx)) run("tab.close", { id });
  }

  const onScreen = () => shownPanes(panes());
  // A sub-agent's chat shows a program its parent runs: closing the chat ends nothing.
  const runsHere = (p, all) => Boolean(p.terminal) && !isSubAgentChat(all.find(k => k.address === p.terminal));
  // A t4-chat's host has no pane to close with its chat (docs/adr/0024): a close the person confirmed ends it now, not at
  // the chat's sweep.
  const endChats = (ps) => {
    const all = terminals();
    for (const p of ps) {
      const k = all.find(k => k.address === p.terminal);
      if (p.chat && k?.labels?.["t4-chat.chat"] && !isSubAgentChat(k)) hc(["kill", p.terminal]);
    }
  };

  async function closePaneNow(pane) {
    const ps = onScreen(), tab = ps.find(p => p.pane === pane)?.tab;
    if (ps.filter(p => p.tab === tab).length === 1) await leave(tab);
    run("pane.close", { pane });
    endChats(ps.filter(p => p.pane === pane));
  }

  // Home is one thing alone (docs/adr/0005): its own tab, a lone pane that is the setting's mod or, set so, a shell. Another mod
  // there, or an idle shell when a mod is wanted, gives way to it; a shell busy with something else keeps its tab, and Home
  // gets a new one.
  async function refitHome(go) {
    const space = knownHome();
    if (!space) return;
    const tabs = new Set(space.tabs.map(c => c.id));
    const ps = panes(), mine = ps.filter(p => tabs.has(p.tab));
    // panes() hasn't caught up with Home yet: showing it is all there is to do.
    if (!mine.length) {
      if (!go) return;
      api.arrive?.(space.id);
      return run("space.select", { id: space.id });
    }
    const fits = (p) => homeMod() ? p.mod === homeMod() : Boolean(p.terminal);
    const owns = mine.filter(p => ps.filter(q => q.tab === p.tab).length === 1);
    let own = owns.find(fits) ?? owns.find(p => p.mod);
    for (const p of own ? [] : owns.filter(p => p.terminal)) if (await atPrompt(p.terminal)) { own = p; break; }
    if (knownHome()?.id !== space.id) return;
    if (own && !fits(own)) {
      run("pane.split", { direction: "right", pane: own.pane, ...fill() });
      run("pane.close", { pane: own.pane });
    }
    if (!go) return;
    // tab.select brings the space along, so nothing else there shows on the way.
    api.arrive?.(space.id);
    if (own) return run("tab.select", { id: own.tab });
    run("tab.new", { space: space.id, name: "Home", folder: home(), ...fill() });
  }

  // Going first, so Herdr's neighbour never shows: being shown costs an agent its unread done.
  async function leave(id) {
    const space = spaces().find(s => s.active);
    // Out of view, closing it moves nothing.
    if (atHome() || !space?.tabs.find(c => c.id === id)?.active) return;
    // A space's last tab takes the space, and Herdr may still ask.
    if (space.tabs.length === 1) return;
    goBack(space.id, id);
  }

  // Back to where the person was before a tab with no agent. Nowhere remembered: Herdr's pick stands.
  function goBack(space, from) {
    const back = trail[space]?.find(id => id !== from && spaces().some(s => s.tabs.some(c => c.id === id)));
    if (!back) return;
    going = { tab: back, until: Date.now() + 500 };
    run("tab.select", { id: back });
  }

  async function closePane(pane, cx) {
    const ps = onScreen(), p = ps.find(p => p.pane === pane);
    if (!p) return;
    const space = spaces().find(s => s.tabs.some(c => c.id === p.tab)), tabs = space?.tabs.map(c => c.id) ?? [];
    const last = ps.filter(q => tabs.includes(q.tab)).length === 1, inHome = space?.id === homeId();
    // Home's last pane stays: a key doesn't empty Home.
    if (inHome && last) return;
    // A space's last pane closes the space, and Herdr asks that itself; not a chat's: Herdr sees no program in it.
    if (!runsHere(p, terminals()) || (last && !p.chat) || await atPrompt(p.terminal)) return closePaneNow(pane);
    ask([namer()(p)], "", `t4-tabs.close-pane-now:${pane}`, cx);
  }

  // Where the person has been, once a frame, by what the app reports: each space's tabs, latest shown first. The one memory
  // the bar keeps; where a close lands reads from it.
  // shortcut: it's gone after a restart, so Herdr's pick stands until a tab has been shown; upgrade if that matters.
  function advance() {
    const all = spaces(), terms = terminals(), ps = shownPanes(panes()), every = agents();
    knowHome(all);
    // An agent started in Home (in its shell) makes that space an ordinary one, named for its folder, where it is: nothing
    // moves, so nothing flickers. Going Home next makes a new Home (docs/adr/0005).
    const homeSpace = knownHome(all);
    if (homeSpace && every.some(a => homeSpace.tabs.some(c => c.id === a.tab))) {
      released.add(homeSpace.id);
      setShared(KEY.home, null);
      run("space.rename", { id: homeSpace.id, name: "" });
      // Home's own tab is called Home, which a card would take for the agent's name.
      for (const c of homeSpace.tabs.filter(c => c.named && c.name === "Home")) run("tab.rename", { id: c.id, name: "" });
      wasHome = false;
    }
    const space = all.find(s => s.active), tab = space?.tabs.find(c => c.active), isHome = atHome(all);
    const liveSpaces = new Set(all.map(s => s.id)), liveTabs = new Set(all.flatMap(s => s.tabs.map(c => c.id)));
    const alive = (id) => liveTabs.has(id);
    for (const sid of Object.keys(trail)) {
      if (!liveSpaces.has(sid)) delete trail[sid];
      else {
        const kept = trail[sid].filter(alive);
        if (kept.length) trail[sid] = kept;
        else delete trail[sid];
      }
    }
    for (const sid of released) if (!liveSpaces.has(sid)) released.delete(sid);
    const was = inView;
    // Herdr's pick shows until Home does, and that isn't somewhere the person went.
    const toHome = () => { going = { until: Date.now() + 500 }; run("t4-tabs.home"); };
    // Home's last program ended, past closePane: the space went with it.
    if (wasHome && all.length && !liveSpaces.has(homeId())) toHome();
    wasHome = isHome;
    // For the closes this mod doesn't make, which leave() can't go ahead of: the tab's menu, the program ending. Herdr has
    // already picked the neighbour, and it may have been shown.
    const byAddress = terminalByAddress(terms);
    const byAgent = new Map(every.map(a => [a.address, a]));
    if (was && !alive(was.tab) && !isHome) {
      // As any tab, unless no space is left to show.
      if (was.agent && !space) toHome();
      else if (space?.id === was.space) goBack(was.space, was.tab);
      // Herdr marked what it showed as seen in the same step it picked it (window active), before any mod hears of it. An agent
      // unread a frame ago that only the pick showed is owed its done back, the way Herdr's Mark unread writes it.
      for (const a of every.filter(a => a.tab === tab?.id)) {
        const before = unread?.get(a.address);
        if (before) owed.set(a.address, { ...before, until: Date.now() + 3000 });
      }
    }
    zoomFollows(every, ps);
    payBack(tab, isHome, ps, byAddress, byAgent);
    // What's unread now, for the next frame's close: its turn.
    unread = new Map(every.filter(a => a.status === "done").map(a => [a.address, { turn: byAddress.get(a.address)?.turn ?? 0 }]));
    if (going && (Date.now() > going.until || (going.tab ? tab?.id === going.tab : isHome))) going = null;
    // Until a close's target shows, what shows is Herdr's pick, not somewhere the person went.
    if (space && tab && !isHome && !going) trail[space.id] = [tab.id, ...(trail[space.id] ?? []).filter(id => id !== tab.id && alive(id))];
    inView = tab && !isHome && !going ? { tab: tab.id, space: space.id, agent: every.some(a => a.tab === tab.id) } : null;
    // Herdr's unread marks above are its agents' alone; the bar draws chats' too.
    return { spaces: all, panes: ps, space, every: withChats(every, ps, all, focused()?.pane), all: terms, home: isHome };
  }

  // For what focuses a pane without zoom.js going first, Herdr's own: a toast, hc, the palette, its keys. Its focus moved and the
  // zoom stayed, or a zoom landed on a pane the focus isn't on: the later of the two wins. What the stale zoom showed for that
  // frame is owed its done, as a close's neighbour is. Once per disagreement: pane.zoom toggles, and a repeat would undo it.
  function zoomFollows(every, ps) {
    const f = ps.find(p => p.focused), z = f && ps.find(p => p.tab === f.tab && p.zoomed), was = focusWas;
    const off = z && z.pane !== f.pane ? `${f.pane}:${z.pane}` : null, told = zoomOff;
    focusWas = f?.pane; zoomOff = off;
    if (!off || off === told) return;
    if (was === f.pane) return run("pane.focus", { pane: z.pane });
    run("pane.zoom", { pane: f.pane });
    const before = unread?.get(z.terminal);
    if (before && every.some(a => a.address === z.terminal)) owed.set(z.terminal, { ...before, until: Date.now() + 3000 });
  }

  // Once what Herdr's pick showed is out of view, and its seen has come back from the core (or the lower write could land first),
  // its turn is unread again. Still in view after a few seconds: the person stayed there, so it was seen after all.
  function payBack(tab, home, ps, byAddress, byAgent) {
    for (const [addr, o] of owed) {
      const k = byAddress.get(addr), a = byAgent.get(addr);
      if (!k || (k.turn ?? 0) !== o.turn || o.turn < 1) { owed.delete(addr); continue; }
      // Done already: the window wasn't active, so nothing was marked.
      if (a?.status === "done") o.seen = true;
      // In its tab but zoomed away from isn't in view either.
      const covered = ps.some(p => p.tab === a?.tab && p.zoomed && p.terminal !== addr);
      if (a?.tab === tab?.id && !home && !covered) { if (Date.now() > o.until) owed.delete(addr); continue; }
      if (!o.seen && !o.seenWriting && Number(k.labels?.["herdr.seen"]) >= o.turn) {
        o.seenWriting = true;
        writeLabel(addr, "herdr.seen", String(o.turn - 1), o.seenTold).then(ok => { o.seenWriting = false; if (ok) o.seen = true; });
        o.seenTold = true;
      }
      if (o.seen || Date.now() > o.until) owed.delete(addr);
    }
  }

  // The space's tabs, as the bar shows them; Home has none to show. `shown`: the one in view, or a close's target on its way.
  function tabOrder() {
    const observation = advance(), { space, home } = observation;
    return { tabs: space && !home ? space.tabs : [], shown: going?.tab ?? space?.tabs.find(c => c.active)?.id, observation };
  }

  // The next or previous tab the bar shows, going around.
  function walkTabs(by) {
    const { tabs: list, shown } = tabOrder();
    if (!list.length) return;
    run("tab.select", { id: list[(list.findIndex(c => c.id === shown) + by + list.length) % list.length].id });
  }

  // arrive(space): set by the keys block; prepares the destination's work frame, tab row and panel before selecting it.
  const api = {
    get atHome() { return atHome(); },
    // The keys block's draw: t4.projects is kept here alone, as the strip's own advance in the same frame would only repeat it.
    advance() {
      const now = advance(), next = rememberProjects(now.spaces, now.panes, homeId(), home(), shared(KEY.projects));
      if (next && !checking()) setShared(KEY.projects, next);
      return now;
    },
    async handle(command, cx) {
      if (command === "close-tab") await closeTab(focused()?.tab, cx);
      else if (command === "close-pane") await closePane(focused()?.pane, cx);
      else if (command.startsWith("close-tab:")) await closeTab(command.slice("close-tab:".length), cx);
      else if (command.startsWith("close-pane:")) await closePane(command.slice("close-pane:".length), cx);
      else if (command.startsWith("close-tab-now:")) {
        const answer = tabAnswer;
        if (answer?.command === command) {
          tabAnswer = null;
          await closeTab(answer.id, cx, answer);
        }
      }
      else if (command.startsWith("close-pane-now:")) await closePaneNow(command.slice("close-pane-now:".length));
      else if (command === "cleanup") await cleanup(cx);
      else if (command.startsWith("stop-pane:")) stopPane(command.slice("stop-pane:".length));
      else if (command.startsWith("go-pane:")) focusPane(command.slice("go-pane:".length));
      else if (command.startsWith("cleanup-now:")) {
        const answer = cleanupAnswer;
        const rest = command.slice("cleanup-now:".length), colon = rest.indexOf(":");
        const serial = colon < 0 ? rest : rest.slice(0, colon), scope = colon < 0 ? "all" : rest.slice(colon + 1);
        if (answer && String(answer.serial) === serial) {
          let targets = null;
          if (scope === "all") {
            targets = new Map(answer.shells);
            cleanupAnswer = null;
          } else if (scope.startsWith("pane:")) {
            const pane = scope.slice("pane:".length), term = answer.shells.get(pane);
            if (term !== undefined) {
              targets = new Map([[pane, term]]);
              answer.shells.delete(pane);
              if (!answer.shells.size) cleanupAnswer = null;
            }
          }
          if (targets?.size) await cleanupNow(targets);
        }
      }
      else if (command === "home") await goHome(cx);
      else if (command === "home-mod") await refitHome(false);
      // As Herdr's own Settings, a dialog; pressed again, it replaces the open one (closing one already gone does nothing).
      else if (command === "settings") {
        if (settingsOpen) closeOverlay(settingsOpen);
        settingsOpen = openOverlay({ mod: "t4-chrome", kind: "dialog", width: 880, props: { view: "settings" } });
      }
      else if (command === "next" || command === "prev") step(command);
      // New work doesn't start in Home, and with no space open there is none to start it in: New picks its space.
      // `new:<space>` names the space (New's pick, a menu's New tab); bare, the one in view.
      // `new-agent:<space>:<agent>` (New tab's menu, each part URI-encoded): that installed agent, started there the same way,
      // in a chat unless the layout's settings say Terminal (chatFor).
      else if (command === "new" || command.startsWith("new:") || command.startsWith("new-agent:")) {
        const agent = command.startsWith("new-agent:"), [rawId = "", rawName = ""] = agent ? command.slice("new-agent:".length).split(":") : [command.slice("new:".length)];
        const all = spaces(), id = agent ? decodeURIComponent(rawId) : rawId, space = all.find(s => id ? s.id === id : s.active);
        if (!space || space.id === knownHome(all)?.id) { if (!agent) run("mod.open", { name: "t4-new-menu" }); }
        else {
          const program = agent ? (await lookAgents(space.machine))?.find(a => a.name === decodeURIComponent(rawName)) : null;
          if (agent && !program) {
            notify({ title: "Agent not found", body: `${decodeURIComponent(rawName)} isn't installed ${space.machine ? `on ${space.machine}` : "on this computer"}.`, level: "warning" });
            return;
          }
          const folder = !space.machine && !checking() ? placeOf(space, panes()) : null;
          if (folder && !(await checkFolder(folder))) {
            notify({ title: "Folder not found", body: `${shortFolder(folder, home())} no longer exists on this computer.`, level: "warning" });
            return;
          }
          const live = spaces().find(s => s.id === space.id);
          if (!live) return;
          const chat = program && chatFor(program, live, layout(), t4Settings().newAgent);
          if (chat) newChat(live, chat); else newTab(live, program);
        }
      }
      // `continue:<agent>:<machine>` (an agent's menu, each part URI-encoded, "" this computer). Not awaited: it takes seconds.
      else if (command === "android" || command.startsWith("android:")) {
        if (checking()) return;
        let id = "";
        if (command.startsWith("android:")) {
          try { id = decodeURIComponent(command.slice("android:".length)); } catch { return; }
        }
        const all = spaces(), space = all.find(s => id ? s.id === id : s.active);
        if (!space || space.id === knownHome(all)?.id) { run("mod.open", { name: "t4-new-menu" }); return; }
        if (!local(space)) { notify({ title: "Android emulator unavailable", body: "Android emulators run on this computer only.", level: "warning" }); return; }
        const host = await locateHost();
        const live = spaces().find(s => s.id === space.id);
        if (!live || live.id === knownHome(spaces())?.id) { run("mod.open", { name: "t4-new-menu" }); return; }
        if (!local(live)) { notify({ title: "Android emulator unavailable", body: "Android emulators run on this computer only.", level: "warning" }); return; }
        if (!host) { notify({ title: "Android emulator unavailable", body: "The Android host isn't built: run update.sh with Rust's cargo on PATH.", level: "warning" }); return; }
        const folder = placeOf(live, panes());
        if (folder && !(await checkFolder(folder))) {
          notify({ title: "Folder not found", body: `${shortFolder(folder, home())} no longer exists on this computer.`, level: "warning" });
          return;
        }
        const ready = spaces().find(s => s.id === live.id);
        if (!ready || ready.id === knownHome(spaces())?.id) { run("mod.open", { name: "t4-new-menu" }); return; }
        if (!local(ready)) { notify({ title: "Android emulator unavailable", body: "Android emulators run on this computer only.", level: "warning" }); return; }
        newTab(ready, { name: "Android", run: [host] });
      }
      else if (command.startsWith("continue:")) {
        const [rawAddress = "", rawMachine = ""] = command.slice("continue:".length).split(":");
        move(decodeURIComponent(rawAddress), decodeURIComponent(rawMachine) || null);
      }
      else if (command.startsWith("space:")) selectSpace(Number(command.slice("space:".length)));
      else if (command === "space-next") walkSpaces(1);
      else if (command === "space-prev") walkSpaces(-1);
      else if (command.startsWith("tab:")) {
        const c = tabOrder().tabs[Number(command.slice("tab:".length)) - 1];
        if (c) run("tab.select", { id: c.id });
      }
      else if (command === "tab-next") walkTabs(1);
      else if (command === "tab-prev") walkTabs(-1);
    },
    frame() {
      const { tabs, observation: { home, every, all, panes } } = tabOrder();
      return { tabs, atHome: home, every, all, panes };
    },
  };
  return api;
}
