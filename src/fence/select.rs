use super::{ghost, items, layout, render, system, view};
use crate::{app::with, domain::system::Sys, i18n::T, keep, report, rules, shell, win::cursor_pos};
use std::{collections::HashSet, path::PathBuf};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::ClientToScreen,
    UI::Input::KeyboardAndMouse::{DragDetect, ReleaseCapture, SetCapture},
};

fn content(h: HWND, p: (i32, i32)) -> (i32, i32) {
    let scroll = view(h, |v| v.scroll).unwrap_or(0);
    let (x, y) = layout::geo_now(h).to_content(p);
    (x, y + scroll)
}

pub(super) fn all(h: HWND) {
    let paths = view(h, |v| v.items.iter().map(|i| i.path.clone()).collect()).unwrap_or_default();
    replace(h, paths);
}

pub(super) fn replace(h: HWND, paths: HashSet<PathBuf>) {
    view(h, |v| v.selected = paths);
    render(h);
}

pub(super) fn selection(h: HWND) -> Vec<PathBuf> {
    view(h, |v| v.items.iter().filter(|i| v.selected.contains(&i.path)).map(|i| i.path.clone()).collect()).unwrap_or_default()
}

pub(super) fn focus(h: HWND, p: &PathBuf) -> Vec<PathBuf> {
    if !view(h, |v| v.selected.contains(p)).unwrap_or(false) {
        replace(h, HashSet::from([p.clone()]));
    }
    selection(h)
}

fn drag(h: HWND, paths: &[PathBuf], at: (i32, i32)) {
    let sys: Vec<Sys> = paths.iter().filter_map(|p| Sys::of(p)).collect();
    if !sys.is_empty() {
        return system::drag(h, at, sys);
    }
    if let Some(desk) = shell::desktop() {
        paths.iter().filter_map(|p| p.file_name()).for_each(|n| rules::ignore(desk.join(n)));
    }
    let image = ghost::at(h, at);
    let pinned = keep::on() && with(|a| paths.iter().any(|p| a.cfg.is_pinned(p))) == Some(true);
    if shell::drag_out(h, paths, image, false, pinned) {
        let errors = keep::release(paths, cursor_pos());
        items::reload_all();
        report::failures(T::ErrMove, &errors);
    }
}

pub(super) fn down(h: HWND, p: (i32, i32), ctrl: bool) {
    let Some(path) = items::item_at(h, p) else {
        let c = content(h, p);
        with(|a| {
            a.view(h).map(|v| {
                v.band = Some((c, c));
                if !ctrl {
                    v.selected.clear();
                }
            })
        });
        unsafe { SetCapture(h) };
        return render(h);
    };
    if ctrl {
        view(h, |v| v.selected.insert(path.clone()) || v.selected.remove(&path));
        return render(h);
    }
    let paths = focus(h, &path);
    let mut pt = POINT { x: p.0, y: p.1 };
    let _ = unsafe { ClientToScreen(h, &mut pt) };
    if unsafe { DragDetect(h, pt) }.as_bool() {
        drag(h, &paths, p);
    } else {
        replace(h, HashSet::from([path]));
    }
}

pub(super) fn track(h: HWND, p: (i32, i32)) -> bool {
    if view(h, |v| v.band.is_none()) != Some(false) {
        return false;
    }
    let c = content(h, p);
    let w = layout::geo_now(h).grid_w();
    let shape = super::shape(h, w);
    let done = with(|a| {
        let flow = layout::flow(a, h, w, shape)?;
        let v = a.view(h)?;
        let (start, _) = v.band?;
        v.band = Some((start, c));
        let hit: HashSet<PathBuf> = flow.in_rect((start.0, start.1, c.0, c.1)).into_iter().map(|i| v.items[i].path.clone()).collect();
        v.selected = hit;
        Some(())
    });
    let active = done.flatten().is_some();
    if active {
        render(h);
    }
    active
}

pub(super) fn up(h: HWND) {
    if with(|a| a.view(h).and_then(|v| v.band.take())).flatten().is_some() {
        let _ = unsafe { ReleaseCapture() };
        render(h);
    }
}
