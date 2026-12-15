//! Copying, moving and binning photos. A photo's companions go with it:
//! its XMP sidecar and, for RAW+JPEG shots, the camera's JPEG. Nothing is
//! ever overwritten: a file that is already there stops the operation for
//! that photo. Moving to the bin can be undone while the app is open.

use std::path::{Path, PathBuf};

/// A photo sent to the bin: where its files were.
#[derive(Debug, Clone, PartialEq)]
pub struct Trashed {
    pub files: Vec<PathBuf>,
}

/// The photo and the files that belong with it.
pub fn with_companions(raf: &Path) -> Vec<PathBuf> {
    let mut files = vec![raf.to_path_buf()];
    let sidecar = crate::xmp::sidecar_of(raf);
    if sidecar.exists() {
        files.push(sidecar);
    }
    if let Some(jpeg) = camera_jpeg_of(raf) {
        files.push(jpeg);
    }
    files
}

/// The JPEG a RAW+JPEG shot left beside its RAF (`DSCF1234.JPG`), if any.
pub fn camera_jpeg_of(raf: &Path) -> Option<PathBuf> {
    ["JPG", "jpg", "JPEG", "jpeg"].iter().map(|ext| raf.with_extension(ext)).find(|p| p.is_file())
}

/// Copies or moves a photo and its companions into `dest`.
pub fn transfer(raf: &Path, dest: &Path, keep_original: bool) -> Result<(), String> {
    let files = with_companions(raf);
    let targets: Vec<PathBuf> = files.iter().map(|f| dest.join(f.file_name().unwrap_or_default())).collect();
    if let Some(taken) = targets.iter().find(|t| t.exists()) {
        return Err(format!("{} is already there, so it was left alone.", taken.display()));
    }
    for (from, to) in files.iter().zip(&targets) {
        let done = if keep_original {
            std::fs::copy(from, to).map(|_| ())
        } else {
            // Across disks a rename fails: copy, then remove.
            std::fs::rename(from, to).or_else(|_| std::fs::copy(from, to).and_then(|_| std::fs::remove_file(from)))
        };
        done.map_err(|e| format!("Could not {} {}: {e}", if keep_original { "copy" } else { "move" }, from.display()))?;
    }
    Ok(())
}

/// Sends a photo and its companions to the desktop's bin.
pub fn trash(raf: &Path) -> Result<Trashed, String> {
    let files = with_companions(raf);
    trash::delete_all(&files).map_err(|e| format!("Could not move {} to the bin: {e}", raf.display()))?;
    Ok(Trashed { files })
}

/// Takes photos back out of the bin.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub fn untrash(trashed: &Trashed) -> Result<(), String> {
    let items = trash::os_limited::list().map_err(|e| format!("Could not read the bin: {e}"))?;
    let wanted: Vec<trash::TrashItem> = items
        .into_iter()
        .filter(|item| trashed.files.iter().any(|f| item.original_path() == *f))
        .collect();
    if wanted.is_empty() {
        return Err("Those files are no longer in the bin.".into());
    }
    trash::os_limited::restore_all(wanted).map_err(|e| format!("Could not take the files out of the bin: {e}"))
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn untrash(_trashed: &Trashed) -> Result<(), String> {
    Err("Taking files out of the bin is not possible on this system; please use the system's bin.".into())
}

/// Opens a file in the program the desktop uses for it.
pub fn open_with_desktop(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    command.arg(path).spawn().map(|_| ()).map_err(|e| format!("Could not open {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_moves_with_its_sidecar_and_jpeg_and_nothing_is_overwritten() {
        let root = std::env::temp_dir().join(format!("xrb-fileops-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let raf = a.join("DSCF0001.RAF");
        std::fs::write(&raf, b"raf").unwrap();
        std::fs::write(a.join("DSCF0001.xmp"), b"xmp").unwrap();
        std::fs::write(a.join("DSCF0001.JPG"), b"jpg").unwrap();
        assert_eq!(with_companions(&raf).len(), 3);
        transfer(&raf, &b, true).unwrap();
        assert!(raf.exists() && b.join("DSCF0001.xmp").exists());
        assert!(transfer(&raf, &b, false).is_err(), "already there");
        std::fs::remove_dir_all(&b).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        transfer(&raf, &b, false).unwrap();
        assert!(!raf.exists() && b.join("DSCF0001.JPG").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
