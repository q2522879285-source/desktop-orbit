use crate::{
    app::with,
    i18n::T,
    store,
    win::{msgbox, stamp},
};
use std::{fs::OpenOptions, io::Write};
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_YESNO},
};

pub fn rotated(file: &str) -> std::path::PathBuf {
    let dir = store::root();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(file);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1 << 20) {
        let _ = std::fs::rename(&path, dir.join(format!("{file}.old")));
    }
    path
}

fn append(file: &str, msg: &str) {
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(rotated(file)) {
        let _ = writeln!(f, "[{}] v{} {msg}", stamp(true), env!("CARGO_PKG_VERSION"));
    }
}

pub fn log(msg: &str) {
    append("errors.log", msg);
}

pub fn confirm(h: HWND, q: T) -> bool {
    with(|a| (a.t(q), a.rtl())).is_some_and(|(q, rtl)| msgbox(Some(h), q, MB_YESNO | MB_ICONQUESTION, rtl) == IDYES)
}

fn message(k: T, detail: &str) -> (String, bool) {
    with(|a| (a.t(k).replace("{}", detail), a.rtl())).unwrap_or_else(|| (detail.to_string(), false))
}

pub fn alert(k: T, detail: &str) {
    let (text, rtl) = message(k, detail);
    shout(&text, rtl);
}

pub fn cannot_start(name: T, err: &str) {
    let (text, rtl) = with(|a| (a.t(T::CannotStart).replacen("{}", a.t(name), 1).replacen("{}", err, 1), a.rtl())).unwrap_or_default();
    shout(&text, rtl);
}

fn shout(text: &str, rtl: bool) {
    log(text);
    crate::visibility::end_peek();
    msgbox(None, text, MB_OK | MB_ICONWARNING, rtl);
}

pub fn tell(k: T, detail: &str) {
    let (text, rtl) = message(k, detail);
    msgbox(None, &text, MB_OK | MB_ICONINFORMATION, rtl);
}

pub fn failures(k: T, errors: &[String]) {
    if !errors.is_empty() {
        let mut shown: Vec<String> = errors.iter().take(10).cloned().collect();
        if errors.len() > 10 {
            shown.push(format!("+{}", errors.len() - 10));
        }
        alert(k, &shown.join("\n"));
    }
}

pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        append("crash.log", &format!("{info}\n{bt}"));
        crate::visibility::rescue();
    }));
}
