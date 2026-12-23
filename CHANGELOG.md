# Uppwind Link companion: changes

Earlier versions: see the notes of each GitHub release.

## 0.4.23

0.4.22 was tagged but never published; its changes are here.

- **A second address for Uppwind Studio.** The companion accepts the studio at `https://uppwind.com` as well as at `https://beta.uppwind.com`. A browser keeps one pairing per address: pair once on each address you use. Earlier versions refuse `https://uppwind.com`.
- **Microsoft Store build: FL Studio is set up by hand.** The package asks for `runFullTrust` only and no longer writes FL Studio's registry settings; the setup shows the MIDI settings to make and where to copy the VST3 plug-in (`Common Files\VST3`). The build downloaded from GitHub is unchanged.

## 0.4.21

- **A new look for every window.** The setup, status and uninstall windows have no title bar and no menu: the window is rounded, you move it by its header, and Minimize, Maximize and Close sit at its top right (on macOS, the three round buttons at its top left in the status window).
- **Cleaner controls.** Flat buttons (violet for the main action, red for Uninstall), rounded cards, real switches and check boxes, small icons for the status sections, and the Inter typeface (embedded in the Windows program, SIL Open Font License) in place of the system font.
- **A discreet scroll bar.** It stays hidden, appears while you scroll or when the pointer is at the right edge, and can be dragged.
- Nothing else changes: same identifiers, options, update path and Store build.

## 0.4.20

- **The native windows are dark again, in the Uppwind look.** The setup, status and uninstall windows use the Studio's violet-black background, lavender text, a dark title bar and dark scroll bars (0.4.19 drew them light, with Windows' default colours).
- **The Uppwind Link wordmark** is back in the windows: UPPWIND in bold and LINK in Light, in capitals, stretched like the site's logo (Helvetica Neue LT Std when it is installed, Segoe UI otherwise); large on the setup window, small in every header. The texts of the windows use Helvetica Neue LT Std too when the machine has it.
- **Buttons** are drawn with a gradient, a light edge and, for the main action and for Uninstall, a soft halo; they lighten while pressed.

- **Script backups keep no Python cache.** When the companion updates or removes a DAW script, the copy in `backups\` leaves out every `__pycache__` folder and `.pyc`/`.pyo` file, at any depth (`__pycache__\uwl_secret.*.pyc` held the MIDI link code, which the backups already left out as `uwl_secret.py`); the check that the copy is complete counts the same way on both sides. Python rebuilds the cache. Backups made by earlier versions lose theirs too: at start, the companion removes that cache from the script backups (`backups\ableton-…`, `backups\fl-…`; never the FL settings backups, never through a link, never during an installer trial) and writes how many files in `companion.log`.
- **Live script 1.4.1 and FL Studio script 1.5.1: a stranger's `HELLO` no longer cancels the studio's MIDI handshake.** Each script keeps the offers of the last 4 `HELLO` and an `AUTH` uses the one it matches; a wrong `AUTH` uses none and no longer shows the code again. Live's script also: a datagram too large for its local channel is refused without a `Log.txt` line (Windows wrote one per datagram), other read errors are logged at most once every 10 s; a new plugin list reads Live's browser at most every 5 s; a code drawn for one launch only is no longer written to `Log.txt`, only its id.
- **FL Studio script 1.5.1: the MIDI link code no longer leaves on the return port.** `PARAM_CHANGED` never carries FL's hint bar while it may show the code (its text, or less than 20 s after the code was shown), and it is sent only once a session is open; a wrong `AUTH` no longer shows the code again; `PARAM_SET` refuses a parameter number the plugin does not have. `SECURITY.md`: remove the `MIDI link code for this FL session` line before sharing FL's Script output.
- `RELEASING.md` and `SECURITY.md`: the account's old name is kept as an empty organisation, so that companions up to 0.4.15, which update through it without checking a signature, still reach this repository; it must never hold a repository `uppwind-app`, and the redirect is checked before each release.
- **The downloaded update is held from its check to its start.** The exe written in `updates\` is opened without write or delete sharing, read back and hashed through that handle, its version block read, and the handle kept until `CreateProcessW` returns; before, it was read back by its path and closed, then started by its path.
- **The started update holds its own file while it installs.** `--self-update` takes its path from Windows (`QueryFullProcessImageNameW`, which follows a rename, instead of `current_exe`), holds that file without write or delete sharing until it ends, checks the path again, and installs nothing if it changed (audit N-1).
- `UWC_DWM_DUMP` (writes captured window images to a folder) and `UWLINK_DEV_FILE` (another state file for Live's script channel) are read only by development builds, like `UWL_HOST_*`; the tests still set `UWLINK_DEV_FILE`.
- Small hardening of what the companion starts: links open only when they are `https://` addresses (Windows too); the cleanup after uninstall or a failed update finds System32 with `GetSystemDirectoryW` and is skipped when a path holds `%` or `"`; the Microsoft Store build refuses `--plugins-elevated`.
- The plugins' port (Uppwind Link Return and Notes) writes at most 10 refusal lines a minute to `companion.log`, then their number, like the studio's port; each port has its own count.
- **A hosted plugin's saved settings are bound to its class.** `plugin-states\<sha256>.bin` is now `UWS2`: the plugin's 16-byte class id, then the settings as before; a file written by another class is refused like a damaged one (the plugin opens with its defaults). Files from earlier versions (`UWS1`) are still read, and saved again as `UWS2` at the next save, so no settings are lost.
- **Plugin host, Windows.** A child (`--plug-scan`, `--plug-host`) of a published build loads modules only from the VST 3 folders the scan reads, and a child that cannot be tied to the companion's job object is stopped (the request fails); a render refuses an effect announcing more than 10 s of latency.
- **Plugin host, macOS (to be tried on a Mac).** If macOS refuses the restart that drops the companion's permissions, `uppwind-link-host` loads nothing; a published companion never loads plugins itself when the helper is missing or of another version; the helper loads the resolved path it checked; the start-up cleanup of `~/jobs` removes only the companion's own `job-<pid>-<n>.in|.out` files.

## 0.4.19

No 0.4.18 was published (its tag points to an earlier build and has no release): what it was meant to bring is here.

- **Native windows on Windows, no more WebView2.** The setup, status and uninstall windows are drawn with Windows' own controls (`companion/src/ui/native`): the same content, buttons, texts and behaviour, the icon next to the clock and its menu unchanged. The status window now has Windows' own title bar (Minimize, Maximize, Close) instead of a drawn one; *Settings* is a button in its header. Nothing starts `msedgewebview2.exe` any more: no extra processes, no WebView2 data folder (the one left by earlier versions in `%LOCALAPPDATA%\Uppwind Link\webview` is removed at start and at uninstall).
- **No proprietary component in the Windows program.** It no longer links Microsoft's WebView2 loader (`WebView2LoaderStatic.lib`), so the additional permission under GNU GPL version 3 section 7 that covered it (`LICENSE-EXCEPTION.txt`) is gone; the program is GPL-3.0-or-later with only the permission for hosting VST 3 plug-ins (`LICENSE-EXCEPTION-HOST.txt`), and the plugins keep theirs (`LICENSE-EXCEPTION-PLUGINS.txt`). The exe's manifest asks for Common Controls 6 (Windows' current look for buttons and boxes).
- **The installed copy is started with `CreateProcessW`**, without inherited handles (before: `std::process::Command` with three inherited NUL handles). Same child: no console, same folder, same environment. This does not change what sandboxes report for the launch (Hybrid Analysis `api-0` is identical before and after).
- **After an update, the installed copy cleans up itself.** The copy started with `--replace` removes the downloaded exe in `updates\` and the previous copy set aside, once they are no longer in use (30 s at most); the downloaded exe no longer starts `cmd.exe` to delete files after it exits. Uninstalling still does (nothing else is left running to remove the running copy), and so does an update that failed, for the downloaded exe only.
- Unchanged: the exe's name, its install folder, registry keys, port, pairing protocol and options (`--install`, `--uninstall`, `--install-plugins`…); updates from 0.4.17 (signed `SHA256SUMS`, the same accepted keys); the Microsoft Store build (`--features store`); macOS (its windows stay on WKWebView).
