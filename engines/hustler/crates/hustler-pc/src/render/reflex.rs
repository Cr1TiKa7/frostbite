//! Reflex: the driver holds the engine's update at the beginning of a frame until the card can take what it makes, so that the player's input is
//! read as late as it can be. It has to hear where each frame's simulation, submission and present begin and end, under one number; frame
//! generation needs the same. (The way of larp-dilih 1.2.2: GPL-3.0.)
//!
//! The number is given at the engine's tick ([`tick`]), waits for the render thread when the frame heaps turn ([`built`]), joins a row when that
//! thread begins the frame ([`posted`]), and the thread that feeds the queues takes the oldest ([`submits`]) for its present ([`present`]).
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::streamline;

/// Streamline's numbers for what a marker says.
const SIMULATION: [u32; 2] = [0, 1];
const SUBMISSION: [u32; 2] = [2, 3];
const PRESENT: [u32; 2] = [4, 5];
/// More frames than these are never on their way: what is older did not come to its present.
const POSTED: usize = 4;

static LAST: AtomicU64 = AtomicU64::new(0);
static TICK: AtomicU64 = AtomicU64::new(0);
static FLIPPED: AtomicU64 = AtomicU64::new(0);
static BUILT: AtomicU64 = AtomicU64::new(0);

/// Frames, and whether a tick gave their number.
#[derive(Default)]
struct Row {
    posted: VecDeque<(u64, bool)>,
    current: Option<(u64, bool)>,
}
static ROW: Mutex<Option<Row>> = Mutex::new(None);

/// Sleeps, microseconds slept; presents under a tick's number and under one of their own; refused.
static COUNTS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

fn row() -> MutexGuard<'static, Option<Row>> {
    let mut row = ROW.lock().unwrap_or_else(PoisonError::into_inner);
    row.get_or_insert_with(Row::default);
    row
}

fn number() -> u64 {
    LAST.fetch_add(1, Relaxed) + 1
}

/// Whether Streamline is there; it hears the mode first.
fn on() -> bool {
    if !streamline::reflex_ready() {
        return false;
    }
    // The mode Streamline heard last. (Several threads come here.)
    static GIVEN: AtomicU64 = AtomicU64::new(u64::MAX);
    static TELLS: Mutex<()> = Mutex::new(());
    if GIVEN.load(Relaxed) != u64::from(streamline::low_latency()) {
        let _one = TELLS.lock().unwrap_or_else(PoisonError::into_inner);
        let mode = streamline::low_latency();
        if GIVEN.load(Relaxed) != u64::from(mode) {
            let said = streamline::reflex_mode(mode);
            GIVEN.store(mode.into(), Relaxed);
            tracing::info!("Reflex: {} (Streamline says {said})", ["off, only its markers are given", "on", "on with boost"][mode.min(2) as usize]);
        }
    }
    true
}

fn mark(kind: u32, frame: u64) {
    COUNTS[4].fetch_add((streamline::reflex_marker(kind, frame) != 0).into(), Relaxed);
}

/// The engine's functions as they were.
pub(crate) static TICKS: AtomicUsize = AtomicUsize::new(0);
pub(crate) static POSTS: AtomicUsize = AtomicUsize::new(0);

/// In place of the engine's tick, on its update thread.
pub(crate) extern "system" fn tick(state: usize) -> usize {
    // SAFETY: the function whose place this took.
    let engine: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(TICKS.load(Acquire)) };
    if !on() {
        return engine(state);
    }
    let frame = number();
    let began = Instant::now();
    COUNTS[4].fetch_add((streamline::reflex_sleep(frame) != 0).into(), Relaxed);
    COUNTS[0].fetch_add(1, Relaxed);
    COUNTS[1].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
    TICK.store(frame, Relaxed);
    mark(SIMULATION[0], frame);
    let result = engine(state);
    TICK.store(0, Relaxed);
    mark(SIMULATION[1], frame);
    result
}

/// The frame heaps turn: the tick has a frame for the render thread.
pub(super) fn built() {
    let frame = TICK.load(Relaxed);
    if frame != 0 && FLIPPED.swap(frame, Relaxed) != frame {
        BUILT.store(frame, Relaxed);
    }
}

/// In place of the engine's function with which its render thread begins a frame. (One that has its token already is shown again.)
pub(crate) extern "system" fn posted(token: u64) -> u64 {
    // SAFETY: the function whose place this took.
    let engine: extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(POSTS.load(Acquire)) };
    super::dlss::frame_begins();
    let built = BUILT.swap(0, Relaxed);
    if token == 0 && streamline::reflex_ready() {
        let frame = if built != 0 { (built, true) } else { (number(), false) };
        if let Some(row) = row().as_mut() {
            row.posted.push_back(frame);
            while row.posted.len() > POSTED {
                row.posted.pop_front();
            }
        }
    }
    engine(token)
}

/// The thread that feeds the queues begins a frame.
pub(super) fn submits() {
    if !on() {
        return;
    }
    let frame = {
        let mut row = row();
        let Some(row) = row.as_mut() else { return };
        let frame = row.posted.pop_front().unwrap_or_else(|| (number(), false));
        row.current = Some(frame);
        frame.0
    };
    mark(SUBMISSION[0], frame);
}

/// It is about to present one: its number (0: nobody wants to know).
pub(super) fn present() -> u64 {
    if !on() {
        return 0;
    }
    let (frame, ticked) = row().as_mut().and_then(|row| row.current.take()).unwrap_or_else(|| (number(), false));
    COUNTS[if ticked { 2 } else { 3 }].fetch_add(1, Relaxed);
    mark(SUBMISSION[1], frame);
    mark(PRESENT[0], frame);
    frame
}

pub(super) fn presented(frame: u64) {
    if frame != 0 {
        mark(PRESENT[1], frame);
    }
}

/// What the log says of it now and then.
pub(super) fn line() -> Option<String> {
    streamline::reflex_ready().then(|| {
        let [sleeps, slept, ticked, own, refused] = COUNTS.each_ref().map(|c| c.load(Relaxed));
        format!(
            "Reflex: {sleeps} sleeps of {:.2} ms on average; {ticked} presents under their tick's number, {own} under one of their own; {refused} calls refused",
            slept as f64 / 1000.0 / sleeps.max(1) as f64
        )
    })
}
