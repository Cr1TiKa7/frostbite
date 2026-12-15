# Camera path benchmark: design

Date: 15 December 2026. Status: proposed, waits for the owner's approval.

## Intent

The owner wants a benchmark path built from points: in benchmark mode they set camera points in the running game, the
layer then walks the character along them, again and again, so two builds can be compared on the same stretch. The path
can be tested at once, without restarting the game.

## Why not write the camera or teleport the character

The layer can read the title's camera (the viewport record's matrix, `Viewports.camera`, already read for frame
generation) but nothing in it writes a camera or a character position. A free camera would also leave the world
unloaded: the title streams around the character, not around the camera. Teleporting needs an address nobody has
found and may be undone by the title's physics. Approaches considered: autopilot by input (chosen), camera only,
character teleport. The owner chose the autopilot.

## Approach: an autopilot that steers with the pad

Each input poll the autopilot reads the camera pose, compares it with the next point and sets the left and right
stick, as the recorded route does through the input script engine (`script.rs`). It writes nothing into the title's
memory and corrects drift (bumps, other speeds) because it steers from what it sees.

- Point: world position (x, y, z), camera yaw and pitch, taken from the camera matrix (rows right, up, back,
  position) at the moment the point is set. The ground plane is the plane perpendicular to the world's up axis (to be
  confirmed in the game: the build is expected to be Z up; a log line at start prints the matrix to check).
- Left stick: the direction to the next point on the ground, expressed in the camera's right and forward on the ground
  (the title moves the character relative to the camera): `x = d . right`, `y = d . forward`, full length, tapering over
  the last 5 m of the last point.
- Right stick: yaw and pitch error toward the point's recorded view (the direction to the next point when it has none
  worth following), proportional with a limit.
- A point counts as reached within 3 m on the ground (the camera trails the character); the last point ends the run.
- No progress (less than 1 m in 8 s) ends the run as cut short ("blocked"); a run also ends cut short on focus loss or
  exit, exactly as route runs do.

## Keys and test without restart

Only taken when `LARP_BENCH_PATH=<file>` is set (the launcher card does not ship a path in this step).
F5 to F10 belong to the layer already, F11 is the route key, so:

- F12: add a point at the current camera. Shift+F12: remove the last point. The file is written after every change.
- F11: start the path (the file is read again, so edits count at once) or stop a running one. A start checks the camera is
  within 15 m of the first point, otherwise it is refused with a banner ("Walk to the first point").
- The banner shows the point count while editing and "Point 3 of 7, 142 m left" while running.

## Measurement

Same as a route run: `benchrun::begin`, per-present samples, `bench-<unix>.json` and `.csv` into
`benchmark-results`, label `path`, 5 s warm-up. The scene fingerprint gate does not apply; the position check replaces it.
Time on the path is not constant between builds (it depends on the frame rate), the distance is.

## File format

Text, one point per line after a header, floats in world units and degrees:

```
# bench path: <name>
# bench start: <text>
x y z yaw pitch
```

## Scope

On foot only (a car steers differently). No shipping in the release ZIP and no launcher card in this step: it is a
tool to build and try a path, packaging follows once the owner is happy with one. No change to the route recorder.

## Risks, to be settled in the game with the owner

1. The world's up axis and the camera matrix layout (row or column order) are expected, not confirmed.
2. The title's right-stick response (angle or rate, inverted pitch) sets the gain; it is a tuning pass in the game.
3. Reading the camera from the input thread returns the record of the thread's flags (`Viewports.thread_mask`); it must
   be checked that it is the live frame's camera.
4. The character may leave the path at stairs, doors or crowds; the stuck check ends such a run instead of hiding it.

## Testing

Unit tests for the parts that do not need the game: the point file round trip and its bad lines, the stick values from a
pose and a target (straight ahead, behind, to the side, near the end), reaching and advancing, the no-progress check, the
start position check. The steering itself is proven only in the game.
