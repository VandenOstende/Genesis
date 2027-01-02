# Public transport: bus lines

## Playing

Select **Buses** in the construction toolbar and click beside ordinary roads to
place stops in driving order. Choose 1 to 12 buses and press **Build line**.
After the last stop the buses return to the first. The panel lists every line
with its buses, waiting people, passengers on board and passengers carried, and
says which stop keeps a line from running. **Remove** takes a line off the map.

- A line has 2 to 24 stops. Consecutive stops on the same side of the road must
  be at least 30 m apart. Stops need an ordinary ground-level road and stay
  clear of junctions. Like all traffic, buses only find routes on roads that
  connect to a junction.
- A stop moves along when the road beside it is widened, narrowed or divided
  into pieces, and the line keeps running.
- Traffic drives on the right. A stop serves buildings on its own side of the
  same stretch of road, within a 250 m walk. People do not cross the road, so
  place stops on both sides.

## How it works

- Buses are vehicles in the ordinary traffic simulation. They are longer than
  cars, queue, obey signals, and hold up traffic while they stand at a stop.
  A bus carries 40 people and stays on the road until its line changes.
- A household member who would otherwise drive compares the bus with the car.
  The bus estimate is the walk to and from the stops, half the time between two
  buses, and the ride. The car estimate is driving time plus 180 seconds for
  walking to the car, parking and walking on. Those 180 seconds are a modelling
  assumption (`CAR_DOOR_TO_DOOR` in `transport/transit/mod.rs`), not a
  measurement. Walking or cycling the whole way is still considered first.
- Only errands that can be done on foot use the bus. Goods keep using vehicles.
- Passengers, buses and waiting people are part of the save.

## Known limits

- If a road under a line is removed, its buses disappear and return once the
  route exists again. People on board give up and choose again from home.
- Crossing traffic can briefly overlook the rear of a bus once its front has
  left a junction.
- There are no fares, timetables, depots, bus lanes or transfers between lines.
