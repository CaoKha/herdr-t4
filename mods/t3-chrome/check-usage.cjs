// Usage limits: what each usage endpoint's answer becomes, which sign-in is read, and what the popup says for each state.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const { elements, find, strings, bundle } = require("./check-kit.js");

const el = elements(), theme = { dim: "#777777", foreground: "#ffffff", border: "#333333", popover: "#222222", ansi1: "#ff0000", ansi3: "#ffff00" };
let files = {}, keychain = null, platform = "macos", answers = {}, clock = Date.now();
class FakeDate extends Date { static now() { return clock; } }
const sent = [];
const scope = vm.createContext({
  div: el, h_flex: el, v_flex: el, image: src => el("image", src), shared: () => null, settings: () => ({}), window: () => ({ platform }),
  openOverlay() {}, JSON, Math, Number, Date: FakeDate, Promise,
  exec: async (cmd, args) => {
    if (cmd === "security") return keychain === null ? { code: 44, stdout: "" } : { code: 0, stdout: keychain };
    const file = Object.keys(files).find(f => args[1].includes(f));
    return file ? { code: 0, stdout: files[file] } : { code: 1, stdout: "" };
  },
  fetch: async (url, { headers }) => {
    sent.push({ url, headers });
    const a = answers[url];
    if (!a) throw new Error("offline");
    return { status: a.status ?? 200, ok: (a.status ?? 200) < 400, json: async () => a.body, headers: { get: n => a.headers?.[n] ?? null } };
  },
});
vm.runInContext(bundle(f => fs.readFileSync(`${__dirname}/${f}`, "utf8"), "usage.js")
  + "\nObject.assign(globalThis, { claudeWindows, codexWindows, opencodeWindows, resetsIn, readClaude, readCodex, readPi, usageInit, usageView });", scope);
const { claudeWindows, codexWindows, opencodeWindows, resetsIn, readClaude, readCodex, readPi, usageInit, usageView } = scope;
const plain = v => JSON.parse(JSON.stringify(v));
const CLAUDE = "https://api.anthropic.com/api/oauth/usage", CODEX = "https://chatgpt.com/backend-api/wham/usage",
  OPENCODE = "https://opencode.ai/inference/go/v1/usage";

(async () => {
  // Room left, rounded and kept within 0–100; a window without a figure is left out.
  assert.deepEqual(plain(claudeWindows({ five_hour: { utilization: 21.6, resets_at: "2026-12-01T10:00:00Z" }, seven_day: { utilization: 130, resets_at: null }, seven_day_opus: null })),
    [{ label: "Session", left: 78, resetsAt: Date.parse("2026-12-01T10:00:00Z") }, { label: "Weekly", left: 0, resetsAt: null }]);
  assert.deepEqual(plain(claudeWindows({ five_hour: { utilization: null, resets_at: null } })), []);
  // Codex names a window by its length; without one, primary is the session and secondary the week.
  assert.deepEqual(plain(codexWindows({ rate_limit: {
    primary_window: { used_percent: 26, reset_at: 1794509482, limit_window_seconds: 18000 },
    secondary_window: { used_percent: 4, reset_at: 1795096282, limit_window_seconds: 2592000 } } })),
    [{ label: "Session", left: 74, resetsAt: 1794509482000 }, { label: "Monthly", left: 96, resetsAt: 1795096282000 }]);
  assert.deepEqual(plain(codexWindows({ rate_limit: { primary_window: null, secondary_window: { used_percent: 50 } } })), [{ label: "Weekly", left: 50, resetsAt: null }]);
  // OpenCode Go: a meter per limit, named as T3 names these windows, its own percent kept within 0–100; a meter not sent is left out.
  assert.deepEqual(plain(opencodeWindows({ usage: {
    rolling: { status: "ok", percent: 5, resetsAt: "2026-12-01T02:01:35.000Z" },
    weekly: { status: "rate-limited", percent: 100, resetsAt: "2026-12-07T00:00:00.000Z" },
    monthly: { status: "ok", percent: 120, resetsAt: null } } })),
    [{ label: "Session", left: 95, resetsAt: Date.parse("2026-12-01T02:01:35.000Z") },
      { label: "Weekly", left: 0, resetsAt: Date.parse("2026-12-07T00:00:00.000Z") },
      { label: "Monthly", left: 0, resetsAt: null }]);
  assert.deepEqual(plain(opencodeWindows({ usage: { rolling: { status: "ok" } } })), []);
  assert.deepEqual(plain(opencodeWindows(null)), []);
  assert.deepEqual(["3d 8h", "2h 14m", "5m", "0m"], [resetsIn((80 * 60 + 30) * 60000), resetsIn(134 * 60000), resetsIn(5.5 * 60000), resetsIn(-1)]);

  // Claude Code: the Keychain item on macOS, else the credentials file; an expired sign-in isn't sent.
  const login = (expiresAt) => JSON.stringify({ claudeAiOauth: { accessToken: "sk-claude", expiresAt } });
  assert.equal(await readClaude(), null, "not signed in");
  files = { "/.credentials.json": login(Date.now() + 60000) };
  answers[CLAUDE] = { body: { five_hour: { utilization: 10, resets_at: null } } };
  assert.deepEqual(plain(await readClaude()), { windows: [{ label: "Session", left: 90, resetsAt: null }] });
  assert.equal(sent.pop().headers.Authorization, "Bearer sk-claude");
  keychain = login(clock - 1);
  assert.match((await readClaude()).note, /^Sign-in expired\. Start Claude Code/);
  assert.equal(sent.length, 0, "an expired token isn't sent");
  keychain = login(Date.now() + 60000);
  answers[CLAUDE] = { status: 401 };
  assert.match((await readClaude()).note, /^Sign-in expired/);
  answers[CLAUDE] = { body: { five_hour: null, seven_day: null } };
  assert.equal((await readClaude()).note, "This account has no plan limits.");
  delete answers[CLAUDE];
  assert.equal((await readClaude()).note, "Couldn't reach the usage service.");
  platform = "linux"; keychain = null; sent.length = 0;

  // Codex: its ChatGPT sign-in with the account it names; an API key alone has no plan limits.
  files = { "/auth.json": JSON.stringify({ OPENAI_API_KEY: "sk-key", tokens: null }) };
  assert.equal(await readCodex(), null);
  files = { "/auth.json": JSON.stringify({ tokens: { access_token: "codex-token", account_id: "acct" } }) };
  answers[CODEX] = { status: 500 };
  assert.equal((await readCodex()).note, "Couldn't read limits (HTTP 500).");
  assert.deepEqual(plain(sent.pop().headers), { Authorization: "Bearer codex-token", "ChatGPT-Account-Id": "acct" });

  // Pi: its key to OpenCode Go, kept in its auth file; a key isn't renewed here, so a refused one says to connect it again.
  files = {};
  assert.equal(await readPi(), null, "no auth.json");
  files = { "/.pi/agent}/auth.json": JSON.stringify({ opencode: { type: "key", key: "zen-key" } }) };
  assert.equal(await readPi(), null, "a pay-as-you-go key has no plan");
  files = { "/.pi/agent}/auth.json": JSON.stringify({ "opencode-go": { type: "key", key: "go-key" } }) };
  answers[OPENCODE] = { body: { usage: { rolling: { status: "ok", percent: 40, resetsAt: "2026-12-01T02:01:35.000Z" } } } };
  assert.deepEqual(plain(await readPi()), { windows: [{ label: "Session", left: 60, resetsAt: Date.parse("2026-12-01T02:01:35.000Z") }] });
  const go = sent.pop();
  assert.deepEqual([go.url, plain(go.headers)], [OPENCODE, { Authorization: "Bearer go-key" }]);
  answers[OPENCODE] = { status: 403 };
  assert.equal((await readPi()).note, "OpenCode Go refuses Pi's key. Connect it again in Pi.");
  answers[OPENCODE] = { body: { usage: { rolling: null, weekly: null, monthly: null } } };
  assert.equal((await readPi()).note, "This account has no plan limits.");
  files = {};

  // Openings: figures under a minute old aren't asked for again; a refusal for asking too often keeps them and waits as told.
  const open = async () => {
    const view = {}, tasks = [], cx = { spawn: f => tasks.push(f(cx)), notify() {}, timer: { every() {} } };
    usageInit(view, cx);
    await Promise.all(tasks);
    return view.usage;
  };
  const figures = (left) => ({ five_hour: { utilization: 100 - left, resets_at: null } });
  files = { "/.credentials.json": JSON.stringify({ claudeAiOauth: { accessToken: "sk-claude", expiresAt: clock + 86400000 } }) };
  answers[CLAUDE] = { body: figures(90) };
  sent.length = 0;
  assert.equal((await open()).claude.windows[0].left, 90);
  answers[CLAUDE] = { body: figures(80) };
  clock += 30000;
  assert.equal((await open()).claude.windows[0].left, 90, "not asked again within a minute");
  assert.equal(sent.length, 1);
  clock += 31000;
  answers[CLAUDE] = { status: 429, headers: { "retry-after": "120" } };
  assert.equal((await open()).claude.windows[0].left, 90, "a 429 keeps the last figures");
  answers[CLAUDE] = { body: figures(80) };
  clock += 61000;
  assert.equal((await open()).claude.windows[0].left, 90, "not asked again before Retry-After ends");
  assert.equal(sent.length, 2);
  clock += 60000;
  assert.equal((await open()).claude.windows[0].left, 80);
  scope.t3Usage = {};
  answers[CLAUDE] = { status: 429 };
  assert.match((await open()).claude.note, /^Too many reads/, "a 429 with no figures says so");
  clock += 59000;
  await open();
  assert.equal(sent.length, 4, "a 429 without Retry-After waits a minute");
  clock += 2000;
  answers[CLAUDE] = { body: figures(70) };
  assert.equal((await open()).claude.windows[0].left, 70);
  files = {}; answers = {}; sent.length = 0;

  // The popup: a section per signed-in program, amber at 20% left and red at 10%, a countdown while the reset is ahead.
  const now = clock;
  const view = { usage: { claude: { windows: [{ label: "Session", left: 20, resetsAt: now + 134 * 60000 + 30000 }, { label: "Weekly", left: 10, resetsAt: now - 1 }] }, codex: null } };
  let tree = usageView(view, theme);
  assert.equal(find(tree, "usage-codex"), null, "a program not signed in has no section");
  const session = find(tree, "usage-claude-Session"), weekly = find(tree, "usage-claude-Weekly");
  assert.deepEqual(strings(session), ["Session", "20% left", "Resets in 2h 14m"]);
  assert.ok(JSON.stringify(session).includes(theme.ansi3) && !JSON.stringify(session).includes(theme.ansi1));
  assert.deepEqual(strings(weekly), ["Weekly", "10% left", ""], "a passed reset has no countdown");
  assert.ok(JSON.stringify(weekly).includes(theme.ansi1));
  view.usage = { claude: { note: "Sign-in expired. Start Claude Code to renew it." } };
  tree = usageView(view, theme);
  assert.deepEqual(strings(find(tree, "usage-claude")), ["Claude Code", "Sign-in expired. Start Claude Code to renew it."]);
  assert.deepEqual(strings(find(tree, "usage-codex")), ["Codex", "Reading…"], "not read yet");
  // Pi names the plan its rows are, then its three windows; at 8% left its figure and bar are red.
  view.usage = { claude: null, codex: null, pi: { windows: [{ label: "Session", left: 95, resetsAt: null }, { label: "Weekly", left: 50, resetsAt: null }, { label: "Monthly", left: 8, resetsAt: null }] } };
  tree = usageView(view, theme);
  const pi = find(tree, "usage-pi");
  assert.deepEqual(strings(pi), ["Pi", "OpenCode Go", "Session", "95% left", "", "Weekly", "50% left", "", "Monthly", "8% left", ""]);
  assert.ok(JSON.stringify(find(pi, "usage-pi-Monthly")).includes(theme.ansi1));
  view.usage = { claude: null, codex: null, pi: null };
  tree = usageView(view, theme);
  assert.deepEqual(strings(tree), ["Sign in to Claude Code, Codex or Pi to see their limits."]);
  console.log("ok: usage limits read, parsed and drawn");
})().catch(e => { console.error(e); process.exit(1); });
