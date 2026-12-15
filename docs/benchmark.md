# Benchmark route

A recorded walk or drive through the capital, replayed by the layer itself, so two
builds can be compared without anyone playing the same route twice. It measures the
whole game, including the title's own CPU work. The world is not deterministic
(traffic and crowds are random), so runs are similar, not identical: compare medians
of several runs and read the spread.

## Play it

1. Start the launcher, open System, press **Start benchmark** (the card is shown when
   `benchmark/capital.route` exists). Every run plays a fresh copy of the shipped saved
   game (`benchmark/save.zip`) in a separate data folder, so your own saves are never
   read for the run, changed or removed, and every run starts from the same state.
2. Choose **Continue** in the game's menu, walk to the start point named on the card if
   the save does not put you there, stand still and press **F11**. The layer watches the scene for three seconds. If it does not look like the
   route's start, the run is refused (see the log: `benchmark: not at the start point`)
   and nothing is written.
3. The route plays by itself. When it ends the game closes and writes
   `benchmark-results/bench-<time>.json` and `.csv` next to `vodka.exe`.

Do not alt-tab during a run: losing focus ends it as cut short and it is not counted.
Run the game once before measuring after an update, so pipelines are built; a run
with pipelines compiling is flagged and left out of comparisons.

## Compare two builds

Put the runs of build A in one folder and build B in another (copy the `bench-*`
files), five or more runs each, then:

```powershell
python -B scripts/bench_compare.py runs-a runs-b --out report.json
```

The report gives, per side, the median of the runs' average fps and the spread
(highest minus lowest), then the difference B minus A with a 95 % bootstrap
interval. Runs that were cut short, had pipelines compiling or saw a scene far from
the others (draws per second) are listed as left out. If the settings of the runs
differ (any `LARP_*` variable, frame cap, resolution) nothing is compared and the
differing settings are named.

A difference smaller than the spread between runs of the same build is noise. Measure
that spread first (two groups of the same build) and write it down before claiming a
change.

## Record a route (maintainers)

```powershell
$env:LARP_BENCH_RECORD = 'G:\vodkarepo\benchmark\capital.route'
```

Start the game with that variable, load the save, stand at the start point, press
**F11**, walk the route (3 to 5 minutes), press **F11** again. The file holds only
button, stick and trigger lines and a header. Edit `# bench start:` to describe the
start point in words. The recorder takes the pad state the title reads; if keyboard
and mouse input is missing from the file, record with a pad.

Ships in the release ZIP as `benchmark/capital.route`, `benchmark/save.zip` and
`benchmark/README.txt`. The save is a zip of the `0009000000000001` folder of a save
(for a maintainer: copy `...\larp\data\7952987A\saves\0009000000000001` into a zip with that
folder as its root). It holds a story slot, an autosave slot, the profile and its settings, no
names.

## Camera path

A path of points that an autopilot walks with the sticks, instead of a recorded route. It writes nothing
into the game: it reads the camera each frame and sets the left stick (walk to the next point, relative to the
camera) and the right stick (turn the view to the point's view). On foot only.

Start the game with `LARP_BENCH_PATH` set to a file (not together with `LARP_BENCH_RECORD`, `LARP_BENCH_RUN` or
`LARP_INPUT_SCRIPT`), best through the launcher started from that shell, as for recording.

- **F12** sets a point at the camera (position and view). **Shift+F12** removes the last point. The file is written
  after every change. A banner at the top shows the number of points.
- **F11** starts the run from wherever you stand: the file is read again, so a change counts at once. The autopilot
  first walks to the first point (banner "Going to the first point", nothing is measured yet); within 3 m of it the
  measured run starts. F11 again stops, in either part.
- During the walk the banner shows the point and the meters left. A point counts as reached within 3 m. A walk that
  gains less than 1 m in 8 s ends as "Stuck" and does not count. The last point ends the run, which writes
  `benchmark-results/bench-<time>.json` and `.csv` like a route run.
- Tuning if the view turns too slowly, too fast or the wrong way: `LARP_BENCH_PATH_YAW` and `LARP_BENCH_PATH_PITCH`
  (stick per radian, default 1.5, a negative number turns the direction round).
- The path file is text: `# bench path: <name>`, `# bench start: <text>`, then one point per line,
  `x y z forward_x forward_y forward_z`.

The camera is read from the game's viewport record on the input thread. If the banner says "The camera is not
readable in this build", this build has no viewport record and the path cannot be used.
