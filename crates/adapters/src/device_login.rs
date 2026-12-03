use std::{
    io,
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
};

use domain::{EntityId, Kind};

pub struct DeviceLogin {
    child: Child,
    response: std::sync::mpsc::Receiver<io::Result<String>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LoginResult {
    Approved(EntityId, Vec<(EntityId, app_core::Presence)>),
    Friends(Vec<(EntityId, app_core::Presence)>),
    Stale,
    Expired,
    MissingContact,
    Http(u16),
    Failed,
}

impl DeviceLogin {
    pub fn start(contact: &str) -> io::Result<Self> {
        let windows = std::env::var_os("SystemRoot")
            .ok_or_else(|| io::Error::other("SystemRoot unavailable"))?;
        let powershell = std::path::PathBuf::from(windows)
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let mut child = Command::new(powershell)
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("device_login.ps1"),
            ])
            .env("VRCFRIENDVIEW_VERSION", env!("CARGO_PKG_VERSION"))
            .env("VRCFRIENDVIEW_API_CONTACT", contact)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn()?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("login output unavailable"))?;
        let (send, response) = std::sync::mpsc::sync_channel(4);
        std::thread::spawn(move || {
            use std::io::{BufRead, Read};
            let mut reader = std::io::BufReader::new(output);
            loop {
                let mut line = String::new();
                match reader.by_ref().take(3_000_000).read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) if line.ends_with('\n') => {
                        if send.send(Ok(line)).is_err() {
                            break;
                        }
                    }
                    Ok(_) => {
                        let _ = send.send(Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "invalid response framing",
                        )));
                        break;
                    }
                    Err(error) => {
                        let _ = send.send(Err(error));
                        break;
                    }
                }
            }
        });
        Ok(Self { child, response })
    }

    pub fn poll(&mut self) -> io::Result<Option<LoginResult>> {
        use std::sync::mpsc::TryRecvError;
        match self.response.try_recv() {
            Ok(result) => result.map(|line| Some(parse_result(line.trim()))),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Ok(Some(LoginResult::Failed)),
        }
    }
}

impl Drop for DeviceLogin {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn parse_result(value: &str) -> LoginResult {
    match value {
        "friends" => LoginResult::Friends(Vec::new()),
        "stale" => LoginResult::Stale,
        "expired" => LoginResult::Expired,
        "contact" => LoginResult::MissingContact,
        _ => {
            if let Some(approval) = value.strip_prefix("approved ") {
                let mut words = approval.split_ascii_whitespace();
                let Some(id) = words.next().and_then(|id| super::entity(id, Kind::Friend)) else {
                    return LoginResult::Failed;
                };
                LoginResult::Approved(id, parse_friends(words))
            } else if let Some(friends) = value.strip_prefix("friends ") {
                LoginResult::Friends(parse_friends(friends.split_ascii_whitespace()))
            } else if let Some(status) = value
                .strip_prefix("http ")
                .and_then(|status| status.parse().ok())
            {
                LoginResult::Http(status)
            } else {
                LoginResult::Failed
            }
        }
    }
}

fn parse_friends<'a>(words: impl Iterator<Item = &'a str>) -> Vec<(EntityId, app_core::Presence)> {
    words
        .filter_map(|word| {
            let (state, user) = word.split_once('=')?;
            let user = super::entity(user, Kind::Friend)?;
            let presence = match state {
                "online" => app_core::Presence::Online,
                "offline" => app_core::Presence::Offline,
                "private" => app_core::Presence::Private,
                world => app_core::Presence::InWorld(super::entity(world, Kind::World)?),
            };
            Some((user, presence))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_the_expected_approval_result() {
        assert_eq!(
            parse_result("approved usr_fixture"),
            LoginResult::Approved(EntityId::parse("usr_fixture").unwrap(), Vec::new())
        );
        assert_eq!(parse_result("approved avtr_fixture"), LoginResult::Failed);
        assert!(
            matches!(parse_result("friends private=usr_test wrld_hub=usr_world"), LoginResult::Friends(entries) if entries.len() == 2)
        );
        assert_eq!(parse_result("http 429"), LoginResult::Http(429));
        assert_eq!(parse_result("expired"), LoginResult::Expired);
    }
}
