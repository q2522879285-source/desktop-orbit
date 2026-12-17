use super::{edit, fence_of, native, peek, reload, reload_all, select};
use crate::{
    keep,
    shell::{self, clip},
    store,
    win::{cursor_pos, key_down},
};
use windows::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

fn copy(sel: &[std::path::PathBuf], cut: bool) {
    if !clip::set(sel, cut) {
        crate::report::alert(crate::i18n::T::ErrClipboard, "");
    }
}

fn paste(h: HWND) {
    let (Some((files, cut)), Some(f)) = (clip::get(), fence_of(h)) else { return };
    let t = &super::browse::tab(h, f.active().clone());
    if t.note.is_some() {
        return;
    }
    let done = if keep::on() && t.portal.is_none() {
        keep::paste(h, &files, cut, f.id, t.id)
    } else {
        shell::transfer(h, &files, &store::tab_dir(t), cut)
    };
    if done {
        crate::undo::forget();
        reload_all();
    }
}

pub(super) fn handle(h: HWND, vk: u16) -> bool {
    let (ctrl, shift, k) = (key_down(VK_CONTROL), key_down(VK_SHIFT), VIRTUAL_KEY(vk));
    let sel: Vec<_> = select::selection(h).into_iter().filter(|p| crate::domain::system::Sys::of(p).is_none()).collect();
    match k {
        VK_DELETE if super::filter::active(h) => {}
        VK_DELETE if !sel.is_empty() => {
            if shell::delete(h, &sel, shift) {
                crate::undo::forget();
                reload(h);
            }
        }
        VK_F2 | VK_RETURN if super::note::active(h) => super::note::begin(h),
        VK_F2 => sel.first().iter().for_each(|p| edit::item(h, p)),
        VK_RETURN if sel.is_empty() && super::filter::first(h).is_some() => {
            super::filter::first(h).iter().for_each(|p| super::browse::open(h, p, ctrl))
        }
        VK_RETURN if sel.len() == 1 => super::browse::open(h, &sel[0], ctrl),
        VK_RETURN => sel.iter().for_each(|p| shell::open(p)),
        VK_BACK if super::filter::back(h) || super::browse::back(h) => {}
        VK_F5 => reload(h),
        VK_TAB if ctrl => super::nav::tab(h, shift),
        _ if super::nav::key(h, k, shift) => {}
        VK_ESCAPE if super::filter::escape(h) => {}
        VK_ESCAPE => select::replace(h, Default::default()),
        VK_A if ctrl => select::all(h),
        VK_F if ctrl && !super::note::active(h) => super::filter::toggle(h),
        VK_C if ctrl && !sel.is_empty() => copy(&sel, false),
        VK_X if ctrl && !sel.is_empty() => copy(&sel, true),
        VK_V if ctrl => paste(h),
        VK_APPS | VK_F10 if (k == VK_APPS || shift) && !sel.is_empty() => {
            peek::keep_open(h, || native::show(h, &sel, cursor_pos()));
        }
        _ => return false,
    }
    true
}
