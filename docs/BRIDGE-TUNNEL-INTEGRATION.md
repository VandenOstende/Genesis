# Bridge and tunnel integration (schema 12)

## Implemented and verified in the local schema12 development build

The new direct road palette exposes Ground, Bridge and Tunnel profiles. The initial structural tool accepts straight spans at least 250 m long, with 100 m run-in/run-out ramps at 6% grade and a fixed plateau height of +6 m (bridge) or -6 m (tunnel). Invalid or conflicting strokes are refused before the master plan changes. These are native structural profiles, independent of lane counts, directions and surface material, not visual road decorations.

The road planner separates ordinary constant-height areas by level. Ramps have explicit native lane endpoints with exact neighboring prototype bindings. The transition identity includes both seam targets; a replan that changes either target reconstructs the transition instead of leaving a stale disconnected seam. Native Lane and SwitchLane connection rules prevent unintended inter-level links and preserve normal directed routes. Vehicles follow native ramp elevation in the renderer; bridge decks/piers and tunnel portals/cutaway expose actual structures. Structure reservations exclude conflicting parking and active paths and prevent false ground frontage/building access; underground travel is hidden in the ordinary terrain view.

## Verified acceptance (separate schema12 fixture)

- 50 native tests passed, including actual native grade actors, seam replan regression and concrete broadcast persistence; matched native/WASM/browser builds passed.
- Direct UI built a 40-lane ground X, then Bridge and Tunnel for 76 real lanes. Four actual trips (both directions on both levels) completed, car elevation reached -6 and +6 m, unintended cross-level route was rejected. Clean save/reopen preserved the exact graph; four further journeys completed. Bulldozing both structures restored the exact 40-lane ground graph. Third clean reopen and ordinary ground trip completed.
- A separate ordinary, naturally populated city built a bridge first, attached surface roads in a later edit, and retained bidirectional learned native paths through subsequent parking/zoning. Eight parking areas with 176 reachable bays; invalid parking and active path overlaps refused. A real household vehicle crossed the bridge on its grocery trip, occupied an actual native bay, survived clean reopen with exact identity/bay/pose, departed from that same bay and returned across the actual elevated plateau (live native z=6), reaching the new bay with the exact same owner. Third clean reopen preserved the final parked state and ran a further 2000 simulation ticks without browser errors or native crash.
- An early unrelated development replan changed four actor IDs while retaining identical geometry and connectivity. The seam identity regression covers exact binding changes, but general arbitrary-plan actor-ID stability remains a separate improvement.

Reproduce with `node repo_scripts/grade-direct-e2e.js` and `node repo_scripts/grade-owner-e2e.js` against the matching schema12 native executable and browser distribution. Set `GENESIS_SERVER_EXE`, `GENESIS_TEST_DIST`, `GENESIS_PLAYWRIGHT_PATH` and `GENESIS_BROWSER_PATH` as needed. Each runner creates a fresh isolated fixture under `target`; never pass a real player save.

## Bends (schema 14 development build)

Bridges and tunnels may follow gentle bends, including an S and bends in the ramps.

- The centreline needs a radius of at least 60 m. Shapes that are tighter, too short or cross themselves are refused with the reason in words.
- Every ramp is 100 m in a straight line. In a bend it gets longer, until the lane on the inside is no steeper than 6%. The needed total length therefore depends on the shape and the number of lanes.
- All lanes, cars and the deck take the height of the road centreline beside them. The road does not bank.
- Ramps are cut square to the road, in the middle of a curve step if needed, so the lanes of neighbouring sections meet exactly.
- Other roads cross at the level part. The underside of the deck stays at least 5.4 m above a street.
- While drawing, the real deck, piers and tunnel walls are shown. A refused shape is red and the status above the toolbar says why.

The code is in `vertical_curves.rs` (shape and ramps), `vertical_structures.rs` (deck, piers and portals), `lane/grade.rs` (heights along a lane) and `structure_preview.rs` / `StructurePreview.tsx` (preview). `LaneGrade` has a new field, so the actor layout changed: saves use `genesis-save-schema-14-curved-structures`, a provisional name until the changes after Alpha 3 are merged. Older saves are not converted.

Verified with native tests on 1 to 6 lanes per direction, both S-shaped and circular, and with `node repo_scripts/grade-direct-e2e.js --curved`: an S-shaped bridge and tunnel over and under the same street, trips in both directions on both, save and reopen with an identical lane graph, and demolition. The same script without `--curved` covers straight structures.

## Limits and compatibility

Structures have a fixed height on flat terrain. There are no arbitrary height settings, water, bridge engineering, elaborate tunnels, or structural physics. Active path/parking crossings of projected structural areas are conservatively refused. General large-city behavior and longer-duration benchmarks remain open. Structure spans need sufficient space for approaches; no instantaneous elevation jumps.

The new actor layout requires `genesis-save-schema-12-mobility-grade-separated`; use a new city for the new profiles. Existing healthy schema11 cities use the repaired schema11 savefix runtime; schema4/8/10 retain their exact prior runtime. No marker rewriting, automatic migration or damaged-save recovery. Keep independent backup copies. Latest now uses the separately packaged same-schema `manager-runtime-v12-traffic-dashboard` browser update over the verified junction-markings engine. Integrated root actual direct UI, queued construction, geometry, named savegames and prior healthy schema11 compatibility tests passed. The same native executable was packaged with corrected parking text and bounded idempotent save-prepare retry. The first actual manager test failed closed after missing a prepare acknowledgement; the corrected complete actual test passed. Independent older runtimes remain untouched.

## Real captured gameplay

![Bridge crossing after actual save/reopen](screenshots/schema12-bridge-crossing.png)

![Tunnel cutaway from the compiled simulation](screenshots/schema12-tunnel-cutaway.png)

![Actual same-owner car returning across the bridge](screenshots/schema12-owned-bridge.png)
