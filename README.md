# Genesis — independent Citybound revival

Genesis is an open-source living city simulation revived from Citybound, originally created by Anselm Eickhoff and contributors. The name now identifies Kevin Vanden Ostende’s independent continuation; it is not the previous standalone Rust/Bevy Genesis experiment or an official upstream release.

## Playable Windows build and development handover

**Genesis v0.1.0-alpha.2** is the current playable build. Start a prepared installation with `Start-Genesis-Latest.cmd`. A source checkout needs the [Windows host build](repo_scripts/desktop-shell/README.md) and a compatible local runtime. See the [development roadmap](ROADMAP.md) and [Dutch handover and test instructions](docs/OVERDRACHT.md).

The [roundabout experiment](docs/ROUNDABOUT-INTEGRATION.md) includes a separate [source patch](docs/experiments/p5-roundabout.patch). Native tests cover market-selected trips and parking reservations through a save and reload. The playable build does not yet expose roundabout construction.

[Controls](docs/screenshots/genesis-alpha2-controls.png) · [Gameplay](docs/screenshots/genesis-alpha2-gameplay.png) · [Reopened city](docs/screenshots/genesis-alpha2-reopened.png)

Original Citybound project references:

* [Upstream homepage](http://cityboundsim.com) (with screenshots and videos)
* [Latest Downloadable Game Builds](http://aeplay.org/citybound-livebuilds) (for Windows, Mac and Linux)
* [Living Design Doc](https://www.notion.so/aeplay/Citybound-Living-Design-Doc-3b42707cbca54d079d301d9190ac85bb) (includes detailed notes, plans, inspirations and references)
* [LICENSE](LICENSE.txt) (AGPL)
* [Contributing & Development](CONTRIBUTING.md) (includes instructions for the custom build process)

---

## Genesis development draft

> **Work in progress.** This is a working continuation of Citybound, not an official release. Original authorship and AGPL-3.0 licensing are preserved. The local build identifier is independent of public GitHub release information.

This update revives the original Rust simulation and replaces the historical browser build pipeline with a more maintainable one, while keeping the underlying map renderer, actor simulation and collaborative planning behaviour. It addresses a reproducible Windows save/reopen crash. The native simulation and WASM now run on stable Rust 1.101.0 with patched legacy dependencies; remaining dependency upgrades and broad safety audits are still open.

## Highlights

| Area | Changes |
| --- | --- |
| Interface | Floating labelled tool dock, visible focus, responsive layout and Nacre typography (Comfortaa display, Inter UI) |
| Direct construction | Build roads and zones without visible projects; native transactions validate changes and safely cancel unfinished work |
| History | Repaired older project history; direct Undo / Redo remains work in progress |
| About | Local version and release placeholders remain WIP; optional real GitHub repository status |
| Credits | Kevin Vanden Ostende as Project Revivor with KVO monogram; original authorship, icon and license attribution retained; donation promotion removed |
| Save safety | Operating-system-backed exclusive city lock, incompatible/partial save rejection and unclean-run marker |
| Save restart | Removed persisted process-local configuration watcher pointers; independent versioned save schema |
| Configuration | Cross-platform process-local polling; invalid config updates retain last valid data |
| Browser build | esbuild 0.28.2, Less 4.10.0, Node 22+; tested using Node 26.3.0 |
| Browser libraries | React 16.14, Ant Design 3.26.20, gl-matrix 2.8.1, immutability-helper 3.1.3, Mousetrap 1.6.5, StackTrace 2.0.2; pinned original Monet revision |
| Rust libraries | Stable 1.101.0 native + WASM; patched licensed legacy actor/storage dependencies; removed notify |
| Roads | Six lane presets, three actual visual materials, native plans and clean reload |
| Main menu | Genesis-inspired local launcher, savegames, clean save/continue/quit, About, Credits, Tutorial and 19 synchronized settings |
| Traffic | Real native signal phases and movement-specific poles; genuine household/business trips and industrial supply chains |
| Construction | Snap and edit roads without missing APIs; actual demolition of roads, zones and individual building lots |
| Tests | Real browser planning, history, implementation, GitHub data, layout, save lock and reload |

## Mobility update (schema 11; verified local development build)

The next runtime expands physical parking and walking/cycling paths into genuine economic transport. Real family-owned cars reserve native spaces, drive to a validated lane entrance, occupy the selected bay only after actual arrival, retain identity, orientation and color after reopening, and release the space only when their next native car trip injects successfully. Occupied/reserved parking lots reject destructive edits. Actual empty-site removal and household demolition retire their own garage/vehicle records and remove the corresponding visual instances. The final movement between the entrance and bay is abstracted rather than animated.

Actual walking and bicycle routes come from household economic needs and distinct real building access gates. A weighted native graph chooses compatible Path modes and travel time; a request within the same physical building completes without creating a fake vehicle or pedestrian. Paths cannot cross actual paved roads, junctions or parking footprint/apron geometry until a safe crossing system exists. Demolishing a route cancels the real trip once, resets the member correctly and removes the render; demolishing the household itself retires its owned movement. No random traffic or decorative occupancy is added.

The combined candidate adds two infrastructure fixes: larger bounded, heap-based Kay actor dispatch tables (preserving the type identifier format), and bounded outbound wire batches so one legitimate packet can exceed the batch target without a panic. Exact packet framing and order are retained; peers that exceed the explicit limits are disconnected instead of risking unlimited buffering.

Isolated combined acceptance demonstrated actual bicycle/walker motion, economic arrivals, exact paused save/reopen, real occupied parking arrival/departure and demolition protection, and unpaused populated clean save/reopen at 1x, 32x and 64x with identical owned in-flight trips and native bay arrival. Two independent replays of the same immutable clean cohort completed the same native trip at the same tick. An earlier disposable populated save had one unexplained native access violation on reopen; that fixture was preserved, not repaired by editing the marker, and later controlled tests did not reproduce it. This is bounded evidence, not a guarantee of universal reliability.

The final local source merges both mobility features and the independent wire fix: 38 native unit tests and three JavaScript mesh tests passed, with matching native/WASM/browser builds. Final runtime regressions so far: six queued construction batches and exact T/X graph after reload, save-and-continue and independent cities (a first UI wait timed out, repeat passed), exact old schema-10 compatibility, and the 22-bay geometry/Foot/Shared path test. Fresh natural-demand browser acceptance of the final bundled runtime passed at the ordinary 32x maximum UI speed: actual bicycle and walking motion, exact in-flight reload, native household retirement and route demolition; eight initial parking facilities, genuine vehicle occupancy, stable access blocker morph, occupied rejection, same-owner departure, empty removal, resident vehicle retirement, exact paused and unpaused 32x save/reopen with actual owned motor trips reaching their assigned bays. After an initial speed-ack test timeout, the identical runtime passed with a longer explicit acknowledgement limit. The Latest launcher now points to schema11, retaining exact schema4, schema8 and schema10 runtimes for existing saves. There is no automatic conversion; create a new city for the new features. No public release has been made.

See [ACTIVE-MOBILITY.md](docs/ACTIVE-MOBILITY.md), [PARKING.md](PARKING.md), and [ROADMAP.md](ROADMAP.md) for precise implementation boundaries. The subsequent grade-separated bridge/tunnel update is described below.
## Storage reliability hotfix (schema 11, same save format)

A long-standing actor-storage mistake prevented concrete state from being re-compacted after some broadcast updates. In a populated test city this caused a household resource record to be stored incorrectly and fail upon a later process restart. The correction uses the concrete actor-state predicate for both broadcast and direct messages. A focused regression creates three real persistent test actors, grows nested state through a broadcast, verifies each concrete state is compact before close, then reopens the mapped data and verifies every value exactly. Native loading additionally checks compact state before any simulation messages and rejects detected non-compact storage rather than continuing. This is a conservative check for that specific persistence issue, not recovery of arbitrary corrupted saves.

The corrected schema11 build passed 39 native tests, matching native/WASM/browser builds, native concurrent construction queue and named-city save-and-continue tests, healthy previous schema11 geometry and populated city copies without changing the saved schema, and two independent actual owned-car clean unpaused checkpoints at 1x and 32x with exact same owner/TripID reaching assigned parking bays. The actual bicycle/walking lifecycle, exact in-flight reload and demolition regressions passed again. One fresh parking test's last assertion sampled a generic car rather than a pending owned vehicle; another snapshot raced other arrivals after demolition. The targeted independent tests retain the exact owned pending state and verify its actual arrival. Healthy schema11 cities use the `manager-runtime-v11-mobility-savefix` runtime and the unchanged schema11 marker. Previous verified runtimes and original player saves are retained. Earlier runtime generations have not been rebuilt with this fix. Do not remove unclean markers; preserve separate backups. An already damaged save cannot be restored by this code change.

## Grade-separated road network (schema 12; current local development build)

Roads now expose an actual native vertical profile in the direct construction palette alongside lane counts and material. Straight bridge and tunnel spans require at least 250 m, fit 100 m approaches at 6% maximum grade, and have fixed +6 m / -6 m plateaus. The first implementation is limited to flat terrain with straight profiles. The native lane graph is partitioned by elevation, with real ramp seam identities bound to exact adjacent lane prototypes so later connected-road replans cannot silently retain stale binding IDs. Bridge decks, piers, portals, terrain cutaway and actual car elevation are rendered from the native structure/vehicle state. A projected crossing does not create an inter-level road connection. Conflicting parking and active-path construction is conservatively refused; no ground frontage is invented for structural spans.

The exact isolated candidate passed 50 native tests, direct native/WASM gameplay and a separate natural household lifecycle. A real resident crossed the only connecting bridge for groceries, occupied a real bay, retained exact owner/vehicle/bay and position through clean save/reopen, then left that bay on its next native trip and returned at measured z=6 to a real bay on the opposite side. Third clean reopen and another 2000 ticks passed, with 158 actual lanes and learned routes in both directions. An early unrelated development replan changed four actor IDs without disconnecting the graph; general arbitrary-plan actor identity stability and large-city benchmarks remain open.

The integrated source independently passed 50 native tests, 18 JavaScript geometry/interaction tests and matched native/WASM/browser builds. Final direct UI test: actual 40-lane ground network, 76 with both structures, four real trips both directions at +/-6 m, forbidden cross-level trip rejected, exact clean reload and four further successful trips, structure demolition restoring exact 40-lane ground graph, third reopen and ordinary trip successful. Six pending construction batches, real signal phases and graph continuity passed. The 22-bay parking / Foot / Shared path geometry, clean reload and selective demolition passed; the first test camera placed only half the intended road because the expanded road dock intercepted a test coordinate, then a fixed camera and exact endpoint assertion reproduced the intended road and passed. Parked-car UI description was corrected to reflect actual occupancy.

A save-and-continue retry exposed a missed frame preparation message after reload. The launcher now repeats the same nonce within its bounded timeout; the verified child repeats only its actual completed result, without re-running preparation. Origin/source/nonce checks and fail-closed timeout remain. Thirteen focused managed-save/direct-transaction tests passed. The final packaged runtime independently passed two named cities, exact road reload, save-and-continue, clean quit, and a prior healthy schema11 city reopened via the repaired matching runtime without migration.

**Current local launcher:** Genesis - Latest, runtime `manager-runtime-v12-genesis-compact-icons`, `citybound-save-schema-12-mobility-grade-separated`. Create a new city for bridge/tunnel tools; previously saved schema4/8/10/healthy11 cities use their exact compatible runtimes (schema11 uses storage-fixed build). Existing saves are not migrated or replaced. No current support for arbitrary curved/height-selectable structures, water engineering, or safe ground crossings for active paths. See [Bridge/tunnel implementation and actual evidence](docs/BRIDGE-TUNNEL-INTEGRATION.md).

![Actual bridge crossing, after native save/reopen](docs/screenshots/schema12-bridge-crossing.png)

![Real tunnel cutaway](docs/screenshots/schema12-tunnel-cutaway.png)

![Real same-owner vehicle on bridge plateau](docs/screenshots/schema12-owned-bridge.png)


## Junction marking refinement (schema 12, same save format)

T and X intersections now use continuous curved white outer markings derived from the exact native turning connectors. The renderer identifies actual matching adjacent road ends and their marked surface, reconstructs the native biarc only when the original coarse sampling reproduces the existing LanePrototype, and refines the marker sampling. Each marker is welded only to real road-marking endpoints within 0.25 m. A pavement-triangle coverage check refuses markings outside actual lane surfaces. Unsupported, ambiguous, unmarked or cross-grade geometry fails closed, rather than inventing markings. Existing straight continuation behavior, stop lines, movement-specific signals, native geometry, actors and directed routes remain unchanged. The underlying coarse physical asphalt geometry is not changed or widened.

The native suite passed 51 tests (including actual T/X exterior-sector counts and unmarked/mixed exclusions). The same healthy disposable schema12 save retained exactly 67 native actor IDs and matching lane endpoints, adjacency, intersection flags and elevations before and after the rendering change. Two real additional native marker meshes were rendered, without gaps in the tested corners. Root matched native/WASM/browser builds and exact prior city reload passed, plus queued construction, native signal phases, exact T/X graph and real bidirectional bridge/tunnel trip/reopen/demolition regressions. The first legacy queue-test count expected zero corner meshes, which is intentionally obsolete; updated test explicitly expects one real ground junction mesh while retaining all genuine graph and stop-bar assertions. Earlier runtime remains kept separately. Existing healthy schema12 cities open with these new markings without migration.

![Real T junction, now continuous exterior lines](docs/screenshots/schema12-junction-T-top.png)

![Real X junction, perspective view](docs/screenshots/schema12-junction-X-perspective.png)

![Real X junction from above](docs/screenshots/schema12-junction-X-top.png)

## Active crossing development (not released)

An isolated candidate demonstrated actual natural pedestrian crossings, exact occupied save/reopen, real continued economic arrival, occupied demolition refusal and exact owner retirement, and separate empty-crossing removal. A longitudinal natural-demand test also confirmed real motor trips traversing the precise crossing segment. However, the directly observed sequence of a specific motor vehicle stopping upstream during a real occupied crosswalk and then continuing after the pedestrian grant is released has not yet been demonstrated. The candidate is held separately until that acceptance gate is met; there are no playable crosswalks in the current schema12 release. No fake pedestrian or motor demand was added in the actual tests.


## Optional live traffic overview (schema 12, browser-only update)

The Traffic toolbar button opens a compact panel showing the current global native renderer feed, not viewport-only statistics. On-road vehicle render instances and actual active Walk/Bicycle trip instances are read from existing native buffers. Signal movement states are deduplicated and labelled as green/red movements rather than whole intersections. Parking uses the native ParkingDirectory snapshot (occupied, reserved, free, registered sites and access records), fetched only while the panel is open. Manual refresh is rate-limited to one request per five seconds; automatic updates at least ten seconds apart, one request in flight, matching request ID and stale/unavailable status. Closing stops dashboard diagnostic calls. Free bays are not a guarantee of road access, and render instances are not a total trip count or speed measurement. Population/business totals and route-level congestion statistics require additional authoritative native interfaces and are not invented here.

Six JavaScript metric tests passed. Exact native executable and WASM hash are unchanged from the verified junction-markings release. The actual compiled dashboard was exercised twice in an isolated candidate and again with final packaged assets on a real populated disposable schema12 save: 3 on-road rendered motor instances, actual 0 walkers and 0 cyclists at that snapshot, 20 green and 48 red movement states, 20 incoming approaches, 8 parking sites/access records, 11 occupied, 2 reserved and 163 free bays. All displayed values matched their real native sources. Manual/automatic throttling, no requests while closed, unique reopened snapshot, no lane/trip creation debug calls, no browser errors, clean server close, and 1600×1000, full 1920×1080 and 1280×720 layouts verified. Same save schema and underlying native build identifier; existing healthy schema12 cities open without migration.

![Real current traffic overview](docs/screenshots/schema12-traffic-dashboard.png)

![Same dashboard in 720p](docs/screenshots/schema12-traffic-dashboard-720p.png)

## Screenshots - actual compiled game

These were captured from the compiled game in isolated disposable cities, not mockups.

### Real schema11 mobility

![Actual parked household vehicle in its occupied bay](docs/screenshots/schema11-real-parking.png)

![Actual household bicycle trip](docs/screenshots/schema11-real-bicycle.png)

![Actual household walking trip](docs/screenshots/schema11-real-walker.png)

### Historical planning and zones (earlier checkpoint)

![Modern planning interface, road preview and zoning tools](docs/screenshots/modern-ui-planning.png)

### About and release information

![Current main-menu About section](docs/screenshots/revival-about.png)

### Credits

![Independent revival credits and Nacre typography in the real main menu](docs/screenshots/revival-nacre-credits.png)

### A real implemented road and residential building

![A real road and generated building using the modern browser build](docs/screenshots/modern-ui-implemented-city.png)

### Building inspection

![FamilyHouse inspector in the actual game](docs/screenshots/modern-ui-inspection.png)

### Reopened after a clean save

![Reopened city retains the original road and generated house](docs/screenshots/modern-ui-reopened-city.png)

### Stable Rust live render

![Actual stable Rust game render](docs/screenshots/modern-rust-render.png)

### Road catalog and visual road materials

![Actual lane material planning](docs/screenshots/road-material-preview.png)

![Three material roads implemented in the simulation](docs/screenshots/road-material-implemented.png)

### Main menu and separated savegames

![Actual Citybound main menu](docs/screenshots/citybound-main-menu.png)

![Two real independent disposable test cities](docs/screenshots/citybound-savegames-two.png)

### Continuous markings at straight road joins

A true degree-two, matching-width, asphalt continuation gets centre and edge markings derived from the actual native connecting lanes; T/X and mismatched material or geometry junctions remain intentionally interrupted. Real browser test compares an identical directed native 16-lane graph before and after the overlay, and verifies a through route. No save schema change is required.

![Before: straight join marking gap](docs/screenshots/straight-join-before.png)

![After: straight road markings continue across the actual join](docs/screenshots/straight-join-after.png)

![T-junction retains conflicts and signals](docs/screenshots/straight-join-t-junction.png)

![X-junction retains conflicts and signals](docs/screenshots/straight-join-x-junction.png)

### Actual traffic signals and road connectivity

![Native T junction with live signal heads](docs/screenshots/traffic-signal-t-junction.png)

![Native multi-direction intersection signals](docs/screenshots/traffic-signal-phase-a.png)

### Actual demolition and modern menu sections

![Selected road demolition preview](docs/screenshots/bulldozer-preview.png)

![Road actor demolished while neighbor remains](docs/screenshots/bulldozer-implemented.png)

![Building demolition action](docs/screenshots/bulldozer-building-implemented.png)

![Real global settings](docs/screenshots/citybound-main-settings.png)

## Gameplay retained

- Draw curved roads using control points. Existing road and lane geometry, intersections, neighbouring-town connections and the microscopic traffic model are retained.
- Create planning projects, designate land-use polygons, edit control points, undo and redo plan steps, then implement the project.
- Six zone choices remain available: residential, commercial, industrial, agricultural, recreational and administrative. Selection does not guarantee complete simulation support for each zone.
- Procedural lots, architecture, households, resource exchanges, shops, farms, market, routefinding, vegetation and time-simulation code remain part of the game.
- Inspect buildings and household information; use Tutorial and Settings & Controls for the original controls.
- The city clock supports pause and adjustable simulation speeds. Camera panning, zoom and rotation remain available.

This is a work-in-progress simulation, not a feature-complete city builder. No claims are made about exhaustive economy, long-run traffic, every zone type or multiplayer stability.

## Why saving changed

The historical actor storage maps live actor memory to files. A process-local configuration watcher contained an External box pointing to memory belonging to the former process. The initial real clean-close/reopen test hit Windows access violation 0xC0000005. The watcher is now a process-local polling cache, outside the persisted actor. Invalid file updates are reported without replacing the last valid configuration.

Citybound now holds an exclusive kernel-managed lock for each open save directory: Windows share-mode exclusion; nonblocking exclusive flock on Unix. This prevents two updated servers opening the same directory while allowing separate worlds. The lock file is deliberately retained; the OS releases its handle when the process dies. Do not delete the lock file during a running session.

A marker records active/uncompleted sessions. It is removed only after simulation stops and mapped actor state is dropped. An unclean session, incompatible save schema, or unversioned nonempty directory is rejected rather than overwritten. These protections are not a transactional save system or automatic crash recovery. Keep independent offline backups. If a city is refused, preserve its files and restore a verified compatible backup; do not casually delete the marker.

**Save compatibility break:** the native actor layout has changed. The current integrated build uses `citybound-save-schema-11-mobility-guarded`, independently of its displayed version. The launcher retains verified schema-10 parking/path geometry, schema-8 direct-construction and schema-4 material saves through the matching runtimes (`CITYBOUND_COMPAT_RUNTIME10`, `CITYBOUND_COMPAT_RUNTIME8` and `CITYBOUND_COMPAT_RUNTIME4`). They are not automatically migrated. Start a new city for parking and active-path tools. A future logical migration must be designed and tested on a copy.

## Running the updated game

Build the matching stable native server and browser assets as described in [MODERN-UI.md](MODERN-UI.md). Open the local main menu using the Windows latest launcher or:

    node repo_scripts/city-manager/manager.js

Open http://127.0.0.18:1261/ in a WebGL-capable browser. Choose New city or a compatible savegame. The Main menu button opens the save/continue and save/return actions. Keep original saves untouched; a clean server close is required before copying or reopening a save. Direct native console play remains an optional fallback.

## Modern browser build

The new builder uses Node 22 or newer and does not require the former Node 12/Parcel 1/deasync pipeline or npm 6 for its JavaScript runtime. Its dependencies and original Monet Git revision are pinned in a separate npm lockfile. Rust WebAssembly output is built directly with stable Rust and the validated compatible stdweb JS bridge.

    npm ci --prefix repo_scripts/modern-build --ignore-scripts --no-audit --no-fund
    node repo_scripts/modern-build/build.js

Build Rust WebAssembly first (see [MODERN-UI.md](MODERN-UI.md)). The builder preserves the native server's HTML template parameters, creates CSS, JS and hashed assets, then copies the existing WASM file into the dist folder. The CJS Promise bootstrap is loaded directly so esbuild's dynamic module namespace cannot wrap the thenable incorrectly.

## GitHub metadata and attribution

The About tab separates the local experimental build from the selected public GitHub repository. The **Check GitHub status** button makes a credential-free, read-only request to the repository's latest-release and open-milestone API. It displays the real tag, milestone title and actual open/closed issue counts, or an explicit unavailable status; it never invents success or a version. The default repository is citybound/citybound. Build with CITYBOUND_GITHUB_REPOSITORY set to owner/repository to point at a future fork. The local version stays WIP until an actual release is made.

Citybound was originally created by **Anselm Eickhoff (ae play)**. Genesis adds **Kevin Vanden Ostende** as Project Revivor of this independent continuation (modified 2026–2027). The revival is intended to remain free to play and open source under GNU AGPL-3.0. Original authorship, icon credits and license notices remain; the current interface does not solicit donations. It is not an official release by the original developer. The displayed build ID can be generated from the actual checked-out Git revision using:

    node repo_scripts/write-version.js

The script derives a tag/revision and dirty flag using Git, not a fake release number.

## Construction queue reliability

Rapid directly applied road edits can reuse deterministic prototype IDs while previous native construction batches are still queued. A single-key pending prototype map used to replace an earlier payload; a morph could consequently panic. Each prototype ID now holds its own persisted FIFO queue. Native/browser tests queue six real demolition/rebuild transactions while the simulation is paused, save and reopen the same disposable city with the exact paused tick and pre-drain lane graph, then resume to the final X junction (40 actual lanes, four real stop bars, 16 movement heads; 22 old and 22 new lane actors). Both stops were clean and the directed eastbound route was preserved. No player save or previous runtime was altered.

## Simulation: population and industrial supply chains

Vehicle trips originate from real household members and business market requests. In three controlled comparative tests with the same five-road layout and a seven-simulation-hour observation window, 0 local residents/0 businesses yielded 0 accepted road trips, 6/3 yielded 10, and 24/11 yielded 37. These are measured scenario results, not fixed traffic multipliers. External portal households were distinguished from local residents.

Industrial zones now allow the existing Mill and Bakery production actors to occupy real lots. Bakeries consume flour and dairy instead of increasing those inventories during production; Bakery, Mill and three farm types now process actual market-evaluation callbacks just like existing Family and GroceryShop actors. The combined schema-8 run completed 22 real business road entries, 21 arrivals in the observation window, including two successful bakery ingredient trips, with seven resident road trips and clean shutdown. The separate isolated production test had five successful bakery ingredient trips. No decorative spawned vehicles, new factory models or truck AI are claimed. Optional native trace `CITYBOUND_TRAFFIC_DEMAND_TRACE=1` is available for isolated diagnostics, disabled by default; results vary across procedural cities.

## Verification

| Check | Result |
| --- | --- |
| Native Windows release server compilation | Passed with stable Rust 1.101.0 |
| Rust WASM and modern JavaScript/CSS bundle | Passed; Node 26.3.0, esbuild 0.28.2 and Less 4.10.0 |
| Rust save-guard unit tests | 4 passed on both historical Rust and stable 1.101.0: duplicate lock, clean reopen, unclean marker, incompatible/partial save protection |
| Fresh modern npm lockfile install | Passed independently; esbuild and Less compiler smoke tests |
| JavaScript regressions | 15 passed at stable material checkpoint; 11 direct-transaction and safe-save tests passed at schema 8 |
| Direct building | Actual roads, zones, T-junction signals, bulldozer, and cancellation without visible Plan mode; exact road IDs survive clean restart |
| Undo / Redo | Verified in earlier project-planning mode; direct-construction undo/redo is work in progress |
| Building inspection | Verified on a real saved Family House: hover, pin, household and three member records, close |
| Actual browser layout | 1920x1080, 1280x720, 800x720 |
| GitHub API | Fixture rendering plus real upstream milestone; no token used |
| Duplicate native process | Rejected before opening same save |
| Clean close and reopen | Real isolated city reopened, retaining exact Road and Zone gesture IDs and generated Building |
| Interrupted native process | Disposable interrupted city rejected; original files retained |
| Full modern Rust 1.101.0 compilation | Passed native and WASM after porting compact, kay, chunky, kay_codegen and stdweb |
| Road catalog and surface E2E | Six exact lane configurations and three material groups, independent actual control-point drags, clean reopen |
| Named savegames and menu | Two actual schema-8 test cities; exact road ID, Save & Continue, independent new city, path/origin checks |
| Camera controls | Real middle-button pan, right-button rotation and wheel zoom; left-click construction unaffected |
| Nacre | Original local Comfortaa and Inter loaded; actual KVO monogram, 3 viewport sizes; credits shown by default |
| Industrial supply | Native compiled and actual mixed zoning test passed, including genuine ingredient procurement and clean stop |
| Launcher settings and credits | 19 persistent settings, verified origin-specific live settings and reconnect; original attribution and AGPL retained; donation promotion removed |
| Historic save migration, power-loss transaction recovery, long-run/load/network stability | Not certified |

The test harness is in repo_scripts/source-e2e.js. It always creates a fresh test directory beneath target and uses a separate loopback address. No original player save was used or migrated.

## Parking areas and active paths

Physical parking construction was verified in an isolated schema-9 game (22 bays, paved entrance to a real road, save/reload and deletion). Independent Foot/Cycle/Shared native paths were verified in isolated schema-10 gameplay with compatible graph links and unchanged 10-lane vehicle topology after building and removal. Detailed scope: [PARKING.md](PARKING.md), [ACTIVE-PATHS.md](ACTIVE-PATHS.md). Real parking occupancy and moving pedestrian/cyclist trips have since been verified and integrated in schema11. The combined queuefix schema-10 runtime was verified in a real disposable city: parking and Foot/Shared native paths preserve their actual saved IDs/route through a clean reopen and separate demolition.

![Native 22-bay parking area and paved road entrance](docs/screenshots/parking-built.png)

![Real parking geometry preserved after reopening](docs/screenshots/parking-reopened.png)

![Actual mode-aware Foot, Cycle and Shared paths](docs/screenshots/active-paths-built.png)

![Actual reopened path geometry and links](docs/screenshots/active-paths-reopened.png)

![Final combined schema-10 parking and paths, from the tested game](docs/screenshots/schema10-combined-network.png)

![Final connected X junction after queued edits, clean save and reopen](docs/screenshots/schema10-queue-reopen.png)

## Genesis project identity and traffic signal modeling

The independent continuation is now named **Genesis**. The previous standalone Rust/Bevy experiment is a separate, paused project. The upstream Citybound attribution, AGPL-3.0, third-party notices, original source reference, native executable and save format remain intact. The launcher retains the original managed city directory and protocol identifiers, so no migration is required. The old Citybound launcher script forwards to the renamed Genesis launcher.

The 3D signals now use one compact, metre-scale vertical three-aspect housing per actual incoming lane, circular lenses, hoods, and integrated small direction indicators. Wider roads use one casing per lane on lane-aligned overhead supports. When direction phases differ, the common lens remains dark and the smaller red/green arrows display the genuine separate movements; when unanimous, the corresponding common lens lights. Red and green follow the actual native connector states; the amber lens remains physically present and unlit because the current native state protocol does not expose a distinct amber phase. No traffic timing or lane graph changes were made. In the actual packaged runtime, all 67 prior directed native lanes remained identical before and after the red/green phase changed; 25 native movement states are represented by seven physical lane casings (four at X, three at T). A separate actual 2+2-lane X tested 20 additional movement states on eight casings and four overhead supports. Eleven signal tests, 28 combined JavaScript regressions, and actual 1080p browser tests passed. An independent named city was built, saved and reopened with its exact original road ID; Save & Continue and a second independent city also passed.

![Genesis main menu and original attribution](docs/screenshots/genesis-main-menu-credits.png)

![Genesis compact signal model at a native X junction](docs/screenshots/genesis-compact-traffic-signals.png)

![Genesis actual multilane gantry signals](docs/screenshots/genesis-compact-multilane.png)

![Genesis original SVG toolbar and zoning icons](docs/screenshots/genesis-own-icons-zones.png)

## Independent Genesis interface icons

All fifteen Icons8 PNG references were replaced with native Genesis vector pictograms using a consistent, locally bundled Nacre line style. The original PNG files remain in the upstream Citybound history and the local pre-replacement archives; they are not included in the new Genesis browser distribution. The original Citybound credits, historical icon attribution in previous versions and applicable third-party license notices remain intact. Toolbar action identifiers, labels, zone colors and behavior have not changed. Icon paths and credit wording are regression-tested, and the actual browser toolbars verify successful loading of individual vector assets.

## Development roadmap

See [ROADMAP.md](ROADMAP.md) for verified features, current priorities and the remaining grade-separated transport, crossing and larger-city improvements.

## Remaining modernization

The JavaScript build is genuinely updated, but React and Ant Design remain within compatible legacy major versions. A new major-version UI migration and security audit are separate milestones. The stable native build no longer requires a historical nightly or cargo-web. The legacy actor layout and dependencies are explicitly preserved and selectively corrected; older major versions still need modernization. See [RUST-MIGRATION.md](RUST-MIGRATION.md) for a staged migration that prioritizes save integrity.

## License and contributing

Genesis continues under GNU AGPL-3.0, with the original [license text](LICENSE.txt) restored verbatim. See [copyright and attribution](COPYRIGHT.md) for the original contributors and the 2026–2027 Genesis revival; bundled third-party licenses remain unchanged. Please review [CONTRIBUTING.md](CONTRIBUTING.md) and use a feature branch.

Only source, intentional documentation and test assets belong in the repository. Do not commit generated build output, local saves, downloaded binaries, credentials, private logs, machine-specific paths or local dependency caches. This development update is not yet a public release.

## Road drawing reliability hotfix (1 January 2027, unchanged schema 12)

A real screen-recorded crash was reproduced in an isolated matching native/browser test city: the original browser mesh grouper panicked at a 2,000-vertex queue limit while previewing a tight curved loop. A new render-only batching wrapper splits oversized indexed meshes triangle-by-triangle, preserves winding and coordinates, retires all parts of a replaced or removed logical prototype, and avoids concatenating all junction lanes and road-marker sides into a single u16-indexed mesh. Native simulation actor layouts and saved city format are unchanged. Three Rust regression tests, including a 14,001-vertex indexed fan with identical triangle coordinates and multi-piece replacement/removal, passed.

Newly authored ground roads use actual Descartes minor arcs, serializing the exact native radius-scaled incoming tangent and bounded outgoing tangent. Earlier segments remain fixed as more points are added. The same resolved centerline is validated against all ordered authored points and plausible segment lengths, and a self-crossing or overlapping single draft is rejected with a visible message instead of constructing a partial or malformed road. Ordinary distinct roads can still cross and connect. To close a loop onto its own earlier stretch, build the first section and then connect a separate road. Automatic safe self-junction splitting and nicer physical asphalt at complicated junctions remain open. No old road or player save is rewritten merely by opening it.

Escape returns to the inspection tool immediately and discards an unfinished private transaction; an already submitted construction is not rolled back. Actual browser acceptance in a fresh local city replayed the original crash actions, accepted a normal native curve, rejected a self-cross, tested Escape from each of Roads, Zones, Parking, Paths and Bulldozer, then built three connected curved roads including a six-lane crossing. Live native geometry reached 1,932 indices and all three exact authored road IDs survived a clean reopening. The exact packaged runtime also passed named-city creation, save/continue, independent second city and secure clean close. 42 JavaScript regression tests and 3 Rust mesh regressions passed. Existing schema-12 saves remain compatible.

Screenshots: [normal native curve preview](docs/screenshots/genesis-road-safe-preview.png), [invalid self-overlap is visibly refused](docs/screenshots/genesis-road-safe-invalid-overlap.png), [real committed roads after reopening](docs/screenshots/genesis-road-safe-reopened.png).
## Standalone Windows application and responsive menu (1 January 2027)

Genesis now opens in a native Windows WinForms executable with an embedded Microsoft WebView2 renderer, not a separate browser tab. It starts and owns a hidden local manager, hosts the existing Rust/WASM simulation, preserves all prior save-schema compatibility mappings and safely waits for the authenticated managed quit acknowledgement and its own manager's exit. Existing cities are untouched; no new account is required. The app has separate local UI preferences (old browser storage is not automatically imported). The existing browser launcher is retained as Start-Genesis-Browser.cmd for explicit fallback. The Latest launcher starts the app without a separate console window. The desktop source, pinned SDK instructions, and build script are in [repo_scripts/desktop-shell](repo_scripts/desktop-shell/README.md); Microsoft WebView2 runtime is required and the local Microsoft DLLs include their license and notices.

The main menu fits available width and height, including active-city actions; all long sections paginate instead of scrolling or clipping. Ten actual browser viewports from 1920 × 1080 to 360 × 440 passed all five sections, active-city layout and accessibility of every one of the 19 settings and an isolated 18-row save-list fixture. The real native desktop window was resized to 500 × 650 and minimum 360 × 440; WebView2 document dimensions exactly matched the client with all five tabs visible and no outer scrollbar. After restoring 1500 × 900, real pointer-created road c9a269ce-d53a-42d7-a740-143c029e5473 survived clean save/return and exact reload; native X requested safe quit, acknowledged, and the owned manager exited with code 0. No user save was opened during these tests.

Screenshots: [native menu](docs/screenshots/genesis-desktop-menu.png), [narrow menu](docs/screenshots/genesis-desktop-narrow-credits.png), [small settings](docs/screenshots/genesis-desktop-minimum-settings.png), [native game](docs/screenshots/genesis-desktop-game.png), [exact city reopened](docs/screenshots/genesis-desktop-reopened.png).
## Graphics and performance settings (1 January 2027)

The existing Settings & controls page now starts with Graphics & performance: Performance (0.7x, 30 FPS, 25% vegetation, facade details and parked-car visuals disabled), Balanced (1x, 60 FPS, 50% vegetation), High (1.5x, 60 FPS, all detail) and Ultra (2x, display-refresh/unlimited, all detail; legacy default). Custom settings can be changed individually: render scale 0.5x to 4x (pixel-budget ceiling 16 MP and 8192 per dimension), 30/60/120/display-refresh limit, vegetation 100/50/25/off, facade props, parked-vehicle visuals and a measured FPS/render-buffer size/CPU draw-submission overlay. The frame limiter skips rendering only; the Rust networking/simulation and per-frame camera input are not throttled. Objects remain simulated, including hidden parked cars. Older runtime clients support existing render scale; the manager identifies whether the new graphics handshake is available. Preferences persist locally and apply on return to the city; no city format change.

Actual paused schema-12 test city at the same tick 104501: Ultra used a 3000x1800 draw buffer at 1500x900 UI, all 3109 vegetation instances, 220 facade instances, 11 parked and 3 moving cars. Performance used 1050x630 (87.75% fewer pixels), 706 vegetation instances, no facade or parked-vehicle rendering, and all 3 moving cars; native counts remained 3109 / 220 / 11. All four presets and independent settings, actual frame cap, FPS overlay, preference persistence, clean close and existing camera/key reconnect pass. These are actual rendered work reductions, not a promise of specific GPU frame rates; automated headless tests use a software renderer. Existing native executable and WASM are byte-identical to road-safe, same save schema 12, 69 JavaScript tests and ten scroll-free menu viewport checks with all 25 controls reachable and active city layout passed. Tests used only disposable copies and fresh test cities. The prior runtime remains locally available.

Screenshots: [graphics settings](docs/screenshots/genesis-graphics-settings.png), [Ultra](docs/screenshots/genesis-graphics-ultra.png), [Performance](docs/screenshots/genesis-graphics-performance.png), [real FPS overlay](docs/screenshots/genesis-graphics-fps-overlay.png).
## Genesis release numbering (1 January 2027)

The revived project has its own human-readable version, starting **v0.1.0-alpha.1**. The map HUD displays GENESIS, ALPHA BUILD · NOT FINAL, and that release version, with the original native build identity retained in diagnostic markup and About. The release manifest is GENESIS_VERSION.json at the project root; the modern build snapshots it into genesis-release.json inside the packaged runtime and stamps the HTML. The launcher reads the selected runtime's manifest, not an arbitrary current source value; older runtime saves without a manifest are identified as legacy development runtimes rather than pretending to be Alpha 1. Increment the alpha prerelease suffix for each subsequently verified playable update; use a new minor release when there is a substantial new feature milestone. Experimental/unpublished intermediate tests do not increment the public-facing release. Release numbering is independent from the original Citybound Git commit label and the native save compatibility schema. This is not a public release or a license change.

Actual schema-12 fresh test city: all three labels and their nonoverlapping positions verified at 1500x900, 1280x720 and 360x440, manager and game report matching release, actual native identity unchanged, clean save confirmed. [Alpha version HUD](docs/screenshots/genesis-alpha-version-detail.png).
## Genesis v0.1.0-alpha.2 — input focus, fullscreen and organized settings

The Windows desktop host starts borderless fullscreen on the selected monitor by default and restores the preferred window mode on future launches. F11 toggles immediately, restoring exact normal or maximized windowed geometry; Escape still cancels the game tool. Settings now has separate Graphics, Controls and Gameplay tabs, with all 25 existing options and a native-only Window mode selector (26 total in Windows), host-confirmed values and no display-mode option in browser fallback. All ten viewport layouts and active-city menus remain accessible through paging, not scrolling; the actual native 1920x1080, 500x650 and 360x440 windows were tested. Graphics reset restores fullscreen default.

Alt+Tab was reproduced in a real test city: after Alt-down followed by blur without key-up, the camera's native UI rotating state stayed true. Reset only transient modifiers, key-pan, drag capture and gesture tracking on focus loss/visibility; preserve camera pose and existing tool/world state. Windows native deactivation sends a trusted loopback parent-to-child input reset, including iframe focus; actual Alt-down and physical native sibling-window activation with no key-up reset all camera states. Wheel zoom, fresh middle/right drag, and construction after interrupted drag are tested. F11 preserves the actual game. A native test also caught a stale game context after a clean save/reopen; replace the game iframe rather than reuse the prior browsing context, only after successful native save or explicit reconnect. The settings handshake always targets the actual current iframe. Final native fixture city-87323b1fc66fd3b11b438ba9, road 5cbd82f9-536d-4abf-acd6-bdc481d4e24f exact reopened and native X saved/closed with clean manager exit. Browser final actual separate two-city save and Save & Continue reopened exact road in each new frame, and the original road drawing panic regression passed too. 69 JS tests passed. The native simulation and WASM remain byte-identical; schema12 saves are compatible with both Alpha 1 and Alpha 2, no migration. No player saves used. Alpha 1 and old native host preserved. AGPL and all original notices retained in packaged Alpha 2.

Screenshots: [Graphics fullscreen](docs/screenshots/genesis-alpha2-fullscreen.png), [windowed](docs/screenshots/genesis-alpha2-windowed.png), [reopened native game](docs/screenshots/genesis-alpha2-reopened.png), [Alpha 2 label](docs/screenshots/genesis-alpha2-version.png).