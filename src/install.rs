//! PerfBar installs itself: the download is this same program, named PerfBar-Setup.exe.
//!
//! No admin rights. It goes to %LOCALAPPDATA%\PerfBar, with a Desktop and a Start menu shortcut, starts with Windows, and is
//! listed in Windows' own "Installed apps" so it can be removed there.

use crate::{app, settings::autostart, win};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::core::{w, Interface, Result, GUID, PCWSTR};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// "PerfBar", or "PerfBar-name" for a test copy, which then never touches the real one.
fn app_name() -> String {
    win::profile().map_or("PerfBar".into(), |p| format!("PerfBar-{p}"))
}

fn uninstall_key() -> String {
    format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}", app_name())
}

fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?).join(app_name()))
}

/// The downloaded file: "PerfBar-Setup.exe", also as "PerfBar-Setup (1).exe".
pub fn is_setup(exe: &Path) -> bool {
    exe.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("setup"))
}

fn message(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let t = win::wide(text);
    unsafe { MessageBoxW(None, PCWSTR(t.as_ptr()), w!("PerfBar"), style | MB_SETFOREGROUND) }
}

/// Installs or updates, then starts PerfBar. Returns the exit code.
pub fn install(quiet: bool) -> i32 {
    if !quiet {
        let ask = "Install PerfBar on this PC?\n\nIt adds a Desktop icon and starts with Windows. You can change that in its settings.";
        if message(ask, MB_YESNO | MB_ICONQUESTION) != IDYES {
            return 1;
        }
    }
    match try_install() {
        Ok(exe) => {
            let started = Command::new(&exe).spawn().is_ok();
            if !quiet {
                let text = if started {
                    "PerfBar is installed and running at the top of your screen.\n\nDouble-click the PerfBar icon on the Desktop to change what it shows."
                } else {
                    "PerfBar is installed. Double-click the PerfBar icon on the Desktop to start it."
                };
                message(text, MB_OK | MB_ICONINFORMATION);
            }
            0
        }
        Err(e) => {
            if !quiet {
                message(&format!("PerfBar could not be installed.\n\n{e}"), MB_OK | MB_ICONERROR);
            }
            2
        }
    }
}

fn try_install() -> std::result::Result<PathBuf, String> {
    let dir = folder().ok_or("The LOCALAPPDATA folder is not set.")?;
    let exe = dir.join("PerfBar.exe");
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let update = exe.exists();

    app::close_running();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let same = matches!((me.canonicalize(), exe.canonicalize()), (Ok(a), Ok(b)) if a == b);
    if !same {
        let bytes = std::fs::read(&me).map_err(|e| e.to_string())?;
        write_retry(&exe, &bytes).map_err(|e| format!("{}: {e}", exe.display()))?;
    }

    shortcuts().iter().try_for_each(|l| shortcut(l, &exe, &dir)).map_err(|e| format!("Shortcut: {}", e.message()))?;
    // an update keeps the choice made in the settings
    if !update || autostart::is_enabled() {
        autostart::set_exe(&exe);
    }
    let (key, path) = (uninstall_key(), exe.display());
    for (name, value) in [
        ("DisplayName", app_name()),
        ("DisplayVersion", VERSION.into()),
        ("Publisher", "PerfBar".into()),
        ("DisplayIcon", format!("{path},0")),
        ("InstallLocation", dir.display().to_string()),
        ("UninstallString", format!("\"{path}\" --uninstall")),
        ("QuietUninstallString", format!("\"{path}\" --uninstall --quiet")),
        ("URLInfoAbout", "https://github.com/hammaselhoucine21-a11y/PerfBar".into()),
    ] {
        win::reg_set(&key, name, &value);
    }
    for name in ["NoModify", "NoRepair"] {
        win::reg_set_dword(&key, name, 1);
    }
    Ok(exe)
}

/// The old copy may stay locked for a moment after it has closed.
fn write_retry(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut last = Ok(());
    for _ in 0..20 {
        last = std::fs::write(path, bytes);
        if last.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    last
}

/// Removes the app; the settings file stays, for a later install.
pub fn uninstall(quiet: bool) -> i32 {
    if !quiet && message("Remove PerfBar from this PC?", MB_YESNO | MB_ICONQUESTION) != IDYES {
        return 1;
    }
    let Some(dir) = folder() else { return 2 };
    app::close_running();
    autostart::remove();
    for l in shortcuts() {
        let _ = std::fs::remove_file(l);
    }
    win::reg_delete_tree(&uninstall_key());
    // a running program cannot delete itself: a hidden command does it two seconds later (the folder only if it is then empty)
    let (exe, dir) = (dir.join("PerfBar.exe"), dir.display().to_string());
    let _ = Command::new("cmd.exe")
        .raw_arg(format!("/d /c \"ping -n 3 127.0.0.1 >nul & del /f /q \"{}\" & rd \"{dir}\"\"", exe.display()))
        .current_dir(std::env::temp_dir())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if !quiet {
        message("PerfBar is removed.", MB_OK | MB_ICONINFORMATION);
    }
    0
}

/// Desktop (also when OneDrive has moved it) and Start menu.
fn shortcuts() -> Vec<PathBuf> {
    [&FOLDERID_Desktop, &FOLDERID_Programs].into_iter().filter_map(known_folder).map(|d| d.join(format!("{}.lnk", app_name()))).collect()
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s.map(PathBuf::from)
    }
}

fn shortcut(link: &Path, exe: &Path, dir: &Path) -> Result<()> {
    let wide = |p: &Path| win::wide(&p.to_string_lossy());
    let (link, exe, dir) = (wide(link), wide(exe), wide(dir));
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(PCWSTR(exe.as_ptr()))?;
        l.SetWorkingDirectory(PCWSTR(dir.as_ptr()))?;
        l.SetIconLocation(PCWSTR(exe.as_ptr()), 0)?;
        l.SetDescription(w!("PerfBar"))?;
        l.cast::<IPersistFile>()?.Save(PCWSTR(link.as_ptr()), true)
    }
}

#[cfg(test)]
mod tests {
    use super::is_setup;
    use std::path::Path;

    #[test]
    fn only_the_download_is_a_setup() {
        assert!(is_setup(Path::new(r"C:\d\PerfBar-Setup.exe")));
        assert!(is_setup(Path::new(r"C:\d\perfbar-setup (1).exe")));
        assert!(!is_setup(Path::new(r"C:\setup\PerfBar.exe")));
    }
}
