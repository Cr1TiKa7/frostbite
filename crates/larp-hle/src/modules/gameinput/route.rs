//! A benchmark route: the input script's steps with a header that names the
//! route, its start point and the scene's fingerprint (draws per second of
//! the route's first seconds). The header is comment lines, so a route is
//! also a valid `LARP_INPUT_SCRIPT`.
//!
//! ```text
//! # bench name: Capital
//! # bench start: In front of the fountain
//! # bench build: 0123456789ab
//! # bench fingerprint: 4800 4750 4900
//! 0.500s down A
//! 1.250s stick l 0.5 1
//! ```
#![allow(dead_code)] // wired up by the recorder and the player

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::script::{self, Step, What, When};
use super::{KeyState, PadState};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Route {
    pub name: String,
    pub start_point: String,
    pub fingerprint: Vec<u32>,
    pub steps: Vec<Step>,
}

/// The route in a file's text: the header, then one step a line in seconds.
/// A press becomes a down and an up, which is also what the recorder writes.
pub(super) fn format_route(route: &Route, build: &str) -> String {
    let mut steps: Vec<(Duration, What)> = Vec::new();
    for step in &route.steps {
        let When::Seconds(at) = step.when else { continue };
        match step.what {
            What::Press(bit, held) => {
                steps.push((at, What::Down(bit)));
                steps.push((at + held, What::Up(bit)));
            }
            what => steps.push((at, what)),
        }
    }
    steps.sort_by_key(|(at, _)| *at);
    let fingerprint: Vec<String> = route.fingerprint.iter().map(u32::to_string).collect();
    let mut text = format!(
        "# bench name: {}\n# bench start: {}\n# bench build: {build}\n# bench fingerprint: {}\n",
        route.name,
        route.start_point,
        fingerprint.join(" ")
    );
    for (at, what) in steps {
        text += &format!("{:.3}s {what}\n", at.as_secs_f64());
    }
    text
}

/// The route in `text`, or the first bad line (from 1) and what is wrong.
pub(super) fn parse_route(text: &str) -> Result<Route, (usize, String)> {
    let (mut name, mut start_point, mut fingerprint) = (String::new(), String::new(), None);
    let mut steps = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let number = i + 1;
        if let Some(rest) = line.trim().strip_prefix("# bench ") {
            match rest.split_once(':') {
                Some(("name", value)) => name = value.trim().to_owned(),
                Some(("start", value)) => start_point = value.trim().to_owned(),
                Some(("fingerprint", value)) => {
                    let draws: Result<Vec<u32>, _> = value.split_whitespace().map(str::parse).collect();
                    fingerprint = Some(draws.map_err(|_| (number, "the fingerprint is not a list of numbers".to_owned()))?);
                }
                _ => {}
            }
            continue;
        }
        for step in script::parse(line).map_err(|(_, e)| (number, e))? {
            if !matches!(step.when, When::Seconds(_)) {
                return Err((number, "a route counts in seconds (`<seconds>s`), not frames".to_owned()));
            }
            steps.push(step);
        }
    }
    match fingerprint {
        Some(fingerprint) if !fingerprint.is_empty() => Ok(Route { name, start_point, fingerprint, steps }),
        _ => Err((1, "no `# bench fingerprint:` line with draws per second".to_owned())),
    }
}

/// Sticks and triggers are written when they moved at least this far from
/// what was written last.
const MOVE: f32 = 0.02;

/// Turns the pad state the title reads, sampled every poll, into steps.
pub(super) struct Recorder {
    start: Instant,
    /// What the steps so far add up to.
    written: PadState,
    steps: Vec<Step>,
}

impl Recorder {
    pub(super) fn new(start: Instant) -> Self {
        Self { start, written: PadState::default(), steps: Vec::new() }
    }

    pub(super) fn observe(&mut self, pad: &PadState, now: Instant) {
        let when = When::Seconds(now.saturating_duration_since(self.start));
        let mut push = |what| self.steps.push(Step { when, what });
        let changed = pad.buttons ^ self.written.buttons;
        for bit in (0..32).map(|i| 1u32 << i).filter(|bit| changed & bit != 0) {
            push(if pad.buttons & bit != 0 { What::Down(bit) } else { What::Up(bit) });
        }
        let far = |a: f32, b: f32| (a - b).abs() >= MOVE;
        let w = &mut self.written;
        w.buttons = pad.buttons;
        if far(pad.left_x, w.left_x) || far(pad.left_y, w.left_y) {
            (w.left_x, w.left_y) = (pad.left_x, pad.left_y);
            push(What::Stick(0, pad.left_x, pad.left_y));
        }
        if far(pad.right_x, w.right_x) || far(pad.right_y, w.right_y) {
            (w.right_x, w.right_y) = (pad.right_x, pad.right_y);
            push(What::Stick(1, pad.right_x, pad.right_y));
        }
        if far(pad.left_trigger, w.left_trigger) {
            w.left_trigger = pad.left_trigger;
            push(What::Trigger(0, pad.left_trigger));
        }
        if far(pad.right_trigger, w.right_trigger) {
            w.right_trigger = pad.right_trigger;
            push(What::Trigger(1, pad.right_trigger));
        }
    }

    /// The route file's text.
    pub(super) fn finish(self, name: &str, start_point: &str, build: &str, fingerprint: Vec<u32>) -> String {
        let route = Route { name: name.to_owned(), start_point: start_point.to_owned(), fingerprint, steps: self.steps };
        format_route(&route, build)
    }
}

/// F11 starts and stops a recording, or starts a replay. It is taken from
/// the title only while a benchmark variable is set.
const BENCH_KEY: u8 = 0x7A;

/// Where `LARP_BENCH_RECORD` says to write the route; none when unset or
/// when an input script is set too (the recording would contain the script).
fn record_path() -> Option<&'static Path> {
    static PATH: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
        let path = std::env::var_os("LARP_BENCH_RECORD").filter(|p| !p.is_empty())?;
        if std::env::var_os("LARP_INPUT_SCRIPT").is_some_and(|p| !p.is_empty()) {
            tracing::warn!("benchmark: LARP_BENCH_RECORD ignored, LARP_INPUT_SCRIPT is set");
            return None;
        }
        Some(PathBuf::from(path))
    });
    PATH.as_deref()
}

static RECORDING: Mutex<Option<Recorder>> = Mutex::new(None);

fn recording() -> MutexGuard<'static, Option<Recorder>> {
    RECORDING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Every poll, with the pad state the title is about to read.
pub(super) fn observe(pad: &PadState, now: Instant) {
    if record_path().is_none() {
        return;
    }
    if let Some(recorder) = recording().as_mut() {
        recorder.observe(pad, now);
    }
}

/// Takes the benchmark key from the keys the title sees; a press (not the
/// hold) starts or stops the recording.
pub(super) fn bench_key(mut keys: Vec<KeyState>) -> Vec<KeyState> {
    static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if record_path().is_none() {
        return keys;
    }
    let held = keys.iter().any(|k| k.virtual_key == BENCH_KEY);
    if HELD.swap(held, std::sync::atomic::Ordering::Relaxed) != held && held {
        toggle_recording();
    }
    keys.retain(|k| k.virtual_key != BENCH_KEY);
    keys
}

fn toggle_recording() {
    let Some(path) = record_path() else { return };
    let mut slot = recording();
    let Some(recorder) = slot.take() else {
        larp_gpu::benchrun::begin("record");
        *slot = Some(Recorder::new(Instant::now()));
        tracing::info!("benchmark: recording started, press the key again to stop");
        return;
    };
    drop(slot);
    let fingerprint = larp_gpu::benchrun::take_fingerprint(10);
    larp_gpu::benchrun::abort();
    if fingerprint.is_empty() {
        tracing::warn!("benchmark: the recording is shorter than a second, nothing written");
        return;
    }
    let name = path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let text = recorder.finish(&name, "describe the start point here", "unknown", fingerprint);
    match std::fs::write(path, text) {
        Ok(()) => tracing::info!(path = %path.display(), "benchmark: route written"),
        Err(e) => tracing::warn!(path = %path.display(), %e, "benchmark: route not written"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::gameinput::{A, B};

    fn route() -> Route {
        Route {
            name: "Capital".into(),
            start_point: "In front of the fountain".into(),
            fingerprint: vec![4800, 4900],
            steps: vec![
                Step { when: When::Seconds(Duration::from_millis(500)), what: What::Down(A) },
                Step { when: When::Seconds(Duration::from_millis(1250)), what: What::Stick(0, 0.5, 1.0) },
                Step { when: When::Seconds(Duration::from_millis(2000)), what: What::Up(A) },
            ],
        }
    }

    #[test]
    fn a_route_round_trips() {
        let text = format_route(&route(), "0123456789ab");
        assert_eq!(parse_route(&text), Ok(route()));
    }

    #[test]
    fn header_is_comment_lines_the_script_parser_accepts() {
        let text = format_route(&route(), "0123456789ab");
        assert_eq!(script::parse(&text).map(|steps| steps.len()), Ok(3));
    }

    #[test]
    fn a_press_is_written_as_down_and_up() {
        let mut r = route();
        r.steps = vec![Step { when: When::Seconds(Duration::from_secs(1)), what: What::Press(B, Duration::from_millis(150)) }];
        let back = parse_route(&format_route(&r, "x")).unwrap();
        assert_eq!(
            back.steps,
            vec![
                Step { when: When::Seconds(Duration::from_millis(1000)), what: What::Down(B) },
                Step { when: When::Seconds(Duration::from_millis(1150)), what: What::Up(B) },
            ]
        );
    }

    #[test]
    fn missing_fingerprint_is_refused_with_line_one() {
        let err = parse_route("0.500s down A\n").unwrap_err();
        assert_eq!(err.0, 1);
        assert!(err.1.contains("fingerprint"), "{}", err.1);
    }

    #[test]
    fn bad_step_names_its_line() {
        let text = "# bench fingerprint: 4800\n0.5s down A\n1.0s jump\n";
        assert_eq!(parse_route(text).unwrap_err().0, 3);
    }

    #[test]
    fn frame_times_are_refused() {
        let text = "# bench fingerprint: 4800\nf120 press A\n";
        let err = parse_route(text).unwrap_err();
        assert_eq!(err.0, 2);
        assert!(err.1.contains("seconds"), "{}", err.1);
    }

    mod recorder {
        use super::super::*;
        use crate::modules::gameinput::{A, PadState};
        use std::time::Instant;

        fn pad(buttons: u32, left: (f32, f32), triggers: (f32, f32)) -> PadState {
            PadState {
                buttons,
                left_trigger: triggers.0,
                right_trigger: triggers.1,
                left_x: left.0,
                left_y: left.1,
                ..PadState::default()
            }
        }

        fn lines(recorder: Recorder) -> Vec<String> {
            recorder
                .finish("n", "s", "b", vec![1])
                .lines()
                .filter(|l| !l.starts_with('#'))
                .map(str::to_owned)
                .collect()
        }

        #[test]
        fn unchanged_state_writes_nothing() {
            let t0 = Instant::now();
            let mut r = Recorder::new(t0);
            r.observe(&PadState::default(), t0);
            r.observe(&PadState::default(), t0 + Duration::from_secs(1));
            assert!(lines(r).is_empty());
        }

        #[test]
        fn a_button_change_writes_down_and_up_lines_with_seconds() {
            let t0 = Instant::now();
            let mut r = Recorder::new(t0);
            r.observe(&pad(A, (0.0, 0.0), (0.0, 0.0)), t0 + Duration::from_millis(500));
            r.observe(&pad(0, (0.0, 0.0), (0.0, 0.0)), t0 + Duration::from_millis(1500));
            assert_eq!(lines(r), ["0.500s down A", "1.500s up A"]);
        }

        #[test]
        fn a_stick_moves_below_0_02_are_not_written() {
            let t0 = Instant::now();
            let at = |ms| t0 + Duration::from_millis(ms);
            let mut r = Recorder::new(t0);
            r.observe(&pad(0, (0.01, 0.0), (0.0, 0.0)), at(100));
            r.observe(&pad(0, (0.5, 0.0), (0.0, 0.0)), at(200));
            r.observe(&pad(0, (0.51, 0.0), (0.0, 0.0)), at(300));
            r.observe(&pad(0, (0.53, 0.0), (0.0, 0.0)), at(400));
            assert_eq!(lines(r), ["0.200s stick l 0.5 0", "0.400s stick l 0.53 0"]);
        }

        #[test]
        fn stick_back_to_zero_is_written_as_0_0() {
            let t0 = Instant::now();
            let mut r = Recorder::new(t0);
            r.observe(&pad(0, (0.0, 1.0), (0.0, 0.0)), t0 + Duration::from_millis(100));
            r.observe(&pad(0, (0.0, 0.0), (0.0, 0.0)), t0 + Duration::from_millis(900));
            assert_eq!(lines(r), ["0.100s stick l 0 1", "0.900s stick l 0 0"]);
        }

        #[test]
        fn trigger_changes_follow_the_same_step_rule() {
            let t0 = Instant::now();
            let mut r = Recorder::new(t0);
            r.observe(&pad(0, (0.0, 0.0), (0.0, 0.015)), t0 + Duration::from_millis(100));
            r.observe(&pad(0, (0.0, 0.0), (0.0, 0.8)), t0 + Duration::from_millis(200));
            assert_eq!(lines(r), ["0.200s trigger r 0.8"]);
        }
    }
}
