//! Help → Check for updates: asks GitHub for the newest full release (never
//! a pre-release), and only when the user asks. For the AppImage, "Update
//! now" downloads the new AppImage next to the running one, checks it
//! (size, the SHA-256 GitHub lists, that it really is an AppImage), keeps
//! the old file as a backup (`… .AppImage.old`), puts the new file in its
//! place and starts it. A Flatpak or other install gets a link instead.
//!
//! Also Help → Report a problem, which opens a GitHub issue form with the
//! version, system and camera already filled in. Nothing is sent until the
//! user submits the form on GitHub.

use eframe::egui;
use sha2::Digest;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

const REPOSITORY: &str = "Toomanyhurdles/x-recipe-bench";
const LATEST: &str = "https://api.github.com/repos/Toomanyhurdles/x-recipe-bench/releases/latest";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// A release on GitHub.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    /// The Linux AppImage: name, address, size, SHA-256 (when GitHub lists it).
    pub appimage: Option<Asset>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

/// "v0.24.0" or "0.24.0" as numbers, for comparing.
pub fn version_numbers(text: &str) -> Vec<u64> {
    text.trim().trim_start_matches(['v', 'V']).split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    version_numbers(candidate) > version_numbers(current)
}

/// Reads GitHub's answer about the latest release.
pub fn parse_release(json: &str) -> Result<Release, String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("GitHub's answer could not be read ({e})"))?;
    let tag = value["tag_name"].as_str().ok_or("GitHub's answer had no version")?;
    let appimage = value["assets"].as_array().and_then(|assets| {
        assets.iter().find_map(|a| {
            let name = a["name"].as_str()?;
            if !name.ends_with("x86_64.AppImage") {
                return None;
            }
            Some(Asset {
                name: name.to_string(),
                url: a["browser_download_url"].as_str()?.to_string(),
                size: a["size"].as_u64().unwrap_or(0),
                sha256: a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(str::to_lowercase),
            })
        })
    });
    Ok(Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        notes: value["body"].as_str().unwrap_or("").replace("\r\n", "\n"),
        page: value["html_url"].as_str().map(str::to_string).unwrap_or_else(|| format!("https://github.com/{REPOSITORY}/releases/latest")),
        appimage,
    })
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(15)).build()
}

fn fetch_latest() -> Result<Release, String> {
    if let Some(path) = std::env::var_os("XRB_TEST_RELEASE") {
        return parse_release(&std::fs::read_to_string(path).map_err(|e| e.to_string())?);
    }
    let response = agent()
        .get(LATEST)
        .set("Accept", "application/vnd.github+json")
        .set("User-Agent", concat!("X Recipe Bench/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => "No release has been published yet.".to_string(),
            e => format!("Could not reach GitHub ({e})."),
        })?;
    let mut body = String::new();
    response.into_reader().take(2 * 1024 * 1024).read_to_string(&mut body).map_err(|e| format!("Could not read GitHub's answer ({e})."))?;
    parse_release(&body)
}

/// How this copy of the app was installed.
#[derive(Debug, Clone, PartialEq)]
pub enum Install {
    /// Running from an AppImage file at this path.
    AppImage(PathBuf),
    Flatpak,
    Other,
}

pub fn install() -> Install {
    if let Some(path) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()) {
        return Install::AppImage(path);
    }
    if xrp_camera::busy::in_flatpak() {
        return Install::Flatpak;
    }
    Install::Other
}

/// Checks a downloaded file is the AppImage GitHub described.
pub fn verify(file: &Path, asset: &Asset) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("Could not read the download ({e})."))?;
    if asset.size > 0 && bytes.len() as u64 != asset.size {
        return Err(format!("The download is {} bytes, not the {} GitHub lists; it was not used.", bytes.len(), asset.size));
    }
    // An ELF program with the AppImage type 2 mark ("AI" 2) at byte 8.
    if !bytes.starts_with(b"\x7fELF") || bytes.get(8..11) != Some(b"AI\x02") {
        return Err("The download is not an AppImage; it was not used.".into());
    }
    if let Some(expected) = &asset.sha256 {
        let got: String = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if &got != expected {
            return Err("The download's checksum does not match the one GitHub lists; it was not used.".into());
        }
    }
    Ok(())
}

/// Puts the new AppImage in place of the running one, keeping the old one
/// as `<name>.old`. Returns the backup's path.
pub fn swap_in(current: &Path, downloaded: &Path) -> Result<PathBuf, String> {
    let backup = PathBuf::from(format!("{}.old", current.display()));
    let _ = std::fs::remove_file(&backup);
    std::fs::rename(current, &backup).map_err(|e| format!("Could not keep the old version as a backup ({e})."))?;
    if let Err(e) = std::fs::rename(downloaded, current) {
        // Put the old one back.
        let _ = std::fs::rename(&backup, current);
        return Err(format!("Could not put the new version in place ({e})."));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(current, std::fs::Permissions::from_mode(0o755));
    }
    Ok(backup)
}

/// Messages from the background work.
enum Progress {
    Checked(Result<Release, String>),
    Downloaded { done: u64 },
    Ready(Result<PathBuf, String>),
}

/// The state of the Check for updates window.
enum Stage {
    Checking,
    UpToDate,
    Available(Release),
    Downloading { release: Release, done: u64 },
    Restarting,
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    stage: Option<Stage>,
    work: Option<Receiver<Progress>>,
}

impl Updater {
    /// Help → Check for updates.
    pub fn check(&mut self, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Progress::Checked(fetch_latest()));
            ctx.request_repaint();
        });
        self.stage = Some(Stage::Checking);
        self.work = Some(rx);
    }

    fn download(&mut self, ctx: &egui::Context, release: Release) {
        let Install::AppImage(current) = install() else { return };
        let Some(asset) = release.appimage.clone() else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = download_and_swap(&asset, &current, &tx, &ctx);
            let _ = tx.send(Progress::Ready(result));
            ctx.request_repaint();
        });
        self.stage = Some(Stage::Downloading { release, done: 0 });
        self.work = Some(rx);
    }

    /// Shows the window while it is open. Returns true when the app should
    /// close because the new version has been started.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        if let Some(rx) = &self.work {
            while let Ok(progress) = rx.try_recv() {
                match progress {
                    Progress::Checked(Ok(release)) if is_newer(&release.version, CURRENT) => self.stage = Some(Stage::Available(release)),
                    Progress::Checked(Ok(_)) => self.stage = Some(Stage::UpToDate),
                    Progress::Checked(Err(e)) => self.stage = Some(Stage::Failed(e)),
                    Progress::Downloaded { done: n } => {
                        if let Some(Stage::Downloading { done, .. }) = &mut self.stage {
                            *done = n;
                        }
                    }
                    Progress::Ready(Ok(path)) => {
                        let restarted = std::process::Command::new(&path).args(std::env::args_os().skip(1)).spawn();
                        self.stage = Some(match restarted {
                            Ok(_) => Stage::Restarting,
                            Err(e) => Stage::Failed(format!("The new version is in place but could not be started ({e}). Close the app and open it again.")),
                        });
                    }
                    Progress::Ready(Err(e)) => self.stage = Some(Stage::Failed(e)),
                }
            }
        }
        if matches!(self.stage, Some(Stage::Restarting)) {
            return true;
        }
        let Some(stage) = &self.stage else { return false };
        let mut open = true;
        let mut start_download = None;
        egui::Window::new("Check for updates")
            .open(&mut open)
            .collapsible(false)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!("This is version {CURRENT}."));
                match stage {
                    Stage::Checking => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Asking GitHub for the latest version…");
                        });
                    }
                    Stage::UpToDate => {
                        ui.label("You have the latest version.");
                    }
                    Stage::Failed(e) => {
                        ui.colored_label(ui.visuals().warn_fg_color, e);
                        ui.hyperlink_to("Open the releases page", format!("https://github.com/{REPOSITORY}/releases/latest"));
                    }
                    Stage::Available(release) | Stage::Downloading { release, .. } => {
                        ui.heading(format!("Version {} is available", release.version));
                        ui.hyperlink_to("Open the release page", &release.page);
                        egui::ScrollArea::vertical().id_salt("release_notes").max_height(320.0).show(ui, |ui| {
                            notes(ui, &release.notes);
                        });
                        ui.separator();
                        if let Stage::Downloading { done, .. } = stage {
                            let total = release.appimage.as_ref().map(|a| a.size).unwrap_or(0).max(1);
                            ui.add(egui::ProgressBar::new(*done as f32 / total as f32).show_percentage());
                            ui.label("Downloading the new version…");
                        } else {
                            match (install(), &release.appimage) {
                                (Install::AppImage(path), Some(_)) => {
                                    if ui
                                        .button("Update now")
                                        .on_hover_text(format!(
                                            "Downloads the new version, keeps this one as {}.old, and restarts.",
                                            path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
                                        ))
                                        .clicked()
                                    {
                                        start_download = Some(release.clone());
                                    }
                                }
                                (Install::AppImage(_), None) => {
                                    ui.label("This release has no AppImage yet; please download it from the release page.");
                                }
                                (Install::Flatpak, _) => {
                                    ui.label("This is the Flatpak version: update it in your software centre, with `flatpak update`, or by installing the new .flatpak file from the release page.");
                                }
                                (Install::Other, _) => {
                                    ui.label("Download the new version from the release page.");
                                }
                            }
                        }
                    }
                    Stage::Restarting => {}
                }
            });
        if let Some(release) = start_download {
            self.download(ctx, release);
        }
        let downloading = matches!(self.stage, Some(Stage::Downloading { .. }));
        if !open && !downloading {
            self.stage = None;
            self.work = None;
        }
        false
    }
}

/// Release notes, with their Markdown headings and bold made plain.
fn notes(ui: &mut egui::Ui, text: &str) {
    for line in text.lines() {
        let line = line.trim_end();
        if let Some(heading) = line.strip_prefix("## ").or_else(|| line.strip_prefix("### ")) {
            ui.add_space(4.0);
            ui.strong(heading.replace("**", ""));
        } else if !line.is_empty() {
            let plain = line.replace("**", "").replace('`', "");
            let plain = plain.strip_prefix("- ").map(|l| format!("• {l}")).unwrap_or(plain);
            ui.add(egui::Label::new(plain).wrap());
        }
    }
}

fn download_and_swap(asset: &Asset, current: &Path, tx: &Sender<Progress>, ctx: &egui::Context) -> Result<PathBuf, String> {
    let dir = current.parent().ok_or("The app's folder could not be found.")?;
    let partial = dir.join(format!("{}.download", current.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
    let response = agent()
        .get(&asset.url)
        .set("User-Agent", concat!("X Recipe Bench/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("Could not download the new version ({e})."))?;
    let mut reader = response.into_reader().take(asset.size.max(1) + 1024 * 1024);
    let mut file = std::fs::File::create(&partial).map_err(|e| format!("Could not save the download next to the app ({e}). Is its folder writable?"))?;
    let mut buffer = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buffer).map_err(|e| format!("The download stopped ({e})."))?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut file, &buffer[..n]).map_err(|e| format!("Could not save the download ({e})."))?;
        done += n as u64;
        let _ = tx.send(Progress::Downloaded { done });
        ctx.request_repaint();
    }
    drop(file);
    if let Err(e) = verify(&partial, asset) {
        let _ = std::fs::remove_file(&partial);
        return Err(e);
    }
    swap_in(current, &partial).inspect_err(|_| {
        let _ = std::fs::remove_file(&partial);
    })?;
    Ok(current.to_path_buf())
}

/// The address of a new GitHub issue (the problem form) with the version,
/// system, camera and the last lines of the Log filled in.
pub fn problem_report_url(camera: &str, log: &[String]) -> String {
    let system = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|v| v.trim_matches('"').to_string())))
        .unwrap_or_else(|| std::env::consts::OS.to_string());
    let kind = match install() {
        Install::AppImage(_) => "AppImage",
        Install::Flatpak => "Flatpak",
        Install::Other => "built from source or other",
    };
    let setup = format!("X Recipe Bench {CURRENT} ({kind})\nSystem: {system}\nCamera: {camera}");
    // Addresses are kept short enough for browsers: the last lines only.
    let mut lines: Vec<&String> = log.iter().rev().take(40).collect();
    lines.reverse();
    let mut log_text = lines.iter().map(|l| l.as_str()).collect::<Vec<_>>().join("\n");
    while log_text.len() > 5000 {
        log_text = log_text.split_once('\n').map(|(_, rest)| rest.to_string()).unwrap_or_default();
    }
    format!(
        "https://github.com/{REPOSITORY}/issues/new?template=problem.yml&setup={}&log={}",
        encode(&setup),
        encode(&log_text)
    )
}

/// Percent-encoding for a query value.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("v0.24.0", "0.23.1"));
        assert!(is_newer("0.23.10", "0.23.9"));
        assert!(!is_newer("v0.23.1", "0.23.1"));
        assert!(!is_newer("0.22.0", "0.23.1"));
    }

    #[test]
    fn githubs_answer_is_read() {
        let json = r###"{"tag_name":"v0.24.0","body":"## New\r\n- **Update** button","html_url":"https://github.com/x/y/releases/tag/v0.24.0",
            "assets":[{"name":"X-Recipe-Bench-0.24.0-windows-x86_64-experimental.exe","browser_download_url":"https://e","size":5},
                      {"name":"X-Recipe-Bench-0.24.0-x86_64.AppImage","browser_download_url":"https://a","size":123,"digest":"sha256:ABCD"}]}"###;
        let r = parse_release(json).unwrap();
        assert_eq!(r.version, "0.24.0");
        assert_eq!(r.notes, "## New\n- **Update** button");
        let a = r.appimage.unwrap();
        assert_eq!((a.url.as_str(), a.size, a.sha256.as_deref()), ("https://a", 123, Some("abcd")));
    }

    #[test]
    fn only_a_matching_appimage_is_swapped_in_and_the_old_one_is_kept() {
        let dir = std::env::temp_dir().join(format!("xrb-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let current = dir.join("X-Recipe-Bench.AppImage");
        std::fs::write(&current, b"old").unwrap();
        let mut new = b"\x7fELF\x02\x01\x01\x00AI\x02".to_vec();
        new.extend_from_slice(&[0u8; 20]);
        let download = dir.join("new.download");
        std::fs::write(&download, &new).unwrap();
        let sha: String = sha2::Sha256::digest(&new).iter().map(|b| format!("{b:02x}")).collect();
        let asset = Asset { name: "x".into(), url: "u".into(), size: new.len() as u64, sha256: Some(sha) };
        verify(&download, &asset).unwrap();
        assert!(verify(&download, &Asset { sha256: Some("00".into()), ..asset.clone() }).is_err());
        assert!(verify(&download, &Asset { size: 3, ..asset.clone() }).is_err());
        std::fs::write(dir.join("not.download"), b"hello, not an appimage at all").unwrap();
        assert!(verify(&dir.join("not.download"), &Asset { size: 0, sha256: None, ..asset.clone() }).is_err());
        let backup = swap_in(&current, &download).unwrap();
        assert_eq!(std::fs::read(&backup).unwrap(), b"old");
        assert_eq!(std::fs::read(&current).unwrap(), new);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_problem_report_address_carries_the_details() {
        let url = problem_report_url("X-T4", &["Connected to the X-T4.".to_string()]);
        assert!(url.contains("template=problem.yml"));
        assert!(url.contains("X-T4") && url.contains("Connected%20to%20the%20X-T4."));
    }
}
