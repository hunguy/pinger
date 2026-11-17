# Minimalist Clock Pinger Implementation Plan

> Goal: add a scheduler-driven sound pinger to the existing clock widget UI in `stitch_dynamic_minimalist_clock_widget/code.html`, while preserving the visual design and clock-hand look/feel.

## Locked Product Decisions

- Start time is a local time-of-day (`HH:MM`) and runs at the next occurrence:
  - today if `start + delay` is still in the future,
  - today, immediately, if that start has passed but the window (`start + delay + duration`) is still open — the run ends at the scheduled end,
  - otherwise tomorrow (the window already closed).
- Delay is added to that start time: `0m`, `5m`, `10m`, `15m`.
- Duration options: `1h`, `2h`, `3h`, `4h`.
- Interval options: `5s`, `5m`, `10m`, `15m`, `30m`, `1h`.
- Sound options are built-in generated tones (no uploaded files, no external assets).
- Clock behavior:
  - Pings are fixed to `start + delay + n × interval`. Starting after that grid has begun joins it: the next ping is the next boundary and the countdown shows the time left to it.
- Menu settings persist in `localStorage` across reloads; the active finish and session state do not.
- The run opens with a ping at start + delay, then pings on every interval boundary.
  - During a run, hands count up from `0h0m0s`.
  - When elapsed interval reaches the selected interval, the display resets to `0h0m0s` and immediately starts the next cycle.
  - The reset is animated: hands sweep clockwise back to zero over ~600ms rather than jumping.
  - User can pause from the config menu.
- Config changes apply live: interval/duration/sound affect the session in progress; start time and delay reshape a session that has not started yet.
- Dial geometry is adjustable from the menu, all live while dragging:
  - `Radius` moves the tick/marker/numeral ring in or out; hands, hub and glyph sizes stay unchanged,
  - `Zoom` scales the whole dial (ring, hands, hub),
  - x/y offset moves the dial inside the card.
- One pill only (bottom left): it counts down to the next ping, and shows the theme name and index for 5s after a style dot is clicked. The separate top-left time pill is retired. The countdown uses the theme's muted text colour (no bold).
- Hour and minute hands are thin (about half the original weight) with a proportionally smaller hub; Porcelain uses off-white hands.
- The config menu takes its colours from the active finish, so it stays legible on the light Porcelain theme.
- The menu closes with a ✕ in its footer or a tap outside it, and reopens from a ☰ button in the top right corner. On phone widths (≤480px) it is a single-column sheet that takes the bottom half and scrolls inside itself, so the clock stays visible above it; it starts closed.

## Scope

- In scope: update `stitch_dynamic_minimalist_clock_widget/code.html`.
- Out of scope:
  - creating a build/test framework,
  - adding external libraries,
  - changing the base widget design language.

## Task Checklist

### Task 1 - Add Config Menu UI (same page, same design language)

- [ ] Replace/extend the existing `.controls-hud` so it contains:
  - [ ] Start time input (`type="time"`).
  - [ ] Delay select with exact options: `0m`, `5m`, `10m`, `15m`.
  - [ ] Duration select with exact options: `1h`, `2h`, `3h`, `4h`.
  - [ ] Sound select with options: `Beep`, `Chime`, `Bell`.
  - [ ] Interval select with exact options: `5s`, `5m`, `10m`, `15m`, `30m`, `1h`.
  - [ ] Radius range slider (ring radius; other elements keep their size), live on drag.
  - [ ] Zoom range slider (whole-dial scale), live on drag.
  - [ ] X offset and Y offset range sliders (dial position), live on drag.
  - [ ] `Start` button.
  - [ ] `Pause` button (toggle label to `Resume` when paused).
- [ ] Add a small status label in the menu for runtime state:
  - [ ] `Idle`
  - [ ] `Scheduled (starts at HH:MM[:SS])`
  - [ ] `Running`
  - [ ] `Paused`
  - [ ] `Completed`
- [ ] Remove/retire demo-only control behavior (`NEXT FINISH`) from UI.

### Task 2 - Add Menu Styling Without Breaking Existing Widget Look

- [ ] Add CSS for new menu rows/labels/selects/buttons using the existing visual style:
  - [ ] translucent glass background,
  - [ ] current font family (`Geist`/`Geist Mono`),
  - [ ] existing corner radii and subtle borders.
- [ ] Keep the clock widget shell and SVG styling unchanged; the bottom-left pill carries the countdown (see Locked Product Decisions).
- [ ] Ensure menu remains usable on smaller windows after stage scaling.

### Task 3 - Introduce Runtime State + Time Utilities

- [ ] Add a single runtime state object (example keys):
  - [ ] `status` (`idle|scheduled|running|paused|completed`)
  - [ ] `scheduledStartMs`
  - [ ] `runEndMs`
  - [ ] `activeElapsedMs`
  - [ ] `lastFrameMs`
  - [ ] `lastIntervalIndexPlayed`
  - [ ] `config` (selected form values in normalized seconds)
- [ ] Add parsing helpers:
  - [ ] UI value -> seconds for delay/interval/duration.
- [ ] Add scheduling helper:
  - [ ] compute next local occurrence of `HH:MM`,
  - [ ] add selected delay minutes,
  - [ ] return absolute epoch ms.
- [ ] Add one reset helper to put display/runtime back to zeroed state.

### Task 4 - Replace Demo Render Logic With Interval Count-Up Clock

- [ ] Keep existing `requestAnimationFrame` loop, but switch from demo timeline logic to scheduler logic.
- [ ] In each frame:
  - [ ] if `scheduled`: wait until `Date.now() >= scheduledStartMs`, then enter `running`.
  - [ ] if `running`: accumulate active elapsed ms based on frame delta.
  - [ ] if `paused`: do not advance active elapsed time.
  - [ ] if duration exceeded: transition to `completed` and stop advancing.
- [ ] For hand movement during running:
  - [ ] compute `elapsedSec = activeElapsedMs / 1000`.
  - [ ] compute `intervalSec` from selected interval.
  - [ ] compute `elapsedInInterval = elapsedSec % intervalSec`.
  - [ ] map elapsed-in-interval to clock-style angles:
    - [ ] second hand from seconds component,
    - [ ] minute hand from minutes component,
    - [ ] hour hand from hour component (12-hour rotation basis).
- [ ] At interval boundary:
  - [ ] ensure visual resets to `0h0m0s`,
  - [ ] animate the hands clockwise back to zero (~600ms, eased),
  - [ ] continue immediately into next interval cycle.
- [ ] Keep the same hand elements/groups (`hour-group`, `min-group`, `sec-group`) for transforms.

### Task 5 - Implement Built-In WebAudio Sounds

- [ ] Add lazy audio engine init on first user interaction (`Start`/`Resume`).
- [ ] Implement tone generators:
  - [ ] `Beep` (single short tone),
  - [ ] `Chime` (2-note rising pattern),
  - [ ] `Bell` (longer decaying tone).
- [ ] Add a `playSelectedSound(soundName)` dispatcher.
- [ ] Trigger sound exactly once per interval completion using interval index change detection.
- [ ] Never trigger interval sound while paused or before scheduled start.

### Task 6 - Wire Controls and State Transitions

- [ ] `Start` button:
  - [ ] read current menu values,
  - [ ] validate all required selections,
  - [ ] compute scheduled start (`startTime + delay`),
  - [ ] set duration end target,
  - [ ] reset active elapsed and boundary trackers,
  - [ ] set status to `scheduled`,
  - [ ] render clock at zero immediately.
- [ ] `Pause` button:
  - [ ] when `running`, transition to `paused`,
  - [ ] when `paused`, resume `running` without time jump,
  - [ ] update button label (`Pause`/`Resume`).
- [ ] If `Start` is clicked while already running/scheduled/paused:
  - [ ] restart from scratch using new form values.
- [ ] Changing a control mid-session applies immediately, no restart:
  - [ ] while scheduled, recompute the window and start at once if it is now open,
  - [ ] while running, interval changes re-anchor the ping counter, duration changes re-set the end time, sound changes affect the next ping.
- [ ] Radius / zoom / x / y sliders apply on every `input` event.

### Task 7 - Keep Visual Baseline Stable

- [ ] Keep exact widget structure and primary styling intact.
- [ ] Keep `updateStageScale()` and responsive stage behavior unchanged.
- [ ] Keep decorative elements unless they conflict with the new menu behavior.
- [ ] Ensure no accidental regressions in SVG rendering (hands, hub, ticks, pills).

## Acceptance Criteria (Must All Pass)

- [ ] User can configure start time, delay, duration, sound, and interval from menu.
- [ ] On `Start`, session schedules correctly for next local occurrence + delay.
- [ ] During active run, hands move continuously as a clock counting up from zero.
- [ ] At each selected interval boundary, clock resets to zero and next cycle begins.
- [ ] Selected sound plays once per interval boundary.
- [ ] `Pause` freezes progression; `Resume` continues from same elapsed point.
- [ ] Session stops at selected duration and no further sounds are played.
- [ ] Changing interval, duration or sound mid-run takes effect without restarting the session.
- [ ] Radius, zoom and x/y offset sliders reshape and move the dial while dragging.
- [ ] Existing widget appearance remains faithful to original design.

## Manual Verification Checklist

### Scheduling
- [ ] Set start time 2 minutes in future + `5m` delay -> status shows scheduled future start.
- [ ] Set start time 2 minutes in the past, duration `1h` -> starts immediately, ends at start + delay + duration.
- [ ] Set start time and duration so that the window has already closed -> schedules for the next day (plus delay).

### Interval Looping
- [ ] Interval `5s`: verify reset at each 5-second boundary.
- [ ] Interval `5m`: verify reset at each 5-minute boundary.
- [ ] Interval `30m` and `1h`: verify long-cycle behavior remains correct.

### Duration Stop
- [ ] Duration `1h`: verify run stops exactly at duration threshold.
- [ ] Verify no additional sound after completion.

### Pause/Resume
- [ ] Pause during running: hands stop moving.
- [ ] Resume: hands continue from paused position, no sudden jump.
- [ ] Pause near interval boundary: no duplicate sound triggers after resume.

### Sound Options
- [ ] `Beep` plays expected short tone at boundary.
- [ ] `Chime` plays two-note pattern at boundary.
- [ ] `Bell` plays longer bell-like tone at boundary.

## Implementation Notes for Claude

- Preserve current file as a single-page implementation (no dependency additions).
- Prefer minimal invasive edits:
  - keep existing SVG/DOM IDs for hand transforms,
  - replace timeline/theme-cycle runtime logic where needed,
  - keep CSS tokens and visual baseline.
- Use clear constants for time units (`MINUTE_MS`, `HOUR_MS`) and option maps.
- Guard against edge cases:
  - rapid button clicking,
  - `AudioContext` suspended state,
  - frame delta spikes (tab backgrounding).
