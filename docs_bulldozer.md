# Bulldozer planning tool

The **Plan > Bulldozer** mode lets the player choose roads, zones or existing building lots.

- Hover over a valid object and click to queue that whole gesture. The red outline marks a queued demolition; the orange outline marks the currently hovered object. Overlapping objects/crossings are rejected rather than silently deleting a random gesture. Choose an unambiguous section.
- The pending count, Undo and Redo follow the native plan history. The actual city is unchanged until **Implement**. The native planner calculates its normal construction, morph and destruction actions.
- Roads retain the existing drawn geometry unless selected for demolition. A zoning designation and a building are separate gestures; removing zoning does not automatically clear its buildings.
- Building demolition acts on the selected occupied building lot, uses the existing building-destruction actor (including removal of households), and does not impose a lasting construction ban. A still-zoned site can naturally redevelop. Building lots already removed by a later road are not selectable without a currently rendered building at the click.
- The natural vegetation gesture is not offered for demolition. Primary pointer click only; drag/pan, right-click and ambiguous targets do not queue destruction.

Implementation: an appended `CBGestureIntent::Bulldozed` history tombstone is ignored by the normal prototype calculators, preserving the existing gesture ID and committed steps. It is not a renderer-only hide operation. Keep matching native and browser versions and do not open saves from an earlier actor schema.

Tests:
- `node --test repo_scripts/bulldozer.test.js`: five focused JS tests (exact gesture selection, Undo/Redo, categories, ambiguous and invalid targets, Stage typed-array normalization).
- 
ode --test repo_scripts/bulldozer-wasm-geometry.test.js: actual compiled WebAssembly wire-shape and area hit tests, safe incomplete geometry, unit tombstone serialization and road/zone/building typed outline meshes.
- `cargo test --locked -p cb_simulation bulldozer_tests --jobs 2`: four focused native Rust tests (road, zoning and building actual prototype destruction; unaffected geometry preserved; Undo/Redo; retained zoning can become vacant and redevelop). The road planner can reassign internal prototype IDs; unchanged construction actors must be mapped via a real geometry-compatible Morph action.
- `node repo_scripts/bulldozer-e2e.js`: isolated browser integration test for two actual roads, pending outline/unchanged renderer, Undo/Redo, Implement, mesh reduction, neighbor and save reopening. Requires matching freshly built native server and WASM bundle.

- `node repo_scripts/bulldozer-landuse-e2e.js`: isolated browser integration test for an actual naturally developed building actor, its staged outline, actor disappearance after Implement, retained zoning, and separate zoning designation demolition while preserving the other zone and road.

Verified gameplay on a fresh isolated source-release test build:
- Road: staged red outline; actual lane-render geometry unchanged before Implement (288 indices); Undo/Redo from live server history; actual geometry reduced to 144 indices after Implement, unrelated road retained its exact intent.
- Building: a naturally developed real house actor was selected by its lot; the actor remained before Implement and disappeared after Implement; the original zone designation was retained.
- Zone: selected separately and removed by committing the real history tombstone; the other zone and the road remained unchanged.
- The E2E scripts save real screenshots in the disposable test folders. No source preview or fixture has been presented as real demolition.
