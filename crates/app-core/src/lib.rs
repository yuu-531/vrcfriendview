use std::{collections::HashMap, io};

use domain::{EntityId, Kind, Observation};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Presence {
    Offline,
    Online,
    Private,
    InWorld(EntityId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Friend(EntityId, Presence),
    WorldChanging,
    PlayerJoined(EntityId, String),
    PlayerLeft(EntityId),
    WorldConfirmed(EntityId),
    AvatarChanging,
    AvatarConfirmed(EntityId),
    Disconnected,
}

pub trait Favorites {
    fn insert(&mut self, id: &EntityId) -> io::Result<bool>;

    fn insert_in_folder(&mut self, id: &EntityId, folder: &str) -> io::Result<bool> {
        if !folder.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "favorite folders need a SQLite profile",
            ));
        }
        self.insert(id)
    }

    fn entries(&self) -> io::Result<Vec<(EntityId, String)>>;

    fn save_friend_memo(&mut self, _id: &EntityId, _memo: &str) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "friend memos need a SQLite profile",
        ))
    }

    fn friend_memos(&self) -> io::Result<Vec<(EntityId, String)>> {
        Ok(Vec::new())
    }

    fn record_world_visit(&mut self, _id: &EntityId) -> io::Result<()> {
        Ok(())
    }

    fn recent_worlds(&self) -> io::Result<Vec<WorldVisit>> {
        Ok(Vec::new())
    }
}

pub struct WorldVisit {
    pub when: String,
    pub world: String,
    pub name: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SaveResult {
    Added,
    AlreadySaved,
    Unconfirmed,
}

pub struct Session {
    pub world: Observation<EntityId>,
    pub players: HashMap<EntityId, String>,
    pub avatar: Observation<EntityId>,
    pub friends: HashMap<EntityId, Observation<Presence>>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            world: Observation::Unavailable,
            players: HashMap::new(),
            avatar: Observation::Unavailable,
            friends: HashMap::new(),
        }
    }
}

impl Session {
    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Friend(id, presence) => {
                self.friends.insert(id, Observation::Confirmed(presence));
            }
            Event::WorldChanging => {
                self.world = Observation::Unavailable;
                self.players.clear();
            }
            Event::PlayerJoined(id, name) => {
                self.players.insert(id, name);
            }
            Event::PlayerLeft(id) => {
                self.players.remove(&id);
            }
            Event::AvatarChanging => self.avatar = Observation::Unavailable,
            Event::WorldConfirmed(id) => self.world = Observation::Confirmed(id),
            Event::AvatarConfirmed(id) => self.avatar = Observation::Confirmed(id),
            Event::Disconnected => {
                mark_previous(&mut self.avatar);
                for state in self.friends.values_mut() {
                    mark_previous(state);
                }
            }
        }
    }

    pub fn save_current(
        &self,
        kind: Kind,
        favorites: &mut (impl Favorites + ?Sized),
    ) -> io::Result<SaveResult> {
        let observation = match kind {
            Kind::World => &self.world,
            Kind::Avatar => &self.avatar,
            Kind::Friend => return Ok(SaveResult::Unconfirmed),
        };
        match observation {
            Observation::Confirmed(id) if id.kind() == kind => Ok(if favorites.insert(id)? {
                SaveResult::Added
            } else {
                SaveResult::AlreadySaved
            }),
            _ => Ok(SaveResult::Unconfirmed),
        }
    }
}

fn mark_previous<T: Clone>(state: &mut Observation<T>) {
    if let Observation::Confirmed(value) = state {
        *state = Observation::Previous(value.clone());
    }
}

pub mod resources;
