use std::path::PathBuf;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Push { Done(usize), Pending, Absent, Failed }
pub fn push(_: &[PathBuf]) -> Push {Push::Failed}
pub fn stop()->bool {true}
pub fn reply()->u32 {windows::Win32::UI::WindowsAndMessaging::WM_APP+91}