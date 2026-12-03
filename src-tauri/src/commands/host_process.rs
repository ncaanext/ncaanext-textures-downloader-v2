//! Starting system programs (git, script, systemd-inhibit) from the app.
//!
//! The Linux AppImage runs the app with its environment pointed at the
//! libraries and data bundled inside the AppImage: `LD_LIBRARY_PATH`, `PATH`,
//! `XDG_DATA_DIRS` and others gain entries under `$APPDIR`. Child processes
//! inherit that environment, so system git would load the AppImage's copies of
//! libraries such as libpcre2 and libnghttp2 instead of its own. When those
//! are older than the system's, git fails, for example with "symbol lookup
//! error ... nghttp2_option_set_no_rfc9113_leading_and_trailing_ws_validation".
//!
//! [`host_command`] removes every `$APPDIR` entry from the child's environment
//! so system programs see the environment the user's system gave the app.

use std::ffi::OsStr;
use std::process::Command;

/// A `Command` for a program installed on the user's system
pub(crate) fn host_command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(all(target_os = "linux", not(target_os = "android")))]
    strip_appimage_env(&mut cmd);
    cmd
}

#[cfg(all(target_os = "linux", not(target_os = "android")))]
fn strip_appimage_env(cmd: &mut Command) {
    let Some(appdir) = std::env::var_os("APPDIR").filter(|d| !d.is_empty()) else {
        return;
    };
    for (key, value) in std::env::vars_os() {
        if let Some(value) = without_appdir(&value, std::path::Path::new(&appdir)) {
            match value {
                Some(kept) => cmd.env(&key, kept),
                None => cmd.env_remove(&key),
            };
        }
    }
}

/// The value of a colon-separated variable without its entries under
/// `appdir`. None when nothing changes; Some(None) when nothing is left.
#[cfg(all(target_os = "linux", not(target_os = "android")))]
fn without_appdir(value: &OsStr, appdir: &std::path::Path) -> Option<Option<std::ffi::OsString>> {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let entries: Vec<&[u8]> = value.as_bytes().split(|&b| b == b':').collect();
    let kept: Vec<&[u8]> = entries
        .iter()
        .copied()
        .filter(|e| !std::path::Path::new(OsStr::from_bytes(e)).starts_with(appdir))
        .collect();
    if kept.len() == entries.len() {
        return None;
    }
    if kept.iter().all(|e| e.is_empty()) {
        return Some(None);
    }
    Some(Some(std::ffi::OsString::from_vec(kept.join(&b':'))))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::without_appdir;
    use std::ffi::OsStr;
    use std::path::Path;

    const APPDIR: &str = "/tmp/.mount_texturJHeOdi";

    fn strip(value: &str) -> Option<Option<String>> {
        without_appdir(OsStr::new(value), Path::new(APPDIR))
            .map(|v| v.map(|s| s.into_string().unwrap()))
    }

    #[test]
    fn removes_bundled_library_paths() {
        assert_eq!(
            strip("/tmp/.mount_texturJHeOdi/usr/lib/:/tmp/.mount_texturJHeOdi/lib64/:/opt/lib"),
            Some(Some("/opt/lib".into()))
        );
    }

    #[test]
    fn removes_variable_left_empty() {
        assert_eq!(strip("/tmp/.mount_texturJHeOdi/usr/lib/:"), Some(None));
        assert_eq!(strip("/tmp/.mount_texturJHeOdi//usr/share/glib-2.0/schemas"), Some(None));
    }

    #[test]
    fn leaves_other_variables_alone() {
        assert_eq!(strip("/usr/local/bin:/usr/bin"), None);
        assert_eq!(strip("x11"), None);
        // A sibling whose name only starts the same isn't inside APPDIR
        assert_eq!(strip("/tmp/.mount_texturJHeOdiX/lib"), None);
    }
}
