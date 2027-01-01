use kay::{ActorSystem, World, TypedID};
use compact::CVec;

pub mod ui;

pub use ::units::{Instant, Ticks, Duration, TICKS_PER_SIM_MINUTE, TICKS_PER_SIM_SECOND,
TimeOfDay, TimeOfDayRange};

pub trait Temporal {
    fn tick(&mut self, dt: f32, current_instant: Instant, world: &mut World);
}

pub trait Sleeper {
    fn wake(&mut self, current_instant: Instant, world: &mut World);
}

#[derive(Compact, Clone)]
pub struct Time {
    id: TimeID,
    current_instant: Instant,
    sleepers: CVec<(Instant, SleeperID)>,
    speed: u16,
}

const CYCLES_BETWEEN_TICKS: u8 = 4;

impl Time {
    pub fn spawn(id: TimeID, _: &mut World) -> Time {
        Time {
            id,
            current_instant: Instant::new(0),
            sleepers: CVec::new(),
            speed: 1,
        }
    }

    pub fn progress(&mut self, world: &mut World) {
        self.run_ticks(self.speed, 0, world);
    }

    /// Runs the ticks of one frame one by one. Messages between actors need a
    /// few cycles to arrive: without the pause, traffic at a high game speed
    /// would drive many ticks on outdated information.
    pub fn run_ticks(&mut self, remaining: u16, pause: u8, world: &mut World) {
        if remaining == 0 {
            return;
        }
        if pause > 0 {
            self.id.run_ticks(remaining, pause - 1, world);
            return;
        }
        {
            TemporalID::global_broadcast(world).tick(
                1.0 / (TICKS_PER_SIM_SECOND as f32),
                self.current_instant,
                world,
            );
            while self
                .sleepers
                .last()
                .map(|&(end, _)| end < self.current_instant)
                .unwrap_or(false)
            {
                let (_, sleeper) = self
                    .sleepers
                    .pop()
                    .expect("just checked that there are sleepers");
                sleeper.wake(self.current_instant, world);
            }
            self.current_instant += Ticks(1);
        }
        self.id.run_ticks(remaining - 1, CYCLES_BETWEEN_TICKS, world);
    }

    pub fn wake_up_in(&mut self, remaining_ticks: Ticks, sleeper_id: SleeperID, _: &mut World) {
        let wake_up_at = self.current_instant + remaining_ticks;
        let maybe_idx = self
            .sleepers
            .binary_search_by_key(&-wake_up_at.iticks(), |&(t, _)| -(t.iticks()));
        let insert_idx = match maybe_idx {
            Ok(idx) | Err(idx) => idx,
        };
        self.sleepers.insert(insert_idx, (wake_up_at, sleeper_id));
    }
}

pub fn setup(system: &mut ActorSystem) {
    system.register::<Time>();
    auto_setup(system);
    ui::auto_setup(system);
}

pub fn spawn(world: &mut World) -> TimeID {
    TimeID::spawn(world)
}

mod kay_auto;
pub use self::kay_auto::*;
