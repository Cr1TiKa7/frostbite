//! The benchmark card: starts the game with the shipped route
//! (`benchmark/capital.route`) and lists what earlier runs wrote into
//! `benchmark-results/`. The layer does the measuring (`LARP_BENCH_RUN`).

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

use anyhow::{Result, ensure};
use serde::Serialize;

/// The shipped route, relative to the game folder.
pub(crate) const ROUTE: &str = "benchmark/capital.route";
const RESULTS: &str = "benchmark-results";

/// What a benchmark run needs set in the game's environment. The layer reads
/// the diagnostics once at start, so they come with the route.
pub(crate) fn env_for(route: &Path) -> Vec<(&'static str, String)> {
    vec![
        ("LARP_BENCH_RUN", route.to_string_lossy().into_owned()),
        ("LARP_BENCH_EXIT", "1".to_owned()),
        ("LARP_SUBMIT_STAGES", "1".to_owned()),
        ("LARP_CARD_TIMES", "1".to_owned()),
        ("LARP_HITCH_MS", "36".to_owned()),
    ]
}

static ARMED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Marks the next game start as a benchmark run; fails without the route.
pub(crate) fn arm(base: &Path) -> Result<()> {
    let route = base.join(ROUTE);
    ensure!(route.is_file(), "The benchmark route is missing from this installation.");
    *ARMED.lock().unwrap_or_else(|e| e.into_inner()) = Some(route);
    Ok(())
}

/// Forgets an armed start that did not happen.
pub(crate) fn disarm() {
    *ARMED.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Adds the benchmark's variables to the game being started, once.
pub(crate) fn apply(child: &mut Command) {
    let Some(route) = ARMED.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    for (key, value) in env_for(&route) {
        child.env(key, value);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Info {
    pub route: bool,
    pub start_point: Option<String>,
}

/// Whether the route is there and where it starts (its header).
pub(crate) fn info(base: &Path) -> Info {
    let text = fs::read_to_string(base.join(ROUTE));
    let start_point = text.as_deref().ok().and_then(|text| {
        text.lines()
            .find_map(|line| line.trim().strip_prefix("# bench start:"))
            .map(|rest| rest.trim().to_owned())
            .filter(|rest| !rest.is_empty())
    });
    Info { route: text.is_ok(), start_point }
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Row {
    pub file: String,
    pub avg_fps: f64,
    pub low1_fps: f64,
    pub hitches: u64,
    /// The run is a fair measurement: complete and no pipelines compiling.
    pub counts: bool,
}

/// The finished runs, newest first. Files that are not summaries are skipped.
pub(crate) fn results(base: &Path) -> Vec<Row> {
    let Ok(entries) = fs::read_dir(base.join(RESULTS)) else { return Vec::new() };
    let mut rows: Vec<(u64, Row)> = entries
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().to_string_lossy().into_owned();
            let stamp: u64 = file.strip_prefix("bench-")?.strip_suffix(".json")?.parse().ok()?;
            let json: serde_json::Value = serde_json::from_str(&fs::read_to_string(entry.path()).ok()?).ok()?;
            let number = |key: &str| json.get(key).and_then(serde_json::Value::as_f64);
            let complete = json.get("complete").and_then(serde_json::Value::as_bool)?;
            Some((
                stamp,
                Row {
                    file,
                    avg_fps: number("avg_fps")?,
                    low1_fps: number("low1_fps")?,
                    hitches: number("hitches")? as u64,
                    counts: complete && number("making_frames")? == 0.0,
                },
            ))
        })
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    rows.into_iter().map(|(_, row)| row).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct View {
    pub route: bool,
    pub start_point: Option<String>,
    pub results: Vec<Row>,
}

pub(crate) fn view(base: &Path) -> View {
    let Info { route, start_point } = info(base);
    View { route, start_point, results: results(base) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("benchrun-launcher-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn env_for_sets_the_route_and_the_diagnostics_and_exit() {
        let env = env_for(Path::new("C:/game/benchmark/capital.route"));
        let get = |key: &str| env.iter().find(|(k, _)| *k == key).map(|(_, v)| v.as_str());
        assert_eq!(get("LARP_BENCH_RUN"), Some("C:/game/benchmark/capital.route"));
        assert_eq!(get("LARP_BENCH_EXIT"), Some("1"));
        assert_eq!(get("LARP_SUBMIT_STAGES"), Some("1"));
        assert_eq!(get("LARP_CARD_TIMES"), Some("1"));
        assert_eq!(get("LARP_HITCH_MS"), Some("36"));
    }

    #[test]
    fn the_start_point_is_read_from_the_route_header() {
        let base = temp("start");
        fs::create_dir_all(base.join("benchmark")).unwrap();
        fs::write(
            base.join(ROUTE),
            "# bench name: Capital\n# bench start: In front of the fountain\n# bench fingerprint: 4800\n0.5s down A\n",
        )
        .unwrap();
        let info = info(&base);
        assert!(info.route);
        assert_eq!(info.start_point.as_deref(), Some("In front of the fountain"));
        let none = super::info(&temp("empty"));
        assert!(!none.route);
        assert_eq!(none.start_point, None);
    }

    #[test]
    fn results_are_read_newest_first_with_their_summary() {
        let base = temp("results");
        let dir = base.join("benchmark-results");
        fs::create_dir_all(&dir).unwrap();
        for (stamp, fps, making) in [(100, 38.5, 0), (200, 39.5, 12)] {
            fs::write(
                dir.join(format!("bench-{stamp}.json")),
                format!(
                    "{{\"label\": \"capital\", \"complete\": true, \"avg_fps\": {fps}, \"low1_fps\": 30.0, \"low01_fps\": 25.0, \"hitches\": 3, \"making_frames\": {making}}}"
                ),
            )
            .unwrap();
        }
        fs::write(dir.join("bench-300.json"), "not json").unwrap();
        fs::write(dir.join("notes.txt"), "ignored").unwrap();
        let rows = results(&base);
        assert_eq!(rows.iter().map(|r| r.file.as_str()).collect::<Vec<_>>(), ["bench-200.json", "bench-100.json"]);
        assert_eq!(rows[0].avg_fps, 39.5);
        assert!(!rows[0].counts, "pipelines were compiling");
        assert!(rows[1].counts);
    }

    #[test]
    fn the_route_is_armed_once_and_applied_once() {
        let base = temp("arm");
        assert!(arm(&base).is_err(), "no route file, no benchmark");
        fs::create_dir_all(base.join("benchmark")).unwrap();
        fs::write(base.join(ROUTE), "# bench fingerprint: 1\n").unwrap();
        arm(&base).unwrap();
        let mut first = std::process::Command::new("x");
        apply(&mut first);
        assert!(first.get_envs().any(|(k, _)| k == "LARP_BENCH_RUN"));
        let mut second = std::process::Command::new("x");
        apply(&mut second);
        assert!(second.get_envs().next().is_none(), "a later start carries nothing");
    }
}
