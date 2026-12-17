pub mod age;
mod games;

use crate::{
    app::with, domain::Config, domain::kind::ignored, domain::pins::key, fence, i18n::T, keep, report, shell, shell::hide::Desk, store,
    tray, win::buttons_down,
};
use std::{
    collections::HashSet,
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Duration,
};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::WM_APP};

pub const WM_DESK: u32 = WM_APP + 20;
pub const TIMER: usize = tray::timers::RULES;
const OWN_SHORTCUT: &str = "Rust Desktop Icons.lnk";
const SETTLE: Duration = Duration::from_secs(10);
const RETRY_MS: u32 = 3000;

fn settled(p: &Path) -> bool {
    let Ok(m) = fs::metadata(p) else { return false };
    [m.modified(), m.created()].into_iter().flatten().filter_map(|t| t.elapsed().ok()).all(|age| age >= SETTLE)
}

fn entries(desks: &[PathBuf]) -> Option<HashSet<PathBuf>> {
    shell::listed(desks).map_err(|e| report::log(&format!("auto-sort: {e}"))).ok().map(HashSet::from_iter)
}

fn movable(p: &Path) -> bool {
    let hidden = fs::metadata(p).is_ok_and(|m| m.file_attributes() & 0x6 != 0);
    !ignored(&store::name(p), hidden, OWN_SHORTCUT)
}

fn put(cfg: &Config, p: &Path, (f, t): (u64, u64), keep: bool) -> Result<bool, (String, bool)> {
    if keep {
        return keep::place(std::slice::from_ref(&p.to_path_buf()), f, t).into_iter().next().map_or(Ok(true), |e| Err((e, false)));
    }
    let Some(tab) = cfg.tab(f, t) else { return Ok(false) };
    store::move_into(p, &store::tab_dir(tab)).map(|_| true).map_err(|e| (format!("{} ({e})", store::name(p)), store::busy(&e)))
}

pub fn watch(tray: HWND) {
    age::start();
    bind(tray);
}

pub fn bind(tray: HWND) {
    let desks = shell::desktops();
    let Some(desk) = desks.first() else { return report::log("auto-sort: no desktop folder") };
    let (seen, w) = (entries(&desks), desks.iter().filter_map(|d| shell::Watch::new(tray, d, WM_DESK)).collect::<Vec<_>>());
    if w.is_empty() && with(|a| a.cfg.auto_sort) == Some(true) {
        report::cannot_start(T::AutoSort, &desk.display().to_string());
    }
    with(|a| {
        a.seen = seen.or(a.seen.take());
        a.desk = w;
    });
}

pub fn changed() {
    tray::timers::set(TIMER, Some(2000));
}

pub fn ignore(p: PathBuf) {
    with(|a| a.seen.as_mut().map(|s| s.insert(p)));
}

pub fn uncover(paths: &[PathBuf]) -> bool {
    if paths.is_empty() || !keep::live() {
        return true;
    }
    if buttons_down() {
        return false;
    }
    if let Some(d) = Desk::open() {
        d.uncover(paths, &fence::footprints());
    }
    true
}

pub fn run(tray: bool, all: bool) {
    crate::undo::step(|| sort(tray, all));
}

fn sort(tray: bool, all: bool) {
    if tray {
        tray::timers::set(TIMER, None);
    }
    keep::reconcile();
    let (desks, user) = (shell::desktops(), shell::desktop());
    let Some((cfg, seen)) = with(|a| (a.cfg.clone(), a.seen.clone())) else { return };
    let (mut moved, mut errors, mut pending) = (0, vec![], HashSet::new());
    let (pinned, keep) = (cfg.pin_keys(), cfg.keep_on_desktop && keep::live());
    let Some(listed) = entries(&desks) else { return };
    let reach = |p: &Path| keep || p.parent() == user.as_deref();
    let loose: Vec<PathBuf> = listed.into_iter().filter(|p| reach(p) && movable(p) && !pinned.contains(&key(p))).collect();
    let fresh: Vec<PathBuf> = seen.map_or(vec![], |seen| loose.iter().filter(|p| !seen.contains(*p)).cloned().collect());
    if all || cfg.auto_sort {
        let (known, renaming) = (games::Known::new(), !all && shell::hide::renaming());
        for p in if all { loose } else { fresh.clone() } {
            if !all && (renaming || !settled(&p)) {
                pending.insert(p);
                continue;
            }
            let kinds = games::kinds(&p, &known);
            match cfg.target_for(&store::name(&p), &kinds).map(|ft| put(&cfg, &p, ft, keep)) {
                Some(Ok(true)) => moved += 1,
                Some(Err((_, true))) if !all => _ = pending.insert(p),
                Some(Err((e, _))) => errors.push(e),
                Some(Ok(false)) => {}
                None => games::wait(&p, &kinds),
            }
        }
    }
    let left: Vec<PathBuf> = fresh.into_iter().filter(|p| p.exists() && with(|a| a.cfg.is_pinned(p)) == Some(false)).collect();
    if !uncover(&left) {
        pending.extend(left);
    }
    if let Some(now) = entries(&desks) {
        with(|a| a.seen = Some(now.into_iter().filter(|p| !pending.contains(p)).collect()));
    }
    if tray && !pending.is_empty() {
        tray::timers::set(TIMER, Some(RETRY_MS));
    }
    if moved > 0 {
        fence::reload_all();
    }
    report::failures(T::ErrMove, &errors);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::{File, FileTimes},
        os::windows::fs::{FileTimesExt, OpenOptionsExt},
        time::SystemTime,
    };

    #[test]
    fn files_wait_until_written_and_hidden_ones_stay() {
        let d = std::env::temp_dir().join(format!("rdi-rules-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let (new, old, copied) = (d.join("new.txt"), d.join("old.txt"), d.join("copied.txt"));
        for p in [&new, &old, &copied] {
            fs::write(p, "x").unwrap();
        }
        let past = SystemTime::now() - Duration::from_secs(60);
        let open = |p: &Path| File::options().write(true).custom_flags(0x0200_0000).open(p).unwrap();
        open(&old).set_times(FileTimes::new().set_modified(past).set_created(past)).unwrap();
        open(&copied).set_times(FileTimes::new().set_modified(past)).unwrap();
        assert!(!settled(&new) && settled(&old) && !settled(&copied) && !settled(&d.join("missing")));
        let hidden = d.join("hidden.txt");
        fs::write(&hidden, "h").unwrap();
        std::process::Command::new("attrib").arg("+h").arg(&hidden).status().unwrap();
        assert!(movable(&old) && !movable(&hidden) && !movable(&d.join("a.crdownload")) && !movable(&d.join(OWN_SHORTCUT)));
        fs::remove_dir_all(d).unwrap();
    }
}
