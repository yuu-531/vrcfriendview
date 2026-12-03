use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use app_core::Event;
use domain::{EntityId, Kind};

pub struct WorldLog {
    directory: Option<PathBuf>,
    active: Option<(PathBuf, LogFile)>,
    scanned: Instant,
    latest: Option<PathBuf>,
}

impl WorldLog {
    pub fn follow(path: &Path) -> io::Result<Self> {
        let directory = path.is_dir().then(|| path.to_owned());
        let active = if let Some(directory) = &directory {
            newest_log(directory)?
                .map(|path| LogFile::open(&path, true).map(|file| (path, file)))
                .transpose()?
        } else {
            Some((path.to_owned(), LogFile::open(path, true)?))
        };
        let latest = active.as_ref().map(|(path, _)| path.clone());
        Ok(Self {
            directory,
            active,
            latest,
            scanned: Instant::now(),
        })
    }

    pub fn poll(&mut self) -> io::Result<Vec<Event>> {
        let mut events = Vec::new();
        if let Some(directory) = &self.directory
            && self.scanned.elapsed() >= Duration::from_secs(1)
        {
            self.scanned = Instant::now();
            if let Some(path) = newest_log(directory)?
                && self.latest.as_ref().is_none_or(|current| &path > current)
            {
                let file = LogFile::open(&path, false)?;
                self.latest = Some(path.clone());
                self.active = Some((path, file));
                events.push(Event::WorldChanging);
            }
        }
        if self.active.as_ref().is_some_and(|(path, _)| !path.exists()) {
            self.active = None;
            events.push(Event::WorldChanging);
        }
        if let Some((_, file)) = &mut self.active {
            events.extend(file.poll()?);
        }
        Ok(events)
    }
}

fn newest_log(directory: &Path) -> io::Result<Option<PathBuf>> {
    let mut newest = None;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with("output_log_") && name.ends_with(".txt"))
        {
            let path = entry.path();
            if newest.as_ref().is_none_or(|current| &path > current) {
                newest = Some(path);
            }
        }
    }
    Ok(newest)
}

struct LogFile {
    file: File,
    offset: u64,
    line: Vec<u8>,
    discard_line: bool,
    parser: WorldParser,
}

impl LogFile {
    fn open(path: &Path, tail_only: bool) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let offset = if tail_only {
            file.seek(SeekFrom::End(0))?
        } else {
            0
        };
        let discard_line = if offset > 0 {
            file.seek(SeekFrom::End(-1))?;
            let mut last = [0];
            file.read_exact(&mut last)?;
            last[0] != b'\n'
        } else {
            false
        };
        Ok(Self {
            file,
            offset,
            line: Vec::new(),
            discard_line,
            parser: WorldParser::default(),
        })
    }

    pub fn poll(&mut self) -> io::Result<Vec<Event>> {
        let mut events = Vec::new();
        if self.file.metadata()?.len() < self.offset {
            self.offset = self.file.seek(SeekFrom::Start(0))?;
            self.line.clear();
            self.discard_line = false;
            self.parser = WorldParser::default();
            events.push(Event::WorldChanging);
        }
        let mut chunk = [0; 8192];
        for _ in 0..8 {
            let length = self.file.read(&mut chunk)?;
            if length == 0 {
                break;
            }
            self.offset += length as u64;
            for &byte in &chunk[..length] {
                if byte == b'\n' {
                    if !self.discard_line
                        && let Some(event) = self.parser.line(&String::from_utf8_lossy(&self.line))
                    {
                        events.push(event);
                    }
                    self.line.clear();
                    self.discard_line = false;
                } else if !self.discard_line {
                    if self.line.len() < 8192 {
                        self.line.push(byte);
                    } else {
                        self.line.clear();
                        self.discard_line = true;
                    }
                }
            }
        }
        Ok(events)
    }
}

#[derive(Default)]
struct WorldParser {
    pending: Option<EntityId>,
}

impl WorldParser {
    fn line(&mut self, line: &str) -> Option<Event> {
        let (header, payload) = line.split_once(" - ")?;
        if !header.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            return None;
        }
        let payload = payload.trim();
        if payload.starts_with("VRCApplication: OnApplicationQuit at ")
            || payload.starts_with("VRCApplication: HandleApplicationQuit at ")
        {
            self.pending = None;
            return Some(Event::WorldChanging);
        }
        let message = payload
            .strip_prefix("[Behaviour] ")
            .or_else(|| payload.strip_prefix("[RoomManager] "))?;
        if let Some(location) = message.strip_prefix("Joining ")
            && location.starts_with("wrld_")
        {
            self.pending = location
                .split_once(':')
                .and_then(|(id, _)| super::entity(id, Kind::World));
            return Some(Event::WorldChanging);
        }
        if let Some(player) = message.strip_prefix("OnPlayerJoined ")
            && let Some((id, name)) = player_identity(player)
        {
            return Some(Event::PlayerJoined(id, name.to_owned()));
        }
        if let Some(player) = message.strip_prefix("OnPlayerLeft ")
            && let Some((id, _)) = player_identity(player)
        {
            return Some(Event::PlayerLeft(id));
        }
        match message {
            "Successfully joined room" | "OnJoinedRoom" => {
                self.pending.take().map(Event::WorldConfirmed)
            }
            _ if message.starts_with("Destination fetching:")
                || message.starts_with("OnLeftRoom")
                || message == "Successfully left room"
                || message.starts_with("OnApplicationQuit") =>
            {
                self.pending = None;
                Some(Event::WorldChanging)
            }
            _ => None,
        }
    }
}

fn player_identity(player: &str) -> Option<(EntityId, &str)> {
    let (name, user) = player.strip_suffix(')')?.rsplit_once(" (")?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    Some((super::entity(user, Kind::Friend)?, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_is_held_until_join_and_private_instance_is_discarded() {
        let mut parser = WorldParser::default();
        let mut read = |message: &str| {
            parser.line(&format!("2026.11.28 12:34:56 Log - [Behaviour] {message}"))
        };
        assert_eq!(read("Successfully joined room"), None);
        assert_eq!(
            read("Joining wrld_first:42~private(example)~nonce(example)"),
            Some(Event::WorldChanging)
        );
        assert_eq!(
            read("Successfully joined room"),
            EntityId::parse("wrld_first").map(Event::WorldConfirmed)
        );
        assert_eq!(read("Joining wrld_second:43"), Some(Event::WorldChanging));
        assert_eq!(read("OnLeftRoom"), Some(Event::WorldChanging));
        assert_eq!(read("Successfully joined room"), None);
        assert_eq!(
            read("OnPlayerJoined Sample (usr_sample)"),
            EntityId::parse("usr_sample").map(|id| Event::PlayerJoined(id, "Sample".to_owned()))
        );
        assert_eq!(
            read("OnPlayerLeft Sample (usr_sample)"),
            EntityId::parse("usr_sample").map(Event::PlayerLeft)
        );
        assert_eq!(read("OnPlayerJoined Sample without user ID"), None);
    }
}
