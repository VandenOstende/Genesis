//! Regression: state growth during a broadcast must be compacted before an actor is persisted.
use compact::{Compact, CVec};
use kay::{Actor, ActorSystem, Fate, Networking, RawID, Tuning, TypedID};
use std::sync::{Arc, Mutex};

#[derive(Copy, Clone, Debug, Hash)]
struct ProbeID(RawID);
impl TypedID for ProbeID {
    type Target = BroadcastProbe;
    fn as_raw(&self) -> RawID { self.0 }
    fn from_raw(id: RawID) -> Self { ProbeID(id) }
}
#[derive(Compact, Clone)]
struct BroadcastProbe {
    id: ProbeID,
    seed: u64,
    values: CVec<CVec<u64>>,
}
impl Actor for BroadcastProbe {
    type ID = ProbeID;
    fn id(&self) -> ProbeID { self.id }
    unsafe fn set_id(&mut self, id: RawID) { self.id = ProbeID(id); }
}
#[derive(Copy, Clone)]
struct SpawnProbe(RawID, u64);
#[derive(Copy, Clone)]
struct GrowProbe(u32);
#[derive(Copy, Clone)]
struct ObserveProbe;
type Observation = (u64, bool, Vec<Vec<u64>>);

fn setup(path: &std::path::Path, spill: Arc<Mutex<Vec<u64>>>, observed: Arc<Mutex<Vec<Observation>>>) -> ActorSystem {
    let mut system = ActorSystem::new_mmap_persisted(
        Networking::new(0, vec!["127.0.0.1:0".into()], 500_000, 2, 1), &path,
        Tuning { instance_chunk_size: 64 * 1024, instance_entry_chunk_size: 64 * 1024,
            instance_versions_chunk_size: 64 * 1024, instance_free_chunk_size: 64 * 1024,
            inbox_queue_chunk_size: 64 * 1024 });
    system.register::<BroadcastProbe>();
    system.add_spawner::<BroadcastProbe, SpawnProbe, _>(|m,_| BroadcastProbe {
        id: ProbeID(m.0), seed: m.1,
        values: vec![vec![m.1].into_iter().collect()].into_iter().collect(),
    }, false);
    system.add_handler::<BroadcastProbe, GrowProbe, _>(move |m, actor, _| {
        for i in 0..m.0 { actor.values[0].push(actor.seed + u64::from(i) + 1); }
        actor.values.push(vec![actor.seed + 100, actor.seed + 101].into_iter().collect());
        if !actor.is_still_compact() { spill.lock().unwrap().push(actor.seed); }
        Fate::Live
    }, false);
    system.add_handler::<BroadcastProbe, ObserveProbe, _>(move |_, actor, _| {
        let compact = actor.is_still_compact();
        let values = if compact { actor.values.iter().map(|row| row.iter().copied().collect()).collect() } else { Vec::new() };
        observed.lock().unwrap().push((actor.seed, compact, values));
        Fate::Live
    }, false);
    system
}

#[test]
fn broadcast_growth_recompacts_every_actor_before_clean_remap() {
    let path = std::env::temp_dir().join(format!("citybound-broadcast-regression-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&path).unwrap();
    let spill = Arc::new(Mutex::new(Vec::new()));
    let observed = Arc::new(Mutex::new(Vec::new()));
    {
        let mut system = setup(&path, spill.clone(), observed.clone());
        assert_eq!(system.validate_compact_state(), Ok(()));
        let mut world = system.world();
        for seed in [11, 22, 33].iter().copied() {
            let id = world.allocate_instance_id::<BroadcastProbe>();
            let swarm = world.local_broadcast::<BroadcastProbe>();
            world.send(swarm, SpawnProbe(id, seed));
        }
        system.process_all_messages();
        let mut world = system.world();
        let all = world.local_broadcast::<BroadcastProbe>();
        world.send(all, GrowProbe(16));
        system.process_all_messages();
        let mut world = system.world();
        world.send(all, ObserveProbe);
        system.process_all_messages();
        assert!(!world.panic_happened());
        let mut grew = spill.lock().unwrap().clone(); grew.sort();
        assert_eq!(grew, vec![11,22,33], "all three concrete actor states must actually spill during broadcast");
        let mut values = observed.lock().unwrap().clone(); values.sort_by_key(|row| row.0);
        assert_eq!(values.len(), 3);
        assert!(values.iter().all(|row| row.1), "all actor states must be compact before closing the stored system");
        for (seed, _, rows) in values.iter() {
            assert_eq!(rows[0], (*seed..=*seed+16).collect::<Vec<_>>());
            assert_eq!(rows[1], vec![seed+100,seed+101]);
        }
    }
    let mut expected = observed.lock().unwrap().clone(); expected.sort_by_key(|row| row.0);
    observed.lock().unwrap().clear();
    {
        let mut system = setup(&path, spill.clone(), observed.clone());
        assert_eq!(system.validate_compact_state(), Ok(()));
        let mut world = system.world();
        let all = world.local_broadcast::<BroadcastProbe>();
        world.send(all, ObserveProbe);
        system.process_all_messages();
        assert!(!world.panic_happened());
        let mut restored = observed.lock().unwrap().clone(); restored.sort_by_key(|row| row.0);
        assert_eq!(restored, expected, "clean reopened actors must retain exactly every nested value");
    }
    // Only the uniquely created test directory is removed, after both systems were dropped.
    std::fs::remove_dir_all(path).unwrap();
}