//! Frame pacing: the title sets a frame interval and waits for each frame
//! to begin. Ours is a clock started by the first interval set, ticking
//! once per interval; the token is the frame number. Each event kind
//! (origin, vblank, flip) happens once per tick, so two waits for the same
//! kind never end on the same tick: the title polls the origin
//! with "token on time-out" (starting its next frame at once) and is paced
//! by a blocking wait for the flip before each present.
//!
//! shortcut: event offsets are ignored (every event is at the tick); tie
//! the clock to presentation if a title paces by them.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::object::{HRESULT, S_FALSE, S_OK, This};

/// What a wait returns when its time is up first.
const TIMEOUT: HRESULT = S_FALSE;
/// The frame-origin event: the one that starts frames and makes tokens.
const ORIGIN: u32 = 0;
/// Make the frame's token even if the wait times out (the title starts the
/// frame early).
const TOKEN_ON_TIMEOUT: u32 = 2;
const SIXTIETH: Duration = Duration::from_micros(16_667);

struct Clock {
    start: Instant,
    /// The tick number at `start` (ticks go on across interval changes).
    first: u64,
}

/// A live F10 cap and the commit window that protects it.
#[derive(Clone, Copy)]
struct Live {
    interval: Duration,
    /// The last frame of the window.
    until: u64,
    /// The interval before the change: the stale value the title may still
    /// ask for in the window. `None` when no clock ran yet.
    stale: Option<Duration>,
}

struct Timer {
    interval: Duration,
    clock: Clock,
}

#[derive(Default)]
struct FrameClock {
    timer: Option<Timer>,
    configured_fps: Option<u32>,
    live: Option<Live>,
}

static CLOCK: Mutex<FrameClock> = Mutex::new(FrameClock {
    timer: None,
    configured_fps: None,
    live: None,
});
static FRAME: AtomicU64 = AtomicU64::new(0);

/// The interval of a cap of `fps` frames a second (> 0), rounded to the
/// nearest microsecond: 8_333 at 120.
fn interval_of(fps: u32) -> Duration {
    Duration::from_micros((1_000_000u64 + u64::from(fps) / 2) / u64::from(fps))
}

fn clock() -> std::sync::MutexGuard<'static, FrameClock> {
    CLOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Remember the effective `frame_rate` setting at boot without starting the
/// title's clock.
pub fn configure_fps(fps: Option<u32>) {
    clock().configured_fps = fps.filter(|&f| f > 0);
}

/// Apply a live F10 `frame_rate` cap immediately, including the title's commit
/// window so stale 60 Hz commits do not revert it.
pub fn apply_live_fps(fps: Option<u32>) {
    clock().apply(fps.filter(|&f| f > 0), None, current());
}

/// Returning `frame_rate` to `default` keeps the brief commit window while
/// clearing any configured override.
pub fn restore_title_fps(fps: Option<u32>) {
    clock().apply(None, fps.filter(|&f| f > 0), current());
}

impl FrameClock {
    fn restart(&mut self, interval: Duration) {
        // A new interval starts from now, after the last tick handed out.
        let first = LAST
            .iter()
            .map(|t| t.load(Ordering::Relaxed))
            .max()
            .unwrap_or(0);
        self.timer = Some(Timer {
            interval,
            clock: Clock {
                start: Instant::now(),
                first,
            },
        });
    }

    fn apply(&mut self, configured: Option<u32>, title: Option<u32>, frame: u64) {
        self.configured_fps = configured;
        let Some(fps) = configured.or(title).filter(|&f| f > 0) else {
            self.live = None;
            return;
        };
        let interval = interval_of(fps);
        let stale = self.timer.as_ref().map(|t| t.interval);
        self.live = Some(Live {
            interval,
            until: frame.saturating_add(4),
            stale,
        });
        self.restart(interval);
        tracing::info!(fps, ?interval, "frame interval: applied live frame_rate setting");
    }

    fn apply_title_interval(&mut self, asked_us: u32, frame: u64) -> Duration {
        let interval = self.effective_interval_us(asked_us, frame);
        if self.timer.as_ref().is_none_or(|t| t.interval != interval) {
            self.restart(interval);
        }
        interval
    }

    fn effective_interval_us(&self, asked_us: u32, frame: u64) -> Duration {
        if let Some(live) = self.live
            && frame <= live.until
        {
            let asked = Duration::from_micros(u64::from(asked_us));
            let own = live.interval < SIXTIETH
                && asked > live.interval
                && asked_us != 16_667
                && live.stale.is_some_and(|old| old != asked);
            if !own {
                return live.interval;
            }
        }
        // The console mode list reports 60 Hz, so the title asks for 16_667 us
        // even when frame_rate is configured to 40 or above 60 (e.g. 120).
        // Honor the configured cap while letting explicit 30 FPS cutscenes pass.
        match (asked_us, self.configured_fps) {
            (16_667, Some(40)) => Duration::from_micros(25_000),
            (16_667, Some(fps)) if fps > 60 => interval_of(fps),
            (0, _) => SIXTIETH,
            (us, _) => Duration::from_micros(u64::from(us)),
        }
    }
}

/// Device method: a frame every `length` microseconds. The period is how
/// many intervals a frame may take to reach the display (pipeline depth),
/// not part of the rate.
pub(crate) extern "system" fn set_interval(
    _: This,
    _output: This,
    length: u32,
    _period: u32,
    _flags: u32,
) -> HRESULT {
    let interval = clock().apply_title_interval(length, current());
    tracing::info!(?interval, asked_us = length, "frame interval: asked by the title");
    S_OK
}

/// The clock's interval now (a sixtieth before the title set one).
fn clock_interval() -> Duration {
    clock().timer.as_ref().map_or(SIXTIETH, |t| t.interval)
}

/// Device method: events are scheduled at every tick.
pub(crate) extern "system" fn schedule(
    _: This,
    _kind: u32,
    _offset: u32,
    _list: *const u8,
    _flags: u32,
) -> HRESULT {
    S_OK
}

/// Frames begun so far (frame waits that ended).
pub fn current() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

/// Per event kind (origin, vblank, flip and later kinds): the last tick a
/// wait for it ended on.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn last(kind: u32) -> &'static AtomicU64 {
    &LAST[(kind as usize).min(LAST.len() - 1)]
}

/// The next tick after now and after the last one a wait for `kind` ended
/// on (an event happens once per tick: a wait woken a little early must not
/// let the next one end on the same tick), and how long until it.
fn next_tick(kind: u32) -> (u64, Duration) {
    let mut clock = clock();
    let t = clock.timer.get_or_insert_with(|| Timer {
        interval: SIXTIETH,
        clock: Clock {
            start: Instant::now(),
            first: 0,
        },
    });
    let elapsed = t.clock.start.elapsed().as_nanos();
    let interval = t.interval.as_nanos().max(1);
    let tick = (t.clock.first + (elapsed / interval + 1) as u64)
        .max(last(kind).load(Ordering::Relaxed) + 1);
    let at = u128::from(tick - t.clock.first) * interval;
    (
        tick,
        Duration::from_nanos(at.saturating_sub(elapsed) as u64),
    )
}

/// Device method: blocks until the next tick (or the time-out); an origin
/// wait then hands out the new frame's token. Other events keep the token
/// the title passes. Ticks are absolute (start plus whole intervals), so
/// lateness never accumulates.
pub(crate) extern "system" fn wait(
    _: This,
    kind: u32,
    timeout_ms: u32,
    _list: *const u8,
    flags: u32,
    token: *mut u64,
) -> HRESULT {
    larp_tracy::title_thread_name("title: waits for frame events");
    let _zones = crate::submitzones::enter(crate::submitzones::Place::FrameWait);
    let origin = kind == ORIGIN;
    let (mut tick, mut wait) = next_tick(kind);
    let limit = Duration::from_millis(u64::from(timeout_ms));
    // A poll: its time is up before the clock's next tick can come.
    let _timed = crate::framewaits::call(if limit < clock_interval() {
        crate::framewaits::Call::EventPoll
    } else {
        crate::framewaits::Call::EventWait
    });
    // A blocking wait for an event that has happened since the last wait
    // for it ended (a frame took longer than a tick) ends at once, on the
    // tick that passed: sleeping on to the next one cost 17 ms of every
    // 730 ms frame (one run: "2.0 frame waits sleeping 16.8 ms"). Polls (a
    // time-out shorter than a tick) answer as before.
    if limit >= wait
        && tick > last(kind).load(Ordering::Relaxed) + 1
    {
        tick -= 1;
        wait = Duration::ZERO;
    }
    crate::framewaits::slept(wait.min(limit).as_micros() as u64);
    let hr = if wait > limit {
        sleep_until(Instant::now() + limit);
        TIMEOUT
    } else {
        sleep_until(Instant::now() + wait);
        last(kind).fetch_max(tick, Ordering::Relaxed);
        S_OK
    };
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::PaceWaits, 1);
        add(C::PaceUs, wait.min(limit).as_micros() as u64);
    }
    // A frame begun on a time-out takes no tick: its flip still does.
    if origin && (hr == S_OK || flags & TOKEN_ON_TIMEOUT != 0) {
        // Tokens count frames (consecutive), not ticks.
        let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
        // The title's frame as it begins one: the origin event's new token.
        larp_tracy::frame_mark_named!("title frame (origin event)");
        crate::host::tick();
        crate::stall::start();
        crate::reflex::submit_begin();
        if !token.is_null() {
            // SAFETY: checked non-null; the title passes its token.
            unsafe { token.write(frame) };
        }
    }
    #[cfg(feature = "diagnostics")]
    tracing::trace!(
        kind,
        timeout_ms,
        flags,
        hr,
        tick,
        wait_us = wait.as_micros() as u64,
        frame = current(),
        "frame wait: returned"
    );
    hr
}

/// Device method: no statistics are kept, so none are returned.
pub(crate) extern "system" fn statistics(
    _: This,
    _token: u64,
    _kinds: u32,
    count: *mut u32,
    _out: *mut u8,
) -> HRESULT {
    if !count.is_null() {
        // SAFETY: checked non-null.
        unsafe { count.write(0) };
    }
    S_OK
}

/// Sleeps for the coarse part of `deadline - now` and spins the final
/// ~1.5 ms so 8.333 ms (120 FPS) intervals do not oversleep on Windows.
fn sleep_until(deadline: Instant) {
    const SPIN: Duration = Duration::from_micros(1_500);
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return;
    }
    if remaining > SPIN {
        std::thread::sleep(remaining - SPIN);
    }
    while Instant::now() < deadline {
        std::hint::spin_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_above_60_overrides_60hz_title_requests_but_keeps_30fps_cutscenes() {
        let tick = Duration::from_micros(8_333);
        let clock = FrameClock {
            configured_fps: Some(120),
            ..Default::default()
        };
        assert_eq!(clock.effective_interval_us(16_667, 0), tick);
        assert_eq!(clock.effective_interval_us(8_333, 0), tick);
        assert_eq!(
            clock.effective_interval_us(33_333, 0),
            Duration::from_micros(33_333)
        );
        assert_eq!(clock.effective_interval_us(0, 0), SIXTIETH);

        let mut clock = FrameClock::default();
        clock.apply_title_interval(16_667, 90);
        clock.apply(Some(120), None, 100);
        assert_eq!(clock.timer.as_ref().unwrap().interval, tick);
        // Inside and after the 4-frame commit window a 60 Hz request stays 120.
        assert_eq!(clock.apply_title_interval(16_667, 104), tick);
        assert_eq!(clock.apply_title_interval(16_667, 200), tick);
        // An explicit 30 FPS cutscene inside the window still applies.
        assert_eq!(
            clock.apply_title_interval(33_333, 102),
            Duration::from_micros(33_333)
        );
        // Returning to 60 or default clears the override after the window.
        clock.apply(Some(60), None, 201);
        assert_eq!(clock.effective_interval_us(16_667, 300), SIXTIETH);
        clock.apply(None, Some(60), 301);
        assert_eq!(clock.effective_interval_us(16_667, 400), SIXTIETH);
    }

    #[test]
    fn configured_40_overrides_60hz_requests() {
        let clock = FrameClock {
            configured_fps: Some(40),
            ..Default::default()
        };
        assert_eq!(
            clock.effective_interval_us(16_667, 0),
            Duration::from_micros(25_000)
        );
        assert_eq!(
            clock.effective_interval_us(33_333, 0),
            Duration::from_micros(33_333)
        );
    }

    #[test]
    fn unset_fps_preserves_title_intervals_verbatim() {
        let clock = FrameClock::default();
        assert_eq!(clock.effective_interval_us(16_667, 0), SIXTIETH);
        assert_eq!(
            clock.effective_interval_us(33_333, 0),
            Duration::from_micros(33_333)
        );
    }
}
