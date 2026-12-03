use std::{collections::HashSet, fs, io, path::Path};

use app_core::{Event, Favorites, Presence};
use domain::{EntityId, Kind};

#[derive(Default)]
pub struct MemoryFavorites {
    entries: HashSet<EntityId>,
}

impl Favorites for MemoryFavorites {
    fn insert(&mut self, id: &EntityId) -> io::Result<bool> {
        Ok(self.entries.insert(id.clone()))
    }

    fn entries(&self) -> io::Result<Vec<(EntityId, String)>> {
        Ok(self
            .entries
            .iter()
            .cloned()
            .map(|id| (id, String::new()))
            .collect())
    }
}

pub struct DirectoryFavorites {
    directory: std::path::PathBuf,
}

impl DirectoryFavorites {
    pub fn open(directory: &Path) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        Ok(Self {
            directory: directory.to_owned(),
        })
    }
}

impl Favorites for DirectoryFavorites {
    fn insert(&mut self, id: &EntityId) -> io::Result<bool> {
        let path = self.directory.join(id.as_str());
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if fs::symlink_metadata(path)?.is_file() {
                    Ok(false)
                } else {
                    Err(error)
                }
            }
            Err(error) => Err(error),
        }
    }

    fn entries(&self) -> io::Result<Vec<(EntityId, String)>> {
        let mut entries = Vec::new();
        for file in fs::read_dir(&self.directory)? {
            let file = file?;
            if file.file_type()?.is_file()
                && let Some(id) = file.file_name().to_str().and_then(EntityId::parse)
            {
                entries.push((id, String::new()));
            }
        }
        Ok(entries)
    }
}

pub fn read_scenario(path: &Path) -> io::Result<Vec<Step>> {
    parse_scenario(&fs::read_to_string(path)?)
}

pub fn parse_scenario(input: &str) -> io::Result<Vec<Step>> {
    input
        .lines()
        .enumerate()
        .filter_map(|(index, line)| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            Some(parse(line).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid scenario command on line {}", index + 1),
                )
            }))
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Apply(Event),
    Remote(remote_replay::RemoteStep),
    Save(Kind),
    Expect(Kind, app_core::SaveResult),
}

fn parse(line: &str) -> Option<Step> {
    match line.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["world", id] => Some(Step::Apply(Event::WorldConfirmed(entity(id, Kind::World)?))),
        ["avatar", id] => Some(Step::Apply(Event::AvatarConfirmed(entity(
            id,
            Kind::Avatar,
        )?))),
        ["world-changing"] => Some(Step::Apply(Event::WorldChanging)),
        ["avatar-changing"] => Some(Step::Apply(Event::AvatarChanging)),
        ["disconnect"] => Some(Step::Apply(Event::Disconnected)),
        ["friend", id, state] => {
            let presence = match *state {
                "online" => Presence::Online,
                "offline" => Presence::Offline,
                "private" => Presence::Private,
                world => Presence::InWorld(entity(world, Kind::World)?),
            };
            Some(Step::Apply(Event::Friend(
                entity(id, Kind::Friend)?,
                presence,
            )))
        }
        ["save", target] => Some(Step::Save(kind(target)?)),
        ["expect-save", target, result] => {
            use app_core::SaveResult;
            let result = match *result {
                "added" => SaveResult::Added,
                "already-saved" => SaveResult::AlreadySaved,
                "unconfirmed" => SaveResult::Unconfirmed,
                _ => return None,
            };
            Some(Step::Expect(kind(target)?, result))
        }
        words => remote_replay::RemoteStep::parse(words).map(Step::Remote),
    }
}

fn kind(value: &str) -> Option<Kind> {
    match value {
        "world" => Some(Kind::World),
        "avatar" => Some(Kind::Avatar),
        _ => None,
    }
}

fn entity(value: &str, kind: Kind) -> Option<EntityId> {
    EntityId::parse(value).filter(|id| id.kind() == kind)
}

pub mod remote;
pub mod remote_replay;

pub mod osc;
pub mod settings;
#[cfg(windows)]
pub mod vrcx;
pub mod world_log;

#[cfg(windows)]
pub mod device_login;
