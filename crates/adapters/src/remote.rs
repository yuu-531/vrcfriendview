use std::collections::HashMap;

use app_core::{Event, Presence, Session};
use domain::{EntityId, Kind, Observation};

/// Applies normalized VRChat observations. A transport must supply a complete
/// snapshot on each connection and attach its generation to subsequent events.
#[derive(Default)]
pub struct RemoteSession {
    generation: u64,
    account: Option<EntityId>,
    pending_avatar: Option<String>,
}

impl RemoteSession {
    pub fn begin(&mut self, session: &mut Session) -> u64 {
        self.generation += 1;
        self.account = None;
        self.pending_avatar = None;
        session.apply(Event::Disconnected);
        self.generation
    }

    pub fn snapshot(
        &mut self,
        session: &mut Session,
        generation: u64,
        account: &str,
        avatar: Option<&str>,
        friends: &[(&str, Presence)],
    ) -> bool {
        if generation == 0 || generation != self.generation || self.account.is_some() {
            return false;
        }
        let Some(account) = super::entity(account, Kind::Friend) else {
            return false;
        };
        let mut observations = HashMap::new();
        for (user, presence) in friends {
            let Some(id) = super::entity(user, Kind::Friend) else {
                return false;
            };
            if id == account
                || observations
                    .insert(id, Observation::Confirmed(presence.clone()))
                    .is_some()
            {
                return false;
            }
        }
        session.friends = observations;
        apply_avatar(session, avatar);
        self.account = Some(account);
        true
    }

    pub fn disconnect(&mut self, session: &mut Session, generation: u64) {
        if generation == self.generation {
            self.begin(session);
        }
    }

    pub fn friend(
        &self,
        session: &mut Session,
        generation: u64,
        user: &str,
        event: FriendUpdate<'_>,
    ) {
        if generation != self.generation || self.account.is_none() {
            return;
        }
        let Some(id) = super::entity(user, Kind::Friend) else {
            return;
        };
        if self.account.as_ref() == Some(&id) {
            return;
        }
        let presence = match event {
            FriendUpdate::Offline => Presence::Offline,
            FriendUpdate::Active => Presence::Online,
            FriendUpdate::Online(location) | FriendUpdate::Location(location) => {
                online_presence(location)
            }
            FriendUpdate::Removed => {
                session.friends.remove(&id);
                return;
            }
        };
        session.apply(Event::Friend(id, presence));
    }

    /// A changed pipeline value invalidates the save target. The caller must
    /// confirm through a subsequent self response before enabling save again.
    pub fn user_update(
        &mut self,
        session: &mut Session,
        generation: u64,
        user: &str,
        avatar: &str,
    ) {
        if self.is_current_user(generation, user)
            && !matches!(&session.avatar, Observation::Confirmed(id) if id.as_str() == avatar)
        {
            self.pending_avatar = Some(avatar.to_owned());
            session.apply(Event::AvatarChanging);
        }
    }

    /// The caller must only pass a response requested after its latest avatar
    /// change notification, discarding superseded requests.
    pub fn confirm_avatar(
        &mut self,
        session: &mut Session,
        generation: u64,
        user: &str,
        avatar: Option<&str>,
    ) {
        if self.is_current_user(generation, user) {
            if let Some(expected) = self.pending_avatar.as_deref() {
                if avatar != Some(expected) {
                    return;
                }
                self.pending_avatar = None;
            }
            apply_avatar(session, avatar);
        }
    }

    fn is_current_user(&self, generation: u64, user: &str) -> bool {
        generation == self.generation && self.account.as_ref().is_some_and(|id| id.as_str() == user)
    }
}

pub enum FriendUpdate<'a> {
    Online(Option<&'a str>),
    Active,
    Offline,
    Location(Option<&'a str>),
    Removed,
}

pub fn online_presence(location: Option<&str>) -> Presence {
    match location {
        Some("private") => Presence::Private,
        Some(location) => location
            .split_once(':')
            .filter(|(_, instance)| !instance.is_empty())
            .and_then(|(world, _)| super::entity(world, Kind::World))
            .map_or(Presence::Online, Presence::InWorld),
        None => Presence::Online,
    }
}

fn apply_avatar(session: &mut Session, avatar: Option<&str>) {
    session.apply(
        avatar
            .and_then(|id| super::entity(id, Kind::Avatar))
            .map_or(Event::AvatarChanging, Event::AvatarConfirmed),
    );
}
