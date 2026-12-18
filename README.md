# Minimalist Clock Pinger

A scheduler-driven sound pinger built into a single-file clock widget. The clock
counts up from zero inside each interval: the run opens with a ping at start +
delay, and at every interval boundary after that the hands sweep clockwise back
to `0h0m0s` and the selected tone plays. The pill at the bottom left counts down
to the next ping, and shows the current theme name for five seconds when you
click one of the dots under the widget.

The app is one file — [dist/index.html](dist/index.html) — with its CSS and JS
inline; the only external request is the Geist font from Google Fonts. No build
step, and `dist/` is the folder Netlify should publish. The site icon is
[dist/icon.png](dist/icon.png) (512px) plus `dist/apple-touch-icon.png`, both
rendered from the widget itself at 1h20m10s.

## Configuration

The glass menu (bottom dock on narrow windows, top right on wide ones) sets:

| Control | Options |
| --- | --- |
| Start | local time of day; runs today if still ahead, today immediately if that start has passed but `start + delay + duration` has not, otherwise tomorrow |
| Delay | 0m / 5m / 10m / 15m |
| Duration | 1h / 2h / 3h / 4h |
| Sound | Beep / Chime / Bell (generated with WebAudio) |
| Interval | 5s / 5m / 10m / 15m / 30m / 1h |
| Radius | distance from the dial centre to the outer ring; the ticks, markers and numerals move, everything else keeps its size |
| Zoom | scales the whole dial (ring, hands, hub) without changing the card |
| X offset, Y offset | move the dial inside the card |

Interval, duration and sound changes apply to a run already in progress; start
time and delay only reshape a session that has not started yet. Every slider
applies live while you drag it. Settings are saved in the browser's
`localStorage`, so a reload keeps every menu value; the theme choice and any run
in progress are not saved.

Pings sit on a fixed grid at `start + delay + n × interval`. Pressing **Start**
after that grid has begun joins it: the next tone is the next boundary, not a
full interval later, and the pill counts down the time actually left.

The menu closes with the ✕ in its footer, or by tapping anywhere outside it, and
reopens with the ☰ button in the top right corner. At phone widths (≤480px) it
docks to the bottom half of the screen, scrolls inside itself, and leaves the
clock visible above it; it starts closed so the clock opens unobstructed.

## macOS menu-bar app

A Tauri 2 menu-bar wrapper lives in [`macos/`](macos/). See [`macos/README.md`](macos/README.md) for how to **develop** (`npx @tauri-apps/cli dev`) and **build** `Pinger.app`.

## Run locally

Double-clicking `dist/index.html` works, but serving it is closer to production:

```bash
python3 -m http.server 8000 --directory dist
```

Then open http://localhost:8000/. Audio only starts after you press **Start**
(browsers block sound before a user gesture).

## Deploy to Netlify

`dist/index.html` is already named for Netlify's root route, so nothing has to be
copied or built.

### Option A — drag and drop

Drag the `dist` folder onto <https://app.netlify.com/drop>. Netlify returns a
live URL immediately; you can rename the site later in Site configuration.

### Option B — Netlify CLI

```bash
npx netlify-cli login
npx netlify-cli deploy --dir=dist --prod
```

`netlify deploy` prints the deploy URL; `--prod` publishes it to the site's main
URL. For later updates, re-run just the deploy command.

### Option C — deploy from Git

1. Push this repository to GitHub/GitLab/Bitbucket.
2. In Netlify: **Add new site → Import an existing project**, pick the repo.
3. Build command: leave empty. Publish directory: `dist`.

Every push to the default branch then redeploys the site.

### Notes

- The site is fully static: no functions, no environment variables, no redirects.
- Sound requires a user gesture on the deployed site exactly as it does locally.
- Nothing needs to be installed to deploy; the whole site is one HTML file plus
  its inline CSS/JS.
