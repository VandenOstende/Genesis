# Road pieces and nodes

Last reviewed: 2027-01-01. A road is drawn as one line, as before, and can then be changed from node to node.

## What the player sees

- **Nodes** lie at road ends, at crossings and roundabouts, and every 15 m in between. The piece at the end of a stretch can be shorter; a rest under 5 m joins its neighbour.
- **Roads > Change pieces.** Choose a road type, then click a piece, or drag along the road for several pieces. Clicking a one-way or asymmetric piece with its own type turns it around.
- **Bulldozer > Road pieces** removes pieces in the same way. **Whole roads** removes everything that was drawn as one road.
- **Undo last change** puts the previous pieces back, as long as nothing else has changed them.
- Bridges and tunnels change as a whole, because their ramps need the full length.
- A change that does not fit is refused with the reason, for example a placed building, a parking lot or a roundabout in the way.

## How it works

Pieces are computed from the plan by `transport_planning/road_pieces.rs` and are not saved. Changing a piece divides its road gesture into ordinary road gestures; the first part keeps the original ID. Equal neighbours become one road again. The save schema is therefore unchanged and existing Alpha 4 cities can use the tool.

`transport_planning/joins.rs` recognises the places where one road simply goes on as another:

- They take less room than a crossing, and traffic that goes straight on does not wait or turn back there.
- Where lanes end, the join is as long as the road allows. The lanes take turns, and a car only merges while no other merging lane is occupied.
- Oncoming cars that stay in their own lanes no longer block each other in junctions.

Changing roads in a busy town also showed an older weakness in the routes: lanes could keep an outdated distance and send cars to each other in circles. In `pathfinding/mod.rs` a lane no longer offers a route to the lane it learned it from, accepts that a known route became longer, and drops routes that lead nowhere. A car that just changed lanes never goes straight back (`microtraffic/mod.rs`).

## Tests

| File | Checks |
| --- | --- |
| `road_pieces_tests.rs` | Division into pieces; every piece of a town widened, narrowed, made one-way, removed and restored, with all lanes connected |
| `roundabout_tests.rs` (`traffic_passes_*`) | Steady traffic over wider and narrower pieces at speeds 1 and 32: every car arrives and car bodies never touch |
| `repo_scripts/road-pieces.test.js` | Pointing, dragging, turning around, undo and building several roads in one step |
| `repo_scripts/road-pieces-e2e.js` | The whole tool in the game, with traffic, saving and reopening, in a disposable city |
