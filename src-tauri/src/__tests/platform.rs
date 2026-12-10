//! Tests for `platform.rs`.

use super::*;

/// The only guard between a link in the UI and the host's opener. A
/// `file://` or a bare path must never reach it.
#[test]
fn only_http_and_https_links_are_opened() {
    for url in [
        "file:///etc/passwd",
        "/etc/passwd",
        "javascript:alert(1)",
        "ftp://example.com",
        " https://elefrac.com",
        "",
    ] {
        assert_eq!(
            open_url(url.into()).unwrap_err().code,
            ErrorCode::UnsupportedLinkScheme,
            "{url:?} should not be opened"
        );
    }
}

fn env(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn change<'a>(c: &'a [(String, Option<String>)], k: &str) -> Option<&'a Option<String>> {
    c.iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

#[test]
fn appimage_env_loses_only_the_mount_entries() {
    let c = host_env_changes(&env(&[
        ("APPDIR", "/tmp/.mount_efXYZ"),
        ("PATH", "/tmp/.mount_efXYZ/usr/bin:/usr/bin:/bin"),
        ("XDG_DATA_DIRS", "/tmp/.mount_efXYZ/usr/share:/usr/share:/home/u/.local/share"),
        ("LD_LIBRARY_PATH", "/tmp/.mount_efXYZ/usr/lib"),
        ("GIO_EXTRA_MODULES", "/tmp/.mount_efXYZ/usr/lib/gio/modules"),
        ("GTK_THEME", "Adwaita:dark"),
        ("HOME", "/home/u"),
    ]));
    assert_eq!(change(&c, "PATH"), Some(&Some("/usr/bin:/bin".to_string())));
    assert_eq!(
        change(&c, "XDG_DATA_DIRS"),
        Some(&Some("/usr/share:/home/u/.local/share".to_string()))
    );
    assert_eq!(change(&c, "LD_LIBRARY_PATH"), Some(&None));
    assert_eq!(change(&c, "GIO_EXTRA_MODULES"), Some(&None));
    assert_eq!(change(&c, "GTK_THEME"), Some(&None));
    assert_eq!(change(&c, "HOME"), None);
    assert_eq!(change(&c, "GTK_PATH"), None, "unset vars are left alone");
}

#[test]
fn outside_an_appimage_nothing_changes() {
    let c = host_env_changes(&env(&[
        ("PATH", "/usr/bin:/bin"),
        ("LD_LIBRARY_PATH", "/opt/steam/lib"),
        ("GTK_THEME", "Adwaita"),
    ]));
    assert!(c.is_empty());
}

#[test]
fn appimage_without_appdir_still_drops_the_library_vars() {
    let c = host_env_changes(&env(&[
        ("APPIMAGE", "/home/u/EF.AppImage"),
        ("PATH", "/usr/bin"),
        ("LD_LIBRARY_PATH", "/x"),
    ]));
    assert_eq!(change(&c, "LD_LIBRARY_PATH"), Some(&None));
    assert_eq!(change(&c, "PATH"), None);
}
