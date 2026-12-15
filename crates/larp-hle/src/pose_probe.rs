//! `LARP_POSE_PROBE=1`: looks for the local player's and the camera's world
//! pose in the title's memory, to log it once a second (nothing else is
//! done, and nothing is read without the variable).
//!
//! The layout is not known, so the probe scans: from each root (the local
//! player, the dominant and the gameplay camera director) it looks at the
//! root's first bytes and at what each pointer in them points to, for a
//! transform: three rows of a rotation (unit length, at right angles) and
//! a position after them, with rows 16 bytes apart (`Mat34V`) or 12 apart.
//! Memory is read through the kernel, so a wild pointer fails and costs
//! nothing. The first report lists every find; later ones only those whose
//! position moved, so walking forward shows which find is the player.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const LOCAL_PLAYER: usize = 0x0ab5_6e38;
const CAM_GAMEPLAY_DIRECTOR: usize = 0x099f_ece8;
const CAM_DOMINANT_DIRECTOR: usize = 0x098c_14e8;
/// How far into a root, and into what its pointers lead to, the scan goes.
const ROOT_BYTES: usize = 0x800;
const TARGET_BYTES: usize = 0x200;
const EVERY: Duration = Duration::from_secs(1);
const MOVED: f32 = 0.05;
const MAX_LINES: usize = 48;

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_POSE_PROBE").ok().is_some_and(|v| matches!(v.trim(), "1" | "on" | "true")))
}

fn read(at: u64, buf: &mut [u8]) -> bool {
    if at < 0x1_0000 || (at >> 47) != 0 {
        return false;
    }
    let mut done = 0usize;
    // SAFETY: the destination is our buffer; the kernel checks the source.
    let ok = unsafe {
        ReadProcessMemory(GetCurrentProcess(), at as *const _, buf.as_mut_ptr().cast(), buf.len(), &mut done)
    };
    ok != 0 && done == buf.len()
}

fn f(bytes: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn row(bytes: &[u8], at: usize) -> [f32; 3] {
    [f(bytes, at), f(bytes, at + 4), f(bytes, at + 8)]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A transform at `at` in `bytes` with its rows `stride` apart: three rows
/// of a rotation, then a position that is a place in the world.
pub(crate) fn transform_at(bytes: &[u8], at: usize, stride: usize) -> Option<[f32; 3]> {
    if at + 3 * stride + 12 > bytes.len() {
        return None;
    }
    let rows = [row(bytes, at), row(bytes, at + stride), row(bytes, at + 2 * stride)];
    for r in rows {
        if !r.iter().all(|v| v.is_finite()) || (dot(r, r) - 1.0).abs() > 0.02 {
            return None;
        }
    }
    if dot(rows[0], rows[1]).abs() > 0.05 || dot(rows[0], rows[2]).abs() > 0.05 || dot(rows[1], rows[2]).abs() > 0.05 {
        return None;
    }
    let pos = row(bytes, at + 3 * stride);
    (pos.iter().all(|v| v.is_finite() && v.abs() < 20_000.0) && dot(pos, pos) > 1.0).then_some(pos)
}

/// Every transform in `bytes`, as (offset, stride, position).
pub(crate) fn transforms(bytes: &[u8]) -> Vec<(usize, usize, [f32; 3])> {
    let mut found = Vec::new();
    for stride in [16, 12] {
        let mut at = 0;
        while at + 3 * stride + 12 <= bytes.len() {
            if let Some(pos) = transform_at(bytes, at, stride) {
                found.push((at, stride, pos));
            }
            at += 4;
        }
    }
    found
}

fn scan(label: &str, root: u64, out: &mut Vec<(String, [f32; 3])>) {
    let mut bytes = vec![0u8; ROOT_BYTES];
    if !read(root, &mut bytes) {
        return;
    }
    for (at, stride, pos) in transforms(&bytes) {
        out.push((format!("{label}+{at:#x}/{stride}"), pos));
    }
    for at in (0..ROOT_BYTES - 8).step_by(8) {
        let target = u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let mut inner = vec![0u8; TARGET_BYTES];
        if target == root || !read(target, &mut inner) {
            continue;
        }
        for (to, stride, pos) in transforms(&inner) {
            out.push((format!("{label}+{at:#x}->+{to:#x}/{stride}"), pos));
        }
    }
}

static NEXT_US: AtomicU64 = AtomicU64::new(0);
static LAST: Mutex<Option<HashMap<String, [f32; 3]>>> = Mutex::new(None);

/// Every poll; reports once a second.
pub(crate) fn tick() {
    if !enabled() {
        return;
    }
    static START: OnceLock<Instant> = OnceLock::new();
    let now = START.get_or_init(Instant::now).elapsed().as_micros() as u64;
    if now < NEXT_US.load(Ordering::Relaxed) {
        return;
    }
    NEXT_US.store(now + EVERY.as_micros() as u64, Ordering::Relaxed);
    let base = crate::vehicle::base();
    if base == 0 {
        return;
    }
    let mut found = Vec::new();
    for (label, global) in [
        ("player", LOCAL_PLAYER),
        ("dominant", CAM_DOMINANT_DIRECTOR),
        ("gameplay", CAM_GAMEPLAY_DIRECTOR),
    ] {
        let mut word = [0u8; 8];
        if read((base + global) as u64, &mut word) {
            scan(label, u64::from_le_bytes(word), &mut found);
        }
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let first = last.is_none();
    let before = last.get_or_insert_with(HashMap::new);
    let mut lines = 0;
    for (name, pos) in &found {
        let moved = before.get(name).is_none_or(|old| (0..3).any(|i| (old[i] - pos[i]).abs() > MOVED));
        if (first || moved) && lines < MAX_LINES {
            lines += 1;
            tracing::info!("pose probe: {name} = {:.2} {:.2} {:.2}{}", pos[0], pos[1], pos[2], if first { "" } else { " (moved)" });
        }
    }
    if first {
        tracing::info!("pose probe: {} transforms found; walk, and the moving ones are listed next", found.len());
    }
    *before = found.into_iter().collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(bytes: &mut [u8], at: usize, v: [f32; 3]) {
        for (i, x) in v.iter().enumerate() {
            bytes[at + 4 * i..at + 4 * i + 4].copy_from_slice(&x.to_le_bytes());
        }
    }

    #[test]
    fn finds_a_rotation_with_a_position_after_it_at_either_stride() {
        for stride in [16usize, 12] {
            let mut bytes = vec![0u8; 256];
            put(&mut bytes, 32, [1.0, 0.0, 0.0]);
            put(&mut bytes, 32 + stride, [0.0, 1.0, 0.0]);
            put(&mut bytes, 32 + 2 * stride, [0.0, 0.0, 1.0]);
            put(&mut bytes, 32 + 3 * stride, [120.5, -80.25, 12.0]);
            let found = transforms(&bytes);
            assert!(found.iter().any(|&(at, s, pos)| at == 32 && s == stride && pos == [120.5, -80.25, 12.0]));
        }
    }

    #[test]
    fn plain_zeroes_and_skewed_rows_are_not_a_transform() {
        assert!(transforms(&[0u8; 256]).is_empty());
        let mut bytes = vec![0u8; 256];
        put(&mut bytes, 0, [1.0, 0.0, 0.0]);
        put(&mut bytes, 16, [1.0, 0.0, 0.0]);
        put(&mut bytes, 32, [0.0, 0.0, 1.0]);
        put(&mut bytes, 48, [5.0, 5.0, 5.0]);
        assert!(transform_at(&bytes, 0, 16).is_none());
    }
}
