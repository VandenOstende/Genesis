use kay::{World, Actor, TypedID};
use compact::{CHashMap, COption, CString, Compact};
use arrayvec::ArrayString;
use serde::de::DeserializeOwned;

pub type Name = ArrayString<[u8; 16]>;
pub trait Config: Compact + 'static {}

#[derive(Compact, Clone)]
pub struct ConfigManager<C: Config> {
    id: ConfigManagerID<C>,
    entries: CHashMap<Name, C>,
}

impl<C: Config> ConfigManager<C> {
    pub fn spawn(
        id: ConfigManagerID<C>,
        initial_entries: &CHashMap<Name, C>,
        _: &mut World,
    ) -> ConfigManager<C> {
        ConfigManager {
            id,
            entries: initial_entries.clone(),
        }
    }

    pub fn request_current(&self, requester: ConfigUserID<C>, world: &mut World) {
        for (name, value) in self.entries.pairs() {
            requester.on_config_change(*name, COption(Some(value.clone())), world);
        }
    }

    pub fn update_entry(&mut self, name: Name, maybe_value: &COption<C>, world: &mut World) {
        if let COption(Some(ref value)) = *maybe_value {
            ConfigUserID::<C>::global_broadcast(world).on_config_change(
                name,
                COption(Some(value.clone())),
                world,
            );
            self.entries.insert(name, value.clone());
        } else {
            ConfigUserID::<C>::global_broadcast(world).on_config_change(name, COption(None), world);
            self.entries.remove(name);
        }
    }

    pub fn update_all_entries(&mut self, entries: &CHashMap<Name, C>, world: &mut World) {
        // TODO: handle disappearing entries?
        self.entries = entries.clone();
        for (name, value) in self.entries.pairs() {
            ConfigUserID::<C>::global_broadcast(world).on_config_change(
                name.clone(),
                COption(Some(value.clone())),
                world,
            );
        }
    }
}

#[cfg(feature = "server")]
use std::{collections::HashMap, cell::RefCell, time::{Instant as WallInstant, Duration as WallDuration}};
use cb_time::actors::{Temporal, TemporalID};
use cb_time::units::Instant;

// OS handles and heap pointers must never be embedded in the persisted actor.
// This cache belongs to the current process/thread, not to the mmap save.
#[cfg(feature = "server")]
thread_local! {
    static CONFIG_POLL: RefCell<HashMap<String, (WallInstant, Option<String>)>> =
        RefCell::new(HashMap::new());
}

#[derive(Compact, Clone)]
pub struct ConfigFileWatcher<CD: Config + DeserializeOwned> {
    id: ConfigFileWatcherID<CD>,
    target: ConfigManagerID<CD>,
    file: CString,
}

impl<CD: Config + DeserializeOwned> ConfigFileWatcher<CD> {
    pub fn spawn(
        id: ConfigFileWatcherID<CD>,
        target: ConfigManagerID<CD>,
        file: &CString,
        _: &mut World,
    ) -> ConfigFileWatcher<CD> {
        ConfigFileWatcher { id, target, file: file.clone() }
    }

    #[cfg(feature = "server")]
    fn read_and_apply(&mut self, only_if_changed: bool, world: &mut World) {
        let path = (*self.file).to_owned();
        let now = WallInstant::now();
        if only_if_changed && CONFIG_POLL.with(|cache| cache.borrow().get(&path)
            .map_or(false, |(last, _)| now.duration_since(*last) < WallDuration::from_secs(1))) {
            return;
        }
        let previous = CONFIG_POLL.with(|cache| cache.borrow().get(&path).and_then(|(_, text)| text.clone()));
        CONFIG_POLL.with(|cache| cache.borrow_mut().insert(path.clone(), (now, previous.clone())));
        match std::fs::read_to_string(&path) {
            Ok(text) if only_if_changed && previous.as_ref() == Some(&text) => {},
            Ok(text) => match serde_yaml::from_str::<HashMap<Name, CD>>(&text) {
                Ok(new_entries) => {
                    self.target.update_all_entries(new_entries.into_iter().collect(), world);
                    CONFIG_POLL.with(|cache| cache.borrow_mut().insert(path.clone(), (now, Some(text))));
                    println!("Loaded configuration {:?}", path);
                }
                Err(error) => eprintln!("Keeping last valid configuration {:?}: {}", path, error),
            },
            Err(error) => eprintln!("Keeping last valid configuration {:?}: {}", path, error),
        }
    }

    pub fn reload(&mut self, world: &mut World) {
        #[cfg(feature = "server")]
        self.read_and_apply(false, world);
    }
}

impl<CD: Config + DeserializeOwned> Temporal for ConfigFileWatcher<CD> {
    fn tick(&mut self, _dt: f32, _current_instant: Instant, world: &mut World) {
        #[cfg(feature = "server")]
        self.read_and_apply(true, world);
    }
}


pub trait ConfigUser<C: Config>: Actor {
    fn local_cache(&mut self) -> &mut CHashMap<Name, C>;
    fn apply_config_change(&mut self, name: Name, maybe_value: &COption<C>, _: &mut World) {
        if let COption(Some(ref value)) = *maybe_value {
            self.local_cache().insert(name, value.clone());
        } else {
            self.local_cache().remove(name);
        }
    }
    fn on_config_change(&mut self, name: Name, maybe_value: &COption<C>, world: &mut World) {
        self.apply_config_change(name, maybe_value, world);
    }
    fn get_initial_config(&self, world: &mut World) {
        ConfigManagerID::<C>::global_first(world).request_current(self.id_as(), world);
    }
}

mod kay_auto;
pub use self::kay_auto::*;
