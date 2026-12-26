//! Starting when the person signs in.

#[cfg(windows)]
mod os {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where Task Manager and Settings note what the person turned off there.
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const NAME: &str = "ControllerEverywhere";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn command() -> Option<String> {
        Some(format!("\"{}\"", std::env::current_exe().ok()?.to_str()?))
    }

    /// As many bytes as there are, up to 2 KB.
    fn read(key: &str, kind: u32) -> Option<Vec<u8>> {
        let (mut buf, mut size) = (vec![0u8; 2048], 2048u32);
        // SAFETY: names that end in zero, and a buffer of the size given.
        let e = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(NAME).as_ptr(), kind, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
        (e == 0).then(|| {
            buf.truncate(size as usize);
            buf
        })
    }

    fn remove(key: &str) {
        // SAFETY: names that end in zero. Not being there is fine.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(NAME).as_ptr()) };
    }

    pub fn starts_at_login() -> Option<bool> {
        let ours: Vec<u8> = wide(&command()?).iter().flat_map(|c| c.to_le_bytes()).collect();
        let turned_off = read(APPROVED, RRF_RT_REG_BINARY).and_then(|b| b.first().copied()).is_some_and(|b| b & 1 == 1);
        Some(read(RUN, RRF_RT_REG_SZ).is_some_and(|b| b == ours) && !turned_off)
    }

    pub fn start_at_login(on: bool) -> Result<(), String> {
        remove(APPROVED);
        if !on {
            remove(RUN);
            return Ok(());
        }
        let value = wide(&command().ok_or("the program's own path can't be read")?);
        // SAFETY: names and a value that end in zero, and the value's size in bytes.
        match unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(NAME).as_ptr(), REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32) } {
            0 => Ok(()),
            e => Err(std::io::Error::from_raw_os_error(e as i32).to_string()),
        }
    }
}

#[cfg(target_os = "macos")]
mod os {
    use objc2_service_management::{SMAppService, SMAppServiceStatus};

    /// macOS starts apps, not bare programs.
    fn in_an_app() -> bool {
        std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"))
    }

    pub fn starts_at_login() -> Option<bool> {
        // SAFETY: a documented call with no conditions.
        in_an_app().then(|| unsafe { SMAppService::mainAppService().status() } == SMAppServiceStatus::Enabled)
    }

    pub fn start_at_login(on: bool) -> Result<(), String> {
        // SAFETY: documented calls with no conditions.
        unsafe {
            let app = SMAppService::mainAppService();
            let done = if on { app.registerAndReturnError() } else { app.unregisterAndReturnError() };
            if on && app.status() == SMAppServiceStatus::RequiresApproval {
                SMAppService::openSystemSettingsLoginItems();
                return Err("turn on ControllerEverywhere in the Login Items that just opened".into());
            }
            done.map_err(|e| e.localizedDescription().to_string())
        }
    }
}

/// `None` where it can't be offered.
pub use os::starts_at_login;
pub use os::start_at_login;
