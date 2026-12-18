use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDate, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::audio::AudioPlayer;

pub const STATE_EVENT: &str = "scheduler:state";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PingerConfig {
    pub start_time: String,
    pub delay_sec: i64,
    pub duration_sec: i64,
    pub interval_sec: i64,
    pub sound: String,
}

impl Default for PingerConfig {
    fn default() -> Self {
        Self {
            start_time: "09:00".to_string(),
            delay_sec: 300,
            duration_sec: 3600,
            interval_sec: 300,
            sound: "Beep".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Idle,
    Scheduled,
    Running,
    Paused,
    Completed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateSnapshot {
    pub status: Status,
    pub scheduled_start_ms: i64,
    pub run_end_ms: i64,
    pub run_limit_ms: i64,
    pub active_elapsed_ms: i64,
    pub last_interval_index_played: i64,
    pub server_now_ms: i64,
    pub config: PingerConfig,
}

pub struct SchedulerInner {
    pub status: Status,
    pub scheduled_start_ms: i64,
    pub run_end_ms: i64,
    pub run_limit_ms: i64,
    pub active_elapsed_ms: i64,
    pub elapsed_anchor: Option<Instant>,
    pub last_interval_index_played: i64,
    pub config: PingerConfig,
    pub shutdown: bool,
}

impl Default for SchedulerInner {
    fn default() -> Self {
        Self {
            status: Status::Idle,
            scheduled_start_ms: 0,
            run_end_ms: 0,
            run_limit_ms: 0,
            active_elapsed_ms: 0,
            elapsed_anchor: None,
            last_interval_index_played: 0,
            config: PingerConfig::default(),
            shutdown: false,
        }
    }
}

pub fn now_epoch_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn local_datetime_ms(date: NaiveDate, time: NaiveTime) -> Option<i64> {
    let naive = date.and_time(time);
    Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| Local.from_local_datetime(&naive).latest())
        .map(|dt| dt.timestamp_millis())
}

pub fn parse_hhmm(hhmm: &str) -> Option<(u32, u32)> {
    let (h_str, m_str) = hhmm.split_once(':')?;
    let h: u32 = h_str.parse().ok()?;
    let m: u32 = m_str.parse().ok()?;
    if h < 24 && m < 60 {
        Some((h, m))
    } else {
        None
    }
}

/// Computes the next local occurrence window [start + delay, start + delay + duration).
/// Matches computeWindow() in dist/index.html.
pub fn compute_window_at(
    hhmm: &str,
    delay_sec: i64,
    duration_sec: i64,
    now_ms: i64,
    today: NaiveDate,
) -> Option<(i64, i64)> {
    let (h, m) = parse_hhmm(hhmm)?;
    let time = NaiveTime::from_hms_opt(h, m, 0)?;

    let mut start_ms = local_datetime_ms(today, time)? + delay_sec * 1000;
    if now_ms >= start_ms + duration_sec * 1000 {
        let tomorrow = today.succ_opt()?;
        start_ms = local_datetime_ms(tomorrow, time)? + delay_sec * 1000;
    }
    Some((start_ms, start_ms + duration_sec * 1000))
}

pub fn compute_window(
    hhmm: &str,
    delay_sec: i64,
    duration_sec: i64,
    now_ms: i64,
) -> Option<(i64, i64)> {
    let today = Local
        .timestamp_millis_opt(now_ms)
        .single()
        .unwrap_or_else(Local::now)
        .date_naive();
    compute_window_at(hhmm, delay_sec, duration_sec, now_ms, today)
}

impl SchedulerInner {
    pub fn snapshot(&self, now_epoch_ms: i64, mono_now: Instant) -> StateSnapshot {
        let active_elapsed_ms = if self.status == Status::Running {
            self.elapsed_anchor
                .map(|a| mono_now.saturating_duration_since(a).as_millis() as i64)
                .unwrap_or(self.active_elapsed_ms)
                .min(self.run_limit_ms)
        } else {
            self.active_elapsed_ms
        };

        StateSnapshot {
            status: self.status,
            scheduled_start_ms: self.scheduled_start_ms,
            run_end_ms: self.run_end_ms,
            run_limit_ms: self.run_limit_ms,
            active_elapsed_ms,
            last_interval_index_played: self.last_interval_index_played,
            server_now_ms: now_epoch_ms,
            config: self.config.clone(),
        }
    }

    fn begin_running(&mut self, limit_ms: i64, now_epoch_ms: i64, mono_now: Instant) {
        self.run_limit_ms = limit_ms;
        let interval_ms = self.config.interval_sec.max(1) * 1000;
        let into_run_ms = (now_epoch_ms - self.scheduled_start_ms).max(0);
        self.active_elapsed_ms = into_run_ms;
        self.elapsed_anchor =
            mono_now.checked_sub(Duration::from_millis(into_run_ms as u64));
        if self.elapsed_anchor.is_none() {
            // Fallback if system uptime < into_run_ms (impossible in practice except tests)
            self.elapsed_anchor = Some(mono_now);
        }
        let cycle = into_run_ms / interval_ms;
        self.last_interval_index_played = if into_run_ms % interval_ms < 1000 {
            cycle - 1
        } else {
            cycle
        };
        self.status = Status::Running;
    }

    pub fn start_session(
        &mut self,
        config: PingerConfig,
        now_epoch_ms: i64,
        mono_now: Instant,
    ) -> Option<String> {
        let win = compute_window(
            &config.start_time,
            config.delay_sec,
            config.duration_sec,
            now_epoch_ms,
        )?;

        self.config = config;
        self.scheduled_start_ms = win.0;
        self.run_end_ms = win.1;
        self.active_elapsed_ms = 0;
        self.last_interval_index_played = 0;

        if now_epoch_ms >= win.0 {
            self.begin_running(win.1 - win.0, now_epoch_ms, mono_now);
            let (_, sound, _) = self.evaluate_tick(now_epoch_ms, mono_now);
            sound
        } else {
            self.run_limit_ms = self.config.duration_sec * 1000;
            self.elapsed_anchor = None;
            self.status = Status::Scheduled;
            None
        }
    }

    pub fn toggle_pause(&mut self, mono_now: Instant) -> bool {
        match self.status {
            Status::Running => {
                if let Some(anchor) = self.elapsed_anchor {
                    self.active_elapsed_ms =
                        mono_now.saturating_duration_since(anchor).as_millis() as i64;
                }
                self.elapsed_anchor = None;
                self.status = Status::Paused;
                true
            }
            Status::Paused => {
                self.elapsed_anchor = mono_now
                    .checked_sub(Duration::from_millis(self.active_elapsed_ms.max(0) as u64))
                    .or(Some(mono_now));
                self.status = Status::Running;
                true
            }
            _ => false,
        }
    }

    pub fn update_config(
        &mut self,
        source: Option<&str>,
        config: PingerConfig,
        now_epoch_ms: i64,
        mono_now: Instant,
    ) -> Option<String> {
        self.config = config;
        let mut sound = None;

        if self.status == Status::Scheduled {
            if let Some(win) = compute_window(
                &self.config.start_time,
                self.config.delay_sec,
                self.config.duration_sec,
                now_epoch_ms,
            ) {
                self.scheduled_start_ms = win.0;
                self.run_end_ms = win.1;
                self.run_limit_ms = self.config.duration_sec * 1000;
                if now_epoch_ms >= win.0 {
                    self.begin_running(win.1 - win.0, now_epoch_ms, mono_now);
                    let (_, s, _) = self.evaluate_tick(now_epoch_ms, mono_now);
                    sound = s;
                }
            }
        } else if self.status == Status::Running || self.status == Status::Paused {
            if self.status == Status::Running {
                if let Some(anchor) = self.elapsed_anchor {
                    self.active_elapsed_ms =
                        mono_now.saturating_duration_since(anchor).as_millis() as i64;
                }
            }
            if source == Some("f-duration") {
                self.run_limit_ms = self.config.duration_sec * 1000;
            }
            if source == Some("f-interval") {
                let interval_sec = self.config.interval_sec.max(1) as f64;
                self.last_interval_index_played =
                    (self.active_elapsed_ms as f64 / 1000.0 / interval_sec).floor() as i64;
            }
            if self.status == Status::Running {
                let (_, s, _) = self.evaluate_tick(now_epoch_ms, mono_now);
                sound = s;
            }
        }

        sound
    }

    /// Evaluates scheduler progression and returns:
    /// (state_changed_for_emit, optional_sound_to_play, optional_next_wakeup_timeout)
    pub fn evaluate_tick(
        &mut self,
        now_epoch_ms: i64,
        mono_now: Instant,
    ) -> (bool, Option<String>, Option<Duration>) {
        let mut changed = false;
        let mut sound_to_play = None;

        if self.status == Status::Scheduled {
            if now_epoch_ms >= self.scheduled_start_ms {
                self.begin_running(self.run_limit_ms, now_epoch_ms, mono_now);
                changed = true;
            } else {
                let remaining = (self.scheduled_start_ms - now_epoch_ms).max(1) as u64;
                return (false, None, Some(Duration::from_millis(remaining.min(1000))));
            }
        }

        if self.status == Status::Running {
            let anchor = self.elapsed_anchor.unwrap_or(mono_now);
            self.active_elapsed_ms = mono_now.saturating_duration_since(anchor).as_millis() as i64;

            if self.active_elapsed_ms >= self.run_limit_ms {
                self.active_elapsed_ms = self.run_limit_ms;
                self.status = Status::Completed;
                self.elapsed_anchor = None;
                return (true, None, None);
            }

            let interval_sec = self.config.interval_sec.max(1);
            let interval_index =
                (self.active_elapsed_ms as f64 / 1000.0 / interval_sec as f64).floor() as i64;
            if interval_index > self.last_interval_index_played {
                self.last_interval_index_played = interval_index;
                sound_to_play = Some(self.config.sound.clone());
                changed = true;
            }

            let next_ping_ms = (self.last_interval_index_played + 1) * interval_sec * 1000;
            let next_event_ms = next_ping_ms.min(self.run_limit_ms);
            let wait_ms = (next_event_ms - self.active_elapsed_ms).max(1) as u64;
            return (changed, sound_to_play, Some(Duration::from_millis(wait_ms)));
        }

        (changed, sound_to_play, None)
    }
}

#[derive(Clone)]
pub struct SchedulerHandle {
    state: Arc<(Mutex<SchedulerInner>, Condvar)>,
    audio: AudioPlayer,
}

impl SchedulerHandle {
    pub fn spawn(app: AppHandle) -> Self {
        let state = Arc::new((Mutex::new(SchedulerInner::default()), Condvar::new()));
        let audio = AudioPlayer::spawn();

        let state_bg = Arc::clone(&state);
        let audio_bg = audio.clone();
        thread::Builder::new()
            .name("pinger-scheduler".into())
            .spawn(move || {
                let (lock, cvar) = &*state_bg;
                let mut guard = lock.lock().expect("scheduler mutex poisoned");
                loop {
                    if guard.shutdown {
                        break;
                    }
                    let now_ms = now_epoch_ms();
                    let mono_now = Instant::now();
                    let (changed, sound, timeout) = guard.evaluate_tick(now_ms, mono_now);
                    let snapshot = if changed || guard.status == Status::Scheduled {
                        Some(guard.snapshot(now_ms, mono_now))
                    } else {
                        None
                    };

                    if let Some(ref s) = sound {
                        audio_bg.play(s);
                    }
                    if let Some(snap) = snapshot {
                        let _ = app.emit(STATE_EVENT, snap);
                    }

                    guard = match timeout {
                        Some(dur) => cvar.wait_timeout(guard, dur).expect("condvar").0,
                        None => cvar.wait(guard).expect("condvar"),
                    };
                }
            })
            .expect("failed to spawn scheduler thread");

        Self { state, audio }
    }

    pub fn snapshot(&self) -> StateSnapshot {
        let (lock, _) = &*self.state;
        let guard = lock.lock().expect("scheduler mutex poisoned");
        guard.snapshot(now_epoch_ms(), Instant::now())
    }

    pub fn start_session(&self, app: &AppHandle, config: PingerConfig) -> StateSnapshot {
        let (lock, cvar) = &*self.state;
        let (sound, snap) = {
            let mut guard = lock.lock().expect("scheduler mutex poisoned");
            let now_ms = now_epoch_ms();
            let mono_now = Instant::now();
            let sound = guard.start_session(config, now_ms, mono_now);
            let snap = guard.snapshot(now_ms, mono_now);
            (sound, snap)
        };
        if let Some(s) = sound {
            self.audio.play(&s);
        }
        cvar.notify_all();
        let _ = app.emit(STATE_EVENT, snap.clone());
        snap
    }

    pub fn toggle_pause(&self, app: &AppHandle) -> StateSnapshot {
        let (lock, cvar) = &*self.state;
        let snap = {
            let mut guard = lock.lock().expect("scheduler mutex poisoned");
            let mono_now = Instant::now();
            guard.toggle_pause(mono_now);
            guard.snapshot(now_epoch_ms(), mono_now)
        };
        cvar.notify_all();
        let _ = app.emit(STATE_EVENT, snap.clone());
        snap
    }

    pub fn update_config(
        &self,
        app: &AppHandle,
        source: Option<String>,
        config: PingerConfig,
    ) -> StateSnapshot {
        let (lock, cvar) = &*self.state;
        let (sound, snap) = {
            let mut guard = lock.lock().expect("scheduler mutex poisoned");
            let now_ms = now_epoch_ms();
            let mono_now = Instant::now();
            let sound = guard.update_config(source.as_deref(), config, now_ms, mono_now);
            let snap = guard.snapshot(now_ms, mono_now);
            (sound, snap)
        };
        if let Some(s) = sound {
            self.audio.play(&s);
        }
        cvar.notify_all();
        let _ = app.emit(STATE_EVENT, snap.clone());
        snap
    }

    pub fn shutdown(&self) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard.shutdown = true;
        }
        cvar.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config(start_time: &str, delay_sec: i64, duration_sec: i64, interval_sec: i64) -> PingerConfig {
        PingerConfig {
            start_time: start_time.to_string(),
            delay_sec,
            duration_sec,
            interval_sec,
            sound: "Beep".to_string(),
        }
    }

    #[test]
    fn window_today_future_and_rollover() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let morning = local_datetime_ms(today, NaiveTime::from_hms_opt(8, 50, 0).unwrap()).unwrap();
        let (start, end) = compute_window_at("09:00", 300, 3600, morning, today).unwrap();
        let expected_start =
            local_datetime_ms(today, NaiveTime::from_hms_opt(9, 5, 0).unwrap()).unwrap();
        assert_eq!(start, expected_start);
        assert_eq!(end, expected_start + 3_600_000);

        // Past window (10:06 > 09:05 + 1h) rolls to tomorrow
        let after = local_datetime_ms(today, NaiveTime::from_hms_opt(10, 6, 0).unwrap()).unwrap();
        let (start2, _) = compute_window_at("09:00", 300, 3600, after, today).unwrap();
        let tomorrow = today.succ_opt().unwrap();
        let expected_tomorrow =
            local_datetime_ms(tomorrow, NaiveTime::from_hms_opt(9, 5, 0).unwrap()).unwrap();
        assert_eq!(start2, expected_tomorrow);
    }

    #[test]
    fn start_mid_window_joins_grid_and_pings_at_boundary() {
        let today = Local::now().date_naive();
        let now_dt = Local::now();
        let base_time = (now_dt - chrono::Duration::seconds(7)).time();
        let hhmm = format!("{:02}:{:02}", base_time.hour(), base_time.minute());
        let now_ms = now_dt.timestamp_millis();

        // Only run test assertion if hh:mm is strictly within window (not near midnight wrap)
        if let Some((start_ms, end_ms)) = compute_window(&hhmm, 0, 3600, now_ms) {
            if now_ms >= start_ms && now_ms < end_ms {
                let mut inner = SchedulerInner::default();
                let mono0 = Instant::now();
                let _ = inner.start_session(test_config(&hhmm, 0, 3600, 5), now_ms, mono0);
                assert_eq!(inner.status, Status::Running);
                let idx_at_start = inner.last_interval_index_played;

                // Advance monotonic clock by 5.1s -> guaranteed to cross next 5s boundary
                let (_, sound, _) = inner.evaluate_tick(now_ms + 5100, mono0 + Duration::from_millis(5100));
                assert_eq!(sound.as_deref(), Some("Beep"));
                assert_eq!(inner.last_interval_index_played, idx_at_start + 1);
            }
        }
        let _ = today;
    }

    #[test]
    fn pause_resume_and_completion() {
        let mut inner = SchedulerInner::default();
        let now_ms = now_epoch_ms();
        let mono0 = Instant::now();
        inner.status = Status::Scheduled;
        inner.scheduled_start_ms = now_ms;
        inner.run_limit_ms = 12_000;
        inner.run_end_ms = now_ms + 12_000;
        inner.config = test_config("00:00", 0, 3600, 5);

        // Transition Scheduled -> Running and play opening ping
        let (changed, sound, _) = inner.evaluate_tick(now_ms, mono0);
        assert!(changed);
        assert_eq!(sound.as_deref(), Some("Beep"));
        assert_eq!(inner.status, Status::Running);

        // Pause at 4s
        assert!(inner.toggle_pause(mono0 + Duration::from_secs(4)));
        assert_eq!(inner.status, Status::Paused);
        assert_eq!(inner.active_elapsed_ms, 4000);

        // Resume 10s later: elapsed must stay at 4s, no jump!
        assert!(inner.toggle_pause(mono0 + Duration::from_secs(14)));
        assert_eq!(inner.status, Status::Running);
        let (_, sound2, _) = inner.evaluate_tick(now_ms + 14_000, mono0 + Duration::from_secs(14));
        assert!(sound2.is_none());

        // Advance 1.1s (5.1s active elapsed) -> boundary 1 ping fires
        let (_, sound3, _) = inner.evaluate_tick(now_ms + 15_100, mono0 + Duration::from_millis(15_100));
        assert_eq!(sound3.as_deref(), Some("Beep"));

        // Advance past 12s active elapsed (4s + 8.5s = 12.5s) -> Completed, no sound
        let (changed_end, sound_end, wait) =
            inner.evaluate_tick(now_ms + 22_500, mono0 + Duration::from_millis(22_500));
        assert!(changed_end);
        assert!(sound_end.is_none());
        assert!(wait.is_none());
        assert_eq!(inner.status, Status::Completed);
    }

    use chrono::Timelike;
}
