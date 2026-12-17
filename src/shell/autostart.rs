use super::{
    reg::{reg_bytes, reg_delete, reg_set},
    task,
};
use crate::domain::autostart::disabled;
use std::env;
use windows::Win32::System::Registry::{RRF_RT_REG_BINARY, RRF_RT_REG_SZ};

pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "RustDesktopIcons";

fn in_run() -> bool {
    reg_bytes(RUN, NAME, RRF_RT_REG_SZ).is_some()
}

fn leave_run() {
    reg_delete(RUN, NAME);
    reg_delete(APPROVED, NAME);
}

pub fn set_autostart(on: bool) -> bool {
    if cfg!(debug_assertions) {
        return true;
    }
    let exe = env::current_exe().ok();
    if !on {
        let gone = task::delete();
        leave_run();
        return gone && !in_run();
    }
    if exe.as_deref().is_some_and(task::register) {
        leave_run();
        return true;
    }
    if let Some(exe) = exe {
        reg_set(RUN, NAME, &format!("\"{}\"", exe.display()));
        reg_delete(APPROVED, NAME);
    }
    in_run()
}

pub fn sync_autostart(on: bool) -> bool {
    if cfg!(debug_assertions) {
        return on;
    }
    let off = reg_bytes(APPROVED, NAME, RRF_RT_REG_BINARY).is_some_and(|b| disabled(&b));
    if !on || off {
        set_autostart(false);
        return false;
    }
    match env::current_exe() {
        Ok(exe) if task::points_to(&exe) => leave_run(),
        _ => _ = set_autostart(true),
    }
    true
}


const ORBIT_NAME:&str="RedMonkeyDesktopOrbit";
fn orbit_install()->Option<std::path::PathBuf>{
 let actual=env::current_exe().ok()?;
 let expected=std::path::PathBuf::from(env::var_os("LOCALAPPDATA")?).join(r"Programs\DesktopOrbit\DesktopOrbit.exe");
 actual.to_string_lossy().eq_ignore_ascii_case(&expected.to_string_lossy()).then_some(expected)
}
fn orbit_os_disabled()->bool{
 reg_bytes(APPROVED,ORBIT_NAME,RRF_RT_REG_BINARY).is_some_and(|b|disabled(&b))
}
pub fn orbit_startup(on:bool,explicit:bool)->Option<bool>{
 let exe=orbit_install()?;
 if !on{
  if reg_bytes(RUN,ORBIT_NAME,RRF_RT_REG_SZ).is_some(){let _=reg_delete(RUN,ORBIT_NAME);}
  return (reg_bytes(RUN,ORBIT_NAME,RRF_RT_REG_SZ).is_none()).then_some(false);
 }
 if orbit_os_disabled()&&!explicit{return Some(false);}
 let target=format!("\"{}\"",exe.display());
 let check=||reg_bytes(RUN,ORBIT_NAME,RRF_RT_REG_SZ).and_then(|b|crate::domain::groups::utf16z(&b)).is_some_and(|v|v==target);
 if !check(){reg_set(RUN,ORBIT_NAME,&target);}
 if !check(){return None;}
 if explicit&&orbit_os_disabled(){let _=reg_delete(APPROVED,ORBIT_NAME);}
 (!orbit_os_disabled()).then_some(true)
}
