//! A guided test routine: the launcher runs the game once per chosen
//! variant (a set of `LARP_*` variables), keeps that run's part of
//! `launcher.log` and a sample of the game's memory every 15 seconds, and
//! packs everything into one zip on the desktop once the last run is over.
//!
//! The variables of a variant are applied to the game's environment only
//! while a run of the session is being started ([`apply`]). They replace
//! the launcher's own CPU and memory tuning for that run, so that each
//! run differs from the others in the variant alone.

use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    config::Config,
    diagnostics::Redactor,
    process::{EIGHT_CORE_ENV, LEANEST_ENV, LEAN_ENV},
};

/// Set in every run, to make the logs tell what a variant changed.
const EXTRA: [(&str, &str); 3] =
    [("LARP_SUBMIT_STAGES", "1"), ("LARP_HITCH_MS", "36"), ("LARP_INFLATE_STATS", "1")];

struct Variant {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    default_on: bool,
    env: &'static [(&'static str, &'static str)],
}

const VARIANTS: [Variant; 8] = [
    Variant {
        id: "default",
        name: "Default",
        description: "No tuning. The reference for every other run.",
        default_on: true,
        env: &[],
    },
    Variant {
        id: "eight-core",
        name: "CPU tuning: 8-core CPU",
        description: "The 8-core profile of the CPU tuning setting.",
        default_on: true,
        env: &EIGHT_CORE_ENV,
    },
    Variant {
        id: "lean",
        name: "Memory saving: Lean",
        description: "Holds back less memory for streaming.",
        default_on: true,
        env: &LEAN_ENV,
    },
    Variant {
        id: "threads-6",
        name: "Translator threads: 6",
        description: "Fewer threads translating the game's command lists.",
        default_on: true,
        env: &[("LARP_THIN_THREADS", "6")],
    },
    Variant {
        id: "threads-10",
        name: "Translator threads: 10",
        description: "More threads translating the game's command lists.",
        default_on: true,
        env: &[("LARP_THIN_THREADS", "10")],
    },
    Variant {
        id: "leanest",
        name: "Memory saving: Leanest",
        description: "Lean, and fewer pipelines kept ready. Watch for hitches in new areas.",
        default_on: false,
        env: &LEANEST_ENV,
    },
    Variant {
        id: "priority-normal",
        name: "Translator priority: normal",
        description: "The translator threads no longer run above normal priority.",
        default_on: false,
        env: &[("LARP_THIN_PRIORITY", "normal")],
    },
    Variant {
        id: "no-lighting-boost",
        name: "No lighting boost",
        description: "The lighting threads keep their normal priority.",
        default_on: false,
        env: &[("LARP_LIGHTING_BOOST", "0")],
    },
];

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Pending,
    Running,
    Done,
}

struct Run {
    variant: &'static Variant,
    status: Status,
    secs: u64,
    samples: usize,
    log_bytes: u64,
}

struct Active {
    log_from: u64,
    since: Instant,
    stop: Arc<AtomicBool>,
    sampler: Option<thread::JoinHandle<Vec<(u64, u64, u64)>>>,
    redactor: Redactor,
}

struct Session {
    dir: PathBuf,
    started: SystemTime,
    runs: Vec<Run>,
    active: Option<Active>,
    zip: Option<PathBuf>,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn session() -> std::sync::MutexGuard<'static, Option<Session>> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogEntry {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    default_on: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RunView {
    id: &'static str,
    name: &'static str,
    status: Status,
    secs: u64,
    samples: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct View {
    /// `idle`, `ready` (a run is next), `running` or `done`.
    phase: &'static str,
    catalog: Vec<CatalogEntry>,
    runs: Vec<RunView>,
    zip: Option<String>,
}

fn view() -> View {
    let catalog = VARIANTS
        .iter()
        .map(|v| CatalogEntry { id: v.id, name: v.name, description: v.description, default_on: v.default_on })
        .collect();
    let guard = session();
    let Some(s) = guard.as_ref() else {
        return View { phase: "idle", catalog, runs: Vec::new(), zip: None };
    };
    let phase = if s.zip.is_some() {
        "done"
    } else if s.active.is_some() {
        "running"
    } else {
        "ready"
    };
    let runs = s
        .runs
        .iter()
        .map(|r| RunView { id: r.variant.id, name: r.variant.name, status: r.status, secs: r.secs, samples: r.samples })
        .collect();
    View { phase, catalog, runs, zip: s.zip.as_ref().map(|p| p.display().to_string()) }
}

fn emit(app: &AppHandle) {
    let _ = app.emit("bench-state", view());
}

pub(crate) fn state() -> View {
    view()
}

/// Opens a session for the variants `ids` (in the order of the catalog).
pub(crate) fn start(app: &AppHandle, base: &Path, ids: &[String]) -> Result<View> {
    let mut guard = session();
    ensure!(guard.as_ref().is_none_or(|s| s.zip.is_some()), "A test session is already open");
    let runs: Vec<Run> = VARIANTS
        .iter()
        .filter(|v| ids.iter().any(|id| id == v.id))
        .map(|variant| Run { variant, status: Status::Pending, secs: 0, samples: 0, log_bytes: 0 })
        .collect();
    ensure!(!runs.is_empty(), "Choose at least one variant");
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let dir = base.join("tests").join(format!("session-{stamp}"));
    fs::create_dir_all(&dir).context("Creating the test session folder")?;
    *guard = Some(Session { dir, started: SystemTime::now(), runs, active: None, zip: None });
    drop(guard);
    emit(app);
    Ok(view())
}

/// Forgets the session (what it wrote stays on disk).
pub(crate) fn reset(app: &AppHandle) -> Result<View> {
    let mut guard = session();
    ensure!(guard.as_ref().is_none_or(|s| s.active.is_none()), "A run is still going. Close the game first.");
    *guard = None;
    drop(guard);
    emit(app);
    Ok(view())
}

/// Before the next run is started: its variables apply from now on, the log
/// is marked where the run begins and the memory sampling starts.
pub(crate) fn prepare(base: &Path, config: &Config) -> Result<()> {
    let mut guard = session();
    let s = guard.as_mut().context("No test session is open")?;
    ensure!(s.zip.is_none(), "The test session is finished");
    ensure!(s.active.is_none(), "A run is already going");
    ensure!(s.runs.iter().any(|r| r.status == Status::Pending), "Every run is done");
    let log = base.join("logs").join("launcher.log");
    let log_from = fs::metadata(&log).map_or(0, |m| m.len());
    let stop = Arc::new(AtomicBool::new(false));
    let exe = config.paths.larp_exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let sampler = {
        let stop = stop.clone();
        thread::Builder::new().name("test-memory".into()).spawn(move || sample_loop(&exe, &stop)).ok()
    };
    let at = s.runs.iter().position(|r| r.status == Status::Pending).unwrap_or(0);
    s.runs[at].status = Status::Running;
    s.active = Some(Active {
        log_from,
        since: Instant::now(),
        stop,
        sampler,
        redactor: Redactor::new(&config.paths, base),
    });
    Ok(())
}

/// The game could not be started: the run is as before.
pub(crate) fn abort_run(app: &AppHandle) {
    let mut guard = session();
    if let Some(s) = guard.as_mut() {
        if let Some(active) = s.active.take() {
            active.stop.store(true, Ordering::Relaxed);
            if let Some(h) = active.sampler {
                let _ = h.join();
            }
        }
        for r in &mut s.runs {
            if r.status == Status::Running {
                r.status = Status::Pending;
            }
        }
    }
    drop(guard);
    emit(app);
}

/// Adds the running variant's variables to the game's environment.
pub(crate) fn apply(child: &mut Command) {
    let guard = session();
    let Some(s) = guard.as_ref() else { return };
    if s.active.is_none() {
        return;
    }
    let Some(run) = s.runs.iter().find(|r| r.status == Status::Running) else { return };
    // Whatever any variant sets is cleared first: the machine's own settings
    // of them (and the launcher's) must not leak into a run.
    for v in &VARIANTS {
        for (key, _) in v.env {
            child.env_remove(key);
        }
    }
    for (key, value) in EXTRA.iter().chain(run.variant.env.iter()) {
        child.env(key, value);
    }
}

/// The game of the running test run has ended: its log and memory samples
/// are saved, and the last run closes the session.
pub(crate) fn run_ended(app: &AppHandle, base: &Path) {
    let finished = {
        let mut guard = session();
        let Some(s) = guard.as_mut() else { return };
        let Some(active) = s.active.take() else { return };
        active.stop.store(true, Ordering::Relaxed);
        let samples = active.sampler.and_then(|h| h.join().ok()).unwrap_or_default();
        let Some(at) = s.runs.iter().position(|r| r.status == Status::Running) else { return };
        let n = at + 1;
        let id = s.runs[at].variant.id;
        let secs = active.since.elapsed().as_secs();
        let log_name = format!("run-{n}-{id}.log");
        let log_bytes = save_log(&base.join("logs").join("launcher.log"), active.log_from, &s.dir.join(&log_name), &active.redactor)
            .unwrap_or(0);
        let ram_name = format!("run-{n}-{id}-memory.csv");
        let _ = save_samples(&s.dir.join(&ram_name), &samples);
        let run = &mut s.runs[at];
        run.status = Status::Done;
        run.secs = secs;
        run.samples = samples.len();
        run.log_bytes = log_bytes;
        s.runs.iter().all(|r| r.status == Status::Done)
    };
    if finished {
        let _ = finish(app);
    }
    emit(app);
}

/// Packs the session into a zip on the desktop (what is done so far).
pub(crate) fn finish(app: &AppHandle) -> Result<View> {
    let mut guard = session();
    let s = guard.as_mut().context("No test session is open")?;
    ensure!(s.active.is_none(), "A run is still going. Close the game first.");
    if s.zip.is_none() {
        let desktop = app.path().desktop_dir().context("Could not locate the desktop folder")?;
        let stamp = s.started.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let zip = desktop.join(format!("vodka-test-{stamp}.zip"));
        write_summary(s)?;
        pack(&s.dir, &zip)?;
        s.zip = Some(zip);
    }
    drop(guard);
    emit(app);
    Ok(view())
}

pub(crate) fn zip_folder() -> Option<PathBuf> {
    session().as_ref().and_then(|s| s.zip.as_ref()).and_then(|z| z.parent().map(Path::to_path_buf))
}

fn save_log(from: &Path, offset: u64, to: &Path, redactor: &Redactor) -> Result<u64> {
    let mut file = File::open(from).context("Opening launcher.log")?;
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut out = File::create(to)?;
    for line in text.lines() {
        writeln!(out, "{}", redactor.line(line))?;
    }
    Ok(bytes.len() as u64)
}

fn save_samples(to: &Path, samples: &[(u64, u64, u64)]) -> Result<()> {
    let mut out = File::create(to)?;
    writeln!(out, "seconds;private_mb;working_set_mb")?;
    for (secs, private, working) in samples {
        writeln!(out, "{secs};{private};{working}")?;
    }
    Ok(())
}

fn write_summary(s: &Session) -> Result<()> {
    let hardware = crate::hardware::detect();
    let runs: Vec<_> = s
        .runs
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let env: Vec<String> =
                EXTRA.iter().chain(r.variant.env.iter()).map(|(k, v)| format!("{k}={v}")).collect();
            serde_json::json!({
                "run": i + 1,
                "id": r.variant.id,
                "name": r.variant.name,
                "done": r.status == Status::Done,
                "seconds": r.secs,
                "memorySamples": r.samples,
                "logBytes": r.log_bytes,
                "environment": env,
            })
        })
        .collect();
    let summary = serde_json::json!({
        "launcherVersion": env!("CARGO_PKG_VERSION"),
        "hardware": hardware,
        "processor": std::env::var("PROCESSOR_IDENTIFIER").ok(),
        "logicalProcessors": std::env::var("NUMBER_OF_PROCESSORS").ok(),
        "runs": runs,
        "note": "Logs are redacted (paths and names) by the launcher. Memory columns are the game's private and working set sizes in MB.",
    });
    fs::write(s.dir.join("session.json"), serde_json::to_vec_pretty(&summary)?)?;
    Ok(())
}

fn pack(dir: &Path, zip: &Path) -> Result<()> {
    let mut writer = zip::ZipWriter::new(File::create(zip).context("Creating the zip on the desktop")?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut names: Vec<_> = fs::read_dir(dir)?.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    names.sort();
    for path in names.iter().filter(|p| p.is_file()) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        writer.start_file(name, options)?;
        writer.write_all(&fs::read(path)?)?;
    }
    writer.finish()?;
    Ok(())
}

/// The game's private and working set size in MB every 15 seconds until
/// `stop`, as (seconds since the start, private, working set).
fn sample_loop(exe: &str, stop: &AtomicBool) -> Vec<(u64, u64, u64)> {
    let begun = Instant::now();
    let mut samples = Vec::new();
    let mut next = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        if Instant::now() >= next {
            if let Some((private, working)) = memory_of(exe) {
                samples.push((begun.elapsed().as_secs(), private, working));
            }
            next += Duration::from_secs(15);
        }
        thread::sleep(Duration::from_millis(500));
    }
    samples
}

#[cfg(windows)]
fn memory_of(exe: &str) -> Option<(u64, u64)> {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
            },
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX},
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };
    // SAFETY: plain queries on structures sized as the calls ask.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut pid = None;
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(exe) {
                    pid = Some(entry.th32ProcessID);
                    break;
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid?).ok()?;
        let mut counters = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let got = GetProcessMemoryInfo(
            process,
            (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        );
        let _ = CloseHandle(process);
        got.ok()?;
        Some((counters.PrivateUsage as u64 >> 20, counters.WorkingSetSize as u64 >> 20))
    }
}

#[cfg(not(windows))]
fn memory_of(_exe: &str) -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_has_unique_ids_and_only_game_variables() {
        for (i, v) in VARIANTS.iter().enumerate() {
            assert!(VARIANTS[i + 1..].iter().all(|other| other.id != v.id), "{} twice", v.id);
            assert!(v.env.iter().all(|(k, _)| k.starts_with("LARP_")), "{}", v.id);
        }
        assert!(VARIANTS.iter().any(|v| v.default_on && v.env.is_empty()), "no plain reference run");
    }

    #[test]
    fn samples_and_files_end_up_in_one_zip() {
        let dir = tempfile::tempdir().unwrap();
        save_samples(&dir.path().join("run-1-default-memory.csv"), &[(0, 100, 80), (15, 120, 90)]).unwrap();
        fs::write(dir.path().join("session.json"), b"{}").unwrap();
        let out = tempfile::tempdir().unwrap();
        let zip = out.path().join("test.zip");
        pack(dir.path(), &zip).unwrap();
        let mut archive = zip::ZipArchive::new(File::open(&zip).unwrap()).unwrap();
        let mut names: Vec<_> = (0..archive.len()).map(|i| archive.by_index(i).unwrap().name().to_owned()).collect();
        names.sort();
        assert_eq!(names, ["run-1-default-memory.csv", "session.json"]);
        let mut csv = String::new();
        archive.by_name("run-1-default-memory.csv").unwrap().read_to_string(&mut csv).unwrap();
        assert!(csv.starts_with("seconds;private_mb;working_set_mb\n0;100;80\n15;120;90"));
    }
}
