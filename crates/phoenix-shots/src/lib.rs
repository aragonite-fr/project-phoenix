use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const REAL_PREFS_ENV: &str = "PHX_USE_REAL_PREFS";
pub const CONFIG_DIR_ENV: &str = "PHOENIX_CONFIG_DIR";
pub const TOKEN_ENV: &str = "PHX_TEST_JETON";

pub fn token_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(TOKEN_ENV).map(PathBuf::from).filter(|p| p.is_absolute()) {
        return Some(path);
    }
    if cfg!(test) || std::env::var_os("PHOENIX_DATA_DIR").is_some_and(|d| !d.is_empty()) {
        return None;
    }
    std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute()).map(|home| home.join(".config/phoenix-test/jeton"))
}

pub fn read_token(path: &Path) -> Result<String, String> {
    let unreadable = || format!("cannot read test token: {}", path.display());
    let file = File::open(path).map_err(|_| unreadable())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if file.metadata().map_err(|_| unreadable())?.permissions().mode() & 0o077 != 0 {
            return Err(format!("unsafe test token permissions: {}", path.display()));
        }
    }
    let mut input = String::new();
    file.take(513).read_to_string(&mut input).map_err(|_| unreadable())?;
    let line = input.strip_suffix("\r\n").or_else(|| input.strip_suffix('\n')).unwrap_or(&input);
    let token = line.trim_matches([' ', '\t']);
    if input.len() > 512 || token.is_empty() || token.contains(char::is_whitespace) {
        return Err(format!("invalid test token: {}", path.display()));
    }
    Ok(token.to_owned())
}

pub fn isolated_config_dir() -> Option<PathBuf> {
    if std::env::var_os(REAL_PREFS_ENV).is_some_and(|v| v == "1") {
        return None;
    }
    if let Some(d) = std::env::var_os(CONFIG_DIR_ENV).filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    Some(std::env::temp_dir().join(format!("phoenix-demo-config-{}", std::process::id())))
}

pub fn isolate_prefs() {
    let Some(dir) = isolated_config_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    // SAFETY: called first thing in main, before any other thread exists.
    unsafe { std::env::set_var(CONFIG_DIR_ENV, &dir) };
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    #[test]
    fn test_token_file() {
        let path = std::env::temp_dir().join(format!("phoenix-test-token-{}", std::process::id()));
        let mut file = File::options().create_new(true).write(true).mode(0o600).open(&path).unwrap();
        let token = "fixture-secret";
        writeln!(file, "{token}").unwrap();
        assert_eq!(read_token(&path).unwrap(), token);
        file.set_permissions(fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!read_token(&path).unwrap_err().contains(token));
        file.set_permissions(fs::Permissions::from_mode(0o600)).unwrap();
        writeln!(file, "{token}").unwrap();
        assert!(!read_token(&path).unwrap_err().contains(token));
        for invalid in [String::new(), format!("{token} {token}"), format!("{token}\n\n"), "x".repeat(513)] {
            fs::write(&path, invalid).unwrap();
            assert!(read_token(&path).is_err());
        }
        fs::remove_file(&path).unwrap();
        assert!(read_token(&path).is_err());
    }
}
