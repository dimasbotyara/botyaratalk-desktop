# botyaratalk-desktop

**English** · [Русский](README.ru.md)

Desktop client for [`botyaratalk`](https://github.com/dimasbotyara/botyaratalk) —
a LAN messenger with voice, video and screen sharing.
**Tauri 2 + Rust**; the interface is the web client itself, loaded over a Remote URL.

> The core idea: the desktop app **does not copy** the web app's HTML/CSS/JS.
> It opens your local server in the system WebView and adds what a browser tab
> cannot do: a server-address setup screen, self-signed certificate handling,
> a tray icon, a global microphone hotkey and native notifications.

![Setup screen](docs/screenshots/setup-screen.png)

| Server check | 100 % packet loss | English UI |
|---|---|---|
| ![ok](docs/screenshots/setup-ping-ok.png) | ![err](docs/screenshots/setup-ping-error.png) | ![en](docs/screenshots/setup-en.png) |

```
┌──────────────────────────── botyaratalk-desktop ────────────────────────────┐
│  Rust (Tauri core)                          WebView (Remote URL)            │
│  ┌────────────────────────┐                ┌──────────────────────────────┐ │
│  │ config.json  ← app_config_dir            │ https://192.168.1.42:14098    │ │
│  │ tray (mic indicator)   │◄── mic-state ──│ voice.js  toggleMute()       │ │
│  │ global hotkey          │─── hotkey ────►│ voice-bridge.js              │ │
│  │ native notifications   │◄── notify ─────│ notifications.js             │ │
│  │ interface language     │── lang ───────►│ server-side i18n             │ │
│  └────────────────────────┘                └──────────────────────────────┘ │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## What works

| Feature | Where it lives | Status |
|---|---|---|
| First-run setup screen (IP/URL) | `ui/setup.*` (local HTML) + `commands::setup_*` | ✅ |
| RU/EN language picker | `ui/setup.js` + `botyaratalk_lang` cookie | ✅ |
| 5-second server ping with reason codes | `commands::setup_test` | ✅ |
| “Try again” / “Another server” after a failure | `commands::server_retry` | ✅ |
| Address persisted in `app_config_dir/config.json` | `config.rs` | ✅ |
| UI loaded from the server (Remote URL) | `windows.rs` | ✅ |
| Self-signed certificate handling | `platform/linux.rs`, `windows.rs`, Info.plist | ✅ |
| Tray menu: Open / Mic / PTT / Change server / Quit | `tray.rs` | ✅ |
| Tray icon: green mic / red crossed-out mic | `tray.rs` + `icons/tray/*` | ✅ |
| Global `Ctrl+Shift+M` hotkey (works minimized) | `hotkey.rs` | ✅ |
| Push-to-talk (optional, toggled from the tray) | `hotkey.rs` + `voice-bridge.js` | ✅ |
| Native notifications, click opens the room | `commands::notify` | ✅ |
| Per-command ACL for the remote origin | `windows::grant_remote_capability` | ✅ |
| Close window → tray, quit only from the menu | `windows::attach_close_handler` | ✅ |
| Media permission handling (mic/camera/screen) | `windows::platform_webview_tweaks` | ✅ |
| WebRTC availability check + honest diagnostics | `webrtc.rs`, `bridge/desktop.js` | ✅ *(see below)* |

The JS half of the bridge lives in `src-tauri/bridge/` and is copied into the
**web repository** (see [`patches/web-integration.md`](patches/web-integration.md)) —
otherwise it would not exist on the page, because the UI comes from the server.

What has actually been built and run, and what still needs a manual check
(no D-Bus or audio devices in the build container) is in
[`docs/verification.md`](docs/verification.md).
Try the setup screen without building: [`docs/setup-preview.html`](docs/setup-preview.html)
(Tauri demo stub), IPC map: [`docs/architecture.html`](docs/architecture.html).

---

## Requirements

* **Rust** 1.77+ (`rustup`) and **Node.js** 18+ (only for the `tauri` CLI)
* **Linux:** `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
  `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`
* **Windows:** WebView2 (already present on Windows 10/11) + MSVC Build Tools
* **macOS:** Xcode Command Line Tools

```bash
# Debian/Ubuntu
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev \
     libayatana-appindicator3-dev librsvg2-dev patchelf
# Fedora
sudo dnf install webkit2gtk4.1-devel gtk3-devel libappindicator-gtk3-devel librsvg2-devel
# Arch
sudo pacman -S webkit2gtk-4.1 gtk3 libayatana-appindicator librsvg
```

---

## Quick start

```bash
git clone https://github.com/dimasbotyara/botyaratalk-desktop.git
cd botyaratalk-desktop

npm install                 # only the @tauri-apps/cli
cargo tauri dev             # or: npm run dev

# release build
cargo tauri build           # or: npm run build
```

Artefacts land in `src-tauri/target/release/bundle/`:
`.deb` / `.AppImage` / `.rpm` (Linux), `.msi` / `.exe` (Windows), `.dmg` / `.app` (macOS).

Verified in practice: `cargo tauri build --bundles deb` produces
`botyaratalk_0.1.0_amd64.deb` at **2.97 MiB** (Installed-Size 8.4 MiB) with
dependencies pulled in automatically (`libwebkit2gtk-4.1-0`, `libgtk-3-0`,
`libayatana-appindicator3-1`):

```bash
sudo dpkg -i botyaratalk_0.1.0_amd64.deb
```

> The first `cargo tauri dev` on a slow machine can take 5–10 minutes: the whole
> Tauri stack is compiled. Later builds take seconds.

### Ports: why 14098, and what if yours is different

The client cannot guess which port your server listens on — the port comes from
the address. Omit it and **14098** is used (`DEFAULT_PORT` in `config.rs`). It is
exactly the rule a browser applies to `https://`.

| You type | The client connects to |
|---|---|
| `192.168.1.42` | `https://192.168.1.42:14098` |
| `192.168.1.42:9000` | `https://192.168.1.42:9000` |
| `http://localhost:8080` | `http://localhost:8080` |

Moved the server to another port (say `9000`)? Just include it in the address.
To make that obvious, a failed check now reports the port it actually probed.

![Port omitted — the default was probed](docs/screenshots/setup-port-mismatch.png)

With the right port it is found immediately:

![Custom port](docs/screenshots/setup-port-custom.png)

> **Upgrading from 0.1.0?** The old built-in default was **5000**. Configs from
> older builds store `default_port: 5000` and/or an address ending in `:5000` —
> that was the compiled default back then, not a conscious choice. On first
> start the client migrates both to 14098 (logged as
> `порт по умолчанию изменился`). A server that genuinely lives on 5000 is kept:
> the migration only fires when `default_port` and the address port **disagree**.
> Deliberately chosen ports (`:9000`) are always left alone.

> **Want a different default port?** Do not touch the sources — set it in
> `config.json` (`~/.config/chat.botyaratalk.desktop/config.json`):
>
> ```json
> { "server": "https://localhost", "default_port": 8080 }
> ```
>
> Addresses without a port (`192.168.1.42`, `localhost`) will then use 8080.
> No rebuild required.
>
> ⚠️ **Easy trap:** if `server` already contains an explicit port, it wins —
> an explicit port always beats the default.

### What happens on first launch

1. Rust finds no `config.json` → opens the **local** setup screen.
2. You enter the address (`192.168.1.42` alone is fine — scheme and port are
   added automatically), pick a language, press “Test” (a 5-second ping), then
   “Connect”.
3. The address is saved to `config.json`, the setup window closes, and the main
   window loads the server UI.
4. From then on the app goes straight to the server; the tray and hotkey always work.

---

## Configuration file

`app_config_dir` is the standard Tauri location:

| OS | Path |
|---|---|
| Linux | `~/.config/chat.botyaratalk.desktop/config.json` |
| Windows | `%APPDATA%\chat.botyaratalk.desktop\config.json` |
| macOS | `~/Library/Application Support/chat.botyaratalk.desktop/config.json` |

```json
{
  "server": "https://192.168.1.42:14098",
  "allow_invalid_certificates": true,
  "shortcut": "Ctrl+Shift+M",
  "close_to_tray": true,
  "default_port": 14098,
  "lang": "ru",
  "disable_dmabuf_renderer": true,
  "saved_at": 1730612345
}
```

* `default_port` — the port appended to addresses that omit one. Defaults to
  **14098**. Change it here if your server lives elsewhere — no rebuild needed.
* The default port is **14098** (until 0.2.0 it was **5000** — old configs are
  migrated automatically). If you moved the server to another port (say
  `9000`), **put it in the address explicitly**: `192.168.1.42:9000`. Without a
  port the client uses the default — the same rule a browser applies to
  `https://`. On failure the setup screen prints which port it actually probed:
  “Checked port …”.
* `shortcut` — any Tauri accelerator (`Ctrl+Shift+M`, `Alt+Space`, `CmdOrCtrl+Shift+J`).
* `lang` — `ru` or `en`. The value is written into the `botyaratalk_lang`
  cookie when the WebView opens, so the server serves the page already
  translated (the messenger's own language switch shows the same value).
* `close_to_tray: false` — closing the window quits the app.
* `disable_dmabuf_renderer` (default `true`) — see the GPU note below.

### Blank window on startup (GBM / DMA-BUF)

If the window opens but stays empty, look for this line in the console:

```
Failed to create GBM buffer of size 920x620: Invalid argument
```

That is WebKitGTK trying to render through the GPU while the driver refuses the
DMA-BUF format. It hits proprietary NVIDIA drivers (especially Wayland and
Optimus laptops), some old integrated GPUs and some VMs. The classic workaround
is `WEBKIT_DISABLE_DMABUF_RENDERER=1`, which switches WebKit to software
rasterisation.

This client sets that variable **itself**, before WebKit starts, so plain
`cargo run` works. To keep hardware acceleration, set
`disable_dmabuf_renderer: false` in `config.json` — or export any `WEBKIT_*`
variable yourself: the app never overrides a value you set explicitly.
* Change the server without editing the file: **tray → “Change server…”**.

The file is written atomically (temp file + `rename`). A corrupt JSON never
blocks startup: it is renamed to `config.json.broken` and the app starts as if
it were the first run.

---

## How the self-signed certificate is handled

`botyaratalk` serves HTTPS with a self-signed certificate — this is required for
`getUserMedia` to work (Secure Context: `https://` or `localhost`). A WebView
refuses such a page by default. Per platform:

| Platform | Mechanism | File |
|---|---|---|
| **Linux** | `WebKitWebContext::set_tls_errors_policy(Ignore)` + `load-failed-with-tls-errors` → `allow_tls_certificate_for_host()` | `src/platform/linux.rs` |
| **Windows** | WebView2 flag `--ignore-certificate-errors` via `additional_browser_args` | `src/windows.rs` |
| **macOS** | `NSAppTransportSecurity` / trust the certificate in the keychain | see below |

Enabled whenever the server is `https://`. Turn it off with
`allow_invalid_certificates: false` if you have a certificate from a local CA.

> **Order matters.** `with_webview()` applies native settings *asynchronously*.
> Navigating immediately means the WebView requests the page before the TLS
> policy exists, and the user gets “Unacceptable TLS certificate”. The window
> therefore opens on `about:blank`, applies the settings, waits for
> confirmation (`platform::wait_ready`) and only then navigates.

### macOS: trusting the certificate

```bash
# add the server certificate to the keychain (recommended)
scp user@server:~/botyaratalk/instance/cert.pem ./botyaratalk-cert.pem
sudo security add-trusted-cert -d -r trustRoot \
     -k /Library/Keychains/System.keychain ./botyaratalk-cert.pem
```

```xml
<!-- or allow a specific host in the bundle's Info.plist (src-tauri/Info.plist) -->
<key>NSAppTransportSecurity</key>
<dict>
  <key>NSExceptionDomains</key>
  <dict>
    <key>192.168.1.42</key>
    <dict>
      <key>NSExceptionAllowsInsecureHTTPLoads</key><true/>
      <key>NSIncludesSubdomains</key><true/>
    </dict>
  </dict>
</dict>
```

---

## Camera, microphone and screen sharing

The desktop client **does not reimplement any media code**. Voice, camera and
screen sharing are the same `voice.js` + WebRTC that the browser runs. The shell
has to provide three things, or media simply will not work:

### 1. Secure Context (required)

`navigator.mediaDevices` only exists in a secure context: `https://`,
`http://localhost` or `file://`. Loading `http://192.168.1.42:14098` in a WebView
gives you `mediaDevices === undefined` and “microphone unavailable” with no
useful error.

The server therefore runs over HTTPS with a self-signed certificate and the
client teaches the WebView to trust it (see above). For local development,
`http://localhost:14098` also counts as secure.

### 2. WebView permissions (required)

A browser asks “allow microphone?” with a popup; a WebView has no such UI — the
request goes to the application. If the app does not answer `Allow`,
`getUserMedia`/`getDisplayMedia` fail with `NotAllowedError`. The handler lives
in `windows.rs::platform_webview_tweaks`:

| `PermissionKind` | What it covers |
|---|---|
| `Microphone` | `getUserMedia({ audio })`, voice channel |
| `Camera` | `getUserMedia({ video })`, your own camera |
| `DisplayCapture` | **`getDisplayMedia()` — screen sharing** |
| `Notifications` | `Notification.requestPermission()` (desktop uses native toasts anyway) |
| `ClipboardRead` | “Paste” from the clipboard button |

`DisplayCapture` is the one that is easy to miss: without it the “share your
screen” button fails silently with `NotAllowedError`. It is enabled explicitly.

### 3. Native dependencies (Linux only)

* **Microphone and camera** — GStreamer: `gstreamer1.0-plugins-good`,
  `gstreamer1.0-plugins-bad`, `gstreamer1.0-libav`.
* **Screen sharing** — WebKitGTK implements it through PipeWire and
  xdg-desktop-portal (that is how `getDisplayMedia` works in WebKit):

```bash
# Debian/Ubuntu
sudo apt install xdg-desktop-portal xdg-desktop-portal-gtk pipewire
# GNOME
sudo apt install xdg-desktop-portal-gnome
# KDE
sudo apt install xdg-desktop-portal-kde
```

The system shows its own “what to share” portal dialog — that is expected
behaviour, not a bug: the WebView does not draw its own window picker.

### 4. Microphone list (Linux)

WebKitGTK often returns an empty or unlabeled `enumerateDevices()`, so the web
settings page cannot list microphones on its own. When that happens the client
falls back to two IPC commands: `audio_inputs` (parses `pactl list sources`,
which works with both PulseAudio and PipeWire) and `set_default_audio_input`
(switches the system default source — WebKitGTK captures the default device,
so the change applies on the fly). `pactl` comes with PulseAudio/PipeWire and is
present on any desktop Linux with sound; without it the client just keeps the
WebView list.

> On Windows and macOS this is simpler: WebView2 (Chromium) and WKWebView
> implement `getDisplayMedia` themselves.

---

## ⚠️ Voice on Linux: WebRTC is missing in WebKitGTK

This is the honest part, and it matters more than everything above.

**Most distributions build WebKitGTK without WebRTC**
(`ENABLE_WEB_RTC` follows `ENABLE_EXPERIMENTAL_FEATURES`, which is off). Checked
on Debian 13 (2.54.0), Ubuntu 24.04/26.04 (2.52.6) and the Flathub GNOME 50
runtime (2.54.1): `getUserMedia` exists, `RTCPeerConnection` does not.

The `enable-webrtc` setting **lies**: it is a stub that stores whatever you give
it and reads back `true` on a build with no WebRTC behind it. This repository
still sets it (it costs nothing and matters on a WebKitGTK built with
`-DENABLE_WEB_RTC=ON`), but it does not pretend that is enough.

Measured on this machine, inside the real app window on a self-signed HTTPS page:

![WebRTC missing](docs/screenshots/webrtc-missing.png)

```json
{ "secureContext": true, "rtc": "undefined", "mediaStream": "function",
  "getUserMedia": true, "getDisplayMedia": true }
```

What the app does about it — instead of failing with a mysterious error:

* `bridge/desktop.js::probeWebRtc()` checks `typeof RTCPeerConnection` (the only
  reliable test) and asks Rust for native details (`webrtc_report`).
* If it is missing, the user gets a plain explanation naming WebKitGTK, and a
  `voice:before-join` guard stops the join before `voice.js` crashes with
  `new RTCPeerConnection(null)` in the console.
* `document.documentElement.dataset.rtc = 'off'` lets the web UI show a banner.

**What to do if you need voice on Linux today:**

| Option | Trade-off |
|---|---|
| Use the browser at the same address | everything works; you lose the tray, hotkey and native toasts |
| Build WebKitGTK with `-DENABLE_WEB_RTC=ON` and bundle it | works, but you ship and maintain a WebKit build; Wayland had GBM issues |
| Use Windows/macOS builds | WebView2 and WKWebView ship WebRTC enabled |
| Move the media stack into Rust (e.g. LiveKit SDK) | largest change: the WebView keeps only the UI |

Everything else — chat, files, notifications, tray, hotkey — works on Linux today.

---

## Security

The Remote URL is code that arrives over the network, so IPC access is granted
narrowly rather than “allow everything”:

1. **App ACL manifest** (`build.rs` → `AppManifest::commands`) enables strict
   mode: without a capability entry, a remote page cannot call **any** command.
2. **`capabilities/local-setup.json`** — only for the local `setup` window
   (`setup_*`, `app_info`, `open_external`, `webrtc_report`).
3. **The remote origin** gets its own runtime capability
   (`windows::grant_remote_capability`) with exactly seven rights:
   `mic_state`, `mic_state_sync`, `notify`, `notification_support`, `app_info`,
   `open_external`, `webrtc_report`. No config, file or process access.
4. **`open_external`** accepts only `http`/`https` — `file://`, `javascript:`
   and `mailto:` are rejected.
5. **Notifications** are sanitised: control characters stripped, lengths capped
   (120/400 chars).
6. **`target="_blank"`** is intercepted (`on_new_window → Deny`): external
   windows never open inside the app.
7. **Command names are matched literally** by the ACL. `invoke('setup-state')`
   fails with “Command not found” while `invoke('setup_state')` works — a trap
   worth knowing.

`csp` in `tauri.conf.json` is `null`: the content is remote and its CSP is set by
the server (see `app/routes.py` in the web repository). The local setup screen
has its own strict CSP inside `ui/setup.html`.

---

## Hotkey and Push-to-Talk

| Action | Toggle mode (default) | Push-to-talk mode |
|---|---|---|
| `Ctrl+Shift+M` pressed | microphone toggles | microphone turns on |
| `Ctrl+Shift+M` released | — | microphone returns to its previous state |
| Outside a voice channel | ignored | ignored |

The mode is switched from the tray: **“Push-to-Talk mode”**. Rust owns the state
(`hotkey.rs::PTT_MODE`), so the menu label stays in sync and the page merely
records the new value from the `ptt-toggled` event — correct even if the WebView
has not loaded yet.

OS auto-repeat is filtered by the `PTT_HELD` flag; otherwise holding the key
would make the track flicker on every repeated `Pressed`.

The hotkey is registered at startup from `config.shortcut`. If another app owns
the combination, the client keeps working and the UI receives
`botyaratalk://hotkey/error` with a human-readable message. The registration is
retried on “Try again”.

---

## Project layout

```
botyaratalk-desktop/
├── package.json                  # only the tauri CLI, no npm runtime deps
├── scripts/make_icons.py         # generates every icon from one drawing
├── patches/web-integration.md    # what to add to the web repository (bridge)
├── docs/
│   ├── architecture.html         # interactive IPC map
│   ├── setup-preview.html        # setup screen with a Tauri stub (no build needed)
│   ├── verification.md           # what was really tested
│   └── screenshots/
├── ui/                           # local setup screen (bundled)
│   ├── setup.html · setup.css · setup.js
│   └── logo.png
└── src-tauri/
    ├── Cargo.toml · build.rs · tauri.conf.json
    ├── capabilities/local-setup.json
    ├── icons/                    # app icons + tray/mic-{on,off}.png
    ├── bridge/                   # JS bridge → copied into the web repository
    │   ├── tauri-core.js         # invoke/listen without npm
    │   ├── events.js             # mirror of src/events.rs
    │   ├── desktop.js            # façade for web code (+ WebRTC probe)
    │   └── voice-bridge.js       # glue to voice.js
    └── src/
        ├── main.rs               # thin wrapper
        ├── lib.rs                # Builder, plugins, setup
        ├── config.rs             # normalize_server + ConfigStore (+ tests)
        ├── commands.rs           # IPC commands (+ tests)
        ├── error.rs              # AppError with machine-readable codes
        ├── events.rs             # event name constants
        ├── state.rs              # AppState, MicState, TrayHandles
        ├── webrtc.rs             # WebRTC diagnostics (see the Linux note)
        ├── windows.rs            # windows + runtime capability grant
        ├── tray.rs               # tray icon and menu
        ├── hotkey.rs             # global hotkey, toggle/PTP
        └── platform/
            ├── mod.rs            # .desktop for Linux, shared stubs
            └── linux.rs          # TLS policy + media settings for WebKitGTK
```

---

## Development

```bash
cargo check                     # fast type check
cargo test                      # unit tests for config/commands
node src-tauri/bridge/__tests__/bridge.test.mjs   # bridge scenarios
cargo clippy -- -D warnings     # lint
RUST_LOG=debug cargo tauri dev  # verbose log (env_logger)
python3 scripts/make_icons.py   # regenerate icons (needs Pillow)
```

### Icons

Every PNG (including the tray states) is generated from
`scripts/make_icons.py` — edit the geometry in one place, run the script, get 16
files. Colours come from the Catppuccin Mocha palette, matching the web app.

The `.icns` for a macOS bundle is built on macOS:

```bash
mkdir icon.iconset && sips -z 16 16 icons/icon.png --out icon.iconset/icon_16x16.png
# … repeat for 32/128/256/512 …
iconutil -c icns icon.iconset -o src-tauri/icons/icon.icns
```

---

## Troubleshooting

| Problem | Cause and fix |
|---|---|
| Blank window, nothing renders at all | WebKitGTK cannot use DMA-BUF with your GPU driver (`Failed to create GBM buffer …` in the log). Handled automatically — see the GPU note under the config example. |
| Blank window, “Unacceptable TLS certificate” | the TLS policy applied after navigation — this is fixed in `platform::wait_ready`; on older builds check `allow_invalid_certificates: true` |
| Microphone/camera do not start | the server is served over `http://` instead of `https://`. `getUserMedia` needs a Secure Context. |
| Screen sharing fails while the camera works | no `xdg-desktop-portal-*` package, or PipeWire is not running |
| “The server does not respond (100 % packet loss)” | server not running, wrong port or a firewall. The setup screen names the cause: DNS / closed port / timeout. |
| “Server found, but the port is closed” although the server runs | you changed the port on the server but not in the address — the client probes the default (14098). Look at the “Checked port N” line and add the port: `192.168.1.42:14098`. |
| “Test” fails but “Connect” works | a host name that resolves to both IPv6 and IPv4 (`localhost`, `nas.local`) while the server listens on IPv4 only. The client tries **every** resolved address, so this no longer happens; if you see it, you are on an older build. |
| Messenger opened in the wrong language | the language is chosen in setup and travels in the `botyaratalk_lang` cookie; change it there or in the messenger's own switch |
| Hotkey does nothing | the combination is taken (see the `hotkey/error` event) or you are not in a voice channel |
| Toast without an icon (Linux) | check `~/.local/share/applications/chat.botyaratalk.desktop`; restart the app |
| The app will not quit | by design: closing hides to the tray. Quit via tray → “Quit”. |
| `cargo tauri dev` fails on `webkit2gtk` | install the 4.1 development package (`libwebkit2gtk-4.1-dev`), not 4.0 |
| No voice on Linux at all | `RTCPeerConnection` is missing in your WebKitGTK — see the section above |

---

## License

MIT — same as [`botyaratalk`](https://github.com/dimasbotyara/botyaratalk).
