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
        let mut close = |second: u32, group: &mut Vec<&Sample>, rows: &mut Vec<Row>| {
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
}
