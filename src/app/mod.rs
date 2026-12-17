pub mod desk_icons;
mod fences;
mod instance;
mod res;
pub use res::{installed_fonts, make as res_font, note_font};
pub mod screens;
pub mod theme;
mod view;

use crate::{
    domain::{Config, Fence},
    fence,
    i18n::{self, T},
    report, rules, settings, shell, store, tray,
    win::*,
};
pub use fences::{duplicate, new_fence, new_note, new_portal, rebuild, recover, register_verb};
use std::{cell::RefCell, collections::HashSet, path::PathBuf};
pub use view::{Filter, Item, Note, Rename, View};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::{HBITMAP, HFONT},
        System::Ole::OleInitialize,
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

pub struct App {
    pub cfg: Config,
    pub views: Vec<View>,
    fonts: Vec<((u16, i32, u32, u32), HFONT)>,
    glyphs: Vec<(char, HBITMAP)>,
    pub taskbar: u32,
    pub seen: Option<HashSet<PathBuf>>,
    pub desk: Vec<shell::Watch>,
    pub panel: Option<settings::Panel>,
    pub dialog: Option<crate::dialog::Dialog>,
    pub sys_drag: Vec<crate::domain::system::Sys>,
    save_error: Option<String>,
    save_reported: bool,
}

impl App {
    pub fn new(cfg: Config, taskbar: u32) -> App {
        App {
            cfg,
            views: vec![],
            fonts: vec![],
            glyphs: vec![],
            taskbar,
            seen: None,
            desk: vec![],
            panel: None,
            dialog: None,
            sys_drag: vec![],
            save_error: None,
            save_reported: false,
        }
    }

    pub fn lang(&self) -> usize {
        i18n::resolve(self.cfg.lang.as_deref(), shell::locale())
    }

    pub fn t(&self, k: T) -> &'static str {
        i18n::get(self.lang(), k)
    }

    pub fn rtl(&self) -> bool {
        i18n::rtl(self.lang())
    }

    pub fn view(&mut self, h: HWND) -> Option<&mut View> {
        self.views.iter_mut().find(|v| v.hwnd == h)
    }

    pub fn fence(&mut self, id: u64) -> Option<&mut Fence> {
        self.cfg.fence_mut(id)
    }

    pub fn fence_of(&mut self, h: HWND) -> Option<&mut Fence> {
        let id = self.view(h)?.id;
        self.fence(id)
    }

    pub fn save(&mut self) {
        match store::save(&self.cfg) {
            Err(e) => {
                report::log(&format!("save failed: {e}"));
                self.save_error.get_or_insert(e.to_string());
            }
            Ok(()) => self.save_reported = false,
        }
    }
}

pub fn save_now() {
    fence::save_notes();
    with(|a| a.save());
    check_save();
}

pub fn check_save() {
    if let Some(e) = with(|a| a.save_error.take().filter(|_| !std::mem::replace(&mut a.save_reported, true))).flatten() {
        report::alert(T::ErrSave, &e);
    }
}

pub fn edit<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    let out = with(|a| {
        let out = f(a);
        a.save();
        out
    });
    check_save();
    out
}

pub fn change(f: impl FnOnce(&mut Config)) {
    edit(|a| f(&mut a.cfg));
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

pub fn text(k: crate::i18n::T) -> String {
    with(|a| a.t(k).to_string()).unwrap_or_default()
}

pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn run() {
    let args:Vec<String>=std::env::args().collect();
    if args.get(1).is_some_and(|x|x=="--restore-native-after") {
        if let Some(pid)=args.get(2).and_then(|x|x.parse().ok()){crate::radial::watchdog(pid);} return
    }
    let test=args.iter().any(|x|x=="--visual-check");
    unsafe {
        let _=SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Some(_mutex)=instance::claim(false) else {
            tray::request(tray::Ask::Settings);
            return
        };
        report::install_panic_hook();
        if OleInitialize(None).is_err(){return}
        let taskbar=RegisterWindowMessageW(w!("TaskbarCreated"));
        let cfg=Config { dblclick_hide:false, auto_update:false, autostart:false,auto_sort:false,..Config::default() };
        APP.with(|a|*a.borrow_mut()=Some(App::new(cfg,taskbar)));
        let Some(t)=tray::create() else{return};
        if !crate::radial::create(test){return}
        tray::add_icon(t);

        tray::timers::set(crate::radial::TIMER,Some(64));
        if test {crate::radial::smoke();PostQuitMessage(0);}
        let mut msg=MSG::default();
        while GetMessageW(&mut msg,None,0,0).as_bool(){
            if !crate::orbit_settings::filter(&msg){let _=TranslateMessage(&msg);DispatchMessageW(&msg);}
        }
        crate::visibility::shutdown();
        crate::radial::close();
        let _=tray::icon(t,NIM_DELETE);
        APP.with(|a|a.borrow_mut().take());
    }
}