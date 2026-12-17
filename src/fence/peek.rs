use super::{BORDER, PEEK, anim, flagged, layout, read, render, update, view};
use crate::domain::side::Side;
use crate::win::{cursor_pos, scale, window_rect};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::PtInRect,
    UI::WindowsAndMessaging::{KillTimer, SetTimer},
};

pub(super) fn enter(h: HWND) {
    if view(h, |v| !std::mem::replace(&mut v.inside, true)) == Some(true) {
        anim::start(h);
        bar_hover(h);
        unsafe { SetTimer(Some(h), PEEK, 200, None) };
    }
}

fn bar_hover(h: HWND) {
    let paints = read(h, |f| (f.look.bar_hover && !f.rolled) || f.active().portal.is_some()) == Some(true);
    let private = crate::app::with(|a| a.cfg.privacy.hover_paints()) == Some(true);
    if paints || private {
        super::render(h);
    }
}

pub(super) fn keep_open(h: HWND, f: impl FnOnce()) {
    flagged(h, |v| &mut v.busy, f);
}

pub(super) fn check(h: HWND) {
    let (x, y) = cursor_pos();
    let inside = unsafe { PtInRect(&window_rect(h), POINT { x, y }) }.as_bool();
    if inside || view(h, |v| v.edit.is_some() || v.note.is_some() || v.busy) != Some(false) {
        return;
    }
    let _ = unsafe { KillTimer(Some(h), PEEK) };
    let (shown, reach) = view(h, |v| {
        (v.inside, v.hold, v.bar_tab, v.labels) = (false, false, None, None);
        (std::mem::take(&mut v.reveal), std::mem::take(&mut v.reach))
    })
    .unwrap_or_default();
    anim::start(h);
    let grown = reach > 0
        && super::fence_of(h).is_some_and(|f| {
            let r = window_rect(h);
            layout::size(h, &f) != (r.right - r.left, r.bottom - r.top)
        });
    if grown && !anim::animating(h) {
        return layout::apply(h);
    }
    bar_hover(h);
    if shown {
        render(h);
    }
}

pub(super) fn reveal(h: HWND, p: (i32, i32)) {
    if !layout::borderless(h) || view(h, |v| v.edit.is_some()) != Some(false) {
        return;
    }
    let g = layout::geo_now(h);
    let full = crate::domain::side::Geo { bar: layout::bar(h), ..g };
    let edge = full.canonical(p).1.1 < scale(h, BORDER);
    let changed = view(h, |v| {
        let next = if v.reveal { full.along_bar(p).is_some() } else { edge };
        std::mem::replace(&mut v.reveal, next) != next
    });
    if changed == Some(true) {
        render(h);
    }
}

pub(super) fn toggle(h: HWND) {
    let (top, bottom) = (window_rect(h).top, layout::side(h) == Side::Bottom);
    view(h, |v| v.hold = true);
    update(h, |f| {
        f.rolled ^= true;
        if bottom && !f.rolled {
            f.y = top;
        }
    });
    anim::start(h);
}
