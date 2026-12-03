#![allow(non_snake_case)]

use std::ffi::c_void;

pub type Hwnd = isize;

#[repr(C)]
pub struct WindowClass {
    pub style: u32,
    pub procedure: extern "system" fn(Hwnd, u32, usize, isize) -> isize,
    pub class_extra: i32,
    pub window_extra: i32,
    pub instance: isize,
    pub icon: isize,
    pub cursor: isize,
    pub background: isize,
    pub menu_name: *const u16,
    pub class_name: *const u16,
}

#[derive(Default)]
#[repr(C)]
pub struct Message {
    window: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    x: i32,
    y: i32,
    private: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassW(class: *const WindowClass) -> u16;
    pub fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        id: isize,
        instance: isize,
        param: *mut c_void,
    ) -> Hwnd;
    pub fn LoadCursorW(instance: isize, cursor: *const u16) -> isize;
    pub fn ShowWindow(window: Hwnd, command: i32) -> i32;
    pub fn GetMessageW(message: *mut Message, window: Hwnd, min: u32, max: u32) -> i32;
    pub fn IsDialogMessageW(window: Hwnd, message: *mut Message) -> i32;
    pub fn TranslateMessage(message: *const Message) -> i32;
    pub fn DispatchMessageW(message: *const Message) -> isize;
    pub fn DefWindowProcW(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize;
    pub fn PostQuitMessage(code: i32);
    pub fn SendMessageW(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize;
    pub fn SetWindowTextW(window: Hwnd, text: *const u16) -> i32;
    pub fn EnableWindow(window: Hwnd, enable: i32) -> i32;
    pub fn MoveWindow(window: Hwnd, x: i32, y: i32, width: i32, height: i32, repaint: i32) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> isize;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn GetStockObject(index: i32) -> isize;
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct DrawItem {
    pub kind: u32,
    pub id: u32,
    pub item: u32,
    pub action: u32,
    pub state: u32,
    pub window: Hwnd,
    pub dc: isize,
    pub rect: Rect,
    pub data: usize,
}

#[repr(C)]
pub struct MinMaxInfo {
    pub reserved: [i32; 2],
    pub max_size: [i32; 2],
    pub max_position: [i32; 2],
    pub min_track: [i32; 2],
    pub max_track: [i32; 2],
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn GetClientRect(window: Hwnd, rect: *mut Rect) -> i32;
    pub fn FillRect(dc: isize, rect: *const Rect, brush: isize) -> i32;
    pub fn DrawTextW(dc: isize, text: *const u16, count: i32, rect: *mut Rect, format: u32) -> i32;
    pub fn DrawFocusRect(dc: isize, rect: *const Rect) -> i32;
    pub fn RedrawWindow(window: Hwnd, rect: *const Rect, region: isize, flags: u32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn SetDCBrushColor(dc: isize, color: u32) -> u32;
    pub fn SetDCPenColor(dc: isize, color: u32) -> u32;
    pub fn SetTextColor(dc: isize, color: u32) -> u32;
    pub fn SetBkMode(dc: isize, mode: i32) -> i32;
    pub fn SetBkColor(dc: isize, color: u32) -> u32;
    pub fn SelectObject(dc: isize, object: isize) -> isize;
    pub fn RoundRect(
        dc: isize,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> i32;
    pub fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        output: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> isize;
    pub fn DeleteObject(object: isize) -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    pub fn DwmSetWindowAttribute(
        window: Hwnd,
        attribute: u32,
        data: *const c_void,
        size: u32,
    ) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn GetDlgCtrlID(window: Hwnd) -> i32;
}

impl Message {
    pub fn tab_shortcut(&self) -> Option<u32> {
        if self.message != 0x100 || unsafe { GetKeyState(0x11) } >= 0 {
            return None;
        }
        match self.wparam {
            0x31 => Some(4),
            0x32 => Some(5),
            0x33 => Some(8),
            0x34 => Some(9),
            0x35 => Some(10),
            0x36 => Some(21),
            _ => None,
        }
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetKeyState(key: i32) -> i16;
    pub fn SetFocus(window: Hwnd) -> Hwnd;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn GetWindowTextW(window: Hwnd, text: *mut u16, count: i32) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn SetTimer(window: Hwnd, id: usize, milliseconds: u32, callback: *const c_void) -> usize;
}

#[repr(C)]
#[derive(Default)]
pub struct OpenFileName {
    pub size: u32,
    pub owner: Hwnd,
    pub(super) instance: isize,
    pub filter: *const u16,
    pub(super) custom_filter: *mut u16,
    pub(super) custom_capacity: u32,
    pub filter_index: u32,
    pub file: *mut u16,
    pub file_capacity: u32,
    pub(super) file_title: *mut u16,
    pub(super) file_title_capacity: u32,
    pub(super) initial_directory: *const u16,
    pub title: *const u16,
    pub flags: u32,
    pub(super) file_offset: u16,
    pub(super) extension_offset: u16,
    pub default_extension: *const u16,
    pub(super) custom_data: isize,
    pub(super) hook: isize,
    pub(super) template_name: *const u16,
    pub(super) reserved: *mut c_void,
    pub(super) reserved_flags: u32,
    pub(super) extended_flags: u32,
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    pub fn GetOpenFileNameW(dialog: *mut OpenFileName) -> i32;
    pub fn GetSaveFileNameW(dialog: *mut OpenFileName) -> i32;
    pub fn CommDlgExtendedError() -> u32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn MessageBoxW(window: Hwnd, message: *const u16, title: *const u16, flags: u32) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn GetWindowTextLengthW(window: Hwnd) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn KillTimer(window: Hwnd, id: usize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetConsoleProcessList(processes: *mut u32, count: u32) -> u32;
    pub fn GetConsoleWindow() -> Hwnd;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn LoadIconW(instance: isize, icon: *const u16) -> isize;
}

#[link(name = "shell32")]
unsafe extern "system" {
    pub fn ShellExecuteW(
        window: Hwnd,
        operation: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
    ) -> isize;
}
