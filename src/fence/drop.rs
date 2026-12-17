use super::{arrange, fence_of, items, reload_all, tabs};
use crate::{
    domain::{Tab, system::Sys},
    i18n::T,
    keep, report, shell, store,
};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::HWND;

fn within(p: &Path, dir: &Path) -> bool {
    p.parent().is_some_and(|q| shell::same_path(q, dir))
}

pub(super) fn target_tab(h: HWND, pt: (i32, i32)) -> Option<Tab> {
    let f = fence_of(h)?;
    Some(super::browse::tab(h, tabs::at(h, pt).and_then(|i| f.tabs.get(i)).unwrap_or(f.active()).clone()))
}

pub(super) fn files(h: HWND, paths: Vec<PathBuf>, pt: (i32, i32)) {
    if items::item_at(h, pt).is_some_and(|p| Sys::of(&p) == Some(Sys::RecycleBin)) {
        if shell::delete(h, &paths, false) {
            crate::undo::forget();
            reload_all();
        }
        return;
    }
    let header = tabs::at(h, pt);
    let Some(tab) = target_tab(h, pt) else { return };
    let dir = store::tab_dir(&tab);
    if header.is_none() && !paths.is_empty() && paths.iter().all(|p| within(p, &dir) || tab.pinned(p)) {
        if super::browse::current(h).is_some() {
            return;
        }
        return arrange::move_within(h, &paths, items::item_at(h, pt));
    }
    let Some(fence) = fence_of(h).map(|f| f.id) else { return };
    put(h, fence, &tab, paths, false);
}

pub(super) fn put(h: HWND, fence: u64, tab: &Tab, paths: Vec<PathBuf>, force: bool) {
    if tab.note.is_some() {
        return;
    }
    let dir = store::tab_dir(tab);
    if keep::on() && tab.portal.is_none() {
        let (desk, mut errors) = (shell::desktop(), vec![]);
        let mut to_desk = |p: PathBuf| match &desk {
            Some(d) if force && shell::on_desktop(&p).is_none() && !store::in_fences(&p) => {
                store::move_into(&p, d).map_err(|e| errors.push(format!("{} ({e})", store::name(&p)))).ok()
            }
            _ => Some(p),
        };
        let moving: Vec<PathBuf> = paths.into_iter().filter(|p| !tab.pinned(p)).filter_map(&mut to_desk).collect();
        errors.extend(keep::place(&moving, fence, tab.id));
        reload_all();
        return report::failures(T::ErrMove, &errors);
    }
    let mut errors = vec![];
    for p in paths.iter().filter(|p| !within(p, &dir)) {
        let desk = shell::on_desktop(p);
        let (own, public) = ((force && desk.is_none()) || desk == Some(0) || store::in_fences(p), desk == Some(1));
        let result = if own {
            store::move_into(p, &dir).map(|_| ()).map_err(|e| e.to_string())
        } else if public {
            match store::move_into(p, &dir) {
                Err(_) if shell::transfer(h, std::slice::from_ref(p), &dir, true) => {
                    crate::undo::forget();
                    Ok(())
                }
                Err(e) => Err(e.to_string()),
                Ok(_) => Ok(()),
            }
        } else {
            shell::link_into(p, &dir).map(|_| ()).map_err(|e| e.to_string())
        };
        if let Err(e) = result {
            errors.push(format!("{} ({e})", store::name(p)));
        }
    }
    reload_all();
    report::failures(T::ErrMove, &errors);
}
