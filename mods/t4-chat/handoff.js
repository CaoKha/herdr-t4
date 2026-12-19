// Where the chat sends what it can't show itself: a file to Files, the changes to Review, a long output to a terminal.

/**
 * What a link in the agent's text points at. Links come from agent output, so only a web page and a local file open: a
 * file's path from the chat's folder `cwd` (or `home`, for `~/`), without the line a link may name (Files opens a file whole).
 * @returns {{ kind: "web", url: string } | { kind: "file", path: string } | { kind: "refused", url: string }}
 */
export function linkTarget(url, cwd, home) {
  const raw = String(url ?? "").trim(), refused = { kind: /** @type {const} */ ("refused"), url: raw };
  if (/^https?:\/\/[^/]/i.test(raw)) return { kind: "web", url: raw };
  let path = raw.replace(/#.*$/, "");
  if (/^file:/i.test(path)) {
    // file:///p and file://localhost/p are this computer's; file://server/p is another's.
    const m = /^file:(?:\/\/(?:localhost)?)?(\/.*)$/i.exec(path);
    if (!m) return refused;
    path = m[1];
  } else if (/^[a-z][a-z0-9+.-]*:(?!\d)/i.test(path)) return refused;
  // Markdown needs a space as %20.
  path = decode(path).replace(/:\d+(?::\d+)?$/, "");
  if (!path || path.startsWith("//")) return refused;
  if (path === "~" || path.startsWith("~/")) path = home + path.slice(1);
  return { kind: "file", path: path.startsWith("/") ? path : `${cwd.replace(/\/$/, "")}/${path.replace(/^\.\//, "")}` };
}

function decode(s) {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
}

/** The files each turn changed, by the index of the turn's last item: a turn ends at the next message, or at the chat's end
 *  once the agent is done. */
export function turnEdits(items, busy) {
  const out = new Map();
  let paths = new Set(), last = -1;
  const end = () => {
    if (paths.size) out.set(last, [...paths]);
    paths = new Set();
  };
  items.forEach((it, i) => {
    if (it.kind === "user") end();
    if (it.kind === "tool" && it.status === "ok" && it.call?.edits) for (const p of it.call.paths) paths.add(p);
    last = i;
  });
  if (!busy) end();
  return out;
}
