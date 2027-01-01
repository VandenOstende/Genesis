# Genesis — roadmap

Last reviewed: 2027-01-01. This roadmap distinguishes verified features in the playable build from isolated prototypes and future work. The project remains independent, open source under GNU AGPL-3.0, free to play by intention, and not yet a public release.

See [the handover](docs/OVERDRACHT.md) for the latest P5 market and parking experiment, test commands and remaining gates before Alpha 3.

## Verified in the playable schema-12 grade-separated mobility family

- [x] Graphics and performance presets with live render scale, FPS cap, vegetation density, facade and parked-vehicle visual controls, and measured FPS overlay. Actual render batches and pixel resolution verified; native simulation and save schema unchanged; all 25 settings fit without scrolling.

- [x] Stable native Rust and WASM builds; responsive main menu and direct, grid-free road/zone construction.
- [x] Six road lane presets, three visual road materials, editing, snapping and real connections.
- [x] Actual native traffic signal phases and directed vehicle routes; normal left construction, right-button rotation and middle-button panning.
- [x] Household and business demand creates real trips according to actual population and economic activity; controlled comparable-city tests.
- [x] Industrial zoning supports Mills and Bakeries, and the original market callbacks and ingredient consumption produce genuine supply trips.
- [x] Named savegames with verified clean stop, reload and save-and-continue; previous versions protected by matching, separate runtimes.
- [x] Independent Credits start screen, project owner KVO monogram, locally bundled Nacre Comfortaa and Inter fonts and their licenses.
- [x] Straight connection marking overlay proven on actual native geometry: exact 16-lane graph and route before/after, intentional T/X gaps preserved.

## P0 — finish the current interaction and network update

- [x] Correct overlapping turning-dependent stop lines: exactly one actual perpendicular stop line per inbound physical lane, verified T/X and unchanged directed car graph.
- [x] Improve ordinary T/X junction presentation: continuous curved exterior markings from exact native connector biarcs, welded to matching actual lane markings and contained inside native pavement. Existing 67-lane same-save graph matches exactly, actual signal/queue and bridge/tunnel regressions pass. Unsupported corners stay unmarked; physical asphalt fillets and wider junction geometry remain a separate enhancement.
- [x] Combined schema-10 parking and Foot/Shared native paths coexist, save/reopen, then parking can be demolished while road and path route remain. Preserve the verified schema-8 runtime; final combined polished launch and compatibility checks passed, including an exact earlier schema-8 city loaded via its matching runtime.
- [x] Protect rapid successive native construction batches. Combined schema-10 T/X stress test exposed a deterministic prototype ID queued twice and lost from a single-key map (isolated test city only). FIFO payload queue implemented and isolated rapid-road test now reaches final connected X with 22 old/22 new native lane IDs; combined build and clean shutdown passed. The new schema label includes `queuefix`; prior playable schema-8 runtime remains unchanged.
- [x] Re-run accumulated construction, signals, save manager, compatibility, geometry and actual natural mobility regressions in schema11. Root tests passed; the first speed-ack/UI save-exit waits timed out but their repeats passed. A general large-city and long-duration performance/safety audit remains open.

## P1 — real parking and active transportation

- [x] Isolated schema-9 parking proof: user-drawn convex site, deterministic 2.5 × 5 m physical bays, 6 m aisle, paved entrance apron, actual geometry and capacity persisted through a clean save/reopen, bulldoze without removing road. This is physical parking only; no vehicle occupancy simulation yet.
- [x] Real parking occupancy: isolated native/browser acceptance passed, including a naturally generated actual owner, entrance arrival, occupied render, byte-identical save/reopen and same-owner departure; occupied demolition refused and empty demolition accepted. Source integrated and final combined local browser acceptance passed, including populated unpaused clean reopening with actual owned vehicles. Performance tests remain open. No animated apron manoeuvre or final walk; no parking-aware quote yet.
- [x] Isolated active-path proof: native Foot, Cycle and Shared geometry and compatible mode links, exact same-save reopen, real independent path bulldozing, unchanged 10-lane car graph. Combined parking/paths integration is the P0 acceptance gate.
- [x] Real walking and cycling: persistent owner-aware native trips from actual distinct building gates, mode-specific weighted routes and economic arrival; no stationary fake movement, exact paused in-flight save/reload, one-time failure recovery after path removal and real household destruction. Final combined browser test passed. Road and parking conflicts remain conservatively blocked pending safe crossing phases.
- [ ] Road crossings for walking and cycling paths (requested by the owner, 2027-01-01): let a drawn Foot, Cycle or Shared path cross a motor road. The game currently refuses this with "Road crossings remain unavailable until safe yielding is implemented." An isolated candidate already verifies native natural walks, occupied save/reopen, safe demolition and actual through-motor demand. Still required before it enters the playable build: direct evidence that the same approaching motor vehicle stops upstream for someone crossing and then drives on. Avoid fabricated behavior.
- [x] Optional live Traffic overview: real global renderer motor/active counts, native parking occupancy/reservation/access, reported signal movement states. No requests while closed, measured throttle and 720p/desktop actual browser acceptance. No fabricated population or speed metrics.
- [ ] Further traffic tuning: population, employment, shops, manufacturing and supply/demand should affect volume and travel times; benchmark intersections and longer-lived cities. Distinguish external portal trips and local residents. Add authoritative population/business and natural trip statistics. No artificial car spawning solely to fill streets.

## P2 — grade separation and network expansion

- [x] Bridges and tunnels as actual grade-separated routes: isolated and final integrated schema12 passed direct UI, real bidirectional journeys, false cross-level refusal, exact save/reload and selective demolition. Seam bindings follow exact adjacent lane identities. 50 native tests and final local save/geometry/queue regression passed. Latest has the new profiles.
- [x] Isolated real population acceptance: naturally generated household car crosses bridge, occupies real bay, reopens with exact identity, releases bay during native return journey, traverses actual +6 m plateau, parks on opposite side and resumes after a third clean reopen. Conflicting parking/paths refused. Final schema12 deployed locally; straight fixed profiles only.
- [ ] Extend intersection designs and road types where actual geometry, access and routing can be verified (including larger multi-lane junctions and roundabouts).
- [ ] Real public transportation, first step: bus lines with player-placed stops, real buses in ordinary traffic and residents who take the bus when it is faster. Implemented on its own branch with city tests; planned for after Alpha 3. See [Public transport](PUBLIC-TRANSPORT.md).
- [ ] Public transportation, later steps: crossing the road to a stop, transfers between lines, depots and timetables, bus lanes, then trams and rail.

- [x] After save-and-continue, verified readiness polling repeats the exact authenticated request without duplicate preparation. Actual two-city save/quit and prior healthy schema11 compatibility tests passed. No migrations.

## Release and compatibility

- [ ] Preserve contributor authorship and every third-party license notice; keep source and build instructions available under AGPL-3.0, font notices included. No patron/donation solicitation.
- [ ] Keep one Latest launcher pointing at the verified runtime. Existing save schemas use matching runtimes; never rewrite markers or open incompatible mmap saves. A future logical migration must be tested separately on disposable copies.
- [ ] Complete extended English README and screenshots with precise test results and limitations. Consolidate local changes; publish only once the final update and GitHub destination are approved.

Technical design and acceptance plans: [Real transportation integration](docs/TRANSPORT-INTEGRATION.md) and [Bridge/tunnel integration](docs/BRIDGE-TUNNEL-INTEGRATION.md). The transport document distinguishes implementation from future design; the bridge/tunnel document records actual verified functionality and limits.

## Alpha 2 quality-of-life
- [x] Actual Windows focus-loss reset (missing Alt/Shift/arrow key-up and interrupted right/middle mouse drag), stable camera on return.
- [x] Native fullscreen startup preference, Graphics Window mode and F11, Escape still cancels tools.
- [x] Graphics/Controls/Gameplay settings tabs; all 25 game settings plus native window mode preserved, responsive paged layout.
- [x] Fresh browser scene context on safe reopen/Save & Continue, real native road persisted and safe closing verified.
- [ ] Continue experimental P5 native roundabouts; repeat journey passed, next simultaneous staged priority. Do not mix with Alpha 2 release.