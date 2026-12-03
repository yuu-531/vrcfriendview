use adapters::{
    MemoryFavorites,
    remote::{FriendUpdate, RemoteSession, online_presence},
};
use app_core::{Presence, SaveResult, Session};
use domain::{EntityId, Kind, Observation};

#[test]
fn anonymous_snapshot_pipeline_and_reconnect() {
    let mut remote = RemoteSession::default();
    let mut session = Session::default();
    let mut saved = MemoryFavorites::default();
    let friend = EntityId::parse("usr_example").unwrap();
    let connection = remote.begin(&mut session);
    assert!(remote.snapshot(
        &mut session,
        connection,
        "usr_self",
        Some("avtr_first"),
        &[
            ("usr_example", online_presence(Some("wrld_sample:12345"))),
            ("usr_removed", Presence::Offline)
        ]
    ));
    assert_eq!(
        session.friends[&friend],
        Observation::Confirmed(Presence::InWorld(EntityId::parse("wrld_sample").unwrap()))
    );
    remote.friend(
        &mut session,
        connection,
        "usr_example",
        FriendUpdate::Location(Some("private")),
    );
    assert_eq!(
        session.friends[&friend],
        Observation::Confirmed(Presence::Private)
    );
    remote.friend(
        &mut session,
        connection,
        "usr_example",
        FriendUpdate::Offline,
    );
    assert_eq!(
        session.friends[&friend],
        Observation::Confirmed(Presence::Offline)
    );
    remote.friend(
        &mut session,
        connection,
        "usr_example",
        FriendUpdate::Online(None),
    );
    assert_eq!(
        session.friends[&friend],
        Observation::Confirmed(Presence::Online)
    );

    remote.user_update(&mut session, connection, "usr_example", "avtr_other");
    assert_eq!(
        session.save_current(Kind::Avatar, &mut saved).unwrap(),
        SaveResult::Added
    );
    remote.user_update(&mut session, connection, "usr_self", "avtr_second");
    remote.confirm_avatar(&mut session, connection, "usr_self", Some("avtr_first"));
    assert_eq!(
        session.save_current(Kind::Avatar, &mut saved).unwrap(),
        SaveResult::Unconfirmed
    );
    remote.confirm_avatar(&mut session, connection, "usr_self", Some("avtr_second"));
    assert_eq!(
        session.avatar,
        Observation::Confirmed(EntityId::parse("avtr_second").unwrap())
    );
    assert_eq!(
        session.save_current(Kind::Avatar, &mut saved).unwrap(),
        SaveResult::Added
    );
    assert_eq!(
        session.save_current(Kind::Avatar, &mut saved).unwrap(),
        SaveResult::AlreadySaved
    );

    remote.disconnect(&mut session, connection);
    assert_eq!(
        session.friends[&friend],
        Observation::Previous(Presence::Online)
    );
    let reconnect = remote.begin(&mut session);
    remote.confirm_avatar(&mut session, connection, "usr_self", Some("avtr_first"));
    remote.friend(
        &mut session,
        reconnect,
        "usr_example",
        FriendUpdate::Offline,
    );
    assert_eq!(
        session.friends[&friend],
        Observation::Previous(Presence::Online)
    );
    assert_eq!(
        session.save_current(Kind::Avatar, &mut saved).unwrap(),
        SaveResult::Unconfirmed
    );
    assert!(remote.snapshot(
        &mut session,
        reconnect,
        "usr_self",
        None,
        &[("usr_example", Presence::Offline)]
    ));
    assert_eq!(session.friends.len(), 1);
    assert_eq!(
        session.friends[&friend],
        Observation::Confirmed(Presence::Offline)
    );
    remote.disconnect(&mut session, connection);
    remote.confirm_avatar(&mut session, reconnect, "usr_self", Some("avtr_third"));
    assert_eq!(
        session.save_current(Kind::Avatar, &mut saved).unwrap(),
        SaveResult::Added
    );
}
