use std::{
    io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};

use super::{
    wide,
    win32::{self, Hwnd, OpenFileName},
};

pub fn run(window: Hwnd, current_profile: Option<&Path>) -> io::Result<Option<PathBuf>> {
    let Some(source) = pick(window, false)? else {
        return Ok(None);
    };
    let destination = match current_profile {
        Some(path) => path.to_owned(),
        None => match pick(window, true)? {
            Some(path) => path,
            None => return Ok(None),
        },
    };
    let preview = adapters::vrcx::import(&source, &destination, false)?;
    let profile_notice = if current_profile.is_none() {
        "完了後は移行先のプロファイルを表示・保存に使用します。\r\n"
    } else {
        ""
    };
    let message = format!(
        "移行先: {}\r\n\r\n追加予定: {} 件\r\n既存・重複: {} 件\r\n無効な行: {} 件\r\n見つからない対応テーブル: {}\r\n\r\n{profile_notice}取り込みを実行しますか？",
        destination.display(),
        preview.added,
        preview.existing,
        preview.invalid,
        preview.missing_tables
    );
    if notify(window, "VRCX移行の確認", &message, 0x124) != 6 {
        return Ok(None);
    }
    let report = adapters::vrcx::import(&source, &destination, true)?;
    notify(
        window,
        "VRCX移行の完了",
        &format!(
            "追加: {} 件\r\n既存・重複: {} 件\r\n無効な行: {} 件",
            report.added, report.existing, report.invalid
        ),
        0x40,
    );
    Ok(Some(destination))
}

pub fn notify(window: Hwnd, title: &str, message: &str, flags: u32) -> i32 {
    unsafe { win32::MessageBoxW(window, wide(message).as_ptr(), wide(title).as_ptr(), flags) }
}

pub fn backup(window: Hwnd, profile: &Path) -> io::Result<bool> {
    let Some(destination) = pick_with_title(window, true, "バックアップ先を選択")? else {
        return Ok(false);
    };
    adapters::vrcx::backup_profile(profile, &destination)?;
    Ok(true)
}

fn pick(window: Hwnd, save: bool) -> io::Result<Option<PathBuf>> {
    pick_with_title(
        window,
        save,
        if save {
            "移行先のプロファイルを選択"
        } else {
            "移行する VRCX.sqlite3 を選択"
        },
    )
}

fn pick_with_title(window: Hwnd, save: bool, title: &str) -> io::Result<Option<PathBuf>> {
    let mut path = vec![0u16; 32768];
    let filter = wide("SQLite データベース\0*.sqlite3;*.sqlite;*.db\0すべてのファイル\0*.*\0");
    let extension = wide("sqlite3");
    let title = wide(title);
    let mut dialog = OpenFileName {
        size: std::mem::size_of::<OpenFileName>() as u32,
        owner: window,
        file: path.as_mut_ptr(),
        file_capacity: path.len() as u32,
        filter: filter.as_ptr(),
        filter_index: 1,
        title: title.as_ptr(),
        default_extension: extension.as_ptr(),
        flags: 0x80000 | 0x800 | 0x8 | if save { 0 } else { 0x1000 },
        ..OpenFileName::default()
    };
    let accepted = unsafe {
        if save {
            win32::GetSaveFileNameW(&mut dialog)
        } else {
            win32::GetOpenFileNameW(&mut dialog)
        }
    };
    if accepted == 0 {
        let code = unsafe { win32::CommDlgExtendedError() };
        if code != 0 {
            return Err(io::Error::other(format!("ファイル選択エラー ({code:#x})")));
        }
        return Ok(None);
    }
    let end = path
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(path.len());
    Ok(Some(PathBuf::from(std::ffi::OsString::from_wide(
        &path[..end],
    ))))
}
