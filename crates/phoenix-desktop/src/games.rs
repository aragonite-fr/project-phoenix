#[cfg(target_os = "linux")]
use std::path::Path;
use std::{collections::BTreeSet, time::Duration};

use gpui::{App, Context, WeakEntity};

pub trait GameHost: Sized + 'static {
    fn registered_games(&self) -> &BTreeSet<String>;
    fn games_scanned(&mut self, running: Option<Result<Vec<String>, ()>>, game: Option<String>, cx: &mut Context<Self>);
}

const POLL: Duration = Duration::from_secs(15);

fn process_names<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut apps: Vec<_> = lines.filter_map(|line| {
        let name = line.trim().rsplit('/').next().unwrap_or_default().trim_start_matches('\u{feff}');
        (!name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)).then(|| name.to_owned())
    }).collect();
    apps.sort_unstable_by_key(|name| name.to_lowercase());
    apps.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    apps
}

#[cfg(target_os = "linux")]
pub fn running_apps_in(proc_root: &Path) -> std::io::Result<Vec<String>> {
    use std::os::unix::fs::MetadataExt;
    let user = std::fs::metadata("/proc/self")?.uid();
    let names: Vec<_> = std::fs::read_dir(proc_root)?
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
        .filter(|e| e.metadata().is_ok_and(|m| m.uid() == user))
        .filter_map(|e| std::fs::read(e.path().join("comm")).ok())
        .map(|comm| String::from_utf8_lossy(&comm).into_owned())
        .collect();
    Ok(process_names(names.iter().map(|n| n.trim_end_matches('\n'))))
}

#[cfg(target_os = "linux")]
pub fn running_apps() -> std::io::Result<Vec<String>> {
    running_apps_in(Path::new("/proc"))
}

#[cfg(not(target_os = "linux"))]
pub fn running_apps() -> std::io::Result<Vec<String>> {
    #[cfg(windows)]
    let output = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and $_.ProcessName -notlike 'Phoenix*' -and $_.ProcessName -ne 'discord-phoenix' } | Select-Object -ExpandProperty ProcessName"])
            .creation_flags(0x0800_0000)
            .output()?
    };
    #[cfg(not(windows))]
    let output = {
        let user = std::env::var_os("USER").ok_or_else(|| std::io::Error::other("User unavailable"))?;
        std::process::Command::new("ps").args(["-U"]).arg(user).args(["-o", "comm="]).output()?
    };
    if !output.status.success() {
        return Err(std::io::Error::other("Process list unavailable"));
    }
    Ok(process_names(String::from_utf8_lossy(&output.stdout).lines()))
}

pub fn current(running: &[String], registered: &BTreeSet<String>, previous: Option<&str>) -> Option<String> {
    previous
        .and_then(|p| running.iter().find(|name| *name == p && registered.contains(*name)))
        .or_else(|| running.iter().find(|name| registered.contains(*name)))
        .cloned()
}

pub fn watch<H: GameHost>(app: WeakEntity<H>, cx: &mut App) {
    if !cfg!(target_os = "linux") {
        return;
    }
    cx.spawn(async move |cx| {
        let mut previous: Option<String> = None;
        loop {
            let Ok(idle) = app.read_with(cx, |a, _| a.registered_games().is_empty()) else { break };
            let running = if idle {
                None
            } else {
                Some(cx.background_executor().spawn(async { running_apps().map_err(|_| ()) }).await)
            };
            let sent = app.update(cx, |a, cx| {
                let apps = running.as_ref().and_then(|r| r.as_ref().ok());
                previous = apps.and_then(|apps| current(apps, a.registered_games(), previous.as_deref()));
                a.games_scanned(running, previous.clone(), cx);
            });
            if sent.is_err() {
                break;
            }
            cx.background_executor().timer(POLL).await;
        }
    })
    .detach();
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn a_registered_game_is_found_until_it_closes() {
        let root = std::env::temp_dir().join(format!("phoenix-games-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let process = |pid: &str, comm: &str| {
            std::fs::create_dir_all(root.join(pid)).unwrap();
            std::fs::write(root.join(pid).join("comm"), format!("{comm}\n")).unwrap();
        };
        process("10", "bash");
        process("11", "factorio");
        process("self", "ignored");
        let registered: BTreeSet<String> = ["factorio", "celeste", "ignored"].map(String::from).into();
        let scan = |previous: Option<&str>| current(&running_apps_in(&root).unwrap(), &registered, previous);
        assert_eq!(running_apps_in(&root).unwrap(), ["bash", "factorio"]);
        assert_eq!(scan(None).as_deref(), Some("factorio"));
        process("12", "celeste");
        assert_eq!(scan(Some("factorio")).as_deref(), Some("factorio"));
        assert_eq!(scan(None).as_deref(), Some("celeste"));
        std::fs::remove_dir_all(root.join("11")).unwrap();
        assert_eq!(scan(Some("factorio")).as_deref(), Some("celeste"));
        std::fs::remove_dir_all(root.join("12")).unwrap();
        assert_eq!(scan(Some("celeste")), None);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(running_apps_in(&root).is_err());
    }
}
