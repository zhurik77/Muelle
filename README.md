# DockTempo

**Powered by MacUniverse IT** · [Source branch](https://github.com/zhurik77/Muelle/tree/codex/docktempo) · [MIT](LICENSE)

<img src="apps/settings/public/docktempo.svg" width="104" alt="DockTempo audio bars">

DockTempo is an independent Windows desktop experience built on the
[Muelle](https://github.com/crafter-station/Muelle) project by Muelle contributors.
It brings the Dock, a searchable window overview and a live music panel together.
This branch retains the original license, technical installation identity and
settings directory so existing users can upgrade in place. Installing it updates
an existing Muelle installation. Save your profile before switching builds.

<img src="assets/brand/docktempo-player.png" width="570" alt="DockTempo player in Russian, displaying test levels">

*Player preview with simulated track data and spectrum levels.*

### One notch for music and system activity

With the interactive notch in Full mode, the song, spectrum, CPU, RAM,
upload and download rates and optional local Codex usage share one black
surface. It stays opaque when focus moves between monitors. Music opens
the player, while the metrics open the main notch. Compact mode drops the
network columns. On smaller displays, the row hides pairs of values so
they never overlap menu items.

The [local Codex meter](scripts/plugins/README.md#local-codex-meter)
shows the percentage **used**. Hover to see the quota window and reset
time. It is an opt-in alternative to enabling the account-based AI panel.

### Try the music panel

1. Enable the interactive notch in Settings. In the menu bar settings, enable
   the system audio spectrum. To see the compact animation, also turn on
   the music player and its visualizer.
2. Click the music island to open the player. Shift-click keeps access to the
   original player. The music tab also works from the idle notch.
3. Switch between bars, a wave and a mirrored display. Expand it to see
   all 24 frequency bands. The compact view combines adjacent pairs.

The spectrum reads the default Windows output mix with WASAPI loopback.
This includes other apps and calls on that device. Audio stays in memory on
the PC. Only 24 levels reach the panel. There is no microphone, audio file,
cloud transfer or change to the sound. Protected content can appear silent.
Spectrum analysis is opt-in. The smaller legacy meter still works independently.

Upstream release checks point to Muelle. Automatic installation defaults to
off in DockTempo. Installing an upstream release replaces this build.
For extension authors see the [plugin guide](scripts/plugins/README.md).

## About the upstream project

<div align="center">
  
<img width="50%" height="617" alt="77b5777d-673c-4f5a-86d0-add3f9eb9087" src="https://github.com/user-attachments/assets/f35f4e8a-b0e3-404a-9f08-52dc8670ccde" />

### A lightweight, macOS-inspired dock for Windows 10 and 11

  Muelle replaces the Windows taskbar with a customizable dock and an optional
  macOS-style menu bar.

  **English** · [Español](README.es.md) · [Français](README.fr.md) · [فارسی](README.fa.md)

</div>

<img width="1500" height="436" alt="Frame 1116606780" src="https://github.com/user-attachments/assets/3c91b488-214d-453d-a8c2-a9e0dc7f245e" />

<img width="1000" height="259" alt="ezgif-6345057d171e16ef" src="https://github.com/user-attachments/assets/e5b2ce63-cec1-4d1d-8ef1-a4fa1c668c40" />

| Clawd Pet | Genie Effect on Minimize |
| :---: | :---: |
| ![GIF showing mascot the Dock and Menu Bar](https://github.com/user-attachments/assets/580b235e-6141-493a-a333-8f2b96f3acca) | ![GIF showing a window minimizing into the Dock with the Genie effect](https://github.com/user-attachments/assets/878503a8-7286-445d-826b-41c18da013bc) |
| **Usage preview** | **Usage detail** |
| ![GIF showing the Dock and Menu Bar automatically hiding and reappearing](https://github.com/user-attachments/assets/60a8f7c0-20fc-429b-977f-d5b4b7d97d88) | ![GIF showing a window minimizing into the Dock with the Genie effect](https://github.com/user-attachments/assets/fbf21cf6-c1c0-4173-9d68-ae883f0d2a45) |

## Features

### Desktop profiles and local plugins

In **Settings → Appearance**, pick a profile to apply it immediately.
Both use Liquid Glass, a bottom Dock, rounded icons, magnification, the
Genie effect and a menu bar with the macOS icon. A click on a foreground
app with a single window keeps it open. With several windows, Clean cycles
through them and Work shows a picker. You can change both in **Settings → Windows**.

| Profile | Dock | Menu bar |
| --- | --- | --- |
| **macOS · Clean** | Larger icons, separate minimized windows, no hover previews | No system monitor |
| **macOS · Work** | Smaller icons, jump lists, previews for multiple windows | CPU, memory, upload and download speeds |

Both hide the Start icon, mascot, weather, Dock clock, music and AI usage.
Pinned apps, groups, display assignments, search, update settings and the
local plugin switch stay as you set them. **Undo profile** restores your
previous choices until Settings closes, preserving subsequent manual edits.

In **Settings → Menu bar → Local plugins**, turn on the switch and choose
**Add UTC clock** to try a plugin. **Open plugins folder** takes you to
`%APPDATA%\Muelle\plugins`. Add, edit or remove a JSON file there.
The [plugin guide](scripts/plugins/README.md) includes the versioned schema,
a clock and a free-space example. Muelle reads plain data, never runs plugin
external programs and skips labels that do not fit. Plugins are off by default.

### Muelle Ultimate

Turn on **Muelle Ultimate** in **Settings → Appearance**, or choose either
desktop profile. Existing setups stay unchanged until you opt in. The new
panels support English and Russian. On other languages they use English.

| Where | What you can do |
| --- | --- |
| Menu bar | Open Windows, Spaces or Settings next to the active app. Items adapt to the available width. The centered notch stays visible even when music is paused and AI is off. |
| Control Center | Click the idle notch or quick settings icon. Adjust output volume, open Windows controls and see CPU, memory, network rates and active plugins. |
| Bell | Choose calendar, clock and system widgets. Toast previews require existing Windows listener access. Without it, open the system list from this panel. |
| Windows | Press **Ctrl + Alt + Space**, filter windows, use the arrows and press Enter. **Alt + `** cycles the current app’s windows on layouts with the OEM 3 key. Both shortcuts can be disabled. Alt + Tab remains available. |
| Spaces | Save the positions of selected windows and restore them on this desktop while they are still open. Nothing is launched. |
| Mission Control | Press **Ctrl + Alt + ↑**, choose Overview in the menu bar or search for `>mission`. Select a window, click a desktop above the grid or choose **+** to create one. |
| Interactive notch | Enable it in Settings and click the idle notch. Choose full metrics, compact metrics or a minimal silhouette. Customize the order and visibility of the modules inside the panel. |
| Dock | Add a calendar or power indicator alongside the clock and weather. Click for notifications or quick controls. The mascot moves out of the way as icons grow. |
| Search | Type `>` for panel shortcuts, e.g. `>windows` or `>плагины`. Try `1.5 km in m` for unit conversion. |
| Plugin catalog | Enable or pause individual labels, add clocks, or connect the optional [FastLLM reader](scripts/plugins/fastllm/README.md). Local JSON producers can be written in any language. |

Mission Control uses live Windows DWM thumbnails. Protected windows have a
placeholder. Windows may freeze or withhold a minimized or off-desktop preview.
The overview reads desktop order from Explorer, checks each switch and falls
back to Task View when necessary. It does not write desktop registry keys.

| Key in Mission Control | Action |
| --- | --- |
| Type, arrows or Tab, Enter | Filter by title or app, select, then activate |
| Ctrl + L | Show only this desktop or all desktops |
| Ctrl + ← / → or Ctrl + 1…9 | Switch to a neighboring desktop or select by number |
| Wheel or PgUp / PgDn | Change page when there are more windows than fit |
| F5, Esc | Refresh, clear the search or leave the overview |

The notch includes a clock, media controls, a file shelf, a focus timer and
a quick note. Drag local files over the notch, wait for the shelf and drop
inside the panel, or use the file picker. The shelf stores up to twelve
references. Removing one leaves the file intact. Paths, the note and timer
deadline stay in local WebView storage. Avoid putting secrets in the note.
The timer resumes from its deadline when reopened. A closed panel does not
run a background alarm.

With the panel open, press **Esc** to close it. The panel runs in the Settings
process on demand. Layouts are stored in `%APPDATA%\Muelle\spaces.json`.
When running a custom build, keep update checks on and automatic installation
off if you want to review upstream releases before replacing your build.

### Dock and Windows integration

- Glass-style dock with smooth, cursor-based icon magnification.
- Choose the dock's screen edge in Settings → Dock → *Position on screen*:
  left, bottom, or right. Bottom is the default.
- In Settings → Dock → *Apps shown*, show all displays' running apps or only
  this display's. Pinned apps stay available on every Dock.
- Launch, pin, reorder, and manage apps, including recent apps and open windows.
- Group pinned apps into a single dock icon: drop one app onto another, click
  the group to fan its apps out, and drag one out of the fan to take it back.
- Hover over a running app to show live, titled previews of its windows
  (Settings → Windows shows them for every app, only for apps with several
  windows, or never); hover a preview to inspect the window at full size without activating it;
  click a preview to switch to that window. Scroll over the previews for more
  windows, or press Escape to dismiss it.
- Minimized windows fold into their app's icon with the Genie effect; turn on
  Settings → Windows → *Show minimized windows* to keep them as live thumbnails
  on the right side of the dock instead.
- Click the app already in front to minimize it, as on the Windows taskbar.
  Turn off *Minimize on click* in Settings → Windows to keep it open.
- Right-click an app to see its jump list, with icons, as on the Windows
  taskbar: pinned and recent items, the app's own categories and its tasks.
- Drag and drop files onto apps, Downloads, or the Recycle Bin.
- An optional clock at the end of the dock, beside the weather: the time and
  a short date in your regional format. Turn it on in Settings → Dock; drag it
  along the dock to put it before or after the weather.
- A shortcuts folder at the right of the dock: its contents open as a menu,
  with a submenu for each folder inside, like a Windows 10 taskbar toolbar.
- Dock and menu bar visibility: always visible, automatic, or intelligent
  (hidden only while the active window reaches under them).
- Appearance: follow Windows, or pick Light, Dark, Frosted glass, Clear or
  Liquid Glass; plus a wallpaper gallery with optional automatic changes.
  Previews are bundled; originals download once and Windows handles rotation offline.
- An optional system monitor in the menu bar: CPU, memory and network speed.
- A search window, opened with Win+S or the menu bar's Search button. Win+S
  replaces Windows Search in Spotlight and Both styles; Launchpad-only leaves
  Windows Search available:
  apps, Windows settings, files by name and by content (through the Windows
  Search index), a calculator, web and keyword searches, and offline
  definitions. Chips, or Ctrl+1 to Ctrl+4, narrow the results to one category.
  It follows the dock's theme and language; configure it, or turn
  it off, in Settings → Search. Definitions are English only and need the
  [WordNet 3.1](https://wordnet.princeton.edu/) dictionary: from a copy of
  this repository, run `scripts\Get-Dictionary.ps1` once.
- Optional music bars follow recent levels of the default audio output; no
  audio capture, and no sampling while paused, hidden or muted.
- A pixel-art mascot for moments worth it: AI plans, the battery, the network,
  the recycle bin and a daily hello. Santa is the default; Claude's crab, a cat,
  a fox, a capybara, a mochi and a girl remain available. Saved choices are kept;
  an optional break reminder is off by default.
- Optional battery levels for compatible connected mice and headsets. Enable
  Settings → Menu bar → *Show accessory battery*; it is off by default.
- A top menu bar with the app in front, clock, network, volume and battery, the
  input language, microphone/camera in use, the hidden tray icons, plus
  the Search and Task View buttons if enabled on the Windows taskbar. The
  Widgets button is off by default and can be enabled in Settings. With more
  than one display, each display shows the bar.
  Promoted tray icons use Windows' cached images and may not reflect live
  animations or speaking/mute states; the hidden-icons flyout remains native.
- A hollow circle before the app's name that opens a menu like macOS's Apple
  menu: about this PC, settings, recent apps, Force Quit, sleep, restart, shut
  down, lock and sign out, asking first before anything that can lose work.
  The ring fills as the menu springs out of it. It can be Windows' logo or your
  own picture instead: PNG (best, transparent), ICO, JPG or BMP; square, 32 to
  1024 pixels, up to 1 MB. Settings → Menu bar turns it off, or only its menu
  or its movement.
- A curved island in the menu bar for usage limits from Claude Code, Codex,
  OpenCode Go, Z.ai GLM Coding Plan, Gemini CLI, and Antigravity. Z.ai shows
  its 5-hour and weekly limits; Gemini Pro and Flash quotas appear separately
  when available.
  Claude uses its Code sign-in, with a local Desktop fallback when account and
  organization can be verified and its saved quota is at most 20 minutes old.
  A web-only sign-in is not read.
- Separate Settings app with live changes and a configurable Genie animation.
  Nine languages: English, Spanish, French, Simplified Chinese, Hindi, Arabic,
  Bengali, Portuguese and Russian. Pick a language or follow Windows automatically.

The Genie effect is **on by default** and can be turned off in Settings → Windows.
While enabled, Muelle temporarily disables Windows window transitions for
tracked windows so its minimize animation can run; those transitions are
restored when Muelle exits.

## Install

**[Download Muelle-Setup.exe](https://github.com/crafter-station/Muelle/releases/latest/download/Muelle-Setup.exe)**
(Windows 10 version 1903 or later, or Windows 11; 64-bit) or pick a version from
[Releases](https://github.com/crafter-station/Muelle/releases).

1. Run `Muelle-Setup.exe`. It installs for your user only: no administrator
   rights, no wizard, about two seconds.
2. Muelle is new, so Windows SmartScreen may not recognize it yet and say it
   protected your PC. Choose **More info → Run anyway**. See the
   [code-signing policy](https://muelle.crafter.run/code-signing-policy).
3. Open **Muelle** from the Start menu, then choose **Dock** to
   personalize the dock and top menu bar.

## Try it on Windows

### Prerequisites

- Windows 10 (version 1903 or later) or Windows 11. On Windows 10, Muelle uses
  the system host backdrop blur when Windows Transparency effects are on and
  falls back to solid panels otherwise.
- Rust with the MSVC toolchain and Visual Studio C++ Build Tools
- Node.js and pnpm

### Run the dock

From the repository root:

```powershell
cargo run -p muelle
```

The dock hides the taskbar while it is running. Press **Ctrl+C** in the
terminal to exit; Muelle should restore the taskbar automatically. If you need
to restore it manually:

```powershell
cargo run -p muelle -- --restore
```

### Run Settings

Keep the dock running, open a second terminal, and run:

```powershell
cd apps\settings
pnpm install
pnpm tauri dev
```

This opens the native Settings window. Frontend changes hot-reload; after
changing the Rust backend, restart `tauri dev`. Settings changes are applied to
the running dock.

## Build and test

See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution requirements and PR evidence.

From the repository root:

```powershell
cargo fmt --all -- --check
cargo test --workspace --locked
```

To build the Settings frontend:

```powershell
cd apps\settings
pnpm build
```

## Project layout

| Path | Purpose |
|---|---|
| `apps/dock` | Native Windows dock |
| `apps/settings` | Tauri desktop settings app |
| `crates/muelle-core` | Platform-independent layout and animation logic |
| `crates/muelle-shell` | Windows shell integration |
| `crates/muelle-config` | Shared settings and persistence |
| `crates/muelle-search` | Search window, run by the dock as a process of its own |
| `muelle` | Astro website |

## Privacy

Muelle collects no data, has no telemetry and never sends anything to the
project. Its network features are optional:

- **Updates:** Settings asks GitHub Releases for a newer version when it
  opens, and once a day, a couple of minutes after you turn on the computer,
  Muelle does the same in the background and installs what it finds. Turn off
  the installing in Settings → System
  → *Install updates automatically*, or everything with *Check for updates
  automatically*.
- **AI provider usage:** while a supported client is running, Muelle reads its
  existing local sign-in and asks that provider for available plan limits
  every five minutes while visible, or when you press Refresh. For Gemini CLI
  and Antigravity, Gemini Pro and Flash quotas are shown separately when
  available; Antigravity is queried through its local service. Credentials stay
  in memory and are never stored by Muelle.
  Claude Desktop's optional fallback reads only local account metadata and
  saved quota observations; it never decrypts Desktop credentials or adds HTTP
  requests. Missing, ambiguous or expired observations are not displayed.
  For Z.ai Coding Plan, Muelle reads
  the key from OpenCode's local `auth.json` or `ZAI_API_KEY` /
  `ZHIPU_API_KEY`, then sends it to Z.ai's quota service. Turn usage queries
  off in Settings → Menu bar → *Show AI provider usage*.

- **Weather:** when enabled, approximate Windows coordinates are sent to
  Open-Meteo for a cached forecast (every 30 minutes while visible, or 60 in
  energy saver). Settings resolves the current device's city through
  BigDataCloud after Windows location consent, caching the name at the same
  approximate coordinates. No IP fallback is used. BigDataCloud may use
  anonymous location/IP pairings to improve its geolocation data. Manual city
  search uses Open-Meteo only when submitted. Turning weather off stops these
  requests.

Weather data: [Open-Meteo](https://open-meteo.com/) · location search:
[GeoNames](https://www.geonames.org/) via Open-Meteo ·
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
Temperatures are rounded and hourly values grouped for display.
Automatic city names: [BigDataCloud](https://www.bigdatacloud.com/docs/free-api/free-reverse-geocode-to-city-api).

Search happens on your PC: what you type is not sent anywhere, and a web search
opens your browser only when you choose that result. What you open from it is
remembered in `%APPDATA%\Muelle\search-history.tsv` to rank it higher; turn that
off, or clear it, in Settings → Search.

Details: [muelle.crafter.run/privacy](https://muelle.crafter.run/privacy).
