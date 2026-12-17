use super::{View, with};
use crate::{domain::Fence, fence, i18n::T, report, shell, store, win::*};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::*,
};

pub fn recover() {
    let dirs = store::filled_dirs();
    let w = work_area_at((0, 0));
    let at = (w.left + sys_scale(40), w.top + sys_scale(40));
    let found = with(|a| {
        let title = a.t(T::Recovered).to_string();
        a.cfg.recover(&dirs, &title, at).inspect(|_| a.save())
    });
    if let Some(Some(id)) = found {
        report::log(&format!("orphan fence folders recovered into fence {id}"));
        super::check_save();
    }
}

pub fn register_verb() {
    if let Some((fence, portal)) = with(|a| (a.t(T::DesktopVerb), a.t(T::DesktopPortalVerb))).filter(|_| !cfg!(debug_assertions)) {
        shell::set_desktop_verbs(fence, portal);
    }
}

pub fn new_fence() {
    create(None, false);
}

pub fn new_note() {
    create(None, true);
}

pub fn new_portal(owner: HWND) {
    if let Some(dir) = shell::pick::folder(owner) {
        create(Some(dir), false);
    }
}

fn create(portal: Option<std::path::PathBuf>, note: bool) {
    crate::visibility::end_peek();
    crate::visibility::reveal();
    let (px, py) = cursor_pos();
    let (s, w) = (sys_scale, work_area_at((px, py)));
    let (fw, fh) = (s(360), s(240));
    let x = (px - fw / 2).clamp(w.left, (w.right - fw).max(w.left));
    let y = (py - fh / 2).clamp(w.top, (w.bottom - fh).max(w.top));
    let Some(f) = super::edit(|a| {
        let name = a.t(if note { T::Note } else { T::Fence }).to_string();
        let title = portal.as_ref().and_then(|p| p.file_name()).map_or(name, |n| n.to_string_lossy().into_owned());
        let mut f = Fence::new(a.cfg.next_id(), &title, (x, y, fw, fh), a.cfg.look.clone());
        f.tabs[0].portal = portal.clone();
        if note {
            f.tabs[0] = crate::domain::Tab::note(f.tabs[0].id, &title);
        }
        a.cfg.fences.push(f.clone());
        f
    }) else {
        return;
    };
    report::failures(T::ErrSave, &open(&f));
    if note {
        fence::edit_note(f.id);
    }
}

pub fn duplicate(id: u64) {
    let Some(f) = super::edit(|a| {
        let src = a.cfg.fence(id)?;
        let r = work_area(&RECT { left: src.x, top: src.y, right: src.x + src.w, bottom: src.y + src.h });
        a.cfg.duplicate(id, [r.left, r.top, r.right - r.left, r.bottom - r.top], sys_scale(16))
    })
    .flatten() else {
        return;
    };
    let errors = open(&f);
    crate::visibility::desks::sync();
    report::failures(T::ErrSave, &errors);
}

fn open(f: &Fence) -> Vec<String> {
    let dirs: Vec<_> = f.tabs.iter().filter(|t| t.files()).map(store::tab_dir).collect();
    let errors = store::ensure(&dirs);
    let Some(h) = fence::create(f) else {
        report::alert(T::ErrFenceWindow, &f.active().title);
        return errors;
    };
    with(|a| a.views.push(View::new(h, f)));
    fence::bind(h);
    errors
}

pub fn rebuild() {
    crate::visibility::end_peek();
    crate::visibility::reveal();
    crate::fence::save_notes();
    let Some((old, fences)) = with(|a| (std::mem::take(&mut a.views), a.cfg.fences.clone())) else {
        return;
    };
    for v in old {
        unsafe { DestroyWindow(v.hwnd).ok() };
    }
    let errors: Vec<String> = fences.iter().flat_map(open).collect();
    crate::fence::bind_owner();
    crate::visibility::desks::sync();
    report::failures(T::ErrSave, &errors);
}
