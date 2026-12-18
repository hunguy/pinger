# Pinger macOS Menu-Bar App (Tauri 2)

Native macOS menu-bar wrapper around [`dist/index.html`](../dist/index.html).

- **Tray icon** — template (system-tinted white/black) clock silhouette; Dock hidden
- **Popover** — rounded, dark frosted-glass panel with the clock; **☰** opens settings
- **Background pings** — Rust scheduler + native `rodio` tones keep firing while the popover is hidden

## Prerequisites

- macOS with **Xcode Command Line Tools** (`xcode-select --install`) — full Xcode is not required for desktop builds
- [Rust](https://rustup.rs/) (`rustc` / `cargo`)
- Node.js 18+ (`npm` / `npx`) for `@tauri-apps/cli`

## Develop

From the `macos/` directory:

```bash
cd macos
npx @tauri-apps/cli dev
```

This compiles the Rust backend, serves `../dist` into the popover webview, and puts a tray icon in the menu bar. Left-click the tray icon to open the clock; right-click for Show/Hide and Quit.

If you have the CLI installed globally (`cargo install tauri-cli`):

```bash
cd macos
cargo tauri dev
```

### Useful paths while developing

| Path | Role |
| --- | --- |
| [`../dist/index.html`](../dist/index.html) | Clock UI + settings (and Tauri JS bridge) |
| [`src-tauri/src/scheduler.rs`](src-tauri/src/scheduler.rs) | Rust-owned ping schedule |
| [`src-tauri/src/audio.rs`](src-tauri/src/audio.rs) | Native Beep / Chime / Bell |
| [`src-tauri/src/lib.rs`](src-tauri/src/lib.rs) | Tray, popover, window effects |
| [`src-tauri/tauri.conf.json`](src-tauri/tauri.conf.json) | Window size, transparency, effects |

After changing only HTML/CSS/JS under `dist/`, a refresh of the open popover (or restarting `dev`) is enough. Rust changes require a rebuild that `tauri dev` handles automatically.

## Build the `.app`

From `macos/`:

```bash
cd macos
npx @tauri-apps/cli build
```

Or:

```bash
cd macos
cargo tauri build
```

**Output:**

```text
macos/src-tauri/target/release/bundle/macos/Pinger.app
```

Open it:

```bash
open src-tauri/target/release/bundle/macos/Pinger.app
```

The bundle is configured as a menu-bar accessory (`LSUIElement` / `ActivationPolicy::Accessory`): no Dock icon, tray-only.

## Tests

```bash
cd macos/src-tauri
cargo test
```

Scheduler unit tests cover start-window rollover, mid-window grid join, and pause/resume/completion.

## Notes

- Pings and sounds are owned by Rust so they continue when the popover is closed.
- Opening `dist/index.html` in a normal browser still uses the original WebAudio + `requestAnimationFrame` path.
- Signing / notarization for distribution outside your machine is out of scope here; local `build` produces an unsigned `.app` suitable for personal use.
