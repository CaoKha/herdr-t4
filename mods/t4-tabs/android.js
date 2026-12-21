import { appHome, checking, exec } from "herdr";

export async function androidHost() {
  if (checking()) return null;
  const r = await exec("sh", ["-c", 'cd "$1" 2>/dev/null || exit 1; [ -L current ] || exit 1; t=$(readlink current) || exit 1; case "$t" in /*) ;; *) t="$(pwd -P)/$t" ;; esac; d=$(cd -P "$t" 2>/dev/null && pwd -P) || exit 1; [ -f "$d/t4-android-host" ] && [ -x "$d/t4-android-host" ] || exit 1; printf "%s/t4-android-host" "$d"', "sh", `${appHome()}/data/herdr-t4/android-host`], { timeout: 5000 }).catch(() => null);
  return r?.code === 0 ? r.stdout.trim() || null : null;
}
