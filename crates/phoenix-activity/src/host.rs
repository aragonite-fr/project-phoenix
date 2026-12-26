use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

const ENV_ALLOWED: &[&str] = &[
    "APPDATA",
    "DBUS_SESSION_BUS_ADDRESS",
    "DISPLAY",
    "HOME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "LOCALAPPDATA",
    "PATH",
    "PULSE_SERVER",
    "SystemRoot",
    "TEMP",
    "TMP",
    "TMPDIR",
    "USERPROFILE",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "XDG_CURRENT_DESKTOP",
    "XDG_DATA_DIRS",
    "XDG_DATA_HOME",
    "XDG_RUNTIME_DIR",
    "XDG_SESSION_TYPE",
];

fn filtered(vars: impl Iterator<Item = (OsString, OsString)>) -> impl Iterator<Item = (OsString, OsString)> {
    vars.filter(|(key, _)| key.to_str().is_some_and(|k| allowed(k, cfg!(windows))))
}

fn allowed(name: &str, ignore_case: bool) -> bool {
    ENV_ALLOWED.iter().any(|&a| if ignore_case { a.eq_ignore_ascii_case(name) } else { a == name })
}

pub fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.env_clear().envs(filtered(std::env::vars_os())).stdin(Stdio::piped()).stdout(Stdio::piped());
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_variables_reach_the_window() {
        let vars = ["DISPLAY", "PHOENIX_TOKEN", "DISCORD_TOKEN", "LD_PRELOAD", "HOME"].map(|k| (OsString::from(k), OsString::from("x")));
        let kept: Vec<_> = filtered(vars.into_iter()).map(|(k, _)| k).collect();
        assert_eq!(kept, ["DISPLAY", "HOME"]);
    }

    #[test]
    fn name_case_only_matters_outside_windows() {
        assert!(allowed("Path", true));
        assert!(allowed("SYSTEMROOT", true));
        assert!(!allowed("Path", false));
        assert!(!allowed("Discord_Token", true));
    }
}
