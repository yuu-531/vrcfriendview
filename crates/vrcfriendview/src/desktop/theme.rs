use super::{wide, win32::*};

const fn rgb(red: u32, green: u32, blue: u32) -> u32 {
    red | (green << 8) | (blue << 16)
}

const BASE: u32 = rgb(20, 23, 29);
const PANEL: u32 = rgb(30, 35, 43);
const BORDER: u32 = rgb(53, 61, 73);
const TEXT: u32 = rgb(242, 244, 254);
const MUTED: u32 = rgb(174, 184, 209);
const ACCENT: u32 = rgb(144, 199, 255);

pub const MARGIN: i32 = 32;
pub const PANEL_TOP: i32 = 88;
pub const CONTENT_X: i32 = 224;

pub fn font(size: i32, weight: i32) -> isize {
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Yu Gothic UI").as_ptr(),
        )
    }
}

pub fn dark_title(window: Hwnd) {
    let enabled = 1_i32;
    unsafe { DwmSetWindowAttribute(window, 20, (&raw const enabled).cast(), 4) };
}

pub fn background(window: Hwnd, dc: isize, home: bool) -> isize {
    unsafe {
        let mut bounds = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        GetClientRect(window, &mut bounds);
        SetDCBrushColor(dc, BASE);
        FillRect(dc, &bounds, GetStockObject(18));
        let (right, bottom) = if home {
            (
                (CONTENT_X + 568).min(bounds.right - MARGIN),
                PANEL_TOP + 394,
            )
        } else {
            (bounds.right - MARGIN, bounds.bottom - 78)
        };
        rounded(
            dc,
            Rect {
                left: CONTENT_X,
                top: PANEL_TOP,
                right,
                bottom,
            },
            PANEL,
            BORDER,
        );
    }
    1
}

pub fn control_colors(dc: isize, id: isize) -> isize {
    let background = if matches!(id, 30..=32) { BASE } else { PANEL };
    let foreground = if matches!(id, 31 | 32 | 34) {
        MUTED
    } else {
        TEXT
    };
    unsafe {
        SetTextColor(dc, foreground);
        SetBkColor(dc, background);
        SetDCBrushColor(dc, background);
        GetStockObject(18)
    }
}

pub fn button(item: &DrawItem, font: isize, active_tab: u32, active_category: u32) -> isize {
    let disabled = item.state & 4 != 0;
    let pressed = item.state & 1 != 0;
    let (fill, border, foreground) = match (disabled, item.id, pressed) {
        (_, 101..=104, _) if item.id == active_category => {
            (rgb(40, 64, 90), rgb(61, 97, 132), ACCENT)
        }
        (_, 101..=104, _) => (PANEL, BORDER, MUTED),
        (_, 4 | 5 | 8..=10 | 21 | 107, _)
            if (item.id == active_tab || (active_tab == 105 && item.id == 107)) =>
        {
            (rgb(40, 64, 90), rgb(61, 97, 132), ACCENT)
        }
        (_, 4 | 5 | 8..=10 | 21 | 107, _) => (BASE, BASE, MUTED),
        (true, _, _) => (PANEL, BORDER, MUTED),
        (_, 1 | 112, true) => (rgb(110, 171, 235), ACCENT, BASE),
        (_, 1 | 112, false) => (ACCENT, ACCENT, BASE),
        (_, _, true) => (BORDER, MUTED, TEXT),
        _ => (PANEL, BORDER, TEXT),
    };
    let mut filter_label = [0_u16; 32];
    let label = wide(match item.id {
        1 => "お気に入りに保存",
        4 => "ホーム",
        5 => "フレンド",
        8 => "お気に入り",
        9 => "履歴",
        10 => "設定",
        12 => "VRCXから取り込む…",
        15 => "メモを保存",
        17 => "IDで追加",
        18 => "ワールドを保存",
        20 => "バックアップ…",
        21 => "同席プレイヤー",
        24 => "設定を保存",
        26 => "一覧を再表示",
        28 => "分類から外す",
        101 => "すべて",
        102 => "ワールド",
        103 => "アバター",
        104 => "フレンド",
        106 => "プロファイルを開く",
        107 => "アカウント",
        108 => "後で",
        112 => "公式サイトでログイン",
        _ => "次のサンプルイベント  →",
    });
    unsafe {
        let text = if matches!(item.id, 7 | 19) {
            GetWindowTextW(
                item.window,
                filter_label.as_mut_ptr(),
                filter_label.len() as i32,
            );
            filter_label.as_ptr()
        } else {
            label.as_ptr()
        };
        SetDCBrushColor(
            item.dc,
            if matches!(
                item.id,
                1 | 7 | 12 | 15 | 17 | 18 | 19 | 20 | 24 | 28 | 101..=104
            ) {
                PANEL
            } else {
                BASE
            },
        );
        FillRect(item.dc, &item.rect, GetStockObject(18));
        rounded(item.dc, item.rect, fill, border);
        let mut rect = item.rect;
        let previous = SelectObject(item.dc, font);
        SetBkMode(item.dc, 1);
        SetTextColor(item.dc, foreground);
        DrawTextW(item.dc, text, -1, &mut rect, 0x25);
        SelectObject(item.dc, previous);
        if item.state & 0x10 != 0 {
            rect.left += 5;
            rect.top += 5;
            rect.right -= 5;
            rect.bottom -= 5;
            DrawFocusRect(item.dc, &rect);
        }
    }
    1
}

unsafe fn rounded(dc: isize, rect: Rect, fill: u32, border: u32) {
    unsafe {
        let previous_brush = SelectObject(dc, GetStockObject(18));
        let previous_pen = SelectObject(dc, GetStockObject(19));
        SetDCBrushColor(dc, fill);
        SetDCPenColor(dc, border);
        RoundRect(dc, rect.left, rect.top, rect.right, rect.bottom, 20, 20);
        SelectObject(dc, previous_pen);
        SelectObject(dc, previous_brush);
    }
}
