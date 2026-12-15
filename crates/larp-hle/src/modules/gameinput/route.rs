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
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::script::{self, Step, What, When};
use super::{KeyState, PadState};
use larp_gpu::benchrun::Status;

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
        Some(_) if steps.is_empty() => Err((1, "the route has no steps".to_owned())),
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
    /// When the last sample was taken, since the start.
    last: Duration,
    /// What the steps so far add up to.
    written: PadState,
    steps: Vec<Step>,
}

impl Recorder {
    pub(super) fn new(start: Instant) -> Self {
        Self { start, last: Duration::ZERO, written: PadState::default(), steps: Vec::new() }
    }

    pub(super) fn observe(&mut self, pad: &PadState, now: Instant) {
        self.last = now.saturating_duration_since(self.start);
        let when = When::Seconds(self.last);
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
    /// What is still held when recording stops is let go at the last sample,
    /// so the replay does not hold it on for ever.
    pub(super) fn finish(mut self, name: &str, start_point: &str, build: &str, fingerprint: Vec<u32>) -> String {
        let when = When::Seconds(self.last);
        let w = self.written;
        let mut release = |what| self.steps.push(Step { when, what });
        for bit in (0..32).map(|i| 1u32 << i).filter(|bit| w.buttons & bit != 0) {
            release(What::Up(bit));
        }
        if w.left_x != 0.0 || w.left_y != 0.0 {
            release(What::Stick(0, 0.0, 0.0));
        }
        if w.right_x != 0.0 || w.right_y != 0.0 {
            release(What::Stick(1, 0.0, 0.0));
        }
        if w.left_trigger != 0.0 {
            release(What::Trigger(0, 0.0));
        }
        if w.right_trigger != 0.0 {
            release(What::Trigger(1, 0.0));
        }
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

/// How long a closing message stays on the screen.
const BANNER_HOLD: Duration = Duration::from_secs(6);
static BANNER_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
/// The recording second the banner shows (`u64::MAX`: none yet).
static BANNER_SECOND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);

/// Shows a closing message that goes away by itself.
pub(super) fn flash(status: Status) {
    larp_gpu::benchrun::show_status(status);
    *BANNER_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + BANNER_HOLD);
}

/// Takes a closing message away once its time is up.
pub(super) fn banner_tick(now: Instant) {
    let mut until = BANNER_UNTIL.lock().unwrap_or_else(|e| e.into_inner());
    if until.is_some_and(|t| now >= t) {
        *until = None;
        larp_gpu::benchrun::hide_status();
    }
}

/// What the title reads while a route plays, taken at the same place and in
/// the same way as a recording, so a replay can be checked against it.
static READ: Mutex<Option<Recorder>> = Mutex::new(None);
static READING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn read_log() -> MutexGuard<'static, Option<Recorder>> {
    READ.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the read-back of a run goes: next to its result, `bench-<unix>.read.route`.
fn read_path(result: &Path) -> PathBuf {
    result.with_extension("read.route")
}

/// Every poll, with the pad state the title is about to read.
pub(super) fn observe(pad: &PadState, now: Instant) {
    if READING.load(std::sync::atomic::Ordering::Relaxed) {
        if let Some(recorder) = read_log().as_mut() {
            recorder.observe(pad, now);
        }
    }
    if record_path().is_none() {
        return;
    }
    banner_tick(now);
    if let Some(recorder) = recording().as_mut() {
        recorder.observe(pad, now);
        // Once a second, which also puts the banner back if the pipelines'
        // progress took its place.
        let seconds = now.saturating_duration_since(recorder.start).as_secs();
        if BANNER_SECOND.swap(seconds, std::sync::atomic::Ordering::Relaxed) != seconds {
            larp_gpu::benchrun::show_status(Status::Recording { seconds });
        }
    }
}

/// Takes the benchmark key from the keys the title sees; a press (not the
/// hold) starts or stops the recording.
pub(super) fn bench_key(mut keys: Vec<KeyState>) -> Vec<KeyState> {
    static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if record_path().is_none() && run_route().is_none() {
        return super::path::keys(keys);
    }
    let held = keys.iter().any(|k| k.virtual_key == BENCH_KEY);
    if HELD.swap(held, std::sync::atomic::Ordering::Relaxed) != held && held {
        if record_path().is_some() {
            toggle_recording();
        } else {
            play_key();
        }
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
        BANNER_SECOND.store(0, std::sync::atomic::Ordering::Relaxed);
        larp_gpu::benchrun::show_status(Status::Recording { seconds: 0 });
        tracing::info!("benchmark: recording started, press the key again to stop");
        return;
    };
    drop(slot);
    let fingerprint = larp_gpu::benchrun::take_fingerprint(10);
    larp_gpu::benchrun::abort();
    if fingerprint.is_empty() {
        tracing::warn!("benchmark: the recording is shorter than a second, nothing written");
        flash(Status::Saved { written: false });
        return;
    }
    let name = path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let text = recorder.finish(&name, "describe the start point here", "unknown", fingerprint);
    match std::fs::write(path, text) {
        Ok(()) => {
            tracing::info!(path = %path.display(), "benchmark: route written");
            flash(Status::Saved { written: true });
        }
        Err(e) => {
            tracing::warn!(path = %path.display(), %e, "benchmark: route not written");
            flash(Status::Saved { written: false });
        }
    }
}

/// How long the run goes on after the route's last step.
const TAIL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Idle,
    Gating,
    Playing { started: Instant, end: Duration },
}

/// What the player asks its caller to do.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Action {
    None,
    /// Start watching the scene against this fingerprint.
    StartGate(Vec<u32>),
    /// The scene is not the route's start.
    Refused,
    /// Start measuring and hand the steps to the input engine.
    Begin(Vec<Step>),
    Finish { complete: bool },
}

/// The replay's state: idle, checking the scene, playing. It owns no clock;
/// callers pass the time and what they know.
pub(super) struct Player {
    route: Route,
    phase: Phase,
}

impl Player {
    pub(super) fn new(route: Route) -> Self {
        Self { route, phase: Phase::Idle }
    }

    fn gating(&self) -> bool {
        self.phase == Phase::Gating
    }

    /// The start key. Only an idle player starts.
    pub(super) fn key(&mut self, _now: Instant) -> Action {
        if self.phase != Phase::Idle {
            return Action::None;
        }
        self.phase = Phase::Gating;
        Action::StartGate(self.route.fingerprint.clone())
    }

    /// Every poll. `gate` is the scene check's result when it has one.
    pub(super) fn tick(&mut self, now: Instant, gate: Option<bool>, focused: bool, exiting: bool) -> Action {
        match self.phase {
            Phase::Idle => Action::None,
            Phase::Gating => match gate {
                None => Action::None,
                Some(false) => {
                    self.phase = Phase::Idle;
                    Action::Refused
                }
                Some(true) => {
                    let last = self
                        .route
                        .steps
                        .iter()
                        .filter_map(|s| if let When::Seconds(at) = s.when { Some(at) } else { None })
                        .max()
                        .unwrap_or_default();
                    self.phase = Phase::Playing { started: now, end: last + TAIL };
                    Action::Begin(self.route.steps.clone())
                }
            },
            Phase::Playing { started, end } => {
                let over = now.saturating_duration_since(started) >= end;
                if over || exiting || !focused {
                    self.phase = Phase::Idle;
                    Action::Finish { complete: over && !exiting && focused }
                } else {
                    Action::None
                }
            }
        }
    }
}

/// The settings a result lists: the `LARP_*` variables that are set (not the
/// benchmark's own, and none whose value is a path), the output size and the
/// frame cap. What is not known says `unknown`.
fn settings_from(
    env: impl Iterator<Item = (String, String)>,
    output: Option<(u32, u32)>,
    cap: Option<u32>,
) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = env
        .filter(|(k, _)| k.starts_with("LARP_") && !k.starts_with("LARP_BENCH_") && k != "LARP_INPUT_SCRIPT")
        .map(|(k, v)| {
            // A path counts by its file name: two different files differ,
            // and no folder of the user's ends up in a shared result.
            let name = v.rsplit(['\\', '/']).find(|part| !part.is_empty()).unwrap_or("");
            (k, if v.contains(['\\', '/']) { name.to_owned() } else { v })
        })
        .collect();
    pairs.sort();
    pairs.push(("frame_rate_cap".to_owned(), cap.map_or_else(|| "unknown".to_owned(), |c| c.to_string())));
    pairs.push((
        "output_resolution".to_owned(),
        output.map_or_else(|| "unknown".to_owned(), |(w, h)| format!("{w}x{h}")),
    ));
    pairs
}

fn run_route() -> Option<&'static Mutex<Player>> {
    static PLAYER: LazyLock<Option<Mutex<Player>>> = LazyLock::new(|| {
        let path = std::env::var_os("LARP_BENCH_RUN").filter(|p| !p.is_empty())?;
        if record_path().is_some() {
            tracing::warn!("benchmark: LARP_BENCH_RUN ignored, LARP_BENCH_RECORD is set");
            return None;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                tracing::warn!(%e, "benchmark: the route is not read, none is played");
                return None;
            }
        };
        match parse_route(&text) {
            Ok(route) => {
                tracing::info!(name = %route.name, steps = route.steps.len(), "benchmark: route loaded, press the benchmark key at the start point");
                Some(Mutex::new(Player::new(route)))
            }
            Err((line, e)) => {
                tracing::warn!(line, "benchmark: route refused, none is played: {e}");
                None
            }
        }
    });
    PLAYER.as_ref()
}

fn results_dir() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("benchmark-results"))
}

pub(super) fn focused() -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut process = 0;
    // SAFETY: plain queries; a null window gives process 0.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut process);
        process == GetCurrentProcessId()
    }
}

fn exit_wanted() -> bool {
    std::env::var("LARP_BENCH_EXIT").is_ok_and(|v| v == "1")
}

/// Does what the player asked. Never called with the player's lock held.
fn perform(action: Action, name: &str) {
    match action {
        Action::None => {}
        Action::StartGate(reference) => {
            tracing::info!("benchmark: checking the scene for a few seconds, stand still");
            larp_gpu::benchrun::start_gate(reference);
            larp_gpu::benchrun::show_status(Status::Checking);
        }
        Action::Refused => {
            tracing::warn!("benchmark: not at the start point, the scene does not match the route's start; nothing is measured");
            flash(Status::Refused);
        }
        Action::Begin(steps) => {
            larp_gpu::benchrun::begin(name);
            *read_log() = Some(Recorder::new(Instant::now()));
            READING.store(true, std::sync::atomic::Ordering::Relaxed);
            script::arm(steps);
            larp_gpu::benchrun::show_status(Status::Running);
            tracing::info!("benchmark: the route runs");
        }
        Action::Finish { complete } => {
            script::disarm();
            write_result(complete, name);
        }
    }
}

/// Ends a measured run: writes its files, shows the closing message and,
/// if asked to, ends the game.
pub(super) fn write_result(complete: bool, name: &str) {
    let settings = settings_from(
        std::env::vars(),
        crate::settings::output_size(),
        larp_gpu::frame::configured_fps(),
    );
    READING.store(false, std::sync::atomic::Ordering::Relaxed);
    let read = read_log().take();
    match results_dir().map(|dir| larp_gpu::benchrun::finish(complete, &settings, &dir)) {
        Some(Ok(path)) => {
            tracing::info!(path = %path.display(), complete, "benchmark: result written");
            if let Some(recorder) = read {
                let text = recorder.finish(name, "what the title read during the replay", "unknown", Vec::new());
                match std::fs::write(read_path(&path), text) {
                    Ok(()) => tracing::info!(path = %read_path(&path).display(), "benchmark: pad read-back written"),
                    Err(e) => tracing::warn!(%e, "benchmark: pad read-back not written"),
                }
            }
        }
        Some(Err(e)) => tracing::warn!(%e, "benchmark: result not written"),
        None => tracing::warn!("benchmark: no folder for the result"),
    }
    flash(Status::Finished { complete });
    if complete && exit_wanted() {
        crate::modules::lifecycle::end_title("benchmark finished", Box::new(|| {}));
    }
}

fn play_key() {
    let Some(player) = run_route() else { return };
    let (action, name) = {
        let mut p = player.lock().unwrap_or_else(|e| e.into_inner());
        (p.key(Instant::now()), p.route.name.clone())
    };
    perform(action, &name);
}

/// Every poll.
pub(super) fn play_tick(now: Instant) {
    let Some(player) = run_route() else { return };
    banner_tick(now);
    let (action, name) = {
        let mut p = player.lock().unwrap_or_else(|e| e.into_inner());
        let gate = if p.gating() { larp_gpu::benchrun::gate_result() } else { None };
        (p.tick(now, gate, focused(), false), p.route.name.clone())
    };
    perform(action, &name);
}

/// The process is ending: a run still going is written as incomplete.
pub(super) fn on_exit() {
    let Some(player) = run_route() else { return };
    let (action, name) = {
        let mut p = player.lock().unwrap_or_else(|e| e.into_inner());
        (p.tick(Instant::now(), None, true, true), p.route.name.clone())
    };
    perform(action, &name);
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
    fn the_read_back_sits_next_to_its_result() {
        assert_eq!(
            read_path(Path::new("benchmark-results/bench-1797336086.json")),
            Path::new("benchmark-results/bench-1797336086.read.route")
        );
    }

    #[test]
    fn a_route_without_steps_is_refused() {
        let err = parse_route("# bench fingerprint: 4800\n").unwrap_err();
        assert_eq!(err.0, 1);
        assert!(err.1.contains("no steps"), "{}", err.1);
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
            assert_eq!(lines(r), ["0.200s stick l 0.5 0", "0.400s stick l 0.53 0", "0.400s stick l 0 0"]);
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
        fn finish_releases_what_is_still_held() {
            let t0 = Instant::now();
            let mut r = Recorder::new(t0);
            let mut held = pad(A, (0.0, 1.0), (0.0, 0.8));
            held.right_x = 0.5;
            r.observe(&held, t0 + Duration::from_millis(100));
            assert_eq!(
                lines(r),
                [
                    "0.100s down A",
                    "0.100s stick l 0 1",
                    "0.100s stick r 0.5 0",
                    "0.100s trigger r 0.8",
                    "0.100s up A",
                    "0.100s stick l 0 0",
                    "0.100s stick r 0 0",
                    "0.100s trigger r 0",
                ]
            );
        }

        #[test]
        fn trigger_changes_follow_the_same_step_rule() {
            let t0 = Instant::now();
            let mut r = Recorder::new(t0);
            r.observe(&pad(0, (0.0, 0.0), (0.0, 0.015)), t0 + Duration::from_millis(100));
            r.observe(&pad(0, (0.0, 0.0), (0.0, 0.8)), t0 + Duration::from_millis(200));
            assert_eq!(lines(r), ["0.200s trigger r 0.8", "0.200s trigger r 0"]);
        }
    }

    mod player {
        use super::super::*;
        use crate::modules::gameinput::A;

        fn route(last_step_s: u64) -> Route {
            Route {
                name: "Capital".into(),
                start_point: String::new(),
                fingerprint: vec![4800],
                steps: vec![Step { when: When::Seconds(Duration::from_secs(last_step_s)), what: What::Down(A) }],
            }
        }

        fn playing(last_step_s: u64, t0: Instant) -> Player {
            let mut p = Player::new(route(last_step_s));
            assert_eq!(p.key(t0), Action::StartGate(vec![4800]));
            assert!(matches!(p.tick(t0, Some(true), true, false), Action::Begin(_)));
            p
        }

        #[test]
        fn a_second_start_key_while_gating_or_playing_is_ignored() {
            let t0 = Instant::now();
            let mut p = Player::new(route(10));
            assert_eq!(p.key(t0), Action::StartGate(vec![4800]));
            assert_eq!(p.key(t0), Action::None);
            assert_eq!(p.tick(t0, None, true, false), Action::None);
            assert!(matches!(p.tick(t0, Some(true), true, false), Action::Begin(steps) if steps == route(10).steps));
            assert_eq!(p.key(t0), Action::None);
        }

        #[test]
        fn scene_mismatch_ends_in_idle_without_files() {
            let t0 = Instant::now();
            let mut p = Player::new(route(10));
            p.key(t0);
            assert_eq!(p.tick(t0, Some(false), true, false), Action::Refused);
            assert_eq!(p.tick(t0, Some(true), true, false), Action::None, "idle ignores a stray result");
            assert_eq!(p.key(t0), Action::StartGate(vec![4800]), "a new try is possible");
        }

        #[test]
        fn route_end_is_last_step_time_plus_two_seconds() {
            let t0 = Instant::now();
            let mut p = playing(10, t0);
            assert_eq!(p.tick(t0 + Duration::from_millis(11_900), None, true, false), Action::None);
            assert_eq!(p.tick(t0 + Duration::from_secs(12), None, true, false), Action::Finish { complete: true });
            assert_eq!(p.tick(t0 + Duration::from_secs(13), None, true, false), Action::None);
        }

        #[test]
        fn focus_loss_or_exit_ends_the_run_incomplete() {
            let t0 = Instant::now();
            let mut p = playing(10, t0);
            assert_eq!(p.tick(t0 + Duration::from_secs(1), None, false, false), Action::Finish { complete: false });
            let mut p = playing(10, t0);
            assert_eq!(p.tick(t0 + Duration::from_secs(1), None, true, true), Action::Finish { complete: false });
        }
    }

    mod settings {
        use super::super::*;

        fn env(pairs: &[(&str, &str)]) -> impl Iterator<Item = (String, String)> {
            pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>().into_iter()
        }

        #[test]
        fn larp_variables_are_listed_sorted_without_paths_or_bench_switches() {
            let got = settings_from(
                env(&[
                    ("PATH", "C:\\Windows"),
                    ("LARP_THIN_THREADS", "6"),
                    ("LARP_BENCH_RUN", "C:\\Users\\me\\capital.route"),
                    ("LARP_SHADER_REPLACE", "C:\\game\\shader-replace"),
                    ("LARP_DLSS_PATH", "C:/game/dlss/nvngx_dlss.dll"),
                    ("LARP_CARD_TIMES", "1"),
                ]),
                Some((1920, 1080)),
                Some(40),
            );
            let keys: Vec<&str> = got.iter().map(|(k, _)| k.as_str()).collect();
            assert_eq!(
                keys,
                ["LARP_CARD_TIMES", "LARP_DLSS_PATH", "LARP_SHADER_REPLACE", "LARP_THIN_THREADS", "frame_rate_cap", "output_resolution"]
            );
            let value = |key: &str| got.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
            assert_eq!(value("LARP_DLSS_PATH"), Some("nvngx_dlss.dll"), "a path counts by its file name");
            assert_eq!(value("LARP_SHADER_REPLACE"), Some("shader-replace"));
            assert_eq!(value("frame_rate_cap"), Some("40"));
            assert_eq!(value("output_resolution"), Some("1920x1080"));
        }

        #[test]
        fn unknown_values_say_unknown() {
            let got = settings_from(env(&[]), None, None);
            assert_eq!(got, [("frame_rate_cap".to_owned(), "unknown".to_owned()), ("output_resolution".to_owned(), "unknown".to_owned())]);
        }
    }
}
