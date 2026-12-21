# Android emulator

The layout can keep the Android emulator workflow inside Herdr: an **Android** terminal tab shows a virtual device's screen, and build, install, launch and log commands stay in ordinary Herdr terminals in the same space.

## Before you start

- Install the [Android CLI](https://developer.android.com/cli) and an Android SDK with the platform tools, emulator and at least one system image. On Linux, the CLI installs with:

  ```sh
  curl -fsSL https://dl.google.com/android/cli/latest/linux_x86_64/install.sh | bash
  ```

  Then run `android sdk install platform-tools emulator` (and `android sdk list --all` to browse other packages), and `android emulator create medium_phone` to create an AVD (the CLI downloads the profile's system image if it is missing). `android info sdk` prints the SDK path.
- Building an Android project with Gradle or `android run` needs a JDK on `PATH` or `JAVA_HOME` (the current project templates use JDK 17).
- The Android tab's host is built by `scripts/update.sh` with Rust's `cargo`. If it was not built, picking **Android emulator** shows a warning and opens nothing; run the update with `cargo` on `PATH`. The host is installed under `~/.config/herdr-app/data/herdr-t4/android-host/current/` (or `$HERDR_APP_HOME`).

The Android tab runs only in a local space, on this computer. Remote spaces have no **Android emulator** row.

## Open a device

In a local space, open the tab bar's `+` menu and pick **Android emulator**. The new **Android** tab shows the emulator host:

- With no emulator running, the picker lists your AVDs. Use Up/Down to choose one and Enter to start it headless. If an AVD is already running, Enter attaches to it instead.
- If exactly one emulator is already running when the tab opens, the host attaches to it immediately. After a failed connection, Enter retries from the picker so you can pick another device.
- A missing `android` CLI or `adb`, a missing SDK package, or no AVDs shows what is missing and how to fix it; install or create it and press Enter to try again.
- Starting an AVD can take a minute on first boot. The tab shows when it is starting, connecting, stopping or attached.

While attached, the header shows the AVD and adb serial and the controls:

| Input | Action |
| --- | --- |
| click on the screen | tap |
| drag on the screen | swipe |
| press, wait, release on one spot | long press |
| printable ASCII keys | type into the focused field (sent in small batches) |
| Enter, Backspace, Tab, arrow keys | the matching device keys |
| `Esc` | Back |
| `F1` | Home |
| `F2` | Recents |
| `F3` | Stop the emulator (asks first; press `Enter` to confirm, any other key cancels) |
| `Ctrl-Q` or `Ctrl-C` | quit the host |

In the picker, `q`, `Esc`, `Ctrl-Q` or `Ctrl-C` quits.

The Android CLI's `android device hub` mirrors a device in a separate desktop window. For in-terminal mirroring inside Herdr as a split, split any terminal pane and run the installed host directly (`~/.config/herdr-app/data/herdr-t4/android-host/current/t4-android-host`, or under your own `HERDR_APP_HOME`); it attaches to the running emulator the same way. The `android` CLI alone gives commands and logs, not the interactive screen.

Quitting the host restores the terminal and leaves the emulator running, so opening **Android emulator** again attaches to it. **Stop** shuts the emulator down. You can also stop it from a terminal with `android emulator stop <serial>`.

## Build, run and read logs

Use ordinary Herdr terminals in the same space (a split or another tab) for the rest of the loop:

```sh
# In the project folder: build, install (delta install) and launch the default debug app.
android run

# Or deploy an already-built APK to one device:
android run --apks=app/build/outputs/apk/debug/app-debug.apk --device=emulator-5554

# Read its logs (use the serial shown in the Android tab header):
"$(android info sdk)/platform-tools/adb" -s emulator-5554 logcat
```

If `adb` is on your `PATH`, plain `adb -s emulator-5554 logcat` works too. Add a filter such as `*:E` or filter by package or PID as needed. `android install :app` installs without launching; `adb install` is the raw alternative.

## Limits

- The screen is refreshed from device screenshots, not a video stream: a capture takes about 0.2 s and the tab polls about twice a second while focused (slower when the terminal is unfocused), redrawing only when the image changes. Taps, typing, logs and build loops work; animations and video look choppy.
- Touch is single-pointer: tap, swipe/drag and long press. Pinch and multi-touch are not forwarded.
- Typing is printable ASCII only; Unicode and on-device input methods are not supported.
- Android Studio's incremental Apply Changes/Live Edit, GUI breakpoint debugger, Layout Inspector, Profiler and device file explorer are not included. Use the Android CLI (`android layout`, `android profiler`, `android input`, `android screen`) or Android Studio for those.
- The Android tab is local-only; physical devices and remote spaces are not supported in this version.
