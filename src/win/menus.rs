use super::*;

pub fn menu() -> HMENU {
    unsafe { CreatePopupMenu().unwrap_or_default() }
}

pub fn literal(text: &str) -> String {
    text.replace('&', "&&")
}

pub fn item(m: HMENU, id: usize, text: &str, checked: bool) {
    let label = if checked { format!("{}\t\u{2713}", literal(text)) } else { literal(text) };
    unsafe { AppendMenuW(m, MF_STRING, id, PCWSTR(wide(&label).as_ptr())).ok() };
}

pub fn icon(m: HMENU, item: u32, by_position: bool, bmp: HBITMAP) {
    let info = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_BITMAP, hbmpItem: bmp, ..Default::default() };
    unsafe { SetMenuItemInfoW(m, item, by_position, &info).ok() };
}

pub fn submenu(m: HMENU, text: &str, child: HMENU) {
    unsafe { AppendMenuW(m, MF_POPUP, child.0 as usize, PCWSTR(wide(&literal(text)).as_ptr())).ok() };
}

pub fn separator(m: HMENU) {
    unsafe { AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null()).ok() };
}

pub fn popup(h: HWND, m: HMENU, rtl: bool) -> usize {
    unsafe {
        let (x, y) = cursor_pos();
        let _ = SetForegroundWindow(h);
        let align = if rtl { TPM_LAYOUTRTL | TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
        let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | align, x, y, None, h, None);
        let _ = DestroyMenu(m);
        let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0));
        r.0 as usize
    }
}
