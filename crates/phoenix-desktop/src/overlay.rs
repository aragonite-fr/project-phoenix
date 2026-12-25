use std::ffi::OsStr;

pub fn available() -> bool {
    let var = std::env::var_os;
    available_in(std::env::consts::OS, var("WAYLAND_DISPLAY").as_deref(), var("DISPLAY").as_deref())
}

fn available_in(os: &str, wayland: Option<&OsStr>, x11: Option<&OsStr>) -> bool {
    let set = |value: Option<&OsStr>| value.is_some_and(|value| !value.is_empty());
    match os {
        "windows" => true,
        "linux" => !set(wayland) && set(x11),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlay_needs_windows_or_a_native_x11_session() {
        let wayland = Some(OsStr::new("wayland-0"));
        let x11 = Some(OsStr::new(":0"));
        let empty = Some(OsStr::new(""));
        assert!(available_in("linux", None, x11));
        assert!(available_in("linux", empty, x11));
        assert!(!available_in("linux", wayland, x11));
        assert!(!available_in("linux", wayland, None));
        assert!(!available_in("linux", None, None));
        assert!(!available_in("linux", None, empty));
        assert!(available_in("windows", None, None));
        assert!(!available_in("macos", None, x11));
    }
}
