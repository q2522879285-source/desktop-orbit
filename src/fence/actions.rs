use super::{fence_of, update, view};
use crate::domain::{Look, inherit::Field};
use crate::{i18n::T, keep, report, rules, shell, store, win::*};
use std::path::Path;
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub fn evacuate(dir: &Path) -> Vec<String> {
    let Some(desk) = shell::desktop() else { return vec![String::from("Desktop")] };
    let (moved, errors) = store::evacuate(dir, &desk);
    moved.into_iter().for_each(rules::ignore);
    errors
}

fn recolor(h: HWND, field: Field, start: impl Fn(&Look) -> u32, put: impl FnOnce(&mut Look, u32)) {
    if let Some(c) = fence_of(h).and_then(|f| choose_color(h, start(&f.look))) {
        update(h, |f| f.set(field, |l| put(l, c)));
    }
}

pub(super) fn color(h: HWND) {
    recolor(h, Field::Color, |l| l.color, |l, c| l.color = c);
}

pub(super) fn tint(h: HWND) {
    recolor(h, Field::Tint, |l| l.tint.unwrap_or(0xFF_FFFF), |l, c| l.tint = Some(c));
}

pub(super) fn bar_color(h: HWND) {
    recolor(h, Field::BarColor, |l| l.bar(), |l, c| l.bar_color = Some(c));
}

pub(super) fn label_color(h: HWND) {
    recolor(h, Field::LabelColor, |l| l.label_color.unwrap_or(0xFF_FFFF), |l, c| l.label_color = Some(c));
}

pub(super) fn reset_look(h: HWND) {
    let Some(id) = super::read(h, |f| f.id) else { return };
    crate::app::edit(|a| a.cfg.reset_look(Some(id)));
    super::restyle(h);
    super::reload(h);
}

fn ask(f: &crate::domain::Fence) -> Option<T> {
    match f.tabs.iter().all(|t| t.note.is_some()) {
        true => f.tabs.iter().any(|t| t.note.as_ref().is_some_and(|n| !n.is_empty())).then_some(T::ConfirmDeleteNote),
        false => Some(T::ConfirmDelete),
    }
}

pub(super) fn empty(h: HWND, tabs: &[crate::domain::Tab]) -> bool {
    view(h, |v| v.watches.clear());
    let errors: Vec<String> = tabs.iter().filter(|t| t.files()).flat_map(|t| evacuate(&store::tab_dir(t))).collect();
    if !errors.is_empty() {
        report::failures(T::ErrDelete, &errors);
        super::bind(h);
    }
    errors.is_empty()
}

pub(super) fn delete(h: HWND) {
    let Some((id, ask)) = super::read(h, |f| (f.id, ask(f))) else { return };
    if ask.is_some_and(|q| !crate::report::confirm(h, q)) {
        return;
    }
    let Some((h, f)) = super::window(id).and_then(|h| Some((h, fence_of(h)?))) else { return };
    if !empty(h, &f.tabs) {
        return;
    }
    crate::app::edit(|a| {
        a.views.retain(|v| v.hwnd != h);
        a.cfg.remove_fence(f.id);
    });
    keep::soon();
    super::system::released(&f.tabs);
    unsafe { DestroyWindow(h).ok() };
}
