# Uppwind Link companion: changes

Earlier versions: see the notes of each GitHub release.

## 0.4.18

- **Native windows on Windows, no more WebView2.** The setup, status and uninstall windows are drawn with Windows' own controls (`companion/src/ui/native`): the same content, buttons, texts and behaviour, the icon next to the clock and its menu unchanged. The status window now has Windows' own title bar (Minimize, Maximize, Close) instead of a drawn one; *Settings* is a button in its header. Nothing starts `msedgewebview2.exe` any more: no extra processes, no WebView2 data folder (the one left by earlier versions in `%LOCALAPPDATA%\Uppwind Link\webview` is removed at start and at uninstall).
- **No proprietary component in the Windows program.** It no longer links Microsoft's WebView2 loader (`WebView2LoaderStatic.lib`), so the additional permission under GNU GPL version 3 section 7 that covered it (`LICENSE-EXCEPTION.txt`) is gone; the program is GPL-3.0-or-later with only the permission for hosting VST 3 plug-ins (`LICENSE-EXCEPTION-HOST.txt`), and the plugins keep theirs (`LICENSE-EXCEPTION-PLUGINS.txt`). The exe's manifest asks for Common Controls 6 (Windows' current look for buttons and boxes).
- Unchanged: the exe's name, its install folder, registry keys, port, pairing protocol and options (`--install`, `--uninstall`, `--install-plugins`…); updates from 0.4.17 (signed `SHA256SUMS`, the same accepted keys); the Microsoft Store build (`--features store`); macOS (its windows stay on WKWebView).
