//! A camera path: points set in the running game, and an autopilot that
//! steers the character along them with the sticks. Nothing is written into
//! the title; the autopilot reads the camera and sets the pad.
//!
//! Everything here is pure (poses and times are passed in), so it is tested
//! without the game. The session that reads the camera, listens to the keys
//! and measures lives further down.

use std::time::{Duration, Instant};

use super::KeyState;

type V3 = [f32; 3];

/// Where the camera is and which way it looks, from the title's camera
/// matrix (rows right, up, back, position).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pose {
    pub pos: V3,
    pub right: V3,
    pub up: V3,
    pub forward: V3,
}

/// A point of the path: the camera's position and the way it looks there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    pub pos: V3,
    pub forward: V3,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Path {
    pub name: String,
    pub start_point: String,
    pub points: Vec<Point>,
}

/// How hard the sticks follow the view's error (stick per radian). A
/// negative number turns the direction round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Gains {
    pub yaw: f32,
    pub pitch: f32,
}

impl Default for Gains {
    fn default() -> Self {
        Self { yaw: 1.5, pitch: 1.5 }
    }
}

/// The sticks the autopilot asks for and how far the next point is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Steer {
    pub left: (f32, f32),
    pub right: (f32, f32),
    /// On the ground, in world units.
    pub distance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Drive {
    Steer { steer: Steer, at: usize, of: usize, meters_left: f32 },
    Done,
    Blocked,
}

/// A point counts as reached within this distance on the ground.
pub(super) const REACH: f32 = 3.0;
/// No progress of `PROGRESS` in `STUCK` ends the run as blocked.
const PROGRESS: f32 = 1.0;
const STUCK: Duration = Duration::from_secs(8);

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}

/// `a` with the part along `up` taken out: what lies on the ground.
fn ground(a: V3, up: V3) -> V3 {
    sub(a, scale(up, dot(a, up)))
}

/// `a` with length 1, or `None` for a vector too short to give a direction.
fn unit(a: V3) -> Option<V3> {
    let n = length(a);
    (n > 1e-3).then(|| scale(a, 1.0 / n))
}

impl Pose {
    /// The camera matrix's rows: right, up, back (looking along minus back)
    /// and position. Unit rows only; anything else is not a camera.
    pub(super) fn from_matrix(m: &[[f32; 4]; 4]) -> Option<Pose> {
        let row = |i: usize| [m[i][0], m[i][1], m[i][2]];
        let [right, up, back, pos] = [row(0), row(1), row(2), row(3)];
        let finite = [right, up, back, pos].iter().all(|r| r.iter().all(|v| v.is_finite()));
        let unit_rows = [right, up, back].iter().all(|r| (dot(*r, *r) - 1.0).abs() < 0.05);
        (finite && unit_rows).then(|| Pose { pos, right, up, forward: scale(back, -1.0) })
    }
}

pub(super) fn format_path(path: &Path) -> String {
    let mut text = format!("# bench path: {}\n# bench start: {}\n", path.name, path.start_point);
    for p in &path.points {
        text.push_str(&format!(
            "{} {} {} {} {} {}\n",
            p.pos[0], p.pos[1], p.pos[2], p.forward[0], p.forward[1], p.forward[2]
        ));
    }
    text
}

/// A path file. A bad line is refused with its number, a file with fewer than
/// two points with number 1.
pub(super) fn parse_path(text: &str) -> Result<Path, (usize, String)> {
    parse(text, 2)
}

/// [`parse_path`] with the fewest points a file may hold.
fn parse(text: &str, fewest: usize) -> Result<Path, (usize, String)> {
    let mut path = Path { name: String::new(), start_point: String::new(), points: Vec::new() };
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let line = line.trim_start_matches('\u{feff}').trim();
        if let Some(rest) = line.strip_prefix("# bench path:") {
            path.name = rest.trim().to_owned();
        } else if let Some(rest) = line.strip_prefix("# bench start:") {
            path.start_point = rest.trim().to_owned();
        } else if line.is_empty() || line.starts_with('#') {
            continue;
        } else {
            let numbers: Vec<f32> = line
                .split_whitespace()
                .map(|w| w.parse::<f32>().ok().filter(|v| v.is_finite()))
                .collect::<Option<_>>()
                .ok_or((number, format!("a number is wrong: {line}")))?;
            let [x, y, z, fx, fy, fz] = numbers[..] else {
                return Err((number, format!("a point has six numbers: {line}")));
            };
            if length([fx, fy, fz]) < 1e-3 {
                return Err((number, "the view direction is empty".to_owned()));
            }
            path.points.push(Point { pos: [x, y, z], forward: [fx, fy, fz] });
        }
    }
    if path.points.len() < fewest {
        return Err((1, "a path needs at least two points".to_owned()));
    }
    Ok(path)
}

/// The world's up axis as a unit vector: the strongest axis of the camera's
/// up row (a level camera's up is the world's).
pub(super) fn world_up(pose: &Pose) -> V3 {
    let (axis, value) = (0..3)
        .map(|i| (i, pose.up[i]))
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .unwrap_or((2, 1.0));
    let mut up = [0.0; 3];
    up[axis] = value.signum();
    up
}

/// The dead zone of the view's error, in radians.
const DEAD: f32 = 0.03;

fn dead(error: f32) -> f32 {
    if error.abs() < DEAD { 0.0 } else { error }
}

/// The sticks that take the camera toward `target` and turn its view to the
/// target's. The title moves the character relative to the camera, so the left
/// stick is the direction to the point in the camera's right and forward on
/// the ground.
pub(super) fn steer(pose: &Pose, up: V3, target: &Point, last: bool, gains: Gains) -> Steer {
    let to = ground(sub(target.pos, pose.pos), up);
    let distance = length(to);
    let forward = unit(ground(pose.forward, up)).or_else(|| unit(ground(pose.up, up)));
    let right = unit(ground(pose.right, up));
    let mut left = (0.0, 0.0);
    let mut yaw = 0.0;
    if let (Some(forward), Some(right)) = (forward, right) {
        if let Some(dir) = unit(to) {
            let speed = if last { (distance / 5.0).clamp(0.3, 1.0) } else { 1.0 };
            left = (dot(dir, right) * speed, dot(dir, forward) * speed);
        }
        if let Some(view) = unit(ground(target.forward, up)) {
            yaw = dead(dot(view, right).atan2(dot(view, forward)));
        }
    }
    let pitch_of = |f: V3| unit(f).map_or(0.0, |f| dot(f, up).clamp(-1.0, 1.0).asin());
    let pitch = dead(pitch_of(target.forward) - pitch_of(pose.forward));
    Steer {
        left,
        right: ((gains.yaw * yaw).clamp(-1.0, 1.0), (gains.pitch * pitch).clamp(-1.0, 1.0)),
        distance,
    }
}

/// What a press of a path key asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Event {
    Add,
    Remove,
    Toggle,
}

/// Which path keys were down at the last poll.
#[derive(Default)]
pub(super) struct Held {
    f11: bool,
    f12: bool,
}

const F11: u8 = 0x7A;
const F12: u8 = 0x7B;

fn shift(keys: &[KeyState]) -> bool {
    keys.iter().any(|k| matches!(k.virtual_key, 0x10 | 0xA0 | 0xA1))
}

/// The presses since the last poll: F11 starts or stops, F12 adds a point,
/// Shift+F12 removes the last one.
pub(super) fn events(keys: &[KeyState], held: &mut Held) -> Vec<Event> {
    let down = |vk: u8| keys.iter().any(|k| k.virtual_key == vk);
    let (f11, f12) = (down(F11), down(F12));
    let mut out = Vec::new();
    if f11 && !held.f11 {
        out.push(Event::Toggle);
    }
    if f12 && !held.f12 {
        out.push(if shift(keys) { Event::Remove } else { Event::Add });
    }
    (held.f11, held.f12) = (f11, f12);
    out
}

/// The path keys are the layer's, the title is not given them.
pub(super) fn without_path_keys(mut keys: Vec<KeyState>) -> Vec<KeyState> {
    keys.retain(|k| k.virtual_key != F11 && k.virtual_key != F12);
    keys
}

pub(super) struct Autopilot {
    points: Vec<Point>,
    next: usize,
    gains: Gains,
    up: Option<V3>,
    best: f32,
    since: Instant,
}

impl Autopilot {
    /// The walk starts at the first point (the character stands there) and
    /// goes to the second.
    pub(super) fn new(points: Vec<Point>, gains: Gains, now: Instant) -> Self {
        Self { points, next: 1, gains, up: None, best: f32::MAX, since: now }
    }

    /// A walk to one point, from wherever the camera is: the way to a path's
    /// first point before the measured run starts.
    pub(super) fn to_point(point: Point, gains: Gains, now: Instant) -> Self {
        Self { points: vec![point], next: 0, gains, up: None, best: f32::MAX, since: now }
    }

    pub(super) fn tick(&mut self, now: Instant, pose: &Pose) -> Drive {
        let up = *self.up.get_or_insert_with(|| world_up(pose));
        let on_ground = |p: &Point| length(ground(sub(p.pos, pose.pos), up));
        while self.next < self.points.len() && on_ground(&self.points[self.next]) < REACH {
            self.next += 1;
            self.best = f32::MAX;
            self.since = now;
        }
        if self.next >= self.points.len() {
            return Drive::Done;
        }
        let d = on_ground(&self.points[self.next]);
        if d < self.best - PROGRESS {
            self.best = d;
            self.since = now;
        } else if now.saturating_duration_since(self.since) >= STUCK {
            return Drive::Blocked;
        }
        let last = self.next == self.points.len() - 1;
        let steer = steer(pose, up, &self.points[self.next], last, self.gains);
        let rest: f32 = self.points[self.next..]
            .windows(2)
            .map(|w| length(ground(sub(w[1].pos, w[0].pos), up)))
            .sum();
        Drive::Steer { steer, at: self.next, of: self.points.len(), meters_left: d + rest }
    }
}

// ---- the session: the camera, the keys, the file and the measurement ----

use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use larp_gpu::benchrun::Status;

use super::{route, script};

/// The path file, when `LARP_BENCH_PATH` names one (and no input script plays).
static FILE: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    if std::env::var_os("LARP_INPUT_SCRIPT").is_some_and(|p| !p.is_empty()) {
        return None;
    }
    std::env::var_os("LARP_BENCH_PATH").filter(|p| !p.is_empty()).map(PathBuf::from)
});

/// A walk in progress.
struct Walk {
    pilot: Autopilot,
    /// The path; while `approach` is set the pilot walks to its first point
    /// and nothing is measured yet.
    path: Path,
    approach: bool,
    name: String,
    /// The second of the walk the banner shows.
    shown: u64,
    started: Instant,
    /// Since when the camera cannot be read.
    blind_since: Option<Instant>,
}

#[derive(Default)]
struct Session {
    held: Held,
    walk: Option<Walk>,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn session() -> std::sync::MutexGuard<'static, Option<Session>> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

fn gains() -> Gains {
    let read = |key: &str, default: f32| {
        std::env::var(key).ok().and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(default)
    };
    let d = Gains::default();
    Gains { yaw: read("LARP_BENCH_PATH_YAW", d.yaw), pitch: read("LARP_BENCH_PATH_PITCH", d.pitch) }
}

fn camera_pose() -> Option<Pose> {
    larp_gpu::dlssfg::camera_now().and_then(|c| Pose::from_matrix(&c.matrix))
}

fn load_for_editing(file: &std::path::Path) -> Path {
    let name = file.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let fresh = Path { name, start_point: "describe the start point here".to_owned(), points: Vec::new() };
    match std::fs::read_to_string(file) {
        Ok(text) => parse(&text, 0).unwrap_or_else(|(line, why)| {
            tracing::warn!(line, why, "camera path: the file is not readable, a new path is started");
            fresh
        }),
        Err(_) => fresh,
    }
}

fn save(file: &std::path::Path, path: &Path) {
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(file, format_path(path)) {
        tracing::warn!(path = %file.display(), %e, "camera path: not written");
    }
}

fn edit(file: &std::path::Path, change: impl FnOnce(&mut Path, Pose)) {
    let Some(pose) = camera_pose() else {
        tracing::warn!("camera path: the title's camera cannot be read, no point is set");
        route::flash(Status::NoCamera);
        return;
    };
    let mut path = load_for_editing(file);
    change(&mut path, pose);
    save(file, &path);
    tracing::info!(points = path.points.len(), "camera path: points");
    route::flash(Status::Points { count: path.points.len() as u32 });
}

/// What the path keys do, and the keys the title keeps.
pub(super) fn keys(keys: Vec<KeyState>) -> Vec<KeyState> {
    let Some(file) = FILE.as_deref() else { return keys };
    let mut slot = session();
    let session = slot.get_or_insert_with(Session::default);
    for event in events(&keys, &mut session.held) {
        match event {
            Event::Add if session.walk.is_none() => {
                edit(file, |path, pose| path.points.push(Point { pos: pose.pos, forward: pose.forward }));
            }
            Event::Remove if session.walk.is_none() => edit(file, |path, _| {
                path.points.pop();
            }),
            Event::Toggle => {
                if session.walk.take().is_some() {
                    script::drive(None);
                    larp_gpu::benchrun::abort();
                    route::flash(Status::Points { count: load_for_editing(file).points.len() as u32 });
                    tracing::info!("camera path: stopped");
                } else {
                    session.walk = start(file);
                }
            }
            _ => {}
        }
    }
    drop(slot);
    without_path_keys(keys)
}

/// F11 with no walk: reads the file again and starts, if the path is good and
/// the camera is readable. The autopilot first goes to the first point, from
/// wherever the camera is; the measured run starts there.
fn start(file: &std::path::Path) -> Option<Walk> {
    let path = match std::fs::read_to_string(file).map_err(|e| (0, e.to_string())).and_then(|t| parse_path(&t)) {
        Ok(path) => path,
        Err((line, why)) => {
            tracing::warn!(line, why, "camera path: not started");
            route::flash(Status::Points { count: load_for_editing(file).points.len() as u32 });
            return None;
        }
    };
    if camera_pose().is_none() {
        tracing::warn!("camera path: the title's camera cannot be read, not started");
        route::flash(Status::NoCamera);
        return None;
    }
    let now = Instant::now();
    tracing::info!(points = path.points.len(), name = %path.name, "camera path: going to the first point");
    let pilot = Autopilot::to_point(path.points[0], gains(), now);
    Some(Walk { pilot, name: path.name.clone(), path, approach: true, shown: u64::MAX, started: now, blind_since: None })
}

/// Ends a walk: the sticks go back to the host, the result is written.
fn finish(walk: Walk, complete: bool, why: Option<Status>) {
    let (name, measured) = (walk.name.clone(), !walk.approach);
    drop(walk);
    script::drive(None);
    if measured {
        route::write_result(complete, &name);
    }
    if let Some(why) = why {
        route::flash(why);
    }
}

/// Every poll: steers while a walk is going.
pub(super) fn tick(now: Instant) {
    if FILE.is_none() {
        return;
    }
    route::banner_tick(now);
    let mut slot = session();
    let Some(state) = slot.as_mut() else { return };
    let Some(mut walk) = state.walk.take() else { return };
    drop(slot);
    let ended = if !route::focused() {
        tracing::warn!("camera path: the window lost the focus, the run is cut short");
        Some((false, None))
    } else if let Some(pose) = camera_pose() {
        walk.blind_since = None;
        match walk.pilot.tick(now, &pose) {
            Drive::Steer { steer, at, of, meters_left } => {
                script::drive(Some([steer.left, steer.right]));
                let second = now.saturating_duration_since(walk.started).as_secs();
                if walk.shown != second {
                    walk.shown = second;
                    let meters = meters_left.round() as u32;
                    larp_gpu::benchrun::show_status(if walk.approach {
                        Status::Approaching { meters }
                    } else {
                        Status::Walking { point: at as u32 + 1, of: of as u32, meters }
                    });
                }
                None
            }
            Drive::Done if walk.approach => {
                // At the first point: the measured run starts here.
                tracing::info!(name = %walk.name, "camera path: at the first point, the run starts");
                larp_gpu::benchrun::begin(&walk.name);
                walk.pilot = Autopilot::new(walk.path.points.clone(), gains(), now);
                (walk.approach, walk.started, walk.shown) = (false, now, u64::MAX);
                None
            }
            Drive::Done => Some((true, None)),
            Drive::Blocked => {
                tracing::warn!("camera path: no progress, the run is cut short");
                Some((false, Some(Status::Blocked)))
            }
        }
    } else {
        let since = *walk.blind_since.get_or_insert(now);
        (now.saturating_duration_since(since) > Duration::from_secs(5)).then(|| {
            tracing::warn!("camera path: the camera was not readable for 5 s, the run is cut short");
            (false, Some(Status::NoCamera))
        })
    };
    match ended {
        Some((complete, why)) => finish(walk, complete, why),
        None => {
            if let Some(state) = session().as_mut() {
                state.walk = Some(walk);
            }
        }
    }
}

/// The process is ending: a walk in progress is written as cut short.
pub(super) fn on_exit() {
    let walk = session().as_mut().and_then(|s| s.walk.take());
    if let Some(walk) = walk {
        finish(walk, false, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: f32) -> Instant {
        static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *T0.get_or_init(Instant::now) + Duration::from_secs_f32(s)
    }

    /// A pose in a world whose up axis is `up`, looking along `forward`
    /// with `right` to its right.
    fn pose(pos: V3, right: V3, up: V3, forward: V3) -> Pose {
        Pose { pos, right, up, forward }
    }

    /// Z up, looking along +Y.
    fn zup(pos: V3) -> Pose {
        pose(pos, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0])
    }

    fn point(pos: V3, forward: V3) -> Point {
        Point { pos, forward }
    }

    const AHEAD: V3 = [0.0, 1.0, 0.0];

    #[test]
    fn a_pose_comes_from_the_camera_matrix_rows() {
        let m = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0, 0.0],
            [5.0, 6.0, 7.0, 1.0],
        ];
        let p = Pose::from_matrix(&m).unwrap();
        assert_eq!((p.pos, p.right, p.up, p.forward), ([5.0, 6.0, 7.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]));
        let mut nan = m;
        nan[3][0] = f32::NAN;
        assert!(Pose::from_matrix(&nan).is_none());
        let mut flat = m;
        flat[2] = [0.0; 4];
        assert!(Pose::from_matrix(&flat).is_none(), "rows must be unit length");
    }

    fn sample() -> Path {
        Path {
            name: "quarry".into(),
            start_point: "At the motel".into(),
            points: vec![point([0.0, 0.0, 1.0], AHEAD), point([10.5, 20.25, 1.0], [1.0, 0.0, 0.0])],
        }
    }

    #[test]
    fn a_path_round_trips() {
        let text = format_path(&sample());
        assert_eq!(parse_path(&text).unwrap(), sample());
    }

    #[test]
    fn a_path_needs_two_points_and_good_lines() {
        let one = "# bench path: a\n0 0 0 0 1 0\n";
        assert!(parse_path(one).unwrap_err().1.contains("two points"));
        let bad = "# bench path: a\n0 0 0 0 1 0\n1 2 three 0 1 0\n";
        assert_eq!(parse_path(bad).unwrap_err().0, 3);
        let nan = "# bench path: a\n0 0 0 0 1 0\nNaN 2 3 0 1 0\n";
        assert_eq!(parse_path(nan).unwrap_err().0, 3);
        let short = "# bench path: a\n0 0 0 0 1 0\n1 2 3\n";
        assert_eq!(parse_path(short).unwrap_err().0, 3);
    }

    #[test]
    fn the_up_axis_is_found_in_a_z_up_and_a_y_up_world() {
        assert_eq!(world_up(&zup([0.0; 3])), [0.0, 0.0, 1.0]);
        let yup = pose([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]);
        assert_eq!(world_up(&yup), [0.0, 1.0, 0.0]);
    }

    fn steered(p: Pose, target: Point, last: bool) -> Steer {
        steer(&p, world_up(&p), &target, last, Gains::default())
    }

    #[test]
    fn the_left_stick_goes_to_the_point_relative_to_the_camera() {
        let s = steered(zup([0.0; 3]), point([0.0, 10.0, 0.0], AHEAD), false);
        assert!((s.left.0).abs() < 1e-5 && (s.left.1 - 1.0).abs() < 1e-5, "{s:?}");
        assert!((s.distance - 10.0).abs() < 1e-4);
        let back = steered(zup([0.0; 3]), point([0.0, -10.0, 0.0], AHEAD), false);
        assert!((back.left.1 + 1.0).abs() < 1e-5);
        let right = steered(zup([0.0; 3]), point([10.0, 0.0, 0.0], AHEAD), false);
        assert!((right.left.0 - 1.0).abs() < 1e-5 && right.left.1.abs() < 1e-5);
        // Height does not count: a point above is as far as one on the ground.
        let above = steered(zup([0.0; 3]), point([0.0, 10.0, 50.0], AHEAD), false);
        assert!((above.distance - 10.0).abs() < 1e-4);
    }

    #[test]
    fn the_right_stick_turns_the_view_to_the_point_s_view() {
        let same = steered(zup([0.0; 3]), point([0.0, 10.0, 0.0], AHEAD), false);
        assert!(same.right.0.abs() < 1e-5 && same.right.1.abs() < 1e-5);
        let to_right = steered(zup([0.0; 3]), point([0.0, 10.0, 0.0], [0.5, 1.0, 0.0]), false);
        assert!(to_right.right.0 > 0.2, "{to_right:?}");
        let to_left = steered(zup([0.0; 3]), point([0.0, 10.0, 0.0], [-0.5, 1.0, 0.0]), false);
        assert!(to_left.right.0 < -0.2);
        let up = steered(zup([0.0; 3]), point([0.0, 10.0, 0.0], [0.0, 1.0, 0.5]), false);
        assert!(up.right.1 > 0.2 && up.right.0.abs() < 1e-5, "{up:?}");
        let down = steered(zup([0.0; 3]), point([0.0, 10.0, 0.0], [0.0, 1.0, -0.5]), false);
        assert!(down.right.1 < -0.2);
        // A turn of 180 degrees still picks a side and saturates.
        let round = steered(zup([0.0; 3]), point([0.0, 10.0, 0.0], [0.0, -1.0, 0.0]), false);
        assert!(round.right.0.abs() > 0.99);
    }

    #[test]
    fn a_negative_gain_turns_the_stick_round() {
        let p = zup([0.0; 3]);
        let t = point([0.0, 10.0, 0.0], [0.0, 1.0, 0.5]);
        let s = steer(&p, world_up(&p), &t, false, Gains { yaw: 1.5, pitch: -1.5 });
        assert!(s.right.1 < -0.2);
    }

    #[test]
    fn the_last_point_slows_the_walk() {
        let near = steered(zup([0.0; 3]), point([0.0, 1.5, 0.0], AHEAD), true);
        let len = (near.left.0.powi(2) + near.left.1.powi(2)).sqrt();
        assert!((0.3..0.9).contains(&len), "{len}");
        let not_last = steered(zup([0.0; 3]), point([0.0, 1.5, 0.0], AHEAD), false);
        assert!((not_last.left.1 - 1.0).abs() < 1e-5);
    }

    #[test]
    fn it_works_in_a_y_up_world_too() {
        let p = pose([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]);
        let s = steered(p, point([0.0, 3.0, -10.0], [0.0, 0.0, -1.0]), false);
        assert!(s.left.0.abs() < 1e-5 && (s.left.1 - 1.0).abs() < 1e-5, "{s:?}");
        assert!((s.distance - 10.0).abs() < 1e-4);
    }

    fn three() -> Vec<Point> {
        vec![point([0.0, 0.0, 0.0], AHEAD), point([0.0, 20.0, 0.0], AHEAD), point([0.0, 40.0, 0.0], AHEAD)]
    }

    #[test]
    fn the_autopilot_walks_the_points_and_is_done_at_the_last() {
        let mut a = Autopilot::new(three(), Gains::default(), at(0.0));
        match a.tick(at(0.1), &zup([0.0, 1.0, 0.0])) {
            Drive::Steer { at, of, meters_left, .. } => {
                assert_eq!((at, of), (1, 3));
                assert!((meters_left - 39.0).abs() < 0.01, "{meters_left}");
            }
            other => panic!("{other:?}"),
        }
        // Close to the second point: on to the third.
        match a.tick(at(5.0), &zup([0.0, 18.0, 0.0])) {
            Drive::Steer { at, .. } => assert_eq!(at, 2),
            other => panic!("{other:?}"),
        }
        assert_eq!(a.tick(at(9.0), &zup([0.0, 39.0, 0.0])), Drive::Done);
    }

    #[test]
    fn no_progress_for_eight_seconds_is_blocked_but_progress_resets_it() {
        let mut a = Autopilot::new(three(), Gains::default(), at(0.0));
        assert!(matches!(a.tick(at(0.0), &zup([0.0, 0.0, 0.0])), Drive::Steer { .. }));
        assert!(matches!(a.tick(at(7.0), &zup([0.0, 0.2, 0.0])), Drive::Steer { .. }));
        assert_eq!(a.tick(at(8.5), &zup([0.0, 0.3, 0.0])), Drive::Blocked);

        let mut b = Autopilot::new(three(), Gains::default(), at(0.0));
        for (t, y) in [(0.0, 0.0), (6.0, 2.0), (12.0, 4.0), (18.0, 6.0)] {
            assert!(matches!(b.tick(at(t), &zup([0.0, y, 0.0])), Drive::Steer { .. }), "t={t}");
        }
    }

    #[test]
    fn a_path_with_fewer_than_two_points_loads_for_editing() {
        assert_eq!(parse(&format_path(&Path { points: vec![point([1.0; 3], AHEAD)], ..sample() }), 0).unwrap().points.len(), 1);
        assert_eq!(parse("", 0).unwrap().points.len(), 0);
        assert!(parse("1 2 x 0 1 0\n", 0).is_err());
    }

    fn key(vk: u8) -> KeyState {
        KeyState { virtual_key: vk, ..KeyState::default() }
    }

    const F11: u8 = 0x7A;
    const F12: u8 = 0x7B;
    const SHIFT: u8 = 0x10;

    #[test]
    fn the_path_keys_act_once_per_press_and_shift_f12_removes() {
        let mut held = Held::default();
        assert_eq!(events(&[], &mut held), vec![]);
        assert_eq!(events(&[key(F12)], &mut held), vec![Event::Add]);
        assert_eq!(events(&[key(F12)], &mut held), vec![], "a hold is one press");
        assert_eq!(events(&[], &mut held), vec![]);
        assert_eq!(events(&[key(SHIFT), key(F12)], &mut held), vec![Event::Remove]);
        assert_eq!(events(&[], &mut held), vec![]);
        assert_eq!(events(&[key(F11)], &mut held), vec![Event::Toggle]);
        assert_eq!(events(&[key(F11), key(F12)], &mut held), vec![Event::Add], "F11 is still held");
    }

    #[test]
    fn the_path_keys_are_taken_from_the_title() {
        let keys = [key(F11), key(F12), key(0x41), key(SHIFT)];
        let left: Vec<u8> = without_path_keys(keys.to_vec()).iter().map(|k| k.virtual_key).collect();
        assert_eq!(left, vec![0x41, SHIFT]);
    }

    #[test]
    fn the_approach_walks_to_the_first_point_from_anywhere_and_is_done_there() {
        let first = point([0.0, 0.0, 0.0], AHEAD);
        let mut a = Autopilot::to_point(first, Gains::default(), at(0.0));
        match a.tick(at(0.1), &zup([0.0, -120.0, 0.0])) {
            Drive::Steer { steer, at, of, meters_left } => {
                assert_eq!((at, of), (0, 1));
                assert!((meters_left - 120.0).abs() < 0.01, "{meters_left}");
                assert!(steer.left.1 > 0.99, "{steer:?}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(a.tick(at(30.0), &zup([0.0, -2.0, 0.0])), Drive::Done);
        // Already standing there: done at once.
        let mut b = Autopilot::to_point(first, Gains::default(), at(0.0));
        assert_eq!(b.tick(at(0.1), &zup([1.0, 1.0, 0.0])), Drive::Done);
        // Stuck on the way is blocked like on the path.
        let mut c = Autopilot::to_point(first, Gains::default(), at(0.0));
        assert!(matches!(c.tick(at(0.0), &zup([0.0, -50.0, 0.0])), Drive::Steer { .. }));
        assert_eq!(c.tick(at(9.0), &zup([0.0, -50.0, 0.0])), Drive::Blocked);
    }
}
