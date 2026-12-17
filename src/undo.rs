use crate::{
    app::with,
    backup,
    domain::{
        Config,
        history::{History, Op},
    },
    i18n::T,
    report, store,
};
use std::{
    cell::RefCell,
    fs, io,
    path::{Path, PathBuf},
};

thread_local! {
    static HISTORY: RefCell<History> = RefCell::new(History::default());
}

fn now() -> Option<Config> {
    with(|a| a.cfg.clone())
}

pub fn step<R>(f: impl FnOnce() -> R) -> R {
    let open = HISTORY.with(|h| h.borrow_mut().begin(now));
    let out = f();
    if open && HISTORY.with(|h| h.borrow_mut().end(now)) {
        for (before, tab) in crate::fence::note_edits() {
            HISTORY.with(|h| h.borrow_mut().under_last(before, tab));
        }
    }
    out
}

pub fn snapshot() -> Option<Config> {
    now()
}

pub fn note_since(before: Config, tab: u64) {
    match HISTORY.with(|h| h.borrow().open()) {
        true => HISTORY.with(|h| h.borrow_mut().under_open(before, tab)),
        false => since(before),
    }
}

pub fn since(before: Config) {
    if HISTORY.with(|h| h.borrow_mut().begin(|| Some(before))) {
        HISTORY.with(|h| h.borrow_mut().end(now));
    }
}

pub fn forget() {
    let now = now();
    HISTORY.with(|h| h.borrow_mut().clear(now.as_ref()));
}

fn note(op: Op) {
    let _ = HISTORY.try_with(|h| h.try_borrow_mut().map(|mut h| h.note(op)));
}

pub fn moved(from: &Path, to: &Path) {
    note(Op::Moved(from.to_path_buf(), to.to_path_buf()));
}

pub fn created(p: &Path) {
    note(Op::Created(p.to_path_buf()));
}

pub fn shortcut(vk: u16) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_Z};
    vk == VK_Z.0 && crate::win::key_down(VK_CONTROL)
}

pub fn available() -> bool {
    HISTORY.with(|h| h.borrow().any())
}

fn back(from: &Path, to: &Path) -> io::Result<PathBuf> {
    let (dir, name) = (from.parent().ok_or(io::ErrorKind::InvalidInput)?, from.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    store::move_named(to, dir, name)
}

fn revert(ops: &[Op]) -> Vec<String> {
    let mut errors = vec![];
    for op in ops.iter().rev() {
        match op {
            Op::Moved(from, to) if to.exists() => match back(from, to) {
                Ok(p) => crate::rules::ignore(p),
                Err(e) => errors.push(format!("{} ({e})", store::name(to))),
            },
            Op::Created(p) if p.exists() => {
                if let Err(e) = fs::remove_file(p) {
                    errors.push(format!("{} ({e})", store::name(p)));
                }
            }
            _ => {}
        }
    }
    errors
}

pub fn undo() {
    let Some(step) = HISTORY.with(|h| h.borrow_mut().pop()) else { return };
    let errors = revert(&step.ops);
    backup::adopt(|c| c.rewind(step.before));
    if let Some(after) = now() {
        HISTORY.with(|h| h.borrow_mut().rebase(&after));
    }
    crate::fence::reload_all();
    report::failures(T::ErrMove, &errors);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rdi-undo-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn moved(from: &Path, dir: &Path) -> Op {
        Op::Moved(from.to_path_buf(), store::move_into(from, dir).unwrap())
    }

    #[test]
    fn files_go_back_in_reverse_order() {
        let d = tmp("order");
        let (desk, a, b) = (d.join("desk"), d.join("a"), d.join("b"));
        fs::create_dir_all(&desk).unwrap();
        fs::write(desk.join("x.txt"), "x").unwrap();
        let first = moved(&desk.join("x.txt"), &a);
        let second = moved(&a.join("x.txt"), &b);
        fs::remove_dir_all(&desk).unwrap();
        fs::write(d.join("link.lnk"), "l").unwrap();
        let errors = revert(&[first, second, Op::Created(d.join("link.lnk"))]);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(fs::read_to_string(desk.join("x.txt")).unwrap(), "x");
        assert!(!a.join("x.txt").exists() && !b.join("x.txt").exists() && !d.join("link.lnk").exists());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_file_renamed_on_its_way_in_gets_its_own_name_back() {
        let d = tmp("renamed");
        let (desk, fence) = (d.join("desk"), d.join("fence"));
        fs::create_dir_all(&desk).unwrap();
        fs::create_dir_all(&fence).unwrap();
        fs::write(fence.join("report.docx"), "other").unwrap();
        fs::write(desk.join("report.docx"), "mine").unwrap();
        let op = moved(&desk.join("report.docx"), &fence);
        assert_eq!(op, Op::Moved(desk.join("report.docx"), fence.join("report (2).docx")));
        assert!(revert(&[op]).is_empty());
        assert_eq!(fs::read_to_string(desk.join("report.docx")).unwrap(), "mine");
        assert!(!fence.join("report (2).docx").exists() && fence.join("report.docx").exists());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn undo_never_overwrites_or_fails_on_what_changed_since() {
        let d = tmp("changed");
        let (desk, fence) = (d.join("desk"), d.join("fence"));
        fs::create_dir_all(&desk).unwrap();
        for n in ["same.txt", "gone.txt", "busy.txt"] {
            fs::write(desk.join(n), "old").unwrap();
        }
        let ops: Vec<Op> = ["same.txt", "gone.txt", "busy.txt"].iter().map(|n| moved(&desk.join(n), &fence)).collect();
        fs::write(desk.join("same.txt"), "new").unwrap();
        fs::remove_file(fence.join("gone.txt")).unwrap();
        let hold = fs::OpenOptions::new().read(true).share_mode(0).open(fence.join("busy.txt")).unwrap();
        let errors = revert(&ops);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].starts_with("busy.txt"));
        assert_eq!(fs::read_to_string(desk.join("same.txt")).unwrap(), "new");
        assert_eq!(fs::read_to_string(desk.join("same (2).txt")).unwrap(), "old");
        assert!(!desk.join("gone.txt").exists() && fence.join("busy.txt").exists());
        drop(hold);
        assert!(revert(&ops[2..]).is_empty() && desk.join("busy.txt").exists());
        assert!(revert(&[Op::Created(d.join("missing.lnk"))]).is_empty());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn file_operations_are_recorded_in_the_running_step() {
        assert!(!available());
        super::moved(Path::new("a"), Path::new("b"));
        assert!(!available());
        step(|| super::moved(Path::new("a"), Path::new("b")));
        assert!(!available());
        since(Config::default());
        assert!(HISTORY.with(|h| h.borrow_mut().pop()).is_some_and(|s| s.ops.is_empty()) && !available());
        assert!(HISTORY.with(|h| h.borrow_mut().begin(|| Some(Config::default()))));
        step(|| {
            super::moved(Path::new("a"), Path::new("b"));
            created(Path::new("c"));
        });
        assert!(!available());
        HISTORY.with(|h| h.borrow_mut().end(|| None));
        assert!(available());
        let ops = HISTORY.with(|h| h.borrow_mut().pop()).unwrap().ops;
        assert_eq!(ops, vec![Op::Moved("a".into(), "b".into()), Op::Created("c".into())]);
    }
}
