# Traffic through the day

Last reviewed: 2027-01-02. All traffic comes from what people and businesses need. Nothing adds cars to fill streets.

## What the player sees

- **Traffic around the clock.** Most people go to work in the morning, others start in the afternoon or at night. Shops and bakeries are supplied day and night, so the streets are quiet at night but not empty.
- **Commuters.** Some people work in the neighbouring towns, and drive there over the roads that lead out of the city. Jobs and shops in the city come first: they pay better, cost less and take less time.
- **Junctions stay clear.** A car waits before the junction when the road behind it is full. The light can therefore be green while cars wait.
- **Buses.** A line keeps running when the road beside a stop is widened, narrowed or divided into pieces. The Traffic overview shows how many buses drive, and which line stands still and why.

## How it works

- `offers/mod.rs` has the three shifts. A shift lasts eight hours and can start during a window: day 5 to 11, evening 11 to 18, night 20 to 2. Shops, bakeries and mills have evening or night jobs where that makes sense.
- Every resident has a fixed personal rhythm: 76% live by day, 14% start later and 10% work at night.
- Drivers of businesses return to their own building after every trip. Before, they stayed at the supplier after the first one.
- Neighbouring towns offer jobs and wholesale goods, and are connected to the road that leads to them. They never cause new zones to be built on.
- Existing cities get the new jobs and opening hours within ten minutes of game time. The save schema is unchanged.
- `can_clear_junction` in `microtraffic/mod.rs` decides whether there is room behind a junction. Cars that turn back are an exception, because two full roads that turn into each other would otherwise wait forever. It does not apply to roundabouts, nor where a road only gets more or fewer lanes.

## Measurements

`rhythm_tests.rs` lets three towns grow for a day and then counts for a day. Large town, 90 families and six junctions:

| | Before | After |
|---|---|---|
| Hours without any car | 20:00 to 4:00 | none |
| Supply trips | none | every hour |
| Trips without a route | 3 | 0, 5 and 14 in three runs |

The `busy_town` tests put 100 and 180 cars on six junctions. Before, both ended with cars that stood still forever; now every car arrives.

## Limits

- In the first hours of a city with roundabouts, cars sometimes circle on a ring until their routes are renewed, and traffic waits behind them. This was so before too: one crossing test fails for it in 6 of 18 runs of the old version and 8 of 18 runs of the new one.
- The Traffic overview does not count residents, jobs and trips yet.
