use super::{movable, put};
use crate::{
    app::with,
    domain::kind::{Kind, candidates, is_game, known},
    domain::pins::key,
    fence,
    i18n::T,
    keep, report, shell, store,
};
use std::{
    cell::{OnceCell, RefCell},
    collections::HashSet,
    path::{Path, PathBuf},
};

const KEPT: usize = 500;

thread_local! {
    static WAITING: RefCell<HashSet<PathBuf>> = RefCell::new(HashSet::new());
}

pub type Known = OnceCell<Vec<String>>;

pub fn kinds(p: &Path, games: &Known) -> Vec<Kind> {
    let link = shell::link_info(p);
    let exe = link.as_ref().and_then(|(_, e)| e.as_deref()).filter(|e| !e.is_empty());
    let game = link.as_ref().is_some_and(|(t, _)| is_game(t)) || exe.is_some_and(|e| known(e, games.get_or_init(shell::games)));
    let via = exe.and_then(|e| match Path::new(e).extension().and_then(|x| x.to_str()) {
        Some(x) => Kind::of(Some(x), false),
        None => (!e.starts_with(r"\\") && Path::new(e).is_dir()).then_some(Kind::Folders),
    });
    candidates(p.extension().and_then(|e| e.to_str()), p.is_dir(), game, via)
}

pub fn wait(p: &Path, kinds: &[Kind]) {
    let link = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url"));
    if link && !kinds.contains(&Kind::Games) {
        WAITING.with(|w| (w.borrow().len() < KEPT).then(|| w.borrow_mut().insert(p.to_path_buf())));
    }
}

pub fn recheck() {
    let waiting: Vec<PathBuf> = WAITING.with(|w| w.borrow_mut().drain().collect());
    let Some(cfg) = with(|a| a.cfg.clone()).filter(|c| c.auto_sort && !waiting.is_empty()) else { return };
    let (keep, games, pinned) = (cfg.keep_on_desktop && keep::live(), Known::new(), cfg.pin_keys());
    let (mut moved, mut errors) = (false, vec![]);
    for p in waiting.into_iter().filter(|p| p.exists() && movable(p) && !pinned.contains(&key(p))) {
        let kinds = kinds(&p, &games);
        match kinds.contains(&Kind::Games).then(|| cfg.target_for(&store::name(&p), &kinds)).flatten() {
            Some(ft) => match put(&cfg, &p, ft, keep).map_err(|(e, _)| e) {
                Ok(m) => moved |= m,
                Err(e) => errors.push(e),
            },
            None => wait(&p, &kinds),
        }
    }
    if moved {
        fence::reload_all();
    }
    report::failures(T::ErrMove, &errors);
}
