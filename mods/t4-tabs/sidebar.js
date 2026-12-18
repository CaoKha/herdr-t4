export function sidebarRail(root) {
  if (root?.id === "sidebar") return root;
  for (const child of root?.children ?? []) {
    const found = sidebarRail(child);
    if (found) return found;
  }
  return undefined;
}

// Where the sidebar's toggle stands, as T3's: one place whether the sidebar shows or not (the brand bar's first button, else the
// tab row's): past the macOS window buttons when the layout draws them (the last ends 52 past traffic_lights' x, then a 14
// gap, in unzoomed screen points).
export function toggleLeft(w, root, zoom = 1) {
  const lights = w?.platform === "macos" && w.titlebar === "none" && !w.fullscreen && root?.traffic_lights;
  return lights ? (root.traffic_lights[0] + 66) / zoom - 4 : 8;
}
