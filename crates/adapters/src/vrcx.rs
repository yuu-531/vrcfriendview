use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    io,
    path::Path,
    ptr,
};

use app_core::Favorites;
use domain::{EntityId, Kind};

#[link(name = "winsqlite3")]
unsafe extern "C" {
    fn sqlite3_open_v2(
        path: *const c_char,
        db: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_errmsg(db: *mut c_void) -> *const c_char;
    fn sqlite3_exec(
        db: *mut c_void,
        sql: *const c_char,
        callback: Option<
            unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int,
        >,
        context: *mut c_void,
        error: *mut *mut c_char,
    ) -> c_int;
    fn sqlite3_changes(db: *mut c_void) -> c_int;
    fn sqlite3_backup_init(
        destination: *mut c_void,
        destination_name: *const c_char,
        source: *mut c_void,
        source_name: *const c_char,
    ) -> *mut c_void;
    fn sqlite3_backup_step(backup: *mut c_void, pages: c_int) -> c_int;
    fn sqlite3_backup_finish(backup: *mut c_void) -> c_int;
    fn sqlite3_errcode(db: *mut c_void) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, milliseconds: c_int) -> c_int;
}

struct Database(*mut c_void);

impl Database {
    fn open(path: &Path, flags: c_int) -> io::Result<Self> {
        let path = path
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid database path"))?;
        let path = CString::new(path)?;
        let mut handle = ptr::null_mut();
        let result = unsafe { sqlite3_open_v2(path.as_ptr(), &mut handle, flags, ptr::null()) };
        let db = Self(handle);
        db.check(result)?;
        db.check(unsafe { sqlite3_busy_timeout(db.0, 3000) })?;
        Ok(db)
    }

    fn check(&self, result: c_int) -> io::Result<()> {
        if result == 0 {
            return Ok(());
        }
        let message = if self.0.is_null() {
            "SQLite could not allocate a connection".into()
        } else {
            unsafe { CStr::from_ptr(sqlite3_errmsg(self.0)) }.to_string_lossy()
        };
        Err(io::Error::other(format!(
            "SQLite error {result}: {message}"
        )))
    }

    fn execute(&self, sql: &str) -> io::Result<usize> {
        let sql = CString::new(sql)?;
        self.check(unsafe {
            sqlite3_exec(self.0, sql.as_ptr(), None, ptr::null_mut(), ptr::null_mut())
        })?;
        Ok(unsafe { sqlite3_changes(self.0) } as usize)
    }

    fn rows(&self, sql: &str) -> io::Result<Vec<Vec<String>>> {
        let sql = CString::new(sql)?;
        let mut rows = Vec::new();
        self.check(unsafe {
            sqlite3_exec(
                self.0,
                sql.as_ptr(),
                Some(collect_row),
                (&raw mut rows).cast(),
                ptr::null_mut(),
            )
        })?;
        Ok(rows)
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { sqlite3_close(self.0) };
        }
    }
}

unsafe extern "C" fn collect_row(
    context: *mut c_void,
    count: c_int,
    values: *mut *mut c_char,
    _: *mut *mut c_char,
) -> c_int {
    let rows = unsafe { &mut *context.cast::<Vec<Vec<String>>>() };
    let values = unsafe { std::slice::from_raw_parts(values, count as usize) };
    rows.push(
        values
            .iter()
            .map(|&value| {
                if value.is_null() {
                    String::new()
                } else {
                    unsafe { CStr::from_ptr(value) }
                        .to_string_lossy()
                        .into_owned()
                }
            })
            .collect(),
    );
    0
}

pub struct Profile(Database);

impl Profile {
    pub fn remove_favorite(&self, id: &EntityId, folder: &str) -> io::Result<bool> {
        let sql = format!(
            "DELETE FROM favorites WHERE id={} AND folder={}",
            quote(id.as_str()),
            quote(folder)
        );
        Ok(self.0.execute(&sql)? == 1)
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        let db = Database::open(path, 2 | 4)?;
        db.execute("BEGIN IMMEDIATE")?;
        initialize(&db)?;
        db.execute("COMMIT")?;
        Ok(Self(db))
    }
}

fn initialize(db: &Database) -> io::Result<()> {
    const PROFILE_ID: &str = "1448236630";
    let app = db.rows("PRAGMA application_id")?;
    if app[0][0] != PROFILE_ID
        && (app[0][0] != "0"
            || !db
                .rows("SELECT name FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' LIMIT 1")?
                .is_empty())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "destination is not a vrcfriendview profile",
        ));
    }
    db.execute("PRAGMA application_id = 1448236630;
                    CREATE TABLE IF NOT EXISTS favorites (id TEXT, folder TEXT, PRIMARY KEY (id, folder));
                    CREATE TABLE IF NOT EXISTS friend_memos (id TEXT PRIMARY KEY, memo TEXT);
                    CREATE TABLE IF NOT EXISTS world_history (visited_at TEXT, world_id TEXT, world_name TEXT, seconds TEXT,
                        PRIMARY KEY (visited_at, world_id, world_name, seconds));")?;
    Ok(())
}

impl Favorites for Profile {
    fn insert(&mut self, id: &EntityId) -> io::Result<bool> {
        let id = quote(id.as_str());
        let sql = format!(
            "INSERT INTO favorites SELECT {id}, '' WHERE NOT EXISTS (SELECT 1 FROM favorites WHERE id = {id})"
        );
        Ok(self.0.execute(&sql)? == 1)
    }

    fn insert_in_folder(&mut self, id: &EntityId, folder: &str) -> io::Result<bool> {
        let folder = folder.trim();
        if folder.is_empty() {
            return self.insert(id);
        }
        if folder.chars().any(char::is_control) || folder.chars().count() > 80 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid favorite folder name",
            ));
        }
        let sql = format!(
            "INSERT INTO favorites (id, folder) VALUES ({},{}) ON CONFLICT (id, folder) DO NOTHING",
            quote(id.as_str()),
            quote(folder)
        );
        Ok(self.0.execute(&sql)? == 1)
    }

    fn entries(&self) -> io::Result<Vec<(EntityId, String)>> {
        Ok(self
            .0
            .rows("SELECT id, folder FROM favorites")?
            .into_iter()
            .filter_map(|row| {
                let [id, folder]: [String; 2] = row.try_into().ok()?;
                Some((EntityId::parse(&id)?, folder))
            })
            .collect())
    }

    fn save_friend_memo(&mut self, id: &EntityId, memo: &str) -> io::Result<()> {
        if id.kind() != Kind::Friend {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a friend ID",
            ));
        }
        self.0.execute(&format!("INSERT INTO friend_memos (id,memo) VALUES ({},{}) ON CONFLICT(id) DO UPDATE SET memo=excluded.memo", quote(id.as_str()), quote(memo)))?;
        Ok(())
    }

    fn friend_memos(&self) -> io::Result<Vec<(EntityId, String)>> {
        Ok(self
            .0
            .rows("SELECT id, memo FROM friend_memos")?
            .into_iter()
            .filter_map(|row| {
                let [id, memo]: [String; 2] = row.try_into().ok()?;
                Some((super::entity(&id, Kind::Friend)?, memo))
            })
            .collect())
    }

    fn record_world_visit(&mut self, id: &EntityId) -> io::Result<()> {
        if id.kind() != Kind::World {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a world ID",
            ));
        }
        self.0.execute(&format!("INSERT OR IGNORE INTO world_history VALUES (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), {}, '', '')", quote(id.as_str())))?;
        Ok(())
    }

    fn recent_worlds(&self) -> io::Result<Vec<app_core::WorldVisit>> {
        Ok(self.0.rows("SELECT visited_at, world_id, world_name FROM world_history ORDER BY visited_at DESC LIMIT 200")?
            .into_iter().filter_map(|row| {
                let [when, world, name] = row.try_into().ok()?;
                Some(app_core::WorldVisit { when, world, name })
            }).collect())
    }
}

/// Takes a consistent SQLite snapshot even when the profile is open in the UI.
pub fn backup_profile(source: &Path, destination: &Path) -> io::Result<()> {
    let source = Database::open(source, 1)?;
    if source
        .rows("PRAGMA application_id")?
        .first()
        .and_then(|row| row.first())
        .map(String::as_str)
        != Some("1448236630")
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "source is not a vrcfriendview profile",
        ));
    }
    std::fs::File::create_new(destination)?;
    let result = (|| {
        let target = Database::open(destination, 2)?;
        let backup =
            unsafe { sqlite3_backup_init(target.0, c"main".as_ptr(), source.0, c"main".as_ptr()) };
        if backup.is_null() {
            return target.check(unsafe { sqlite3_errcode(target.0) });
        }
        let step = unsafe { sqlite3_backup_step(backup, -1) };
        let finish = unsafe { sqlite3_backup_finish(backup) };
        if step != 101 {
            target.check(step)?;
            return Err(io::Error::other("SQLite backup did not complete"));
        }
        target.check(finish)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(destination);
    }
    result
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct ImportReport {
    pub added: usize,
    pub existing: usize,
    pub invalid: usize,
    pub missing_tables: usize,
}

pub fn import(source: &Path, destination: &Path, commit: bool) -> io::Result<ImportReport> {
    if destination.exists() && source.canonicalize()? == destination.canonicalize()? {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "source and destination must differ",
        ));
    }
    let source = Database::open(source, 1)?;
    source.execute("BEGIN")?;
    let tables = source.rows("SELECT name FROM sqlite_master WHERE type = 'table'")?;
    let exists = destination.exists();
    let target = Database::open(
        if !commit && !exists {
            Path::new(":memory:")
        } else {
            destination
        },
        2 | 4,
    )?;
    target.execute("BEGIN IMMEDIATE")?;
    initialize(&target)?;
    let report = import_rows(&source, &target, &tables)?;
    target.execute(if commit { "COMMIT" } else { "ROLLBACK" })?;
    Ok(report)
}

fn import_rows(
    source: &Database,
    target: &Database,
    tables: &[Vec<String>],
) -> io::Result<ImportReport> {
    let mut report = ImportReport::default();
    for (table, select, kind, id_index, insert) in [
        (
            "favorite_world",
            "world_id,group_name",
            Kind::World,
            0,
            "INSERT OR IGNORE INTO favorites VALUES",
        ),
        (
            "favorite_avatar",
            "avatar_id,group_name",
            Kind::Avatar,
            0,
            "INSERT OR IGNORE INTO favorites VALUES",
        ),
        (
            "favorite_friend",
            "user_id,group_name",
            Kind::Friend,
            0,
            "INSERT OR IGNORE INTO favorites VALUES",
        ),
        (
            "memos",
            "user_id,memo",
            Kind::Friend,
            0,
            "INSERT OR IGNORE INTO friend_memos VALUES",
        ),
        (
            "gamelog_location",
            "created_at,world_id,world_name,time",
            Kind::World,
            1,
            "INSERT OR IGNORE INTO world_history VALUES",
        ),
    ] {
        if !tables.iter().any(|row| row[0] == table) {
            report.missing_tables += 1;
            continue;
        }
        for row in source.rows(&format!("SELECT {select} FROM {table} ORDER BY rowid"))? {
            if super::entity(&row[id_index], kind).is_none() {
                report.invalid += 1;
                continue;
            }
            let values = row
                .iter()
                .map(|value| quote(value))
                .collect::<Vec<_>>()
                .join(",");
            if target.execute(&format!("{insert} ({values})"))? == 1 {
                report.added += 1;
            } else {
                report.existing += 1;
            }
        }
    }
    if report.missing_tables == 5 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "no supported VRCX tables found",
        ));
    }
    Ok(report)
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_commit_deduplication_and_rollback() -> io::Result<()> {
        let scratch =
            std::env::temp_dir().join(format!("vrcfriendview-migration-{}", std::process::id()));
        std::fs::create_dir(&scratch)?;
        let source = scratch.join("VRCX.sqlite3");
        let target = scratch.join("test-profile.sqlite3");
        let backup = scratch.join("backup.sqlite3");
        let result = (|| {
            let fixture = Database::open(&source, 2 | 4)?;
            fixture.execute("CREATE TABLE favorite_avatar (avatar_id TEXT, group_name TEXT);
                INSERT INTO favorite_avatar VALUES ('avtr_example', 'A'), ('avtr_example', 'B');
                CREATE TABLE memos (user_id TEXT, memo TEXT);
                INSERT INTO memos VALUES ('usr_friend', 'friend''s note');
                CREATE TABLE gamelog_location (created_at TEXT, world_id TEXT, world_name TEXT, time INT);
                INSERT INTO gamelog_location VALUES ('2026-01-01', 'wrld_example', 'Sample', 48);")?;
            let report = import(&source, &target, false)?;
            assert_eq!(
                report,
                ImportReport {
                    added: 4,
                    missing_tables: 2,
                    ..ImportReport::default()
                }
            );
            assert!(!target.exists());
            assert_eq!(import(&source, &target, true)?, report);
            assert_eq!(import(&source, &target, true)?.existing, 4);
            let mut profile = Profile::open(&target)?;
            assert!(!profile.insert(&EntityId::parse("avtr_example").unwrap())?);
            assert_eq!(
                profile
                    .0
                    .rows("SELECT folder FROM favorites ORDER BY folder")?,
                [["A"], ["B"]]
            );
            assert_eq!(
                profile.0.rows("SELECT memo FROM friend_memos")?,
                [["friend's note"]]
            );

            let friend = EntityId::parse("usr_friend").unwrap();
            profile.save_friend_memo(&friend, "Edited memo")?;
            assert_eq!(import(&source, &target, true)?.existing, 4);
            backup_profile(&target, &backup)?;
            let mut copy = Profile::open(&backup)?;
            assert_eq!(copy.entries()?.len(), 2);
            let id = EntityId::parse("avtr_example").unwrap();
            assert!(copy.insert_in_folder(&id, "New group")?);
            assert!(!copy.insert_in_folder(&id, " New group ")?);
            assert_eq!(copy.entries()?.len(), 3);
            assert!(copy.remove_favorite(&id, "New group")?);
            assert!(!copy.remove_favorite(&id, "New group")?);
            assert_eq!(copy.entries()?.len(), 2);
            assert_eq!(profile.entries()?.len(), 2);
            assert_eq!(copy.friend_memos()?, [(friend, "Edited memo".to_owned())]);
            assert_eq!(
                backup_profile(&target, &backup).unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );

            fixture.execute(
                "INSERT INTO favorite_avatar VALUES ('avtr_extra', 'A');
                INSERT INTO memos VALUES ('usr_fail', 'abort');",
            )?;
            profile.0.execute(
                "CREATE TRIGGER fail_memo BEFORE INSERT ON friend_memos
                WHEN NEW.id = 'usr_fail' BEGIN SELECT RAISE(ABORT, 'test failure'); END;",
            )?;
            assert!(import(&source, &target, true).is_err());
            assert!(
                profile
                    .0
                    .rows("SELECT id FROM favorites WHERE id='avtr_extra'")?
                    .is_empty()
            );
            Ok(())
        })();
        let _ = std::fs::remove_file(&source);
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::remove_file(&backup);
        let _ = std::fs::remove_dir(&scratch);
        result
    }
}
