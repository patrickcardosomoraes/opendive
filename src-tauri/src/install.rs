//! The app has to live in Applications. Opened from inside the installer, it works until the disk
//! image is ejected, and nothing tells the person.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The `.app` this process runs from. None under `tauri dev`, where permissions belong to the Terminal.
pub fn app_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = exe.ancestors().nth(3)?;
    (bundle.extension()? == "app").then(|| bundle.to_path_buf())
}

/// True for a disk image and for the hidden copy that macOS makes of an app that was only downloaded.
fn is_temporary(bundle: &Path) -> bool {
    bundle.starts_with("/Volumes") || bundle.components().any(|part| part.as_os_str() == "AppTranslocation")
}

pub fn runs_outside_applications() -> bool {
    app_bundle().is_some_and(|bundle| is_temporary(&bundle))
        || (cfg!(not(target_os = "macos")) && std::env::var_os("OPENDIVE_SIM_DISK_IMAGE").is_some())
}

fn copy_all(from: &Path, to: &Path) -> bool {
    let mut copy = if cfg!(target_os = "macos") {
        Command::new("/usr/bin/ditto")
    } else {
        let mut cp = Command::new("cp");
        cp.arg("-R");
        cp
    };
    copy.arg(from).arg(to).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    copy.status().is_ok_and(|status| status.success())
}

/// Copies the app to `applications`. A version that was there goes to `trash`, and comes back when
/// the new one cannot take its place.
fn copy_into(bundle: &Path, applications: &Path, trash: &Path) -> Result<PathBuf, String> {
    let by_hand = || "Não consegui copiar sozinho. Arraste o OpenDive para a pasta Aplicativos e abra de lá.".to_string();
    let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
    let target = applications.join("OpenDive.app");
    let fresh = applications.join(format!(".OpenDive {stamp}.app"));
    if !copy_all(bundle, &fresh) {
        let _ = std::fs::remove_dir_all(&fresh);
        return Err(by_hand());
    }
    let old = trash.join(format!("OpenDive {stamp}.app"));
    let had_one = target.exists();
    if had_one && std::fs::rename(&target, &old).is_err() {
        let _ = std::fs::remove_dir_all(&fresh);
        return Err(by_hand());
    }
    if std::fs::rename(&fresh, &target).is_err() {
        if had_one {
            let _ = std::fs::rename(&old, &target);
        }
        let _ = std::fs::remove_dir_all(&fresh);
        return Err(by_hand());
    }
    Ok(target)
}

/// Only on the person's own click.
pub fn move_to_applications() -> Result<PathBuf, String> {
    let bundle = app_bundle().filter(|b| is_temporary(b)).ok_or("O OpenDive já está instalado.")?;
    let trash = dirs::home_dir().unwrap_or_default().join(".Trash");
    copy_into(&bundle, Path::new("/Applications"), &trash)
}

/// Waits for this process to end: two copies at once would fight over the shortcuts.
pub fn open_after_exit(bundle: &Path) -> Result<(), String> {
    Command::new("/bin/sh")
        .args([
            "-c",
            r#"while kill -0 "$1" 2>/dev/null; do sleep 0.1; done; exec /usr/bin/open "$2""#,
            "sh",
        ])
        .arg(std::process::id().to_string())
        .arg(bundle)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Não consegui reabrir sozinho. Feche o OpenDive e abra de novo. ({e})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_when_it_runs_from_the_installer() {
        for place in ["/Volumes/OpenDive/OpenDive.app", "/private/var/folders/x/T/AppTranslocation/1A/d/OpenDive.app"] {
            assert!(is_temporary(Path::new(place)), "{place}");
        }
        for place in ["/Applications/OpenDive.app", "/Users/p/Applications/OpenDive.app"] {
            assert!(!is_temporary(Path::new(place)), "{place}");
        }
    }

    #[test]
    fn installs_and_keeps_the_old_version_in_the_trash() {
        let dir = tempfile::tempdir().unwrap();
        let [disk, applications, trash] = ["disk", "apps", "trash"].map(|name| dir.path().join(name));
        let bundle = disk.join("OpenDive.app");
        for (folder, version) in [(&bundle, "nova"), (&applications.join("OpenDive.app"), "antiga")] {
            std::fs::create_dir_all(folder.join("Contents")).unwrap();
            std::fs::write(folder.join("Contents/versao"), version).unwrap();
        }
        let version = |app: &Path| std::fs::read_to_string(app.join("Contents/versao")).unwrap();

        // Without a trash to keep the old one, nothing changes.
        assert!(copy_into(&bundle, &applications, &trash).is_err());
        assert_eq!(version(&applications.join("OpenDive.app")), "antiga");
        assert_eq!(std::fs::read_dir(&applications).unwrap().count(), 1);

        std::fs::create_dir_all(&trash).unwrap();
        let installed = copy_into(&bundle, &applications, &trash).unwrap();
        assert_eq!(version(&installed), "nova");
        let old = std::fs::read_dir(&trash).unwrap().next().unwrap().unwrap().path();
        assert_eq!(version(&old), "antiga");
        assert_eq!(std::fs::read_dir(&applications).unwrap().count(), 1);
    }
}
