//! Scripted gamepad input, `LARP_INPUT_SCRIPT=<path>`: timed steps that
//! press host pad slot 0's buttons, sticks and triggers, for runs nobody
//! plays. Slot 0 is then always connected: the script's state on top of the
//! host pad there (buttons added, a stick or trigger the script sets taking
//! its value), or the script's alone with none there. The steps run in the
//! poll thread, so a reading is made per change of the merged state.
//!
//! One step a line, `#` starts a comment:
//!
//! ```text
//! <when> <what>
//! <when>: <seconds>s since the process started | f<frame> (frames begun)
//! <what>: press <button> [<ms>]   down, held <ms> (150), up
//!         down <button> | up <button>
//!         stick <l|r> <x> <y>     -1 to 1, up positive; held until the
//!                                 next; 0 0 hands it back to the host
//!         trigger <l|r> <v>       0 to 1; 0 hands it back to the host
//! ```
//!
//! Buttons: A, B, X, Y, MENU, VIEW, UP, DOWN, LEFT, RIGHT, LEFT_SHOULDER,
//! RIGHT_SHOULDER, LEFT_STICK, RIGHT_STICK (any case). Each step happens
//! once, at the first poll at or after its moment; steps due at the same
//! poll happen in file order. A bad line refuses the whole script.

use std::fmt;
use std::time::{Duration, Instant};

use super::{
    A, B, DOWN, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER,
    RIGHT_STICK, Source, UP, VIEW, X, Y,
};

const BUTTONS: [(&str, u32); 14] = [
    ("A", A),
    ("B", B),
    ("X", X),
    ("Y", Y),
    ("MENU", MENU),
    ("VIEW", VIEW),
    ("UP", UP),
    ("DOWN", DOWN),
    ("LEFT", LEFT),
    ("RIGHT", RIGHT),
    ("LEFT_SHOULDER", LEFT_SHOULDER),
    ("RIGHT_SHOULDER", RIGHT_SHOULDER),
    ("LEFT_STICK", LEFT_STICK),
    ("RIGHT_STICK", RIGHT_STICK),
];

const PRESS: Duration = Duration::from_millis(150);

/// Steps handed over by a benchmark route (`arm`), taken by the next poll.
static ARMED: std::sync::Mutex<Option<Vec<Step>>> = std::sync::Mutex::new(None);
static IS_ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Set by `disarm`: the next poll lets go of everything the script holds.
static RESET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sticks an autopilot sets (left, right), on top of the host's.
static DRIVE: std::sync::Mutex<Option<[(f32, f32); 2]>> = std::sync::Mutex::new(None);
static IS_DRIVEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The autopilot's sticks from the next pad reading on; `None` hands both
/// sticks back to the host.
pub(super) fn drive(sticks: Option<[(f32, f32); 2]>) {
    *DRIVE.lock().unwrap_or_else(|e| e.into_inner()) = sticks;
    IS_DRIVEN.store(sticks.is_some(), std::sync::atomic::Ordering::Release);
}

fn driven() -> Option<[(f32, f32); 2]> {
    if !IS_DRIVEN.load(std::sync::atomic::Ordering::Acquire) {
        return None;
    }
    *DRIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// `pad` with both sticks replaced by the autopilot's, when it has any.
fn with_drive(mut pad: PadState, sticks: Option<[(f32, f32); 2]>) -> PadState {
    if let Some([(left_x, left_y), (right_x, right_y)]) = sticks {
        (pad.left_x, pad.left_y, pad.right_x, pad.right_y) = (left_x, left_y, right_x, right_y);
    }
    pad
}

/// Ends a route: pending steps are dropped and every button, stick and
/// trigger the script holds is let go, so a finished run leaves no input
/// behind.
pub(super) fn disarm() {
    *ARMED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    IS_ARMED.store(false, std::sync::atomic::Ordering::Release);
    RESET.store(true, std::sync::atomic::Ordering::Release);
}

/// Hands the script engine steps whose seconds count from now, not from the
/// process start. Needs the engine, which `wrap` builds when `LARP_BENCH_RUN`
/// is set.
pub(super) fn arm(steps: Vec<Step>) {
    *ARMED.lock().unwrap_or_else(|e| e.into_inner()) = Some(steps);
    IS_ARMED.store(true, std::sync::atomic::Ordering::Release);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum When {
    Seconds(Duration),
    Frame(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum What {
    Press(u32, Duration),
    Down(u32),
    Up(u32),
    /// Left (0) or right (1), x, y.
    Stick(usize, f32, f32),
    Trigger(usize, f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Step {
    pub(super) when: When,
    pub(super) what: What,
}

fn button_name(bit: u32) -> &'static str {
    BUTTONS.iter().find(|b| b.1 == bit).map_or("?", |b| b.0)
}

fn side_name(side: usize) -> &'static str {
    if side == 0 { "l" } else { "r" }
}

impl fmt::Display for What {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            What::Press(b, held) => write!(f, "press {} {} ms", button_name(b), held.as_millis()),
            What::Down(b) => write!(f, "down {}", button_name(b)),
            What::Up(b) => write!(f, "up {}", button_name(b)),
            What::Stick(s, x, y) => write!(f, "stick {} {x} {y}", side_name(s)),
            What::Trigger(s, v) => write!(f, "trigger {} {v}", side_name(s)),
        }
    }
}

fn when(word: &str) -> Result<When, String> {
    if let Some(frame) = word.strip_prefix('f') {
        frame
            .parse()
            .map(When::Frame)
            .map_err(|_| format!("bad frame `{word}`"))
    } else if let Some(seconds) = word.strip_suffix('s') {
        seconds
            .parse::<f64>()
            .ok()
            .filter(|s| *s >= 0.0)
            .and_then(|s| Duration::try_from_secs_f64(s).ok())
            .map(When::Seconds)
            .ok_or_else(|| format!("bad time `{word}`"))
    } else {
        Err(format!("`{word}` is no time (`<seconds>s` or `f<frame>`)"))
    }
}

fn button(word: &str) -> Result<u32, String> {
    BUTTONS
        .iter()
        .find(|b| b.0.eq_ignore_ascii_case(word))
        .map(|b| b.1)
        .ok_or_else(|| format!("unknown button `{word}`"))
}

fn side(word: &str) -> Result<usize, String> {
    match word {
        "l" | "L" => Ok(0),
        "r" | "R" => Ok(1),
        _ => Err(format!("`{word}` is neither l nor r")),
    }
}

fn level(word: &str, low: f32) -> Result<f32, String> {
    word.parse::<f32>()
        .ok()
        .filter(|v| (low..=1.0).contains(v))
        .ok_or_else(|| format!("`{word}` is not a number from {low} to 1"))
}

fn what(words: &[&str]) -> Result<What, String> {
    Ok(match words {
        ["press", b] => What::Press(button(b)?, PRESS),
        ["press", b, ms] => {
            let ms = ms
                .parse::<u64>()
                .ok()
                .filter(|&ms| ms > 0)
                .ok_or_else(|| format!("`{ms}` is no hold in milliseconds"))?;
            What::Press(button(b)?, Duration::from_millis(ms))
        }
        ["down", b] => What::Down(button(b)?),
        ["up", b] => What::Up(button(b)?),
        ["stick", s, x, y] => What::Stick(side(s)?, level(x, -1.0)?, level(y, -1.0)?),
        ["trigger", s, v] => What::Trigger(side(s)?, level(v, 0.0)?),
        _ => return Err("not a step (press, down, up, stick, trigger)".into()),
    })
}

/// The steps of a script, or the first bad line (from 1) and what is wrong.
pub(super) fn parse(text: &str) -> Result<Vec<Step>, (usize, String)> {
    let mut steps = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default();
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((first, rest)) = words.split_first() else {
            continue;
        };
        let step = when(first).and_then(|when| what(rest).map(|what| Step { when, what }));
        steps.push(step.map_err(|e| (i + 1, e))?);
    }
    Ok(steps)
}

/// The host's input with the script's pad on host slot 0.
struct Scripted {
    host: Box<dyn Source>,
    started: Instant,
    /// Steps still to happen, in file order.
    pending: Vec<Step>,
    buttons: u32,
    /// A press's release: when, and the button.
    releases: Vec<(Instant, u32)>,
    sticks: [Option<(f32, f32)>; 2],
    triggers: [Option<f32>; 2],
}

impl Scripted {
    /// Drops the steps to come and lets go of everything held.
    fn clear(&mut self) {
        self.pending.clear();
        self.buttons = 0;
        self.releases.clear();
        self.sticks = [None; 2];
        self.triggers = [None; 2];
    }

    /// Brings the script up to now: releases first, so a press made in this
    /// poll is seen down by at least one reading.
    fn advance(&mut self) {
        let now = Instant::now();
        if RESET.swap(false, std::sync::atomic::Ordering::Acquire) {
            self.clear();
        }
        if IS_ARMED.swap(false, std::sync::atomic::Ordering::Acquire) {
            if let Some(steps) = ARMED.lock().unwrap_or_else(|e| e.into_inner()).take() {
                self.clear();
                self.started = now;
                self.pending = steps;
            }
        }
        let buttons = &mut self.buttons;
        self.releases.retain(|&(at, bit)| {
            let due = at <= now;
            if due {
                *buttons &= !bit;
            }
            !due
        });
        if self.pending.is_empty() {
            return;
        }
        let elapsed = now.saturating_duration_since(self.started);
        let frame = larp_gpu::frame::current();
        let due = |s: &Step| match s.when {
            When::Seconds(at) => elapsed >= at,
            When::Frame(at) => frame >= at,
        };
        let (due, left): (Vec<Step>, Vec<Step>) =
            std::mem::take(&mut self.pending).into_iter().partition(due);
        self.pending = left;
        for step in due {
            tracing::debug!(
                "input script: frame {frame}, {:.1} s: {}",
                elapsed.as_secs_f64(),
                step.what
            );
            match step.what {
                What::Press(bit, held) => {
                    self.buttons |= bit;
                    self.releases.push((now + held, bit));
                }
                What::Down(bit) => self.buttons |= bit,
                What::Up(bit) => self.buttons &= !bit,
                What::Stick(s, x, y) => self.sticks[s] = (x != 0.0 || y != 0.0).then_some((x, y)),
                What::Trigger(s, v) => self.triggers[s] = (v != 0.0).then_some(v),
            }
        }
    }

    /// The host pad with the script's state on top.
    fn over(&self, pad: PadState) -> PadState {
        let [(left_x, left_y), (right_x, right_y)] = [
            self.sticks[0].unwrap_or((pad.left_x, pad.left_y)),
            self.sticks[1].unwrap_or((pad.right_x, pad.right_y)),
        ];
        with_drive(
            PadState {
                buttons: pad.buttons | self.buttons,
                left_trigger: self.triggers[0].unwrap_or(pad.left_trigger),
                right_trigger: self.triggers[1].unwrap_or(pad.right_trigger),
                left_x,
                left_y,
                right_x,
                right_y,
            },
            driven(),
        )
    }
}

impl Source for Scripted {
    fn pad(&mut self, slot: usize) -> Option<(PadState, u32)> {
        self.host.pad(slot)
    }
    fn pad_is_playstation(&self, slot: usize) -> bool {
        self.host.pad_is_playstation(slot)
    }
    fn apply_script(&mut self, slot_zero: &mut Option<PadState>) -> bool {
        self.advance();
        *slot_zero = Some(self.over(slot_zero.unwrap_or_default()));
        self.buttons & B != 0
    }
    fn keys(&mut self) -> Vec<super::KeyState> {
        self.host.keys()
    }
    fn rumbler(&self) -> super::Rumbler {
        self.host.rumbler()
    }
}

/// When the process was created; the script's seconds count from it.
fn process_start() -> Instant {
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own process and four valid out pointers.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    let now = Instant::now();
    // FILETIME: 100 ns units since 1601, 11,644,473,600 s before 1970.
    let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    let created = Duration::from_nanos(created.saturating_mul(100));
    let since_1601 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        + Duration::from_secs(11_644_473_600);
    let start = since_1601
        .checked_sub(created)
        .filter(|_| ok != 0 && created != Duration::ZERO)
        .and_then(|age| now.checked_sub(age));
    match start {
        Some(start) => start,
        None => {
            tracing::warn!("input script: no process start time; seconds count from now");
            now
        }
    }
}

/// The host's input, with the script `LARP_INPUT_SCRIPT` names played on
/// slot 0; the host's alone when it is unset, unreadable or has a bad line.
pub(super) fn wrap(host: Box<dyn Source>) -> Box<dyn Source> {
    let Some(path) = std::env::var_os("LARP_INPUT_SCRIPT").filter(|p| !p.is_empty()) else {
        if ["LARP_BENCH_RUN", "LARP_BENCH_PATH"].iter().any(|k| std::env::var_os(k).is_some_and(|p| !p.is_empty())) {
            tracing::info!("benchmark: the input engine is ready for a route, pad slot 0 is connected");
            return Box::new(Scripted {
                host,
                started: process_start(),
                pending: Vec::new(),
                buttons: 0,
                releases: Vec::new(),
                sticks: [None; 2],
                triggers: [None; 2],
            });
        }
        return host;
    };
    let path = std::path::PathBuf::from(path);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            tracing::warn!(path = %path.display(), %e, "input script: not read, none is played");
            return host;
        }
    };
    match parse(&text) {
        Ok(steps) => {
            let started = process_start();
            tracing::info!(
                path = %path.display(),
                steps = steps.len(),
                process_age_s = format_args!("{:.1}", started.elapsed().as_secs_f64()),
                "input script: played on pad slot 0, which is connected from now on"
            );
            Box::new(Scripted {
                host,
                started,
                pending: steps,
                buttons: 0,
                releases: Vec::new(),
                sticks: [None; 2],
                triggers: [None; 2],
            })
        }
        Err((line, e)) => {
            tracing::warn!(path = %path.display(), line, "input script: refused, none is played: {e}");
            host
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::gameinput::{A, B, KeyState, Rumbler, X};

    struct NoHost;

    impl Source for NoHost {
        fn pad(&mut self, _slot: usize) -> Option<(PadState, u32)> {
            None
        }
        fn keys(&mut self) -> Vec<KeyState> {
            Vec::new()
        }
        fn rumbler(&self) -> Rumbler {
            Box::new(|_, _| {})
        }
    }

    /// The tests that arm, disarm or drive share statics; they run one at a time.
    static STATICS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn scripted() -> Scripted {
        Scripted {
            host: Box::new(NoHost),
            started: Instant::now(),
            pending: Vec::new(),
            buttons: 0,
            releases: Vec::new(),
            sticks: [None; 2],
            triggers: [None; 2],
        }
    }

    #[test]
    fn a_drive_replaces_both_sticks_and_nothing_else() {
        let pad = PadState { buttons: A, left_trigger: 0.4, left_x: 0.9, left_y: 0.9, right_x: -0.9, right_y: 0.1, ..PadState::default() };
        assert_eq!(with_drive(pad, None), pad);
        let driven = with_drive(pad, Some([(0.0, 1.0), (0.0, 0.0)]));
        assert_eq!((driven.left_x, driven.left_y, driven.right_x, driven.right_y), (0.0, 1.0, 0.0, 0.0));
        assert_eq!((driven.buttons, driven.left_trigger), (A, 0.4));
    }

    #[test]
    fn disarm_releases_everything_the_script_holds() {
        let _serial = STATICS.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = scripted();
        s.pending = vec![Step { when: When::Seconds(Duration::from_secs(60)), what: What::Down(B) }];
        s.buttons = A;
        s.sticks[0] = Some((0.0, 1.0));
        s.triggers[1] = Some(0.8);
        s.releases.push((Instant::now() + Duration::from_secs(5), X));
        disarm();
        s.advance();
        assert!(s.pending.is_empty());
        assert_eq!((s.buttons, s.sticks, s.triggers), (0, [None; 2], [None; 2]));
        assert!(s.releases.is_empty());
    }

    #[test]
    fn arming_a_route_starts_from_a_clean_state() {
        let _serial = STATICS.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = scripted();
        s.buttons = A;
        s.sticks[0] = Some((0.0, 1.0));
        arm(vec![Step { when: When::Seconds(Duration::from_secs(10)), what: What::Down(B) }]);
        s.advance();
        assert_eq!((s.buttons, s.sticks), (0, [None; 2]), "nothing left over from before");
        assert_eq!(s.pending.len(), 1);
    }

    #[test]
    fn armed_steps_count_from_the_arm_moment_not_process_start() {
        let _serial = STATICS.lock().unwrap_or_else(|e| e.into_inner());
        let long_ago = Instant::now().checked_sub(Duration::from_secs(60)).unwrap_or_else(Instant::now);
        let mut scripted = Scripted {
            host: Box::new(NoHost),
            started: long_ago,
            pending: Vec::new(),
            buttons: 0,
            releases: Vec::new(),
            sticks: [None; 2],
            triggers: [None; 2],
        };
        arm(vec![Step { when: When::Seconds(Duration::from_secs(10)), what: What::Down(A) }]);
        scripted.advance();
        assert_eq!(scripted.pending.len(), 1, "ten seconds after the arm moment, not yet due");
        assert_eq!(scripted.buttons, 0);
        assert!(scripted.started.elapsed() < Duration::from_secs(5));
    }
}
