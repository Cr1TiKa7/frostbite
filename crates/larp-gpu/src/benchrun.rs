//! The benchmark route's measuring: frames fed from the present hook are
//! grouped by second, summed up and written as result files.

/// A frame interval at or over this counts as a hitch (`ab.ps1`'s 36 ms).
pub const HITCH_US: u32 = 36_000;
/// Seconds at the start of a run that the summary leaves out.
pub const WARMUP_SECONDS: u32 = 5;
/// Seconds the scene check watches before it decides.
pub const GATE_SECONDS: u32 = 3;
/// How far, in percent, the live draws may be from the route's reference.
pub const GATE_TOLERANCE_PERCENT: u64 = 20;

/// One presented frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub dt_us: u32,
    pub draws: u32,
    pub prep_us: u32,
    /// Pipelines were being compiled during the frame.
    pub making: bool,
}

/// One second of a run. `prep_ms` and `draws` are medians of the second.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub second: u32,
    pub frames: u32,
    pub avg_ms: f64,
    pub worst_ms: f64,
    pub prep_ms: f64,
    pub draws: u32,
    pub hitches: u32,
}

/// A run's totals, without the seconds the caller skipped.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub frames: u32,
    pub seconds: f64,
    pub avg_fps: f64,
    pub low1_fps: f64,
    pub low01_fps: f64,
    pub prep_ms: f64,
    pub hitches: u32,
    pub making_frames: u32,
}

#[derive(Default)]
pub struct Collector {
    samples: Vec<Sample>,
}

fn median<T: Copy + Ord>(values: &mut [T]) -> Option<T> {
    values.sort_unstable();
    values.get(values.len() / 2).copied()
}

/// The value at `share` (0 to 1) of an ascending list, by the rule of the
/// present-interval log line.
fn percentile(sorted: &[u32], share: f64) -> u32 {
    sorted[((sorted.len() - 1) as f64 * share).round() as usize]
}

impl Collector {
    pub fn push(&mut self, sample: Sample) {
        self.samples.push(sample);
    }

    /// Each sample with the second it began in.
    fn by_second(&self) -> impl Iterator<Item = (u32, &Sample)> {
        let mut at = 0u64;
        self.samples.iter().map(move |s| {
            let second = (at / 1_000_000) as u32;
            at += u64::from(s.dt_us);
            (second, s)
        })
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = Vec::new();
        let mut group: Vec<&Sample> = Vec::new();
        let mut current = 0;
        let close = |second: u32, group: &mut Vec<&Sample>, rows: &mut Vec<Row>| {
            if group.is_empty() {
                return;
            }
            let sum: u64 = group.iter().map(|s| u64::from(s.dt_us)).sum();
            let worst = group.iter().map(|s| s.dt_us).max().unwrap_or(0);
            let mut prep: Vec<u32> = group.iter().map(|s| s.prep_us).collect();
            let mut draws: Vec<u32> = group.iter().map(|s| s.draws).collect();
            rows.push(Row {
                second,
                frames: group.len() as u32,
                avg_ms: sum as f64 / group.len() as f64 / 1e3,
                worst_ms: f64::from(worst) / 1e3,
                prep_ms: f64::from(median(&mut prep).unwrap_or(0)) / 1e3,
                draws: median(&mut draws).unwrap_or(0),
                hitches: group.iter().filter(|s| s.dt_us >= HITCH_US).count() as u32,
            });
            group.clear();
        };
        for (second, sample) in self.by_second() {
            if second != current {
                close(current, &mut group, &mut rows);
                current = second;
            }
            group.push(sample);
        }
        close(current, &mut group, &mut rows);
        rows
    }

    /// The totals of the samples that began at or after `skip_seconds`.
    pub fn summary(&self, skip_seconds: u32) -> Summary {
        let kept: Vec<&Sample> = self.by_second().filter(|(s, _)| *s >= skip_seconds).map(|(_, s)| s).collect();
        let mut dts: Vec<u32> = kept.iter().map(|s| s.dt_us).collect();
        let micros: u64 = dts.iter().map(|&d| u64::from(d)).sum();
        let seconds = micros as f64 / 1e6;
        let mut prep: Vec<u32> = kept.iter().map(|s| s.prep_us).collect();
        dts.sort_unstable();
        let (low1, low01) = if dts.is_empty() {
            (0.0, 0.0)
        } else {
            (1e6 / f64::from(percentile(&dts, 0.99)), 1e6 / f64::from(percentile(&dts, 0.999)))
        };
        Summary {
            frames: kept.len() as u32,
            seconds,
            avg_fps: if seconds > 0.0 { kept.len() as f64 / seconds } else { 0.0 },
            low1_fps: low1,
            low01_fps: low01,
            prep_ms: f64::from(median(&mut prep).unwrap_or(0)) / 1e3,
            hitches: kept.iter().filter(|s| s.dt_us >= HITCH_US).count() as u32,
            making_frames: kept.iter().filter(|s| s.making).count() as u32,
        }
    }

    /// Draws per second of the first `seconds` seconds.
    pub fn fingerprint(&self, seconds: u32) -> Vec<u32> {
        self.rows().iter().take(seconds as usize).map(|r| r.draws).collect()
    }
}

/// Whether the live scene, as the median draws per frame over the check's
/// window, is within [`GATE_TOLERANCE_PERCENT`] of the reference's median.
pub fn scene_matches(reference: &[u32], live_draws_median: u32) -> bool {
    let mut reference = reference.to_vec();
    let Some(median) = median(&mut reference) else { return false };
    let (live, median) = (u64::from(live_draws_median) * 100, u64::from(median));
    live >= median * (100 - GATE_TOLERANCE_PERCENT) && live <= median * (100 + GATE_TOLERANCE_PERCENT)
}

enum State {
    Idle,
    /// Watching the scene before the route starts.
    Gate { reference: Vec<u32>, collector: Collector },
    Run { label: String, collector: Collector },
}

/// The measuring state machine. The process-wide one is behind the free
/// functions below; tests drive their own.
pub struct Engine {
    state: State,
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

impl Engine {
    pub const fn new() -> Self {
        Self { state: State::Idle }
    }

    pub fn is_active(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    /// Begins the scene check; ignored while a check or a run is going.
    pub fn start_gate(&mut self, reference: Vec<u32>) {
        if matches!(self.state, State::Idle) {
            self.state = State::Gate { reference, collector: Collector::default() };
        }
    }

    /// `None` while the check collects, then once `Some(match)`, after which
    /// the engine is idle again.
    pub fn gate_result(&mut self) -> Option<bool> {
        let State::Gate { reference, collector } = &self.state else { return None };
        let micros: u64 = collector.samples.iter().map(|s| u64::from(s.dt_us)).sum();
        if micros < u64::from(GATE_SECONDS) * 1_000_000 {
            return None;
        }
        let mut draws: Vec<u32> = collector.samples.iter().map(|s| s.draws).collect();
        let live = median(&mut draws).unwrap_or(0);
        let matches = scene_matches(reference, live);
        self.state = State::Idle;
        Some(matches)
    }

    /// Starts a measured run; ignored while a check or a run is going.
    pub fn begin(&mut self, label: &str) {
        if matches!(self.state, State::Idle) {
            self.state = State::Run { label: label.to_owned(), collector: Collector::default() };
        }
    }

    /// Drops a run or a check without writing anything.
    pub fn abort(&mut self) {
        self.state = State::Idle;
    }

    pub fn feed(&mut self, sample: Sample) {
        match &mut self.state {
            State::Idle => {}
            State::Gate { collector, .. } | State::Run { collector, .. } => collector.push(sample),
        }
    }

    /// Draws per second of the first `seconds` seconds of the run so far.
    pub fn take_fingerprint(&self, seconds: u32) -> Vec<u32> {
        match &self.state {
            State::Run { collector, .. } => collector.fingerprint(seconds),
            _ => Vec::new(),
        }
    }

    /// Ends the run and writes `bench-<unix seconds>.csv` and `.json` into
    /// `dir`; returns the json's path.
    pub fn finish(
        &mut self,
        complete: bool,
        settings: &[(String, String)],
        dir: &std::path::Path,
    ) -> std::io::Result<std::path::PathBuf> {
        let State::Run { label, collector } = std::mem::replace(&mut self.state, State::Idle) else {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no benchmark run is going"));
        };
        std::fs::create_dir_all(dir)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut csv = String::from("second,frames,avg_ms,worst_ms,prep_ms,draws,hitches\n");
        for r in collector.rows() {
            csv += &format!(
                "{},{},{:.3},{:.3},{:.3},{},{}\n",
                r.second, r.frames, r.avg_ms, r.worst_ms, r.prep_ms, r.draws, r.hitches
            );
        }
        let s = collector.summary(WARMUP_SECONDS);
        // A run that never left the warm-up measured nothing.
        let complete = complete && collector.rows().last().is_some_and(|r| r.second > WARMUP_SECONDS);
        let pairs: Vec<String> = settings
            .iter()
            .map(|(k, v)| format!("    \"{}\": \"{}\"", escape(k), escape(v)))
            .collect();
        let json = format!(
            "{{\n  \"label\": \"{}\",\n  \"complete\": {complete},\n  \"frames\": {},\n  \"seconds\": {:.3},\n  \
             \"avg_fps\": {:.3},\n  \"low1_fps\": {:.3},\n  \"low01_fps\": {:.3},\n  \"prep_ms\": {:.3},\n  \
             \"hitches\": {},\n  \"making_frames\": {},\n  \"warmup_seconds\": {WARMUP_SECONDS},\n  \
             \"settings\": {{\n{}\n  }}\n}}\n",
            escape(&label),
            s.frames,
            s.seconds,
            s.avg_fps,
            s.low1_fps,
            s.low01_fps,
            s.prep_ms,
            s.hitches,
            s.making_frames,
            pairs.join(",\n"),
        );
        let path = dir.join(format!("bench-{stamp}.json"));
        std::fs::write(path.with_extension("csv"), csv)?;
        std::fs::write(&path, json)?;
        Ok(path)
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

static ENGINE: std::sync::Mutex<Engine> = std::sync::Mutex::new(Engine::new());
static ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn with<R>(f: impl FnOnce(&mut Engine) -> R) -> R {
    let mut engine = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    let r = f(&mut engine);
    ACTIVE.store(engine.is_active(), std::sync::atomic::Ordering::Relaxed);
    r
}

/// Whether a scene check or a run is going.
pub fn active() -> bool {
    ACTIVE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn start_gate(reference: Vec<u32>) {
    with(|e| e.start_gate(reference));
}

pub fn gate_result() -> Option<bool> {
    with(Engine::gate_result)
}

pub fn begin(label: &str) {
    with(|e| e.begin(label));
}

pub fn abort() {
    with(Engine::abort);
}

/// Draws per second of the first `seconds` seconds of the run so far.
pub fn take_fingerprint(seconds: u32) -> Vec<u32> {
    with(|e| e.take_fingerprint(seconds))
}

/// Called for every presented frame. Costs one atomic load while idle.
pub fn feed(dt_us: u32, draws: u32, prep_us: u32, making: bool) {
    if active() {
        with(|e| e.feed(Sample { dt_us, draws, prep_us, making }));
    }
}

pub fn finish(complete: bool, settings: &[(String, String)], dir: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    with(|e| e.finish(complete, settings, dir))
}

/// What the on-screen banner says about the benchmark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// A route is being recorded; the seconds so far.
    Recording { seconds: u64 },
    /// The scene is being compared with the route's start.
    Checking,
    /// The route plays and is measured.
    Running,
    /// The scene did not match the route's start.
    Refused,
    /// A run ended, whole or cut short.
    Finished { complete: bool },
    /// A recording ended; whether a route was written.
    Saved { written: bool },
    /// Camera path points being set.
    Points { count: u32 },
    /// The autopilot walks to point `point` (1 based) of `of`.
    Walking { point: u32, of: u32, meters: u32 },
    /// A path start was refused: the camera is too far from the first point.
    FarFromStart { meters: u32 },
    /// The autopilot got stuck.
    Blocked,
    /// The title's camera cannot be read in this build.
    NoCamera,
}

/// The banner's panel for a status.
pub fn status_panel(status: Status) -> crate::overlay::Panel {
    use crate::overlay::{Band, Panel, Row, Span, Tone};
    const COLUMNS: u16 = 44;
    let (head, tone, detail) = match status {
        Status::Recording { seconds } => (
            format!("REC  {}:{:02}", seconds / 60, seconds % 60),
            Tone::Rgb([235, 64, 52]),
            "Recording the benchmark route. F11 stops.",
        ),
        Status::Checking => ("BENCHMARK".to_owned(), Tone::Heading, "Checking the start point. Stand still."),
        Status::Running => ("BENCHMARK".to_owned(), Tone::Heading, "The route is running. Do not switch windows."),
        Status::Refused => ("BENCHMARK".to_owned(), Tone::Rgb([235, 64, 52]), "Not at the start point. Nothing is measured."),
        Status::Finished { complete: true } => ("BENCHMARK".to_owned(), Tone::Heading, "Done. The result is written."),
        Status::Finished { complete: false } => ("BENCHMARK".to_owned(), Tone::Rgb([235, 64, 52]), "Cut short. The run does not count."),
        Status::Saved { written: true } => ("REC".to_owned(), Tone::Heading, "Route saved."),
        Status::Saved { written: false } => ("REC".to_owned(), Tone::Rgb([235, 64, 52]), "Too short. Nothing saved."),
        Status::Points { count } => (
            format!("PATH  {count} point{}", if count == 1 { "" } else { "s" }),
            Tone::Heading,
            "F12 adds a point here. F11 starts the walk.",
        ),
        Status::Walking { point, of, meters } => (
            format!("PATH  point {point} of {of}"),
            Tone::Heading,
            &*format!("{meters} m left. F11 stops."),
        ),
        Status::FarFromStart { meters } => (
            "PATH".to_owned(),
            Tone::Rgb([235, 64, 52]),
            &*format!("Walk to the first point ({meters} m away)."),
        ),
        Status::Blocked => ("PATH".to_owned(), Tone::Rgb([235, 64, 52]), "Stuck. The run does not count."),
        Status::NoCamera => ("PATH".to_owned(), Tone::Rgb([235, 64, 52]), "The camera is not readable in this build."),
    };
    let row = |text: String, tone| Row { band: Band::Plain, spans: vec![Span { column: 0, text, tone }] };
    Panel { columns: COLUMNS, rows: vec![row(head, tone), row(detail.to_owned(), Tone::Text)] }
}

/// Shows the banner at the top of the output from the next present on.
pub fn show_status(status: Status) {
    crate::overlay::show_at_top(status_panel(status));
}

/// Takes the banner away.
pub fn hide_status() {
    crate::overlay::hide_top();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_all(c: &mut Collector, count: usize, dt_us: u32) {
        for _ in 0..count {
            c.push(Sample { dt_us, draws: 4000, prep_us: 8000, making: false });
        }
    }

    #[test]
    fn rows_group_frames_by_elapsed_second() {
        let mut c = Collector::default();
        feed_all(&mut c, 60, 16_667);
        let rows = c.rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].frames, 60);
        assert!((rows[0].avg_ms - 16.667).abs() < 0.01);
    }

    #[test]
    fn lows_use_the_99th_and_99_9th_percentile_frame_time() {
        let mut c = Collector::default();
        feed_all(&mut c, 990, 10_000);
        feed_all(&mut c, 10, 50_000);
        let s = c.summary(0);
        assert_eq!(s.low1_fps, 100.0);
        assert_eq!(s.low01_fps, 20.0);
    }

    #[test]
    fn summary_skips_the_warmup_seconds() {
        let mut c = Collector::default();
        feed_all(&mut c, 50, 100_000); // 5 s at 10 fps
        feed_all(&mut c, 500, 10_000); // 5 s at 100 fps
        let s = c.summary(5);
        assert!((s.avg_fps - 100.0).abs() < 0.01, "{}", s.avg_fps);
        assert_eq!(s.frames, 500);
    }

    #[test]
    fn hitches_count_frames_at_or_over_36_ms() {
        let mut c = Collector::default();
        c.push(Sample { dt_us: 36_000, draws: 1, prep_us: 0, making: false });
        c.push(Sample { dt_us: 35_999, draws: 1, prep_us: 0, making: false });
        assert_eq!(c.summary(0).hitches, 1);
    }

    #[test]
    fn making_frames_counts_frames_with_pipelines_compiling() {
        let mut c = Collector::default();
        c.push(Sample { dt_us: 10_000, draws: 1, prep_us: 0, making: true });
        c.push(Sample { dt_us: 10_000, draws: 1, prep_us: 0, making: false });
        c.push(Sample { dt_us: 10_000, draws: 1, prep_us: 0, making: true });
        assert_eq!(c.summary(0).making_frames, 2);
    }

    #[test]
    fn fingerprint_is_draws_per_second_of_the_first_seconds() {
        let mut c = Collector::default();
        for draws in [4800, 4900, 5000] {
            for _ in 0..10 {
                c.push(Sample { dt_us: 100_000, draws, prep_us: 0, making: false });
            }
        }
        assert_eq!(c.fingerprint(2), vec![4800, 4900]);
        assert_eq!(c.fingerprint(9), vec![4800, 4900, 5000]);
    }

    #[test]
    fn scene_matches_within_twenty_percent_of_the_reference_median() {
        let reference = [4800, 4900, 5000];
        assert!(scene_matches(&reference, 4000));
        assert!(!scene_matches(&reference, 3900));
        assert!(scene_matches(&reference, 5880));
        assert!(!scene_matches(&reference, 5900));
        assert!(!scene_matches(&[], 4000));
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("benchrun-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn run_of(engine: &mut Engine, seconds_of_frames: usize) {
        for _ in 0..seconds_of_frames {
            engine.feed(Sample { dt_us: 16_667, draws: 4000, prep_us: 8000, making: false });
        }
    }

    #[test]
    fn json_has_the_summary_and_the_settings() {
        let dir = temp("json");
        let mut e = Engine::new();
        e.begin("capital");
        run_of(&mut e, 600);
        let json = e.finish(true, &[("frame_rate_cap".into(), "40".into())], &dir).unwrap();
        let text = std::fs::read_to_string(json).unwrap();
        assert!(text.contains("\"complete\": true"), "{text}");
        assert!(text.contains("\"label\": \"capital\""), "{text}");
        assert!(text.contains("\"frame_rate_cap\": \"40\""), "{text}");
        assert!(text.contains("\"warmup_seconds\": 5"), "{text}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn csv_has_one_row_per_second_and_the_header() {
        let dir = temp("csv");
        let mut e = Engine::new();
        e.begin("capital");
        run_of(&mut e, 600);
        let json = e.finish(true, &[], &dir).unwrap();
        let text = std::fs::read_to_string(json.with_extension("csv")).unwrap();
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("second,frames,avg_ms,worst_ms,prep_ms,draws,hitches"));
        assert_eq!(lines.count(), 10);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn feed_is_ignored_while_idle() {
        let dir = temp("idle");
        let mut e = Engine::new();
        run_of(&mut e, 10);
        assert!(!e.is_active());
        assert!(e.finish(true, &[], &dir).is_err());
    }

    #[test]
    fn begin_twice_keeps_the_first_run() {
        let dir = temp("twice");
        let mut e = Engine::new();
        e.begin("first");
        run_of(&mut e, 60);
        e.begin("second");
        let json = e.finish(true, &[], &dir).unwrap();
        let text = std::fs::read_to_string(json).unwrap();
        assert!(text.contains("\"label\": \"first\""), "{text}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn gate_waits_three_seconds_then_decides() {
        let mut e = Engine::new();
        e.start_gate(vec![4000; 5]);
        run_of(&mut e, 120); // 2 s
        assert_eq!(e.gate_result(), None);
        run_of(&mut e, 60); // past 3 s
        assert_eq!(e.gate_result(), Some(true));
        assert_eq!(e.gate_result(), None, "decided once, then idle");
        assert!(!e.is_active());
        e.start_gate(vec![100; 5]);
        run_of(&mut e, 200);
        assert_eq!(e.gate_result(), Some(false));
    }

    #[test]
    fn a_run_shorter_than_the_warmup_is_marked_incomplete() {
        let dir = temp("short");
        let mut e = Engine::new();
        e.begin("capital");
        run_of(&mut e, 120); // 2 s, all of it warm-up
        let json = e.finish(true, &[], &dir).unwrap();
        assert!(std::fs::read_to_string(json).unwrap().contains("\"complete\": false"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn incomplete_run_is_marked_complete_false() {
        let dir = temp("incomplete");
        let mut e = Engine::new();
        e.begin("capital");
        run_of(&mut e, 120);
        let json = e.finish(false, &[], &dir).unwrap();
        assert!(std::fs::read_to_string(json).unwrap().contains("\"complete\": false"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn abort_ends_the_run_without_files() {
        let dir = temp("abort");
        let mut e = Engine::new();
        e.begin("capital");
        run_of(&mut e, 60);
        e.abort();
        assert!(!e.is_active());
        assert!(e.finish(true, &[], &dir).is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn the_fingerprint_is_read_from_the_run_so_far() {
        let mut e = Engine::new();
        e.begin("capital");
        run_of(&mut e, 120); // 2 s
        assert_eq!(e.take_fingerprint(10), vec![4000, 4000]);
        assert!(Engine::new().take_fingerprint(10).is_empty());
    }

    #[test]
    fn the_banner_names_what_the_benchmark_is_doing() {
        let text = |status| -> String {
            status_panel(status).rows.iter().flat_map(|r| r.spans.iter().map(|s| s.text.clone())).collect::<Vec<_>>().join(" | ")
        };
        assert!(text(Status::Recording { seconds: 125 }).starts_with("REC  2:05 | "));
        assert!(text(Status::Recording { seconds: 7 }).starts_with("REC  0:07"));
        assert!(text(Status::Checking).contains("Stand still"));
        assert!(text(Status::Refused).contains("Not at the start point"));
        assert!(text(Status::Finished { complete: false }).contains("does not count"));
        assert!(text(Status::Saved { written: false }).contains("Nothing saved"));
        assert!(text(Status::Points { count: 3 }).starts_with("PATH  3 points | "));
        assert!(text(Status::Points { count: 1 }).starts_with("PATH  1 point | "));
        assert!(text(Status::Walking { point: 3, of: 7, meters: 142 }).starts_with("PATH  point 3 of 7 | 142 m left"));
        assert!(text(Status::FarFromStart { meters: 123 }).contains("Walk to the first point (123 m away)"));
        assert!(text(Status::Blocked).contains("Stuck"));
        assert!(text(Status::NoCamera).contains("not readable"));
    }
}
