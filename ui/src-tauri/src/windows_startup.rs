//! The manifest normally elevates the GUI. Check the effective token before
//! creating the single-instance endpoint, including on installer launches.
use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::UI::{
        Shell::{IsUserAnAdmin, ShellExecuteW},
        WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, SW_SHOWNORMAL},
    },
};

fn launch_allowed(admin: bool, retried: bool, request: impl FnOnce() -> bool) -> Result<bool, ()> {
    if admin {
        return Ok(true);
    }
    if retried || !request() {
        return Err(());
    }
    Ok(false)
}

fn denied() -> bool {
    unsafe {
        MessageBoxW(null_mut(),w!("无法获得管理员权限，客户端已停止启动。请允许 Windows 管理员授权或联系 IT。\nAdministrator access is required. Approve the Windows prompt or contact IT."),w!("Tunnel Link"),MB_ICONERROR|MB_OK);
    }
    false
}

pub fn ready() -> bool {
    let admin = unsafe { IsUserAnAdmin() != 0 };
    let retried = std::env::args_os()
        .skip(1)
        .any(|arg| arg == "--admin-relaunch");
    launch_allowed(admin, retried, || {
        let Ok(path) = std::env::current_exe() else {
            return false;
        };
        let exe: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // Only relaunch this executable. Never forward external arguments,
        // worker paths or credentials into a privileged process.
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                w!("runas"),
                exe.as_ptr(),
                w!("--admin-relaunch"),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        result as isize > 32
    })
    .unwrap_or_else(|_| denied())
}

#[cfg(test)]
mod tests {
    use super::launch_allowed;
    #[test]
    fn only_elevated_gui_can_start_and_relaunch_is_bounded() {
        for retried in [false, true] {
            assert_eq!(launch_allowed(true, retried, || panic!()), Ok(true));
        }
        assert_eq!(launch_allowed(false, false, || true), Ok(false));
        assert_eq!(launch_allowed(false, false, || false), Err(()));
        assert_eq!(launch_allowed(false, true, || panic!()), Err(()));
    }
}
