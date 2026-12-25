//! Hustler, the second engine (`engines/hustler`). Its programs lie in
//! `hustler` beside the VODKA core, and what they make of the player's own
//! game lies there and in `hustler` of the cache folder. Nothing of VODKA's is
//! changed, and saves are never touched here.
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::SystemTime,
};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use tauri::{State as AppState, async_runtime};

use crate::{
    Launcher, Reply, begin_operation,
    config::{self, Config, GAME_EXE},
    instance, process, reply, save_import, settings,
};

const FOLDER: &str = "hustler";
const MAKER: &str = "hustler.exe";
const SHADERS: &str = "shadermaker.exe";
const PROGRAMS: [&str; 3] = [MAKER, "hustler_game.dll", SHADERS];
/// The player's own game as a Windows program. Hustler wants this name.
const GAME: &str = "larp.exe";
const PACK: &str = "render.pack";
const MARKER: &str = "setup.json";
const DIRECT3D: &str = "D3D12/D3D12Core.dll";

struct Places {
    programs: PathBuf,
    cache: PathBuf,
}

impl Places {
    fn of(config: &Config, root: &Path) -> Self {
        Self { programs: root.join(FOLDER), cache: config.paths.cache_dir.join(FOLDER) }
    }

    fn pack(&self) -> PathBuf {
        self.cache.join(PACK)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum State {
    /// The programs are not there.
    Missing,
    NeedsSetup,
    Ready,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    state: State,
    /// It was set up, for another version of Hustler or of the game.
    changed: bool,
    folder: PathBuf,
}

type Stamp = BTreeMap<String, (u64, u64)>;

/// Sizes and times of everything a setup depends on or makes. Hashing the game
/// at every look would take seconds; Hustler itself checks the build it is for.
fn stamp(config: &Config, places: &Places) -> Option<Stamp> {
    let game = &config.paths.game_dir;
    let made = [("larp.exe", places.programs.join(GAME)), ("render.pack", places.pack())];
    PROGRAMS
        .into_iter()
        .map(|name| (name, places.programs.join(name)))
        .chain([GAME_EXE, "shaders.rpf"].map(|name| (name, game.join(name))))
        .chain(made)
        .map(|(name, path)| {
            let meta = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
            let time = meta.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?;
            Some((name.to_owned(), (meta.len(), time.as_secs())))
        })
        .collect()
}

pub(crate) fn status(config: &Config, root: &Path) -> Status {
    let places = Places::of(config, root);
    let marker = fs::read(places.programs.join(MARKER)).ok();
    let state = if !PROGRAMS.iter().all(|name| places.programs.join(name).is_file()) {
        State::Missing
    } else if places.programs.join(DIRECT3D).is_file()
        && marker.as_deref().and_then(|bytes| serde_json::from_slice::<Stamp>(bytes).ok())
            .is_some_and(|done| stamp(config, &places) == Some(done))
    {
        State::Ready
    } else {
        State::NeedsSetup
    };
    Status {
        state,
        changed: state == State::NeedsSetup && marker.is_some(),
        folder: places.programs,
    }
}

/// No variable of the user's own reaches Hustler: many of VODKA's mean something else to it.
fn managed(name: &OsStr) -> bool {
    let name = name.to_string_lossy().to_ascii_uppercase();
    name.starts_with("LARP_") || name.starts_with("HUSTLER_")
}

fn command(places: &Places, program: &str, inherited: impl Iterator<Item = OsString>) -> Command {
    let mut command = process::command(places.programs.join(program));
    command.current_dir(&places.programs);
    for name in inherited.filter(|name| managed(name)) {
        command.env_remove(name);
    }
    command
}

fn inherited() -> impl Iterator<Item = OsString> {
    std::env::vars_os().map(|(name, _)| name)
}

pub(crate) struct Step {
    pub(crate) message: &'static str,
    pub(crate) command: Command,
}

/// Puts what the setup needs in place and says what has to run. Each program
/// skips what an earlier, stopped setup has finished.
pub(crate) fn setup(config: &Config, root: &Path) -> Result<Vec<Step>> {
    let places = Places::of(config, root);
    config::validate_path("gameDir", &config.paths.game_dir)?;
    ensure!(
        status(config, root).state != State::Missing,
        "Hustler is not installed. Unpack its archive into {}.",
        root.display()
    );
    ensure!(
        config.paths.game_dir.join("shaders.rpf").is_file(),
        "The game folder has no shaders.rpf. Hustler needs it."
    );
    ensure!(
        has_c_runtime(),
        "Install the Microsoft Visual C++ Redistributable (x64), then set up Hustler again."
    );
    config::writable_dir(&config.paths.cache_dir)?;
    fs::create_dir_all(&places.cache)?;
    // The launcher's own verified copy. Hustler loads it from beside its program.
    let ours = root.join(DIRECT3D);
    ensure!(
        crate::runtimes::verified(root, "agility"),
        "Install Direct3D 12 Agility SDK in System → Runtimes, then set up Hustler again."
    );
    let theirs = places.programs.join(DIRECT3D);
    if fs::read(&theirs).ok() != Some(fs::read(&ours)?) {
        fs::create_dir_all(theirs.parent().unwrap())?;
        fs::copy(&ours, &theirs).with_context(|| format!("Copying {}", ours.display()))?;
    }
    let game = &config.paths.game_dir;
    let mut program = command(&places, MAKER, inherited());
    program.arg("pc-program").arg(game.join(GAME_EXE)).arg(places.programs.join(GAME));
    let mut shaders = command(&places, SHADERS, inherited());
    shaders.arg("make").arg(game).arg(places.pack()).arg("--cache").arg(&places.cache);
    Ok(vec![
        Step { message: "Preparing the game for Hustler", command: program },
        Step { message: "Preparing Hustler's shaders", command: shaders },
    ])
}

/// Notes a setup that went through.
pub(crate) fn finish(config: &Config, root: &Path) -> Result<()> {
    let places = Places::of(config, root);
    let done = stamp(config, &places).context("Hustler's setup left files out. Check Logs.")?;
    settings::atomic_write(&places.programs.join(MARKER), &serde_json::to_vec(&done)?)
}

fn has_c_runtime() -> bool {
    let Some(windows) = std::env::var_os("SystemRoot") else { return false };
    let system = Path::new(&windows).join("System32");
    ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"]
        .iter()
        .all(|name| system.join(name).is_file())
}

/// The command for Play. The saves are backed up before the first one.
pub(crate) fn play(config: &Config, root: &Path, nvidia: bool) -> Result<Command> {
    let state = status(config, root);
    ensure!(
        state.state == State::Ready,
        if state.changed {
            "Hustler or the game has changed. Set up Hustler again on the Play page."
        } else {
            "Set up Hustler first on the Play page."
        }
    );
    config::validate_path("gameDir", &config.paths.game_dir)?;
    let data = config::data_dir(&config.paths.data_dir)?;
    config::writable_dir(&config.paths.cache_dir)?;
    save_import::before_engine(&data)
        .context("Hustler did not start because your saves could not be backed up")?;
    Ok(play_command(config, root, &data, nvidia, inherited()))
}

fn play_command(
    config: &Config,
    root: &Path,
    data: &Path,
    nvidia: bool,
    inherited: impl Iterator<Item = OsString>,
) -> Command {
    let places = Places::of(config, root);
    let (paths, launch) = (&config.paths, &config.launch);
    let mut child = command(&places, GAME, inherited);
    child
        .env("LARP_GAME_DIR", &paths.game_dir)
        .env("LARP_DATA_DIR", data)
        .env("LARP_CACHE_DIR", &places.cache)
        .env("LARP_PC_RENDER_PACK", places.pack())
        // Without it the file would be made in the program's folder, and go with it.
        .env(
            "LARP_MNK_BINDINGS",
            crate::bindings::resolve_path(&paths.bindings, &paths.game_dir, data, root),
        )
        .env("LARP_NO_MODS", "1")
        .env("LARP_CONSOLE", &launch.console)
        .env(
            "LARP_RESOLUTION",
            if launch.resolution == settings::DEFAULT { "auto" } else { &launch.resolution },
        )
        .env("LARP_DSTORAGE_CACHE_GB", launch.dstorage_cache_gb.unwrap_or(15).to_string())
        .env("LARP_RAIN_FIX", if launch.rain_fix { "1" } else { "0" });
    if nvidia {
        for (folder, file, wanted, path) in [
            ("dlss", "nvngx_dlss.dll", "LARP_PC_DLSS", "LARP_DLSS_PATH"),
            ("streamline", "sl.interposer.dll", "LARP_PC_STREAMLINE", "LARP_PC_STREAMLINE_PATH"),
        ] {
            if let Some(dir) = process::resolve_runtime_dir(root, &paths.game_dir, folder, file) {
                child.env(wanted, "1").env(path, dir);
            }
        }
        if launch.dlss_preset != settings::DEFAULT {
            child.env("LARP_DLSS_PRESET", &launch.dlss_preset);
        }
    }
    let owned = launch.owned();
    if !owned.is_empty() {
        child.env("LARP_OWNED", owned);
    }
    if !launch.game_language.is_empty() && launch.game_language != "auto" {
        child.env("LARP_GAME_LANGUAGE", &launch.game_language);
    }
    if let Some(mb) = launch.stream_budget {
        child.env("LARP_STREAM_BUDGET_MB", mb.to_string());
    }
    if launch.subrender_workers != 0 {
        child.env("LARP_SUBRENDER_WORKERS", launch.subrender_workers.to_string());
    }
    if launch.weather_fix {
        child.env("LARP_WEATHER_FIX", "1");
    }
    if !launch.allow_tearing {
        child.env("LARP_NO_TEARING", "1");
    }
    if !launch.ds_triggers {
        child.env("LARP_DS_TRIGGERS", "0");
    }
    if !launch.ds_haptics {
        child.env("LARP_DS_HAPTICS", "0");
    }
    if matches!(launch.ds_trigger_strength.as_str(), "strong" | "medium" | "weak" | "off") {
        child.env("LARP_DS_TRIGGER_STRENGTH", &launch.ds_trigger_strength);
    }
    if !launch.ds_lightbar.is_empty() && launch.ds_lightbar != "dynamic" {
        child.env("LARP_DS_LIGHTBAR", &launch.ds_lightbar);
    }
    if launch.skip_intro {
        child.arg("-skipToIIS");
    }
    child
}

/// Deletes the programs and what they made. Checks both folders before it touches one.
fn remove(config: &Config, root: &Path) -> Result<()> {
    let places = Places::of(config, root);
    let mut there = Vec::new();
    for dir in [&places.programs, &places.cache] {
        if !dir.is_absolute() || !fs::exists(dir)? && fs::symlink_metadata(dir).is_err() {
            continue;
        }
        ensure!(
            save_import::plain_dir(dir),
            "{} is a link or no folder. Remove it yourself.",
            dir.display()
        );
        let real = dir.canonicalize()?;
        for kept in [&config.paths.data_dir, &config.paths.game_dir, &config.paths.bindings] {
            ensure!(
                kept.as_os_str().is_empty()
                    || !kept.canonicalize().is_ok_and(|kept| kept.starts_with(&real)),
                "{} contains {}. Nothing was removed.",
                dir.display(),
                kept.display()
            );
        }
        there.push(dir);
    }
    for dir in there {
        fs::remove_dir_all(dir).with_context(|| format!("Removing {}", dir.display()))?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn hustler_status(config: Config) -> Reply<Status> {
    async_runtime::spawn_blocking(move || {
        reply(process::runtime_dir(&config.paths.larp_exe).map(|root| status(&config, &root)))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn remove_hustler(state: AppState<'_, Launcher>, config: Config) -> Reply<Status> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let (_operation, _settings) = begin_operation(&state, "An installation is already in progress")?;
        if state.runner.busy() {
            return Err("Stop the active operation first".into());
        }
        reply((|| {
            let root = process::runtime_dir(&config.paths.larp_exe)?;
            let _installation = instance::lock_install(&root)?;
            remove(&config, &root)?;
            Ok(status(&config, &root))
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Pc {
        _temp: tempfile::TempDir,
        root: PathBuf,
        config: Config,
    }

    fn write(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn pc() -> Pc {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        let mut config = Config { engine: "hustler".into(), ..Config::default() };
        config.paths.game_dir = base.join("game");
        config.paths.data_dir = base.join("data");
        config.paths.cache_dir = base.join("cache");
        let root = base.join("launcher");
        config.paths.larp_exe = root.join("vodka-continued.exe");
        write(root.join("vodka-continued.exe"), "core");
        for name in [GAME_EXE, "shaders.rpf"] {
            write(base.join("game").join(name), name);
        }
        fs::create_dir_all(base.join("data")).unwrap();
        fs::create_dir_all(base.join("cache")).unwrap();
        Pc { root, config, _temp: temp }
    }

    fn unpack(pc: &Pc) {
        for name in PROGRAMS {
            write(pc.root.join(FOLDER).join(name), name);
        }
    }

    fn set_up(pc: &Pc) {
        unpack(pc);
        write(pc.root.join(FOLDER).join(DIRECT3D), "d3d");
        write(pc.root.join(FOLDER).join(GAME), "made");
        write(pc.config.paths.cache_dir.join(FOLDER).join(PACK), "pack");
        finish(&pc.config, &pc.root).unwrap();
    }

    fn save(pc: &Pc) -> PathBuf {
        let file = pc.config.paths.data_dir.join(save_import::TITLE).join("saves/slot");
        write(file.clone(), "save");
        file
    }

    fn variables(command: &Command) -> BTreeMap<String, Option<String>> {
        let text = |value: &OsStr| value.to_string_lossy().into_owned();
        command.get_envs().map(|(name, value)| (text(name), value.map(text))).collect()
    }

    #[test]
    fn the_state_follows_the_files() {
        let pc = pc();
        let now = || status(&pc.config, &pc.root);
        assert_eq!(now().state, State::Missing);
        unpack(&pc);
        assert_eq!((now().state, now().changed), (State::NeedsSetup, false));
        // A stopped setup leaves no note.
        assert!(finish(&pc.config, &pc.root).is_err());
        set_up(&pc);
        assert_eq!((now().state, now().changed), (State::Ready, false));
        // A new version of the engine or the game.
        for file in [pc.root.join(FOLDER).join(MAKER), pc.config.paths.game_dir.join("shaders.rpf")] {
            let before = fs::read(&file).unwrap();
            fs::write(&file, "another version").unwrap();
            assert_eq!((now().state, now().changed), (State::NeedsSetup, true), "{}", file.display());
            fs::write(&file, before).unwrap();
            set_up(&pc);
        }
        fs::remove_file(pc.config.paths.cache_dir.join(FOLDER).join(PACK)).unwrap();
        assert_eq!(now().state, State::NeedsSetup);
    }

    #[test]
    fn setup_names_what_is_missing() {
        let pc = pc();
        let why = || setup(&pc.config, &pc.root).err().unwrap().to_string();
        assert!(why().starts_with("Hustler is not installed"));
        unpack(&pc);
        // No Direct3D of Microsoft's beside the core.
        assert!(why().contains("System → Runtimes") || why().contains("Visual C++"));
        fs::remove_file(pc.config.paths.game_dir.join("shaders.rpf")).unwrap();
        assert!(why().contains("shaders.rpf"));
    }

    #[test]
    fn play_starts_hustler_with_its_own_variables_only() {
        let mut pc = pc();
        pc.config.launch.skip_intro = true;
        pc.config.launch.resolution = "2560x1440".into();
        pc.config.launch.ds_triggers = false;
        write(pc.root.join("dlss/nvngx_dlss.dll"), "dlss");
        let user = ["LARP_PC_SCALE", "larp_set", "HUSTLER_AFTER", "PATH"].map(OsString::from);
        let data = &pc.config.paths.data_dir;
        let start = |nvidia| play_command(&pc.config, &pc.root, data, nvidia, user.clone().into_iter());
        let command = start(true);
        assert_eq!(command.get_program(), pc.root.join("hustler/larp.exe"));
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["-skipToIIS"]);
        let variables = variables(&command);
        for gone in ["LARP_PC_SCALE", "larp_set", "HUSTLER_AFTER"] {
            assert_eq!(variables[gone], None, "{gone}");
        }
        assert!(!variables.contains_key("PATH"));
        let text = |path: PathBuf| Some(path.to_string_lossy().into_owned());
        let cache = pc.config.paths.cache_dir.join("hustler");
        for (name, value) in [
            ("LARP_CACHE_DIR", text(cache.clone())),
            ("LARP_PC_RENDER_PACK", text(cache.join("render.pack"))),
            ("LARP_DATA_DIR", text(data.clone())),
            ("LARP_NO_MODS", Some("1".into())),
            ("LARP_RESOLUTION", Some("2560x1440".into())),
            ("LARP_DSTORAGE_CACHE_GB", Some("15".into())),
            ("LARP_DS_TRIGGERS", Some("0".into())),
            ("LARP_PC_DLSS", Some("1".into())),
            ("LARP_DLSS_PATH", text(pc.root.join("dlss"))),
        ] {
            assert_eq!(variables[name], value, "{name}");
        }
        // Never in the folder that is removed with the engine.
        assert!(!variables["LARP_MNK_BINDINGS"].as_ref().unwrap().contains("hustler"));
        assert!(!variables.contains_key("LARP_PC_STREAMLINE"));
        assert!(!self::variables(&start(false)).contains_key("LARP_PC_DLSS"));
    }

    #[test]
    fn saves_are_backed_up_once_before_the_first_start() {
        let pc = pc();
        assert!(play(&pc.config, &pc.root, false).is_err(), "not set up");
        set_up(&pc);
        let slot = save(&pc);
        let title = slot.ancestors().nth(2).unwrap().to_owned();
        let backups = || {
            fs::read_dir(&title).unwrap().flatten()
                .filter(|entry| entry.file_name().to_string_lossy().starts_with("saves-backup")).count()
        };
        play(&pc.config, &pc.root, false).unwrap();
        play(&pc.config, &pc.root, false).unwrap();
        assert_eq!(backups(), 1);
        assert_eq!(fs::read_to_string(slot).unwrap(), "save");
    }

    #[test]
    fn removal_takes_the_engine_and_keeps_everything_else() {
        let pc = pc();
        set_up(&pc);
        let slot = save(&pc);
        let warm = pc.config.paths.cache_dir.join("vodka-pipelines");
        write(warm.clone(), "warm");
        remove(&pc.config, &pc.root).unwrap();
        assert_eq!(status(&pc.config, &pc.root).state, State::Missing);
        assert!(!pc.root.join(FOLDER).exists() && !pc.config.paths.cache_dir.join(FOLDER).exists());
        for kept in [slot, warm, pc.config.paths.larp_exe.clone()] {
            assert!(kept.is_file(), "{}", kept.display());
        }
        remove(&pc.config, &pc.root).unwrap();
    }

    #[test]
    fn removal_refuses_a_folder_with_saves_or_a_link() {
        let mut pc = pc();
        set_up(&pc);
        pc.config.paths.data_dir = pc.root.join(FOLDER).join("data");
        let slot = save(&pc);
        assert!(remove(&pc.config, &pc.root).unwrap_err().to_string().contains("Nothing was removed"));
        assert!(slot.is_file() && pc.config.paths.cache_dir.join(FOLDER).is_dir());

        let pc = self::pc();
        let elsewhere = pc.root.with_file_name("elsewhere");
        write(elsewhere.join("mine.txt"), "mine");
        let link = pc.root.join(FOLDER);
        assert!(process::command("cmd.exe").args(["/c", "mklink", "/j"]).arg(&link).arg(&elsewhere)
            .output().unwrap().status.success());
        assert!(remove(&pc.config, &pc.root).is_err());
        assert!(elsewhere.join("mine.txt").is_file());
    }
}
