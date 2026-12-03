use std::{io, path::Path};

use adapters::{DirectoryFavorites, MemoryFavorites, Step, read_scenario};
use app_core::{Favorites, Session};

#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod diagnostics;

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    match (
        args.next(),
        args.next(),
        args.next(),
        args.next(),
        args.next(),
    ) {
        #[cfg(windows)]
        (Some(command), config, dll, None, None) if command == "diagnose" => {
            let settings = config
                .as_deref()
                .map(Path::new)
                .map(adapters::settings::Settings::load)
                .transpose()?
                .unwrap_or_default();
            println!(
                "display={:?} memory_limit_bytes={:?} release_order={:?}",
                settings.display,
                settings.memory.limit_bytes,
                settings.memory.release_order()
            );
            println!(
                "private_working_set_bytes={}",
                diagnostics::private_working_set()?
            );
            if let Some(dll) = dll {
                let (installed, hmd_present) = diagnostics::probe_steamvr(Path::new(&dll))?;
                println!("steamvr_runtime_installed={installed} hmd_present={hmd_present}");
            }
            Ok(())
        }
        (Some(command), Some(path), None, None, None) if command == "replay" => {
            replay(Path::new(&path), MemoryFavorites::default())
        }
        (Some(command), Some(path), Some(flag), Some(directory), None)
            if command == "replay" && flag == "--favorites-dir" =>
        {
            replay(
                Path::new(&path),
                DirectoryFavorites::open(Path::new(&directory))?,
            )
        }
        #[cfg(windows)]
        (Some(command), Some(source), Some(destination), flag, None)
            if command == "import-vrcx" && flag.as_ref().is_none_or(|flag| flag == "--commit") =>
        {
            let report = adapters::vrcx::import(
                Path::new(&source),
                Path::new(&destination),
                flag.is_some(),
            )?;
            println!(
                "mode={} added={} existing={} invalid={} missing_tables={}",
                if flag.is_some() { "commit" } else { "preview" },
                report.added,
                report.existing,
                report.invalid,
                report.missing_tables
            );
            Ok(())
        }
        #[cfg(windows)]
        (Some(command), Some(log), Some(path), None, None) if command == "world-log" => {
            desktop::run_world_log(Path::new(&log), path.into(), None)
        }
        #[cfg(windows)]
        (Some(command), Some(log), Some(path), Some(flag), Some(port))
            if command == "world-log" && flag == "--osc" =>
        {
            desktop::run_world_log(Path::new(&log), path.into(), Some(parse_port(&port)?))
        }
        #[cfg(windows)]
        (Some(command), Some(port), Some(path), None, None) if command == "osc" => {
            desktop::run_osc(parse_port(&port)?, path.into())
        }
        #[cfg(windows)]
        (Some(command), Some(profile_flag), Some(profile), Some(settings_flag), Some(settings))
            if command == "desktop"
                && profile_flag == "--profile-db"
                && settings_flag == "--settings" =>
        {
            desktop::run_profile(demo_steps()?, profile.into(), Some(settings.into()))
        }
        #[cfg(windows)]
        (Some(command), Some(flag), Some(path), None, None)
            if command == "desktop" && flag == "--settings" =>
        {
            desktop::run_with_settings(demo_steps()?, MemoryFavorites::default(), path.into())
        }
        #[cfg(windows)]
        (Some(command), Some(flag), Some(path), None, None)
            if command == "desktop" && flag == "--profile-db" =>
        {
            desktop::run_profile(demo_steps()?, path.into(), Default::default())
        }
        #[cfg(windows)]
        (None, None, None, None, None) => open_desktop(None),
        #[cfg(windows)]
        (Some(command), None, None, None, None) if command == "desktop" => open_desktop(None),
        #[cfg(windows)]
        (Some(command), Some(flag), Some(directory), None, None)
            if command == "desktop" && flag == "--favorites-dir" =>
        {
            open_desktop(Some(Path::new(&directory)))
        }
        #[cfg(not(windows))]
        (None, None, None, None, None) => {
            println!("Usage: vrcfriendview replay <scenario> [--favorites-dir <directory>]");
            Ok(())
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected desktop, replay, osc, world-log, import-vrcx, or diagnose",
        )),
    }
}

#[cfg(windows)]
fn parse_port(value: &std::ffi::OsStr) -> io::Result<u16> {
    value
        .to_str()
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|&port| port != 0)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a UDP port from 1 to 65535",
            )
        })
}

#[cfg(windows)]
fn open_desktop(directory: Option<&Path>) -> io::Result<()> {
    let steps = demo_steps()?;
    match directory {
        Some(path) => desktop::run(steps, DirectoryFavorites::open(path)?),
        None => desktop::run(steps, MemoryFavorites::default()),
    }
}

#[cfg(windows)]
fn demo_steps() -> io::Result<Vec<Step>> {
    adapters::parse_scenario(include_str!("../../../fixtures/remote-session.txt"))
}

fn replay(path: &Path, mut favorites: impl Favorites) -> io::Result<()> {
    let mut session = Session::default();
    let mut remote = adapters::remote_replay::RemoteReplay::default();
    for (index, step) in read_scenario(path)?.into_iter().enumerate() {
        let operation_id = index + 1;
        match step {
            Step::Apply(event) => {
                session.apply(event);
                println!("operation={operation_id} event=applied");
            }
            Step::Remote(step) => {
                if !remote.apply(&mut session, step) {
                    return Err(io::Error::other(format!(
                        "operation {operation_id}: remote input rejected"
                    )));
                }
                println!("operation={operation_id} event=remote-applied");
            }
            Step::Save(kind) => {
                let result = session.save_current(kind, &mut favorites)?;
                println!("operation={operation_id} save={kind:?} result={result:?}");
            }
            Step::Expect(kind, expected) => {
                let result = session.save_current(kind, &mut favorites)?;
                println!("operation={operation_id} save={kind:?} result={result:?}");
                if result != expected {
                    return Err(io::Error::other(format!(
                        "operation {operation_id}: expected {expected:?}, got {result:?}"
                    )));
                }
            }
        }
    }
    println!("friends={}", session.friends.len());
    Ok(())
}
