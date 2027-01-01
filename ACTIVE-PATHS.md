# Active transportation networks — schema 10

The direct construction tools include independent Foot (1.8 m), Cycle (2.6 m) and Shared (3.5 m) paths. The actual native plan stores their geometry, reserves the surface and generates mode-compatible joins at endpoints and crossings. Compatible path endpoints snap to native paths in the browser. Shared paths admit walking and cycling; dedicated paths admit only their respective mode. Path-only geometry does not create Road or Lane actors, car connections, or fake building frontage. The paths reserve land and exclude vegetation from their physical footprints.

## Verified in isolated gameplay

- Three actual native Foot, Shared and Cycle gestures were built using direct user-interface controls.
- Foot to Shared is a walking connection; Shared to Cycle is bicycle-compatible only. The prohibited cross-mode routes are rejected.
- A Shared path crossing the existing car road leaves the exact 10 actual car LaneIDs, geometry and previous/next adjacency unchanged.
- Path-category bulldozing removed the exact Cycle path only. Foot and Shared remained linked, with the original car graph unchanged.
- A clean reopen restored the exact remaining gesture IDs, tombstone, and walking route; both native sessions closed normally. No player save was used.

These are actual path geometries and native mode graph accessibility, not a population of animated walking or cycling agents. Real member trips, travel mode selection, pedestrian-specific traffic phases and vehicle parking occupancy remain in ROADMAP.md.

The combined parking and active-path actor structure uses a new save schema, `citybound-save-schema-10-parking-active-paths-queuefix` (the first internal schema-10 fixture was not promoted). Older schema-8 and older schema-4 cities must use their exact compatible runtimes; no automatic migration is claimed.
