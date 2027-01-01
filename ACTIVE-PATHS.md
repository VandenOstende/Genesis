# Active transportation networks — schema 10

The direct construction tools include independent Foot (1.8 m), Cycle (2.6 m) and Shared (3.5 m) paths. The actual native plan stores their geometry, reserves the surface and generates mode-compatible joins at endpoints and crossings. Compatible path endpoints snap to native paths in the browser. Shared paths admit walking and cycling; dedicated paths admit only their respective mode. Path-only geometry does not create Road or Lane actors, car connections, or fake building frontage. The paths reserve land and exclude vegetation from their physical footprints.

## Verified in isolated gameplay

- Three actual native Foot, Shared and Cycle gestures were built using direct user-interface controls.
- Foot to Shared is a walking connection; Shared to Cycle is bicycle-compatible only. The prohibited cross-mode routes are rejected.
- A Shared path crossing the existing car road leaves the exact 10 actual car LaneIDs, geometry and previous/next adjacency unchanged.
- Path-category bulldozing removed the exact Cycle path only. Foot and Shared remained linked, with the original car graph unchanged.
- A clean reopen restored the exact remaining gesture IDs, tombstone, and walking route; both native sessions closed normally. No player save was used.

These are actual path geometries and native mode graph accessibility, not a population of animated walking or cycling agents. Real member trips, travel mode selection, pedestrian-specific traffic phases and vehicle parking occupancy remain in ROADMAP.md.

The combined parking and active-path actor structure uses a new save schema, `genesis-save-schema-10-parking-active-paths-queuefix` (the first internal schema-10 fixture was not promoted). Older schema-8 and older schema-4 cities must use their exact compatible runtimes; no automatic migration is claimed.

## Road crossings

A Foot, Cycle or Shared path drawn over an ordinary ground road becomes a crossing, shown as a zebra. The rules live in `cb_simulation/src/transport/crossings.rs`:

- Somebody waiting at the kerb makes every lane, and every lane-change strip, hold its cars before the crossing. A car that is too close to stop drives on first.
- A lane reports that it is locked when no car is on the crossing and each approaching car stands still or is too far away to arrive in time. From then on no car can pass the line. Only when all lanes are locked may people step onto the road, and the lanes stay locked until the last person has left it.
- People who keep coming can start for 150 ticks; after every use the cars get at least 240 ticks.
- A car that would join from a building on top of an occupied crossing waits beside the road.
- There is no crossing on or close to a junction, roundabout, bridge or tunnel, at less than about 45 degrees to the road, or where a path ends on the road. Such places are counted in the Paths panel and routes avoid them.
- Removing the road or path releases the cars. A road change keeps anyone from starting to cross for 30 ticks.

Crossings at traffic lights, a refuge halfway a wide road and looking ahead for approaching cyclists (they stop at the kerb first) are not included.

Tests: `cb_simulation/src/crossing_tests.rs` (whole cities, checked tick by tick: no car on an occupied crossing, the same car stops and then drives on, reopening the city with people on the road, demolition) and `repo_scripts/crossing-e2e.js` (browser). The extra cars and repeated walks in the busy-street tests are sent by the test; `residents_cross_by_themselves` uses only household trips.
