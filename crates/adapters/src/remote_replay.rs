use app_core::Session;

use crate::remote::{FriendUpdate, RemoteSession, online_presence};

#[derive(Debug, PartialEq, Eq)]
pub enum RemoteStep {
    Connect,
    Disconnect,
    Snapshot {
        account: String,
        avatar: Option<String>,
        friends: Vec<(String, app_core::Presence)>,
    },
    Friend {
        event: String,
        user: String,
        location: Option<String>,
    },
    UserUpdate {
        user: String,
        avatar: String,
    },
    ConfirmAvatar {
        user: String,
        avatar: Option<String>,
    },
}

impl RemoteStep {
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["remote-connect"] => Some(Self::Connect),
            ["remote-disconnect"] => Some(Self::Disconnect),
            ["remote-snapshot", account, avatar, friends @ ..] => {
                let friends = friends
                    .iter()
                    .map(|item| {
                        let (id, location) = item.split_once('=')?;
                        let presence = match location {
                            "offline" => app_core::Presence::Offline,
                            "-" => online_presence(None),
                            location => online_presence(Some(location)),
                        };
                        Some((id.to_owned(), presence))
                    })
                    .collect::<Option<_>>()?;
                Some(Self::Snapshot {
                    account: (*account).to_owned(),
                    avatar: optional(avatar),
                    friends,
                })
            }
            [
                event @ ("friend-online" | "friend-location"),
                user,
                location,
            ] => Some(Self::Friend {
                event: (*event).to_owned(),
                user: (*user).to_owned(),
                location: optional(location),
            }),
            [
                event @ ("friend-offline" | "friend-active" | "friend-delete"),
                user,
            ] => Some(Self::Friend {
                event: (*event).to_owned(),
                user: (*user).to_owned(),
                location: None,
            }),
            ["user-update", user, avatar] => Some(Self::UserUpdate {
                user: (*user).to_owned(),
                avatar: (*avatar).to_owned(),
            }),
            ["remote-avatar-confirmed", user, avatar] => Some(Self::ConfirmAvatar {
                user: (*user).to_owned(),
                avatar: optional(avatar),
            }),
            _ => None,
        }
    }
}

fn optional(word: &str) -> Option<String> {
    (word != "-").then(|| word.to_owned())
}

#[derive(Default)]
pub struct RemoteReplay {
    remote: RemoteSession,
    generation: u64,
}

impl RemoteReplay {
    pub fn apply(&mut self, session: &mut Session, step: RemoteStep) -> bool {
        match step {
            RemoteStep::Connect => self.generation = self.remote.begin(session),
            RemoteStep::Disconnect => self.remote.disconnect(session, self.generation),
            RemoteStep::Snapshot {
                account,
                avatar,
                friends,
            } => {
                let friends: Vec<_> = friends
                    .iter()
                    .map(|(id, state)| (id.as_str(), state.clone()))
                    .collect();
                return self.remote.snapshot(
                    session,
                    self.generation,
                    &account,
                    avatar.as_deref(),
                    &friends,
                );
            }
            RemoteStep::Friend {
                event,
                user,
                location,
            } => {
                let update = match event.as_str() {
                    "friend-online" => FriendUpdate::Online(location.as_deref()),
                    "friend-location" => FriendUpdate::Location(location.as_deref()),
                    "friend-offline" => FriendUpdate::Offline,
                    "friend-active" => FriendUpdate::Active,
                    "friend-delete" => FriendUpdate::Removed,
                    _ => return false,
                };
                self.remote.friend(session, self.generation, &user, update);
            }
            RemoteStep::UserUpdate { user, avatar } => {
                self.remote
                    .user_update(session, self.generation, &user, &avatar)
            }
            RemoteStep::ConfirmAvatar { user, avatar } => {
                self.remote
                    .confirm_avatar(session, self.generation, &user, avatar.as_deref())
            }
        }
        true
    }
}
