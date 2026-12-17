mod layouts;
pub mod timers;
pub mod updates;

use crate::{
    app::{new_fence, new_portal, rebuild, save_now, screens, with},
    i18n::T,
    keep,
    layered::glyph as g,
    prefs, report, rules, search, settings, visibility,
    win::*,
};
use windows::{
    Win32::{
        Foundation::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

const WM_TRAY: u32 = WM_APP + 1;
const WM_ASK: u32 = WM_APP + 3;
const CLASS: PCWSTR = if cfg!(debug_assertions) { w!("RedMonkeyDesktopOrbit.Tray.dev") } else { w!("RedMonkeyDesktopOrbit.Tray") };
const URL: &str = "https://github.com/Flybrow/rust-desktop-icons";

pub fn hwnd() -> Option<HWND> {
    unsafe { FindWindowW(CLASS, None) }.ok()
}

#[derive(Clone, Copy)]
pub enum Ask {
    Settings,
    Fence,
    Portal,
}

impl Ask {
    pub fn from(new: bool, portal: bool) -> Self {
        if portal {
            Ask::Portal
        } else if new {
            Ask::Fence
        } else {
            Ask::Settings
        }
    }
}

pub fn request(ask: Ask) {
    if let Some(h) = hwnd() {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(h, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let _ = PostMessageW(Some(h), WM_ASK, WPARAM(ask as usize), LPARAM(0));
        }
    }
}

pub fn launch(h: HWND, ask: Ask) {
    match ask {
        Ask::Settings => {}
        Ask::Fence => new_fence(),
        Ask::Portal => new_portal(h),
    }
}

pub fn create() -> Option<HWND> {
    register(CLASS, Some(proc));
    let h =
        unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst()), None).ok()? };
    allow(h, &[WM_ASK, WM_TRAY, crate::keep::reply()]);
    Some(h)
}

pub fn add_icon(h: HWND) {
    let shown = icon(h, NIM_ADD) || icon(h, NIM_MODIFY);
    if !shown {
        report::log("tray icon not added yet, retrying");
    }
    timers::set(timers::ICON, (!shown).then_some(2000));
}

pub fn icon(h: HWND, op: NOTIFY_ICON_MESSAGE) -> bool {
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON);
        let icon = LoadImageW(Some(inst()), PCWSTR(1 as _), IMAGE_ICON, size, size, LR_DEFAULTCOLOR | LR_SHARED)
            .map(|i| HICON(i.0))
            .unwrap_or_default();
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: h,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: icon,
            ..Default::default()
        };
        for (d, s) in nid.szTip.iter_mut().zip("桌面浮环".encode_utf16()) {
            *d = s;
        }
        Shell_NotifyIconW(op, &nid).as_bool()
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_TRAY if lp.0 as u32 == WM_RBUTTONUP => menu_at(h),
        WM_TRAY if lp.0 as u32 == WM_LBUTTONDBLCLK => crate::radial::force_open(),
        WM_ASK => crate::radial::force_open(),
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION if wp.0 != 0 => {crate::radial::close();PostQuitMessage(0);}
        WM_CLOSE => PostQuitMessage(0),
        WM_TIMER if wp.0==crate::radial::TIMER=>crate::radial::tick(),
        WM_TIMER if wp.0==timers::ICON=>add_icon(h),

        _ if with(|a|a.taskbar)==Some(m)=>{add_icon(h);crate::radial::repair();},
        _=>return DefWindowProcW(h,m,wp,lp),
    }
    LRESULT(0)
}

fn menu_at(h: HWND){
    let m=menu();
    item(m,5,"浮环设置…",false);
    separator(m);
    item(m,1,"展开桌面浮环",false);
    item(m,2,"切换隐藏",false);
    item(m,3,"暂停并恢复原桌面",false);
    separator(m);
    item(m,4,"退出并恢复原桌面",false);
    match popup(h,m,false){
        1=>crate::radial::force_open(),
        2=>crate::radial::toggle(),
        3=>crate::radial::reset_native(),
        4=>unsafe{PostQuitMessage(0)},
        5=>crate::radial::open_settings(h),
        _=>{}
    }
}