# Parking areas: physical construction and tested native occupancy

## What is implemented

Select **Parking** in the construction toolbar; click the corners of a convex site
(3–32 distinct points, at most 400 metres span) directly beside a road and
double-click the last point. The site needs a usable road-facing entrance and
room for at least one bay. Road and occupied building-lot overlap, overlapping
parking sites, concave/self-intersecting and degenerate shapes are rejected.
Road access is measured against the actual paved road footprint, not just
the centreline. A frontage with all three entrance samples within 1.5 m of
road pavement is considered near enough; the actual 6-metre-wide paved apron
then crosses the reserved shoulder only to the visible outer road surface.
The apron is part of the native parking geometry: trees and vacant parcels
are excluded and overlapping occupied building lots or parking sites are refused.

Native parking layout is deterministic: a continuous shared 6-metre driving
aisle, rows of actual 2.5 × 5-metre bays, and no bay or aisle segment outside
the convex polygon. The game paints the real native geometry; the toolbar
reports built lots, physical bay capacity and road-adjacent lot count.
Native planning reserves the entire footprint against vacant lots and
vegetation without turning parking edges into road frontage. Existing occupied
building lots cannot be overlapped. Selecting the Parking category in the
bulldozer removes the actual parking gesture and releases the footprint;
existing roads remain. If the adjacent road is removed later, the physical
parking site survives as disconnected.

The parking intent and prototype are persisted in the authoritative native
plan and saved/reopened normally. Native actor/storage layout has changed:
the verified geometry-only release uses schema 10 queuefix and its exactly matched WASM bundle (the earlier isolated proof used schema 9). Older
schema-4, schema-7 and schema-8 saves must continue with their corresponding
verified runtime until a real logical save migration is implemented. No
editing of schema markers.

## Geometry-only playable baseline

There is no parking vehicle ownership, reservation, trip re-routing, parking
maneuver or occupancy simulation in this stage. The road-adjacent entrance
and paved apron are geometric, not a lane graph connector. The shown capacity is physical
capacity only, not current occupancy; no synthetic cars are shown. Only
convex sites and one shared aisle with two flanking rows are supported.
Changes in the adjacent road can alter access/layout; no persistent parking
vehicle assignments exist to migrate.

## Next functional step: verified isolated occupancy implementation

Attach a real parking actor to a routable non-intersection lane.
When a real household member Trip resolves its original destination,
choose an available reachable site close to that destination and reserve a
specific bay. Route the native moving vehicle to the entrance using actual
PreciseLocation; only mark the bay occupied on Trip success. Preserve
the original household task destination to abstract the short walk.
If the next trip for the same household member starts, it should depart
from that entrance and release its bay upon successful injection. Failures,
demolition, household destruction and disconnection must clean reservations.
Capacity must not create fabricated trip demand or vehicle render instances.

## Native occupancy verification (verified local schema11 release)

The independently built parking candidate passed its actual natural-demand game test on 1 January 2027. Real household member trips reserve a specific native bay, inject onto a connected lane, drive to the validated entrance offset, and occupy the reserved bay only after a genuine arrival. The same owner’s subsequent successful road injection releases its previous bay. The stable vehicle identity is shared by the moving and parked render states, so a car cannot appear twice for the same owner. Reserved or occupied facilities reject destructive edits before the master plan changes; an empty facility can be demolished normally.

The final disposable browser test had eight facilities and 176 physical bays. A real Family member parked at site 22, bay 0, and a clean save/reopen preserved exactly the same owner, bay, position, orientation and RGB. The real screenshots before and after reload were byte-identical. An occupied-lot demolition was rejected, the same member's next actual driving trip released the bay, then an empty facility was demolished. Both sessions closed cleanly, with no browser errors. This verifies the isolated native and matching WASM implementation; the combined active-mobility build subsequently passed the final real browser acceptance, including exact paused and unpaused populated reopening with actual owned cars arriving at native bays. Latest now uses schema11 and retains older exact runtimes. One earlier isolated unpaused save access violation remains unreproduced; preserve independent backups and never bypass unclean-save guards.

Remaining boundaries: the final few metres from the lane entrance to the exact bay and the subsequent walk to the original destination are abstracted, not animated. No on-street parking, towing or impound system, nor parking-aware route-time market quote. Unsafe conflicts between active paths and parking areas must be conservatively blocked until a real crossing/reservation system exists.