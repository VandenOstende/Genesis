# Roundabouts (Alpha 3)

Last reviewed: 2027-01-01. Playable roundabouts are part of Genesis v0.1.0-alpha.3 and later. Alpha 2 has no roundabouts.

## How it works

A roundabout is an ordinary native junction area whose connecting lanes form a one-way ring. Cars use the normal lane actors, routing and car following. There is no coordinator, reservation or separate transfer protocol.

- **Intent.** The player places `CBGestureIntent::Roundabout` with a centre and a radius. The radius is the driving line of the ring and is limited to 8-40 m. The roads are cut off 9 m outside it, and closer to rings below 16 m (7 m at the smallest). Cars drive slower on those small rings.
- **Ring.** `roundabout::connecting_lanes` gives every incoming road lane an entry curve and every outgoing road lane an exit curve, joined by ring segments. Traffic runs counter-clockwise. The junction has no traffic signals.
- **Fallback.** If the roads do not allow a ring, the planner builds an ordinary junction at the same place. Reasons include a road that does not point towards the centre, roads that are too close together for the size, or another junction that is too close. A later road change can cause this too, so existing traffic always keeps a usable junction.
- **Changes.** Adding or removing a road rebuilds the ring. Unrelated roads leave it alone.
- **Level.** Roundabouts exist at ground level only.

## Give-way rules

`roundabout::yield_rules` produces one-sided rules between the lanes, and `transport/microtraffic/mod.rs` applies them:

- A car on the ring near the merge holds entering cars at their give-way line. A moving ring car counts from two seconds of travel further away.
- A car that has passed its give-way line is reported to the ring as a car to follow.
- Entering also requires 10 m of room behind a slow car on the ring, so a busy ring keeps some slack.
- Two entry lanes of the same road take turns of 480 ticks, in an order that changes every turn.
- The speed on entries, ring and exits is at most 6 m/s.
- `Time::run_ticks` runs the ticks of one frame one by one with a short pause for messages, so high game speeds do not drive on outdated information.

Lanes leaving a roundabout seed their own routing landmark, because their single predecessor would otherwise keep them from becoming one.

## Building tool

`RoundaboutTool.tsx` has no fixed sizes: the player places the centre and sets the size with the mouse.

1. The pointer snaps to a crossing or road end within 20 m, otherwise to the nearest road.
2. The first click places the centre. The ring then follows the mouse, in whole metres from the smallest radius that fits (at least 8 m, so 16 m across) up to 40 m. Shape and validity come from the simulation's own planner through `roundabout_site::check`, which also gives the reason when a place is refused, such as a building or parking lot in the way.
3. The next click builds it. Pressing, pulling and letting go in one movement works as well. A size that does not fit turns red and is not built; a click well outside it places the centre there instead. **Cancel** discards the preview. **Undo** removes the last roundabout, or restores one that was just demolished.
4. The bulldozer has a Roundabouts category. After removal the roads meet in an ordinary junction again.

A road drawn onto a roundabout snaps to its centre so that it can join. A new or edited road that would break an existing roundabout is refused with the reason.

## Saves

The saved actor layout changed, so Alpha 3 has its own schema.

| | Alpha 3 | Alpha 2 |
| --- | --- | --- |
| Version | `0.1.0-alpha.3` | `0.1.0-alpha.2` |
| Save schema | `genesis-save-schema-13-roundabouts` | `genesis-save-schema-12-mobility-grade-separated` |
| Runtime folder under `target` | `manager-runtime-v13-genesis-alpha-3` | `manager-runtime-v12-genesis-alpha-2-visfix` |

The launchers keep opening schema-12 cities in the Alpha 2 runtime through `GENESIS_COMPAT_RUNTIME12`. Cities are not converted; roundabouts need a new city.

## Tests in the source

| File | Covers |
| --- | --- |
| `cb_simulation/src/transport/transport_planning/roundabout_tests.rs` | Ring shapes with three to five arms and with two lanes per direction; fallback to an ordinary junction; light and heavy traffic; three uneven and six arms; speed 32; a blocked exit; save and reopen with cars on the ring |
| `cb_simulation/src/transport/transport_planning/roundabout_site.rs` | Valid and refused places, later roads and snapping |
| `cb_simulation/src/city_tests.rs` | Whole towns around a roundabout: purchases that start by themselves at speeds 1, 4 and 32, opening hours, parking, and demolition and rebuilding under traffic |
| `repo_scripts/roundabout-tool.test.js` | Size from the mouse, undo, road snapping, the bulldozer category and refusal messages |

The roundabout traffic tests check after every simulated frame that car bodies do not touch. They also check that every arm gets a turn.

Run them from the project root, with the toolchain set up as in [RUST-MIGRATION.md](../RUST-MIGRATION.md). `GENESIS_ROUNDABOUT_TEST_MMAP_ROOT` can point to an existing folder for the disposable test cities; otherwise they go to the system's temporary folder.

```powershell
cargo test --locked --offline --release -p cb_simulation --lib
node --test repo_scripts/roundabout-tool.test.js
```

## Limits

- Roads must point towards the centre, and neighbouring roads need enough space on the ring for the chosen size.
- Two lanes per direction share a single-lane ring. There are no multi-lane rings.
- There are no crossings for pedestrians or cyclists. Crossings over roads are separate work and not part of Alpha 3.

## Earlier experiment

Before this approach, an isolated candidate used a coordinator that admitted one car at a time and reserved every lane of the ring. Alpha 3 does not use any of it. The [source patch](experiments/p5-roundabout.patch) is kept for reference and applies to the Alpha 2 source, not to the current source. The full test log of that experiment is in the Git history: `git show 59f6835:docs/ROUNDABOUT-INTEGRATION.md`.
