# Uppwind Link companion: changes

Earlier versions: see the notes of each GitHub release.

## Unreleased

- `RELEASING.md` and `SECURITY.md`: the account's old name (`alakazam777`) is kept as an empty organisation, so that companions up to 0.4.15, which update through it without checking a signature, still reach this repository; it must never hold a repository `uppwind-app`, and the redirect is checked before each release.
- **The downloaded update is held from its check to its start.** The exe written in `updates\` is opened without write or delete sharing, read back and hashed through that handle, its version block read, and the handle kept until `CreateProcessW` returns; before, it was read back by its path and closed, then started by its path.
- `UWC_DWM_DUMP` (writes captured window images to a folder) and `UWLINK_DEV_FILE` (another state file for Live's script channel) are read only by development builds, like `UWL_HOST_*`; the tests still set `UWLINK_DEV_FILE`.
- Small hardening of what the companion starts: links open only when they are `https://` addresses (Windows too); the cleanup after uninstall or a failed update finds System32 with `GetSystemDirectoryW` and is skipped when a path holds `%` or `"`; the Microsoft Store build refuses `--plugins-elevated`.
- The plugins' port (Uppwind Link Return and Notes) writes at most 10 refusal lines a minute to `companion.log`, then their number, like the studio's port; each port has its own count.
- **A hosted plugin's saved settings are bound to its class.** `plugin-states\<sha256>.bin` is now `UWS2`: the plugin's 16-byte class id, then the settings as before; a file written by another class is refused like a damaged one (the plugin opens with its defaults). Files from earlier versions (`UWS1`) are still read, and saved again as `UWS2` at the next save, so no settings are lost.

## 0.4.19

No 0.4.18 was published (its tag points to an earlier build and has no release): what it was meant to bring is here.

- **Native windows on Windows, no more WebView2.** The setup, status and uninstall windows are drawn with Windows' own controls (`companion/src/ui/native`): the same content, buttons, texts and behaviour, the icon next to the clock and its menu unchanged. The status window now has Windows' own title bar (Minimize, Maximize, Close) instead of a drawn one; *Settings* is a button in its header. Nothing starts `msedgewebview2.exe` any more: no extra processes, no WebView2 data folder (the one left by earlier versions in `%LOCALAPPDATA%\Uppwind Link\webview` is removed at start and at uninstall).
- **No proprietary component in the Windows program.** It no longer links Microsoft's WebView2 loader (`WebView2LoaderStatic.lib`), so the additional permission under GNU GPL version 3 section 7 that covered it (`LICENSE-EXCEPTION.txt`) is gone; the program is GPL-3.0-or-later with only the permission for hosting VST 3 plug-ins (`LICENSE-EXCEPTION-HOST.txt`), and the plugins keep theirs (`LICENSE-EXCEPTION-PLUGINS.txt`). The exe's manifest asks for Common Controls 6 (Windows' current look for buttons and boxes).
- **The installed copy is started with `CreateProcessW`**, without inherited handles (before: `std::process::Command` with three inherited NUL handles). Same child: no console, same folder, same environment. This does not change what sandboxes report for the launch (Hybrid Analysis `api-0` is identical before and after).
- **After an update, the installed copy cleans up itself.** The copy started with `--replace` removes the downloaded exe in `updates\` and the previous copy set aside, once they are no longer in use (30 s at most); the downloaded exe no longer starts `cmd.exe` to delete files after it exits. Uninstalling still does (nothing else is left running to remove the running copy), and so does an update that failed, for the downloaded exe only.
- Unchanged: the exe's name, its install folder, registry keys, port, pairing protocol and options (`--install`, `--uninstall`, `--install-plugins`…); updates from 0.4.17 (signed `SHA256SUMS`, the same accepted keys); the Microsoft Store build (`--features store`); macOS (its windows stay on WKWebView).
