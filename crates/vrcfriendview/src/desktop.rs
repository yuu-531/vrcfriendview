use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io,
};

use adapters::{Step, remote_replay::RemoteReplay};
use app_core::{Favorites, Presence, SaveResult, Session};
use domain::{EntityId, Kind, Observation};

mod migration;
mod theme;
mod win32;

use win32::*;

struct Desktop {
    session: Session,
    remote: RemoteReplay,
    steps: VecDeque<Step>,
    favorites: Box<dyn Favorites>,
    profile: Option<std::path::PathBuf>,
    memos: std::collections::HashMap<EntityId, String>,
    visible_friends: Vec<EntityId>,
    favorite_rows: RefCell<Vec<(EntityId, String)>>,
    login: Option<adapters::device_login::DeviceLogin>,
    account_status: String,
    authenticated: bool,
    account: Option<EntityId>,
    accounts: Vec<EntityId>,
    account_directory: std::path::PathBuf,
    contact_path: std::path::PathBuf,
    memo_drafts: std::collections::HashMap<EntityId, String>,
    controls: [Hwnd; 60],
    fonts: [isize; 3],
    online_only: bool,
    listings_paused: bool,
    memory_resume_at: Option<std::time::Instant>,
    settings: adapters::settings::Settings,
    settings_path: std::path::PathBuf,
    osc: Option<adapters::osc::AvatarReceiver>,
    world_log: Option<adapters::world_log::WorldLog>,
}

thread_local! {
    static TAB: Cell<u32> = const { Cell::new(4) };
    static FAVORITE_CATEGORY: Cell<u32> = const { Cell::new(101) };
    static DESKTOP: RefCell<Option<Desktop>> = const { RefCell::new(None) };
}

pub fn run(steps: Vec<Step>, favorites: impl Favorites + 'static) -> io::Result<()> {
    run_window(steps, favorites, None, None, None, None)
}

pub fn run_with_settings(
    steps: Vec<Step>,
    favorites: impl Favorites + 'static,
    settings_path: std::path::PathBuf,
) -> io::Result<()> {
    run_window(steps, favorites, None, None, Some(settings_path), None)
}

pub fn run_profile(
    steps: Vec<Step>,
    profile: std::path::PathBuf,
    settings_path: Option<std::path::PathBuf>,
) -> io::Result<()> {
    let favorites = adapters::vrcx::Profile::open(&profile)?;
    run_window(steps, favorites, None, None, settings_path, Some(profile))
}

pub fn run_osc(port: u16, profile: std::path::PathBuf) -> io::Result<()> {
    let favorites = adapters::vrcx::Profile::open(&profile)?;
    run_window(
        Vec::new(),
        favorites,
        Some(adapters::osc::AvatarReceiver::listen(port)?),
        None,
        None,
        Some(profile),
    )
}

pub fn run_world_log(
    log: &std::path::Path,
    profile: std::path::PathBuf,
    osc_port: Option<u16>,
) -> io::Result<()> {
    let favorites = adapters::vrcx::Profile::open(&profile)?;
    let world_log = adapters::world_log::WorldLog::follow(log)?;
    let osc = osc_port
        .map(adapters::osc::AvatarReceiver::listen)
        .transpose()?;
    run_window(
        Vec::new(),
        favorites,
        osc,
        Some(world_log),
        None,
        Some(profile),
    )
}

fn run_window(
    steps: Vec<Step>,
    favorites: impl Favorites + 'static,
    osc: Option<adapters::osc::AvatarReceiver>,
    world_log: Option<adapters::world_log::WorldLog>,
    settings_path: Option<std::path::PathBuf>,
    profile: Option<std::path::PathBuf>,
) -> io::Result<()> {
    let settings_path = settings_path
        .or_else(|| {
            profile
                .as_ref()
                .map(|path| path.with_extension("settings.txt"))
        })
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA").map(|root| {
                std::path::PathBuf::from(root)
                    .join("vrcfriendview")
                    .join("settings.txt")
            })
        })
        .unwrap_or_else(|| std::path::PathBuf::from("vrcfriendview-settings.txt"));
    let settings = match adapters::settings::Settings::load(&settings_path) {
        Ok(settings) => settings,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Default::default(),
        Err(error) => return Err(error),
    };
    let account_directory = settings_path.with_extension("accounts");
    let contact_path = settings_path.with_extension("contact.txt");
    let memos = favorites.friend_memos()?.into_iter().collect();
    let mut desktop = Desktop {
        session: Session::default(),
        remote: RemoteReplay::default(),
        steps: steps
            .into_iter()
            .filter(|step| matches!(step, Step::Apply(_) | Step::Remote(_)))
            .collect(),
        favorites: Box::new(favorites),
        profile,
        memos,
        visible_friends: Vec::new(),
        favorite_rows: RefCell::new(Vec::new()),
        login: None,
        account_status: "未確認".to_owned(),
        authenticated: false,
        account: None,
        accounts: Vec::new(),
        account_directory,
        contact_path,
        memo_drafts: std::collections::HashMap::new(),
        controls: [0; 60],
        online_only: false,
        listings_paused: false,
        memory_resume_at: None,
        settings,
        settings_path,
        osc,
        world_log,
        fonts: [
            theme::font(16, 400),
            theme::font(20, 600),
            theme::font(32, 700),
        ],
    };
    // Apply connection setup together with the first sample snapshot.
    if desktop.steps.len() >= 2 {
        desktop.advance();
        desktop.advance();
    }
    DESKTOP.with(|slot| slot.replace(Some(desktop)));
    let result = window_loop();
    if let Some(desktop) = DESKTOP.with(|slot| slot.replace(None)) {
        for font in desktop.fonts {
            unsafe { DeleteObject(font) };
        }
    }
    result
}

fn window_loop() -> io::Result<()> {
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let name = wide("VrcFriendViewDesktop");
        let class = WindowClass {
            style: 0,
            procedure,
            class_extra: 0,
            window_extra: 0,
            instance,
            icon: LoadIconW(instance, 101usize as *const u16),
            cursor: LoadCursorW(0, 32512usize as *const u16),
            background: 0,
            menu_name: std::ptr::null(),
            class_name: name.as_ptr(),
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        let window = CreateWindowExW(
            0,
            name.as_ptr(),
            wide("vrcfriendview").as_ptr(),
            0x02cf0000,
            i32::MIN,
            i32::MIN,
            980,
            620,
            0,
            0,
            instance,
            std::ptr::null_mut(),
        );
        if window == 0 {
            return Err(io::Error::last_os_error());
        }
        theme::dark_title(window);
        minimize_owned_console();
        ShowWindow(window, 5);
        let mut message = Message::default();
        loop {
            match GetMessageW(&mut message, 0, 0, 0) {
                -1 => return Err(io::Error::last_os_error()),
                0 => return Ok(()),
                _ => {
                    if let Some(tab) = message.tab_shortcut() {
                        with_desktop(|desktop| {
                            desktop.select_tab(window, tab);
                            let index = match tab {
                                4 | 5 => tab + 6,
                                21 => 35,
                                _ => tab + 9,
                            };
                            SetFocus(desktop.controls[index as usize]);
                            0
                        });
                    } else if IsDialogMessageW(window, &mut message) == 0 {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }
        }
    }
}

fn minimize_owned_console() {
    let mut processes = [0_u32; 2];
    unsafe {
        if GetConsoleProcessList(processes.as_mut_ptr(), processes.len() as u32) == 1 {
            let window = GetConsoleWindow();
            if window != 0 {
                ShowWindow(window, 7);
            }
        }
    }
}

extern "system" fn procedure(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize {
    match message {
        0x14 => theme::background(window, wparam as isize, TAB.get() == 4),
        0x133 | 0x134 | 0x138 => {
            theme::control_colors(wparam as isize, unsafe { GetDlgCtrlID(lparam) } as isize)
        }
        0x2b => DESKTOP.with(|slot| {
            // Owner-drawn controls can request painting during a state change.
            let font = slot
                .try_borrow()
                .ok()
                .and_then(|state| state.as_ref().map(|desktop| desktop.fonts[0]))
                .unwrap_or_else(|| unsafe { GetStockObject(17) });
            theme::button(
                unsafe { &*(lparam as *const DrawItem) },
                font,
                TAB.get(),
                FAVORITE_CATEGORY.get(),
            )
        }),
        0x24 => {
            unsafe { (*(lparam as *mut MinMaxInfo)).min_track = [900, 610] };
            0
        }
        1 => with_desktop(|desktop| desktop.create(window)),
        5 => with_desktop(|desktop| {
            let width = (lparam as u32 & 0xffff) as i32;
            let height = ((lparam as u32 >> 16) & 0xffff) as i32;
            desktop.layout(width, height);
            unsafe { RedrawWindow(window, std::ptr::null(), 0, 0x85) };
            0
        }),
        0x111 if wparam == (0x300 << 16) | 6 => with_desktop(|desktop| {
            desktop.refresh_friends();
            0
        }),
        0x111 if wparam == 0x3000010 => with_desktop(|desktop| {
            desktop.refresh_library_tab(8);
            0
        }),
        0x111 if wparam == 0x300000e => {
            DESKTOP.with(|slot| {
                if let Ok(mut state) = slot.try_borrow_mut()
                    && let Some(desktop) = state.as_mut()
                {
                    desktop.capture_memo_draft();
                }
            });
            0
        }
        0x111 if wparam == 0x10003 => with_desktop(|desktop| {
            desktop.show_selected_memo();
            0
        }),
        0x111 if wparam == 12 => import_profile(window),
        0x111 if wparam == 28 => remove_favorite(window),
        0x111 if wparam == 0x1000b && TAB.get() == 8 => with_desktop(|desktop| {
            desktop.update_remove_button();
            0
        }),
        0x111 if wparam == 20 => backup_profile(window),
        0x111 if wparam == 112 => open_official_login(window),
        0x111 if wparam >> 16 == 0 => with_desktop(|desktop| {
            match wparam & 0xffff {
                1 => desktop.save_target(Kind::Avatar),
                15 => desktop.save_selected_memo(),
                17 => desktop.add_favorite(),
                18 => desktop.save_target(Kind::World),
                19 => desktop.toggle_login(window),
                106 => desktop.switch_saved_account(window),
                107 => desktop.select_tab(window, 105),
                108 => desktop.select_tab(window, 4),
                24 => desktop.save_settings(),
                26 => desktop.restore_listings(),
                2 => {
                    let status = desktop.advance();
                    desktop.refresh(status);
                }
                7 => {
                    desktop.online_only = !desktop.online_only;
                    set_text(
                        desktop.controls[13],
                        if desktop.online_only {
                            "オンラインのみ"
                        } else {
                            "すべての状態"
                        },
                    );
                    desktop.refresh_friends();
                }
                category @ 101..=104 if TAB.get() == 8 => {
                    FAVORITE_CATEGORY.set(category as u32);
                    desktop.refresh_library_tab(8);
                    unsafe { RedrawWindow(window, std::ptr::null(), 0, 0x85) };
                }
                tab @ (4 | 5 | 8..=10 | 21) => desktop.select_tab(window, tab as u32),
                _ => {}
            }
            0
        }),
        0x113 if wparam == 3 => with_desktop(|desktop| {
            desktop.check_memory();
            0
        }),
        0x113 => with_desktop(|desktop| {
            desktop.poll_osc();
            desktop.poll_world_log();
            desktop.poll_login(window);
            0
        }),
        2 => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn import_profile(window: Hwnd) -> isize {
    let current = DESKTOP.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|desktop| desktop.profile.clone())
    });
    let result = migration::run(window, current.as_deref()).and_then(|path| {
        path.map(|path| {
            let profile = adapters::vrcx::Profile::open(&path)?;
            let memos = profile.friend_memos()?.into_iter().collect();
            Ok((path, profile, memos))
        })
        .transpose()
    });
    match result {
        Ok(Some((path, profile, memos))) => with_desktop(|desktop| {
            desktop.profile = Some(path);
            unsafe { EnableWindow(desktop.controls[34], 1) };
            desktop.favorites = Box::new(profile);
            desktop.memos = memos;
            desktop.refresh_friends();
            set_text(desktop.controls[5], "VRCXデータを取り込みました");
            0
        }),
        Ok(None) => 0,
        Err(error) => {
            migration::notify(window, "VRCX移行エラー", &error.to_string(), 0x10);
            0
        }
    }
}

fn remove_favorite(window: Hwnd) -> isize {
    let target = DESKTOP.with(|slot| {
        let state = slot.borrow();
        let desktop = state.as_ref()?;
        Some((desktop.profile.clone()?, desktop.selected_favorite()?))
    });
    let Some((profile, (id, folder))) = target else {
        return 0;
    };
    let label = if folder.is_empty() {
        "未分類"
    } else {
        &folder
    };
    let message = format!("{id} を「{label}」から外しますか？");
    if migration::notify(window, "お気に入りの分類解除", &message, 0x124) != 6 {
        return 0;
    }
    let result = adapters::vrcx::Profile::open(&profile)
        .and_then(|profile| profile.remove_favorite(&id, &folder));
    with_desktop(|desktop| {
        if TAB.get() == 8 {
            desktop.refresh_library_tab(8);
        }
        set_text(
            desktop.controls[5],
            match result {
                Ok(true) => "選択した分類から外しました",
                Ok(false) => "この分類にはすでに登録されていません",
                Err(_) => "分類から外せませんでした",
            },
        );
        0
    })
}

fn open_official_login(window: Hwnd) -> isize {
    let operation = wide("open");
    let address = wide("https://vrchat.com/home/login");
    let null = std::ptr::null();
    // The shell can dispatch window messages while finding the default browser.
    // Leave desktop state available to those callbacks.
    let result =
        unsafe { ShellExecuteW(window, operation.as_ptr(), address.as_ptr(), null, null, 1) };
    with_desktop(|desktop| {
        desktop.account_status = if result > 32 {
            "公式ログインページを開きました".to_owned()
        } else {
            format!("既定のブラウザーを開けませんでした (Windows {result})")
        };
        desktop.update_login_status();
        0
    })
}

fn backup_profile(window: Hwnd) -> isize {
    let profile = DESKTOP.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|desktop| desktop.profile.clone())
    });
    let Some(profile) = profile else { return 0 };
    match migration::backup(window, &profile) {
        Ok(true) => with_desktop(|desktop| {
            set_text(desktop.controls[5], "プロファイルをバックアップしました");
            0
        }),
        Ok(false) => 0,
        Err(error) => {
            migration::notify(window, "バックアップエラー", &error.to_string(), 0x10);
            0
        }
    }
}

fn with_desktop(action: impl FnOnce(&mut Desktop) -> isize) -> isize {
    DESKTOP.with(|slot| slot.borrow_mut().as_mut().map_or(0, action))
}

impl Desktop {
    fn create(&mut self, window: Hwnd) -> isize {
        const CHILD: u32 = 0x50000000;
        for (index, (class, title, extra, id)) in [
            ("STATIC", "着用中のアバター", 0, 33),
            ("STATIC", "", 0, 34),
            ("BUTTON", "お気に入りに保存", 0x1000b, 1),
            ("BUTTON", "次のサンプルイベント", 0x1000b, 2),
            ("LISTBOX", "", 0x00210081, 3),
            ("STATIC", "", 0, 32),
            ("STATIC", "vrcfriendview", 0, 30),
            ("STATIC", "オフラインプレビュー", 0, 31),
            ("STATIC", "フレンド", 0, 35),
            ("STATIC", "検索", 0, 34),
            ("BUTTON", "ホーム", 0x1000b, 4),
            ("BUTTON", "フレンド", 0x1000b, 5),
            ("EDIT", "", 0x00810080, 6),
            ("BUTTON", "すべての状態", 0x1000b, 7),
            ("STATIC", "ユーザーID", 0, 34),
            ("STATIC", "状態", 0, 34),
            ("STATIC", "公開ワールド", 0, 34),
            ("BUTTON", "お気に入り", 0x1000b, 8),
            ("BUTTON", "履歴", 0x1000b, 9),
            ("BUTTON", "設定", 0x1000b, 10),
            ("STATIC", "", 0, 35),
            ("LISTBOX", "", 0x00210081, 11),
            ("BUTTON", "VRCXから取り込む…", 0x1000b, 12),
            ("STATIC", "フレンドメモ", 0, 34),
            ("EDIT", "", 0x00210844, 14),
            ("BUTTON", "メモを保存", 0x1000b, 15),
            ("STATIC", "ID・分類で検索", 0, 34),
            ("EDIT", "", 0x00810080, 16),
            ("BUTTON", "IDで追加", 0x1000b, 17),
            ("STATIC", "現在のワールド", 0, 33),
            ("STATIC", "", 0, 34),
            ("BUTTON", "ワールドを保存", 0x1000b, 18),
            ("STATIC", "", 0, 111),
            ("BUTTON", "API接続（試験）", 0x1000b, 19),
            ("BUTTON", "バックアップ…", 0x1000b, 20),
            ("BUTTON", "同席プレイヤー", 0x1000b, 21),
            ("STATIC", "表示モード", 0, 34),
            ("COMBOBOX", "", 0x00210003, 22),
            ("STATIC", "メモリ上限（MB、無効は off）", 0, 34),
            ("EDIT", "", 0x00810080, 23),
            ("STATIC", "解放順", 0, 34),
            ("COMBOBOX", "", 0x00210003, 25),
            ("BUTTON", "設定を保存", 0x1000b, 24),
            ("BUTTON", "一覧を再表示", 0x1000b, 26),
            ("STATIC", "追加先の分類", 0, 34),
            ("EDIT", "", 0x00810080, 27),
            ("BUTTON", "分類から外す", 0x1000b, 28),
            ("BUTTON", "すべて", 0x1000b, 101),
            ("BUTTON", "ワールド", 0x1000b, 102),
            ("BUTTON", "アバター", 0x1000b, 103),
            ("BUTTON", "フレンド", 0x1000b, 104),
            ("BUTTON", "アカウント", 0x1000b, 107),
            ("STATIC", "ブラウザーでVRChatにログインしますか？", 0, 35),
            ("STATIC", "API向けアプリ連絡先（メールまたはURL）", 0, 34),
            ("EDIT", "", 0x00810080, 109),
            ("COMBOBOX", "", 0x00210003, 110),
            ("BUTTON", "プロファイルを開く", 0x1000b, 106),
            ("BUTTON", "後で", 0x1000b, 108),
            ("BUTTON", "公式サイトでログイン", 0x1000b, 112),
            (
                "STATIC",
                "アプリ内のフレンド更新には、別途API接続が必要です。",
                0,
                34,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            unsafe {
                let control = CreateWindowExW(
                    0,
                    wide(class).as_ptr(),
                    wide(title).as_ptr(),
                    CHILD | extra,
                    0,
                    0,
                    0,
                    0,
                    window,
                    id,
                    GetModuleHandleW(std::ptr::null()),
                    std::ptr::null_mut(),
                );
                if control == 0 {
                    return -1;
                }
                let font = match index {
                    0 | 8 | 20 | 29 => self.fonts[1],
                    6 => self.fonts[2],
                    _ => self.fonts[0],
                };
                SendMessageW(control, 0x30, font as usize, 1);
                self.controls[index] = control;
            }
        }
        unsafe {
            let hint = wide("ユーザーID・ワールド・メモを検索");
            SendMessageW(self.controls[12], 0x1501, 1, hint.as_ptr() as isize);
            let tabs = [124_i32, 215_i32];
            SendMessageW(self.controls[4], 0x192, tabs.len(), tabs.as_ptr() as isize);
            SendMessageW(self.controls[27], 0xc5, 511, 0);
            SendMessageW(self.controls[45], 0xc5, 80, 0);
        }
        unsafe {
            ShowWindow(self.controls[43], 0);
            if SetTimer(window, 3, 1000, std::ptr::null()) == 0 {
                return -1;
            }
        }
        self.initialize_settings_controls();
        self.initialize_account_controls();
        self.select_tab(window, 105);
        if self.osc.is_some() || self.world_log.is_some() {
            set_text(
                self.controls[7],
                match (self.osc.is_some(), self.world_log.is_some()) {
                    (true, true) => "VRChat OSC・ログ",
                    (true, false) => "VRChat OSC",
                    _ => "VRChat ログ",
                },
            );
            unsafe {
                ShowWindow(self.controls[3], 0);
                if SetTimer(window, 1, 150, std::ptr::null()) == 0 {
                    return -1;
                }
            }
            self.refresh(if self.osc.is_some() {
                "VRChatからのアバター読み込み通知を待っています"
            } else {
                "選択したログの新しいワールド参加を待っています"
            });
        } else {
            self.refresh("匿名サンプルを表示中");
        }
        0
    }

    fn layout(&self, width: i32, height: i32) {
        use theme::{CONTENT_X, MARGIN, PANEL_TOP};
        let content = CONTENT_X + 24;
        let width_inside = (width - content - MARGIN - 24).max(1);
        let avatar_width = width_inside.min(520);
        let footer = height - 58;
        for (control, (x, y, w, h)) in self.controls.into_iter().zip([
            (content, PANEL_TOP + 22, avatar_width, 32),
            (content, PANEL_TOP + 70, avatar_width, 52),
            (content, PANEL_TOP + 151, 214, 44),
            (width - MARGIN - 216, footer, 216, 40),
            (
                content,
                PANEL_TOP + 142,
                width_inside,
                (height - PANEL_TOP - 336).max(1),
            ),
            (CONTENT_X, footer + 8, (width - CONTENT_X - 264).max(1), 25),
            (MARGIN, 20, 350, 42),
            (width - MARGIN - 160, 35, 160, 24),
            (content, PANEL_TOP + 22, width_inside, 32),
            (content, PANEL_TOP + 58, 56, 24),
            (MARGIN, PANEL_TOP, 160, 42),
            (MARGIN, PANEL_TOP + 50, 160, 42),
            (
                content + 56,
                PANEL_TOP + 54,
                (width_inside - 204).max(1),
                28,
            ),
            (content + width_inside - 138, PANEL_TOP + 52, 138, 32),
            (content + 2, PANEL_TOP + 109, 200, 25),
            (content + 280, PANEL_TOP + 109, 176, 25),
            (
                content + 485,
                PANEL_TOP + 109,
                (width_inside - 485).max(1),
                25,
            ),
            (MARGIN, PANEL_TOP + 100, 160, 42),
            (MARGIN, PANEL_TOP + 150, 160, 42),
            (MARGIN, PANEL_TOP + 200, 160, 42),
            (content, PANEL_TOP + 22, width_inside, 32),
            (
                content,
                PANEL_TOP + if TAB.get() == 8 { 187 } else { 72 },
                width_inside,
                (height
                    - PANEL_TOP
                    - if TAB.get() == 8 {
                        281
                    } else if TAB.get() == 10 {
                        228
                    } else {
                        166
                    })
                .max(1),
            ),
            (content + width_inside - 190, PANEL_TOP + 18, 190, 36),
            (content, height - 187, width_inside - 166, 22),
            (content, height - 161, width_inside - 166, 62),
            (content + width_inside - 150, height - 161, 150, 36),
            (content, PANEL_TOP + 105, 134, 24),
            (content + 134, PANEL_TOP + 101, width_inside - 278, 28),
            (content + width_inside - 132, PANEL_TOP + 98, 132, 34),
            (content, PANEL_TOP + 246, avatar_width, 32),
            (content, PANEL_TOP + 325, avatar_width, 25),
            (content, PANEL_TOP + 322, 214, 44),
            (
                content + 228,
                PANEL_TOP + 253,
                (width_inside - 228).max(1),
                42,
            ),
            (content, PANEL_TOP + 250, 206, 40),
            (content + width_inside - 366, PANEL_TOP + 18, 166, 36),
            (MARGIN, PANEL_TOP + 250, 160, 42),
            (content, PANEL_TOP + 75, 260, 24),
            (content, PANEL_TOP + 101, width_inside.min(390), 170),
            (content, PANEL_TOP + 147, 320, 24),
            (content, PANEL_TOP + 173, 145, 28),
            (content, PANEL_TOP + 218, 260, 24),
            (content, PANEL_TOP + 244, width_inside.min(420), 220),
            (content, PANEL_TOP + 289, 155, 36),
            (width - MARGIN - 216, footer, 216, 40),
            (content, PANEL_TOP + 143, 134, 24),
            (content + 134, PANEL_TOP + 139, width_inside - 278, 28),
            (content + width_inside - 132, PANEL_TOP + 136, 132, 34),
            (content, PANEL_TOP + 53, 104, 34),
            (content + 112, PANEL_TOP + 53, 104, 34),
            (content + 224, PANEL_TOP + 53, 104, 34),
            (content + 336, PANEL_TOP + 53, 104, 34),
            (MARGIN, PANEL_TOP + 300, 160, 42),
            (content, PANEL_TOP + 66, width_inside, 32),
            (content, PANEL_TOP + 176, width_inside, 22),
            (content, PANEL_TOP + 206, width_inside.min(420), 30),
            (content, PANEL_TOP + 325, (width_inside - 192).min(420), 220),
            (content + width_inside - 180, PANEL_TOP + 322, 180, 34),
            (content + 220, PANEL_TOP + 104, 110, 40),
            (content, PANEL_TOP + 104, 206, 40),
            (content, PANEL_TOP + 149, width_inside, 22),
        ]) {
            if control != 0 {
                unsafe { MoveWindow(control, x, y, w, h, 1) };
            }
        }
    }

    fn select_tab(&self, window: Hwnd, tab: u32) {
        TAB.set(tab);
        let home = tab == 4;
        let friends = tab == 5;
        for (index, visible) in [
            (0, home),
            (1, home),
            (2, home),
            (4, friends),
            (8, friends),
            (9, friends),
            (12, friends),
            (13, friends),
            (14, friends),
            (15, friends),
            (16, friends),
            (20, tab >= 8),
            (21, tab >= 8 && tab != 10 && tab != 105),
            (22, tab == 10),
            (23, friends),
            (24, friends),
            (25, friends),
            (26, tab == 8),
            (27, tab == 8),
            (28, tab == 8),
            (29, home),
            (30, home),
            (31, home),
            (32, tab == 105),
            (33, tab == 105),
            (34, tab == 10),
            (36, tab == 10),
            (37, tab == 10),
            (38, tab == 10),
            (39, tab == 10),
            (40, tab == 10),
            (41, tab == 10),
            (42, tab == 10),
            (44, tab == 8 && self.profile.is_some()),
            (45, tab == 8 && self.profile.is_some()),
            (46, tab == 8 && self.profile.is_some()),
            (47, tab == 8),
            (48, tab == 8),
            (49, tab == 8),
            (50, tab == 8),
            (52, tab == 105),
            (53, tab == 105),
            (54, tab == 105),
            (55, tab == 105),
            (56, tab == 105),
            (57, tab == 105),
            (58, tab == 105),
            (59, tab == 105),
        ] {
            unsafe { ShowWindow(self.controls[index], if visible { 5 } else { 0 }) };
        }
        if tab == 10 {
            unsafe { EnableWindow(self.controls[34], i32::from(self.profile.is_some())) };
        }
        if tab == 105 {
            self.update_login_status();
        }
        if tab >= 8 {
            let mut bounds = Rect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if unsafe { GetClientRect(window, &mut bounds) } != 0 {
                self.layout(bounds.right, bounds.bottom);
            }
            self.refresh_library_tab(tab);
        }
        unsafe { RedrawWindow(window, std::ptr::null(), 0, 0x85) };
    }

    fn refresh_library_tab(&self, tab: u32) {
        if self.listings_paused && !matches!(tab, 10 | 105) {
            set_text(
                self.controls[20],
                match tab {
                    8 => "お気に入り",
                    9 => "ワールド訪問履歴",
                    _ => "同席プレイヤー",
                },
            );
            return;
        }
        self.favorite_rows.borrow_mut().clear();
        let input = favorite_query(self.controls[27]);
        let query = input.to_lowercase();
        let (title, rows) = match tab {
            8 => (
                "お気に入り",
                self.favorites.entries().map(|mut entries| {
                    entries.retain(|(id, folder)| {
                        matches_favorite_category(id)
                            && (id.as_str().to_lowercase().contains(&query)
                                || folder.to_lowercase().contains(&query)
                                || (folder.is_empty() && "未分類".contains(&query)))
                    });
                    entries.sort_by(|(left_id, left_folder), (right_id, right_folder)| {
                        (left_folder, left_id.as_str()).cmp(&(right_folder, right_id.as_str()))
                    });
                    let rows = entries
                        .iter()
                        .map(|(id, folder)| {
                            let label = if folder.is_empty() {
                                "未分類"
                            } else {
                                folder
                            };
                            format!("{label}    {id}")
                        })
                        .collect();
                    self.favorite_rows.replace(entries);
                    rows
                }),
            ),
            9 => (
                "ワールド訪問履歴",
                self.favorites.recent_worlds().map(|visits| {
                    visits
                        .into_iter()
                        .map(|visit| {
                            let world = if visit.name.is_empty() {
                                &visit.world
                            } else {
                                &visit.name
                            };
                            format!("{}    {world}", visit.when)
                        })
                        .collect()
                }),
            ),
            21 => ("同席プレイヤー", Ok(self.player_rows())),
            105 => ("アカウント", Ok(Vec::new())),
            _ => ("設定", Ok(Vec::new())),
        };
        set_text(self.controls[20], title);
        if tab == 8 {
            unsafe {
                EnableWindow(
                    self.controls[28],
                    i32::from(
                        EntityId::parse(&input)
                            .as_ref()
                            .is_some_and(matches_favorite_category),
                    ),
                )
            };
        }
        let rows = match rows {
            Ok(rows) if rows.is_empty() => vec![if tab == 8 {
                if query.is_empty() {
                    "保存済みのお気に入りはありません"
                } else {
                    "検索条件に一致するお気に入りはありません"
                }
                .to_owned()
            } else if tab == 21 {
                "参加者を確認できていません".to_owned()
            } else {
                "ワールド訪問履歴はありません".to_owned()
            }],
            Ok(rows) => rows,
            Err(_) => vec!["保存データを読み込めませんでした".to_owned()],
        };
        unsafe {
            SendMessageW(self.controls[21], 0x184, 0, 0);
            for row in rows {
                if SendMessageW(self.controls[21], 0x180, 0, wide(&row).as_ptr() as isize) < 0 {
                    self.favorite_rows.borrow_mut().clear();
                    break;
                }
            }
        }
        self.update_remove_button();
    }

    fn selected_favorite(&self) -> Option<(EntityId, String)> {
        if TAB.get() != 8 || self.listings_paused {
            return None;
        }
        let index = unsafe { SendMessageW(self.controls[21], 0x188, 0, 0) };
        self.favorite_rows
            .borrow()
            .get(usize::try_from(index).ok()?)
            .cloned()
    }

    fn update_remove_button(&self) {
        let enabled = self.profile.is_some() && self.selected_favorite().is_some();
        unsafe { EnableWindow(self.controls[46], i32::from(enabled)) };
    }

    fn player_rows(&self) -> Vec<String> {
        let mut players: Vec<_> = self.session.players.iter().collect();
        players.sort_by(|(left, left_name), (right, right_name)| {
            (left_name, left.as_str()).cmp(&(right_name, right.as_str()))
        });
        players
            .into_iter()
            .map(|(id, name)| {
                let relationship = if self.session.friends.contains_key(id) {
                    "  ·  フレンド"
                } else {
                    ""
                };
                format!("{name}{relationship}    {id}")
            })
            .collect()
    }

    fn initialize_settings_controls(&self) {
        use app_core::resources::DisplayMode;
        let mode = match self.settings.display {
            DisplayMode::Automatic => 0,
            DisplayMode::Both => 1,
            DisplayMode::Desktop => 2,
            DisplayMode::SteamVr => 3,
        };
        let order = RELEASE_ORDERS
            .iter()
            .position(|candidate| candidate.0 == self.settings.memory.release_order())
            .unwrap_or(0);
        let limit = self.settings.memory.limit_bytes.map_or_else(
            || "off".to_owned(),
            |bytes| (bytes.get() / 1_000_000).to_string(),
        );
        set_text(self.controls[39], &limit);
        unsafe {
            for label in [
                "自動",
                "デスクトップとSteamVR",
                "デスクトップのみ",
                "SteamVRのみ",
            ] {
                SendMessageW(self.controls[37], 0x143, 0, wide(label).as_ptr() as isize);
            }
            for (_, _, label) in RELEASE_ORDERS {
                SendMessageW(self.controls[41], 0x143, 0, wide(label).as_ptr() as isize);
            }
            SendMessageW(self.controls[37], 0x14e, mode, 0);
            SendMessageW(self.controls[41], 0x14e, order, 0);
            SendMessageW(self.controls[39], 0xc5, 32, 0);
        }
    }

    fn save_settings(&mut self) {
        let mode = unsafe { SendMessageW(self.controls[37], 0x147, 0, 0) } as usize;
        let order = unsafe { SendMessageW(self.controls[41], 0x147, 0, 0) } as usize;
        let Some(mode) = ["automatic", "both", "desktop", "steamvr"].get(mode) else {
            return;
        };
        let Some((_, order, _)) = RELEASE_ORDERS.get(order) else {
            return;
        };
        let limit = favorite_query(self.controls[39]);
        let input = format!("display={mode}\nmemory-limit-mb={limit}\nrelease-order={order}");
        let Ok(settings) = adapters::settings::Settings::parse(&input) else {
            set_text(
                self.controls[5],
                "メモリ上限は正の整数または off を指定してください",
            );
            return;
        };
        if settings.save(&self.settings_path).is_err() {
            set_text(self.controls[5], "設定ファイルを保存できませんでした");
            return;
        }
        self.settings = settings;
        if self.settings.memory.limit_bytes.is_none() && self.listings_paused {
            self.restore_listings();
        }
        set_text(self.controls[5], "設定ファイルを保存しました");
    }

    fn check_memory(&mut self) {
        if self.listings_paused
            || self
                .memory_resume_at
                .is_some_and(|time| std::time::Instant::now() < time)
        {
            return;
        }
        let policy = self.settings.memory;
        let _ = policy.enforce(
            || crate::diagnostics::private_working_set().map(|bytes| bytes as u64),
            |resource| {
                if resource == app_core::resources::Resource::Desktop {
                    self.pause_listings();
                    true
                } else {
                    false
                }
            },
        );
    }

    fn pause_listings(&mut self) {
        self.listings_paused = true;
        self.visible_friends = Vec::new();
        self.favorite_rows.replace(Vec::new());
        unsafe {
            SendMessageW(self.controls[4], 0x184, 0, 0);
            SendMessageW(self.controls[21], 0x184, 0, 0);
            ShowWindow(self.controls[3], 0);
            ShowWindow(self.controls[43], 5);
        }
        set_text(self.controls[8], "フレンド");
        self.update_remove_button();
        self.show_selected_memo();
        set_text(
            self.controls[5],
            "メモリ上限に達したため一覧の表示を休止しました",
        );
    }

    fn restore_listings(&mut self) {
        self.listings_paused = false;
        self.memory_resume_at =
            Some(std::time::Instant::now() + std::time::Duration::from_secs(15));
        unsafe {
            ShowWindow(self.controls[43], 0);
            if self.osc.is_none() && self.world_log.is_none() && !self.steps.is_empty() {
                ShowWindow(self.controls[3], 5);
            }
        }
        self.refresh_friends();
        if matches!(TAB.get(), 8 | 9 | 21) {
            self.refresh_library_tab(TAB.get());
        }
        set_text(self.controls[5], "一覧を再表示しました");
    }

    fn advance(&mut self) -> &'static str {
        match self.steps.pop_front() {
            Some(Step::Apply(event)) => self.session.apply(event),
            Some(Step::Remote(step)) => {
                if !self.remote.apply(&mut self.session, step) {
                    return "サンプルイベントを適用できませんでした";
                }
            }
            _ => return "サンプルの最後に到達しました",
        }
        "サンプルイベントを適用しました"
    }

    fn poll_osc(&mut self) {
        let Some(receiver) = self.osc.as_mut() else {
            return;
        };
        match receiver.poll() {
            Ok(Some(event)) => {
                let status = if matches!(event, app_core::Event::AvatarConfirmed(_)) {
                    "着用アバターを受信しました"
                } else {
                    "受信から60秒経過したため保存を保留しました"
                };
                self.session.apply(event);
                self.refresh(status);
            }
            Ok(None) => {}
            Err(_) => {
                self.session.apply(app_core::Event::AvatarChanging);
                self.refresh("OSCの受信に失敗しました");
            }
        }
    }

    fn initialize_account_controls(&mut self) {
        let contact = std::fs::read_to_string(&self.contact_path)
            .ok()
            .or_else(|| std::env::var("VRCFRIENDVIEW_API_CONTACT").ok())
            .unwrap_or_default();
        unsafe { SendMessageW(self.controls[54], 0xc5, 128, 0) };
        set_text(self.controls[54], contact.trim());
        self.reload_accounts();
    }

    fn reload_accounts(&mut self) {
        self.accounts = std::fs::read_dir(&self.account_directory)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                if !entry.file_type().ok()?.is_file() || path.extension()?.to_str()? != "sqlite3" {
                    return None;
                }
                EntityId::parse(path.file_stem()?.to_str()?).filter(|id| id.kind() == Kind::Friend)
            })
            .collect();
        self.accounts
            .sort_by(|left, right| left.as_str().cmp(right.as_str()));
        let combo = self.controls[55];
        unsafe {
            SendMessageW(combo, 0x14b, 0, 0);
            for id in &self.accounts {
                SendMessageW(combo, 0x143, 0, wide(id.as_str()).as_ptr() as isize);
            }
            let selected = self
                .account
                .as_ref()
                .and_then(|id| self.accounts.iter().position(|candidate| candidate == id))
                .unwrap_or(0);
            SendMessageW(combo, 0x14e, selected, 0);
            EnableWindow(self.controls[56], i32::from(!self.accounts.is_empty()));
        }
    }

    fn open_account_profile(&mut self, id: &EntityId) -> io::Result<()> {
        std::fs::create_dir_all(&self.account_directory)?;
        let path = self.account_directory.join(format!("{id}.sqlite3"));
        let profile = adapters::vrcx::Profile::open(&path)?;
        let memos = profile.friend_memos()?.into_iter().collect();
        if self.account.as_ref() != Some(id) {
            self.memo_drafts.clear();
            self.session.apply(app_core::Event::AvatarChanging);
            self.session.apply(app_core::Event::WorldChanging);
        }
        self.session.friends.clear();
        self.profile = Some(path);
        self.favorites = Box::new(profile);
        self.memos = memos;
        self.account = Some(id.clone());
        if self.osc.is_none() && self.world_log.is_none() {
            self.steps.clear();
            set_text(self.controls[7], "VRChat アカウント");
            unsafe { ShowWindow(self.controls[3], 0) };
        }
        self.reload_accounts();
        Ok(())
    }

    fn switch_saved_account(&mut self, window: Hwnd) {
        let selected = unsafe { SendMessageW(self.controls[55], 0x147, 0, 0) };
        let Some(id) = usize::try_from(selected)
            .ok()
            .and_then(|index| self.accounts.get(index))
            .cloned()
        else {
            return;
        };
        if self.open_account_profile(&id).is_ok() {
            self.login = None;
            self.authenticated = false;
            unsafe { KillTimer(window, 2) };
            self.account_status = format!("{id} · ローカルプロファイル");
            self.refresh("プロファイルを切り替えました");
        } else {
            self.account_status = "プロファイルを開けませんでした".to_owned();
        }
        self.update_login_status();
    }

    fn toggle_login(&mut self, window: Hwnd) {
        if self.login.take().is_some() {
            unsafe { KillTimer(window, 2) };
            if self.authenticated {
                self.authenticated = false;
                self.session.friends.clear();
                self.refresh("フレンドAPIの通信を終了しました");
                self.account_status = "ログアウトしました".to_owned();
            } else {
                self.account_status = "確認を中止しました".to_owned();
            }
        } else {
            let contact = favorite_query(self.controls[54]);
            if !(3..=128).contains(&contact.len())
                || !contact.bytes().all(|byte| byte.is_ascii_graphic())
                || !(contact.contains('@') || contact.starts_with("https://"))
            {
                self.account_status =
                    "連絡先にメールアドレスまたは HTTPS URL を入力してください".to_owned();
                self.update_login_status();
                return;
            }
            if let Some(parent) = self
                .contact_path
                .parent()
                .filter(|path| !path.as_os_str().is_empty())
            {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&self.contact_path, &contact);
            self.account_status = match adapters::device_login::DeviceLogin::start(&contact) {
                Ok(login) if unsafe { SetTimer(window, 2, 250, std::ptr::null()) } != 0 => {
                    self.login = Some(login);
                    "VRChatのブラウザー承認を待っています".to_owned()
                }
                _ => "本人確認を開始できませんでした".to_owned(),
            };
        }
        self.update_login_status();
    }

    fn poll_login(&mut self, window: Hwnd) {
        use adapters::device_login::LoginResult;
        let Some(login) = self.login.as_mut() else {
            return;
        };
        let result = match login.poll() {
            Ok(None) => return,
            Ok(Some(result)) => result,
            Err(_) => LoginResult::Failed,
        };
        if let LoginResult::Friends(friends) = result {
            if self.authenticated {
                self.session.friends.clear();
                for (user, state) in friends {
                    self.session
                        .friends
                        .entry(user)
                        .or_insert(Observation::Confirmed(state));
                }
                self.refresh("VRChatのフレンド一覧を更新しました");
            }
            return;
        }
        if result == LoginResult::Stale {
            for state in self.session.friends.values_mut() {
                if let Observation::Confirmed(value) = state {
                    *state = Observation::Previous(value.clone());
                }
            }
            self.refresh("フレンドAPIに再接続中 · 前回の状態を表示しています");
            return;
        }
        if !matches!(result, LoginResult::Approved(..)) {
            self.login = None;
            unsafe { KillTimer(window, 2) };
            if self.authenticated {
                self.authenticated = false;
                self.session.friends.clear();
                self.refresh("フレンドAPIの接続が終了しました");
            }
        }
        self.account_status = match result {
            LoginResult::Friends(_) | LoginResult::Stale => unreachable!(),
            LoginResult::Approved(id, friends) => {
                if self.open_account_profile(&id).is_err() {
                    self.login = None;
                    unsafe { KillTimer(window, 2) };
                    self.account_status =
                        "ログインしましたが、プロファイルを開けませんでした".to_owned();
                    self.update_login_status();
                    return;
                }
                self.authenticated = true;
                self.session.friends.clear();
                for (user, state) in friends {
                    self.session
                        .friends
                        .entry(user)
                        .or_insert(Observation::Previous(state));
                }
                self.refresh("ブラウザー承認時点のフレンド状態を表示しています");
                format!("本人確認済み: {id}")
            }
            LoginResult::Expired => "承認の有効期限が切れました".to_owned(),
            LoginResult::MissingContact => {
                "連絡先にメールアドレスまたは HTTPS URL を入力してください".to_owned()
            }
            LoginResult::Http(status) => format!("VRChat APIエラー (HTTP {status})"),
            LoginResult::Failed => "本人確認に失敗しました".to_owned(),
        };
        self.update_login_status();
    }

    fn update_login_status(&self) {
        set_text(self.controls[32], &self.account_status);
        unsafe { EnableWindow(self.controls[54], i32::from(self.login.is_none())) };
        set_text(
            self.controls[33],
            if self.authenticated {
                "ログアウト"
            } else if self.login.is_some() {
                "確認を中止"
            } else {
                "API接続（試験）"
            },
        );
    }

    fn poll_world_log(&mut self) {
        let Some(reader) = self.world_log.as_mut() else {
            return;
        };
        match reader.poll() {
            Ok(events) if !events.is_empty() => {
                let mut history_saved = true;
                for event in events {
                    if let app_core::Event::WorldConfirmed(id) = &event
                        && self.favorites.record_world_visit(id).is_err()
                    {
                        history_saved = false;
                    }
                    self.session.apply(event);
                }
                if matches!(TAB.get(), 9 | 21) {
                    self.refresh_library_tab(TAB.get());
                }
                self.refresh(if history_saved {
                    "VRChatログからワールド・同席状況を更新しました"
                } else {
                    "ワールドの状態を更新しましたが、履歴を保存できませんでした"
                });
            }
            Ok(_) => {}
            Err(_) => {
                self.session.apply(app_core::Event::WorldChanging);
                self.refresh("VRChatログを読み込めませんでした");
            }
        }
    }

    fn refresh(&mut self, status: &str) {
        let avatar = match &self.session.avatar {
            Observation::Confirmed(id) => format!("{id}  |  確認済み"),
            Observation::Previous(id) => format!("{id}  |  前回の記録"),
            Observation::Unavailable => "取得待ち".to_owned(),
        };
        set_text(self.controls[1], &avatar);
        let world = match &self.session.world {
            Observation::Confirmed(id) => id.as_str(),
            _ => "取得待ち",
        };
        set_text(self.controls[30], world);
        unsafe {
            EnableWindow(
                self.controls[31],
                i32::from(matches!(self.session.world, Observation::Confirmed(_))),
            )
        };
        set_text(self.controls[5], status);
        unsafe {
            EnableWindow(
                self.controls[2],
                i32::from(matches!(self.session.avatar, Observation::Confirmed(_))),
            );
            EnableWindow(self.controls[3], i32::from(!self.steps.is_empty()));
        }
        self.refresh_friends();
    }

    fn refresh_friends(&mut self) {
        if self.listings_paused {
            return;
        }
        let mut search = [0_u16; 256];
        let length =
            unsafe { GetWindowTextW(self.controls[12], search.as_mut_ptr(), search.len() as i32) };
        let query = String::from_utf16_lossy(&search[..length.max(0) as usize]);
        let query = query.trim().to_lowercase();
        let selected = self.selected_friend().cloned();
        let mut friends: Vec<_> = self
            .session
            .friends
            .keys()
            .chain(self.memos.keys())
            .cloned()
            .collect();
        friends.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        friends.dedup();
        let list = self.controls[4];
        unsafe { SendMessageW(list, 0x184, 0, 0) };
        self.visible_friends.clear();
        for id in friends {
            let observation = self
                .session
                .friends
                .get(&id)
                .unwrap_or(&Observation::Unavailable);
            let (state, world) = friend_columns(observation);
            let state = if self.session.players.contains_key(&id) {
                "同席確認済み".to_owned()
            } else {
                state
            };
            let online = matches!(
                observation,
                Observation::Confirmed(Presence::Online | Presence::Private | Presence::InWorld(_))
            );
            let matches_memo = self
                .memos
                .get(&id)
                .is_some_and(|memo| memo.to_lowercase().contains(&query));
            if (self.online_only && !online && !self.session.players.contains_key(&id))
                || (!id.as_str().to_lowercase().contains(&query)
                    && !world.to_lowercase().contains(&query)
                    && !matches_memo)
            {
                continue;
            }
            let row = wide(&format!("{id}\t{state}\t{world}"));
            if unsafe { SendMessageW(list, 0x180, 0, row.as_ptr() as isize) } >= 0 {
                self.visible_friends.push(id);
            }
        }
        if let Some(index) =
            selected.and_then(|id| self.visible_friends.iter().position(|row| *row == id))
        {
            unsafe { SendMessageW(list, 0x186, index, 0) };
        }
        let count = self.visible_friends.len();
        let heading = if count == 0 {
            "フレンド · 該当なし".to_owned()
        } else {
            format!("フレンド · {count} 件")
        };
        set_text(self.controls[8], &heading);
        self.show_selected_memo();
    }

    fn selected_friend(&self) -> Option<&EntityId> {
        let index = unsafe { SendMessageW(self.controls[4], 0x188, 0, 0) };
        self.visible_friends.get(usize::try_from(index).ok()?)
    }

    fn show_selected_memo(&self) {
        let selected = self.selected_friend();
        let editable = selected.is_some() && self.profile.is_some();
        let message = match selected {
            None => "フレンドを選択するとメモを表示します",
            Some(id) => self
                .memo_drafts
                .get(id)
                .or_else(|| self.memos.get(id))
                .map_or(
                    if editable {
                        ""
                    } else {
                        "メモはありません"
                    },
                    String::as_str,
                ),
        };
        let message = message.replace("\r\n", "\n").replace('\n', "\r\n");
        unsafe { SendMessageW(self.controls[24], 0xcf, usize::from(!editable), 0) };
        set_text(self.controls[24], &message);
        let changed = selected.is_some_and(|id| self.memo_drafts.contains_key(id));
        unsafe { EnableWindow(self.controls[25], i32::from(editable && changed)) };
    }

    fn capture_memo_draft(&mut self) {
        if self.profile.is_none() {
            return;
        }
        let Some(id) = self.selected_friend().cloned() else {
            return;
        };
        let field = self.controls[24];
        let length = unsafe { GetWindowTextLengthW(field) } as usize;
        let mut buffer = vec![0u16; length + 1];
        let read =
            unsafe { GetWindowTextW(field, buffer.as_mut_ptr(), buffer.len() as i32) } as usize;
        let draft = String::from_utf16_lossy(&buffer[..read]).replace("\r\n", "\n");
        let saved = self
            .memos
            .get(&id)
            .map_or("", String::as_str)
            .replace("\r\n", "\n");
        let changed = draft != saved;
        if changed {
            self.memo_drafts.insert(id, draft);
        } else {
            self.memo_drafts.remove(&id);
        }
        unsafe { EnableWindow(self.controls[25], i32::from(changed)) };
    }

    fn save_selected_memo(&mut self) {
        let Some(id) = self.selected_friend().cloned() else {
            return;
        };
        let Some(draft) = self.memo_drafts.get(&id) else {
            return;
        };
        if self.favorites.save_friend_memo(&id, draft).is_err() {
            set_text(self.controls[5], "メモを保存できませんでした");
            return;
        }
        if let Some(memo) = self.memo_drafts.remove(&id) {
            self.memos.insert(id, memo);
        }
        self.refresh_friends();
        set_text(self.controls[5], "フレンドメモを保存しました");
    }

    fn add_favorite(&mut self) {
        let Some(id) =
            EntityId::parse(&favorite_query(self.controls[27])).filter(matches_favorite_category)
        else {
            return;
        };
        let folder = if self.profile.is_some() {
            favorite_query(self.controls[45])
        } else {
            String::new()
        };
        let status = match self.favorites.insert_in_folder(&id, &folder) {
            Ok(true) => "お気に入りに追加しました",
            Ok(false) => "すでにお気に入りに登録されています",
            Err(_) => "お気に入りに保存できませんでした",
        };
        self.refresh_library_tab(8);
        set_text(self.controls[5], status);
    }

    fn save_target(&mut self, kind: Kind) {
        let status = match self.session.save_current(kind, self.favorites.as_mut()) {
            Ok(SaveResult::Added) => "お気に入りに追加しました",
            Ok(SaveResult::AlreadySaved) => "すでにお気に入りに登録されています",
            Ok(SaveResult::Unconfirmed) => "対象を確認できるまで保存を保留します",
            Err(_) => "お気に入りに保存できませんでした",
        };
        set_text(self.controls[5], status);
    }
}

fn friend_columns(observation: &Observation<Presence>) -> (String, &str) {
    let (state, previous) = match observation {
        Observation::Confirmed(state) => (state, false),
        Observation::Previous(state) => (state, true),
        Observation::Unavailable => return ("取得不可".to_owned(), "—"),
    };
    let (label, world) = match state {
        Presence::Offline => ("オフライン", "—"),
        Presence::Online => ("オンライン", "—"),
        Presence::Private => ("オンライン", "非公開"),
        Presence::InWorld(world) => ("オンライン", world.as_str()),
    };
    (
        if previous {
            format!("前回: {label}")
        } else {
            label.to_owned()
        },
        world,
    )
}

use app_core::resources::Resource::{self, Desktop as D, Images as I, SteamVr as V};

const RELEASE_ORDERS: [([Resource; 3], &str, &str); 6] = [
    (
        [D, V, I],
        "desktop,steamvr,images",
        "デスクトップ → SteamVR → 画像",
    ),
    (
        [D, I, V],
        "desktop,images,steamvr",
        "デスクトップ → 画像 → SteamVR",
    ),
    (
        [V, D, I],
        "steamvr,desktop,images",
        "SteamVR → デスクトップ → 画像",
    ),
    (
        [V, I, D],
        "steamvr,images,desktop",
        "SteamVR → 画像 → デスクトップ",
    ),
    (
        [I, D, V],
        "images,desktop,steamvr",
        "画像 → デスクトップ → SteamVR",
    ),
    (
        [I, V, D],
        "images,steamvr,desktop",
        "画像 → SteamVR → デスクトップ",
    ),
];

fn matches_favorite_category(id: &EntityId) -> bool {
    match FAVORITE_CATEGORY.get() {
        102 => id.kind() == Kind::World,
        103 => id.kind() == Kind::Avatar,
        104 => id.kind() == Kind::Friend,
        _ => true,
    }
}

fn favorite_query(window: Hwnd) -> String {
    let mut buffer = [0u16; 512];
    let count = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..count as usize])
        .trim()
        .to_owned()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn set_text(window: Hwnd, text: &str) {
    unsafe { SetWindowTextW(window, wide(text).as_ptr()) };
}
