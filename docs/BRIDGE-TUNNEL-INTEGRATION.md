# Bridge and tunnel integration (schema 12)

## Implemented and verified in the local schema12 development build

The new direct road palette exposes Ground, Bridge and Tunnel profiles. The initial structural tool accepts straight spans at least 250 m long, with 100 m run-in/run-out ramps at 6% grade and a fixed plateau height of +6 m (bridge) or -6 m (tunnel). Invalid or conflicting strokes are refused before the master plan changes. These are native structural profiles, independent of lane counts, directions and surface material, not visual road decorations.

The road planner separates ordinary constant-height areas by level. Ramps have explicit native lane endpoints with exact neighboring prototype bindings. The transition identity includes both seam targets; a replan that changes either target reconstructs the transition instead of leaving a stale disconnected seam. Native Lane and SwitchLane connection rules prevent unintended inter-level links and preserve normal directed routes. Vehicles follow native ramp elevation in the renderer; bridge decks/piers and tunnel portals/cutaway expose actual structures. Structure reservations exclude conflicting parking and active paths and prevent false ground frontage/building access; underground travel is hidden in the ordinary terrain view.

## Verified acceptance (separate schema12 fixture)

- 50 native tests passed, including actual native grade actors, seam replan regression and concrete broadcast persistence; matched native/WASM/browser builds passed.
- Direct UI built a 40-lane ground X, then Bridge and Tunnel for 76 real lanes. Four actual trips (both directions on both levels) completed, car elevation reached -6 and +6 m, unintended cross-level route was rejected. Clean save/reopen preserved the exact graph; four further journeys completed. Bulldozing both structures restored the exact 40-lane ground graph. Third clean reopen and ordinary ground trip completed.
- A separate ordinary, naturally populated city built a bridge first, attached surface roads in a later edit, and retained bidirectional learned native paths through subsequent parking/zoning. Eight parking areas with 176 reachable bays; invalid parking and active path overlaps refused. A real household vehicle crossed the bridge on its grocery trip, occupied an actual native bay, survived clean reopen with exact identity/bay/pose, departed from that same bay and returned across the actual elevated plateau (live native z=6), reaching the new bay with the exact same owner. Third clean reopen preserved the final parked state and ran a further 2000 simulation ticks without browser errors or native crash.
- An early unrelated development replan changed four actor IDs while retaining identical geometry and connectivity. The seam identity regression covers exact binding changes, but general arbitrary-plan actor-ID stability remains a separate improvement.

Reproduce with `node repo_scripts/grade-direct-e2e.js` and `node repo_scripts/grade-owner-e2e.js` against the matching schema12 native executable and browser distribution. Set `CITYBOUND_SERVER_EXE`, `CITYBOUND_TEST_DIST`, `CITYBOUND_PLAYWRIGHT_PATH` and `CITYBOUND_BROWSER_PATH` as needed. Each runner creates a fresh isolated fixture under `target`; never pass a real player save.

## Limits and compatibility

This first implementation uses fixed straight profiles on flat terrain. It does not simulate curved structures, arbitrary height settings, water, bridge engineering, elaborate tunnels, or structural physics. Active path/parking crossings of projected structural areas are conservatively refused. General large-city behavior and longer-duration benchmarks remain open. Structure spans need sufficient space for approaches; no instantaneous elevation jumps.

The new actor layout requires `citybound-save-schema-12-mobility-grade-separated`; use a new city for the new profiles. Existing healthy schema11 cities use the repaired schema11 savefix runtime; schema4/8/10 retain their exact prior runtime. No marker rewriting, automatic migration or damaged-save recovery. Keep independent backup copies. Latest now uses the separately packaged same-schema `manager-runtime-v12-traffic-dashboard` browser update over the verified junction-markings engine. Integrated root actual direct UI, queued construction, geometry, named savegames and prior healthy schema11 compatibility tests passed. The same native executable was packaged with corrected parking text and bounded idempotent save-prepare retry. The first actual manager test failed closed after missing a prepare acknowledgement; the corrected complete actual test passed. Independent older runtimes remain untouched.

## Real captured gameplay

![Bridge crossing after actual save/reopen](screenshots/schema12-bridge-crossing.png)

![Tunnel cutaway from the compiled simulation](screenshots/schema12-tunnel-cutaway.png)

![Actual same-owner car returning across the bridge](screenshots/schema12-owned-bridge.png)
