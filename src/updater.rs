use crate::projects;
use eframe::egui;
use serde::Deserialize;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_OWNER: &str = "MichaelStetson";
pub const REPO_NAME: &str = "Thumbnail-Maker";

#[cfg(windows)]
const ASSET_NAME: &str = "AutoThumbnailMaker.exe";
#[cfg(not(windows))]
const ASSET_NAME: &str = "AutoThumbnailMaker-linux-x86_64";

#[derive(Debug, Clone)]
pub struct ReleaseUpdate {
    pub tag: String,
    pub version: String,
    pub title: String,
    pub notes: String,
    pub html_url: String,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size: u64,
}

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    CheckResult {
        manual: bool,
        result: Result<Option<ReleaseUpdate>, String>,
    },
    DownloadProgress {
        downloaded: u64,
        total: u64,
    },
    InstallReady,
    InstallError(String),
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Remove leftover `.old` / `.update.tmp` files next to the running executable from a prior update.
pub fn cleanup_old_binary() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old_path = old_backup_path(&exe);
    if old_path.exists() {
        let _ = fs::remove_file(&old_path);
    }
    let tmp_path = temp_download_path(&exe);
    if tmp_path.exists() {
        let _ = fs::remove_file(&tmp_path);
    }
}

fn old_backup_path(exe: &Path) -> PathBuf {
    let mut name = exe
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| "AutoThumbnailMaker".into());
    name.push(".old");
    exe.with_file_name(name)
}

fn temp_download_path(exe: &Path) -> PathBuf {
    let mut name = exe
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| "AutoThumbnailMaker".into());
    name.push(".update.tmp");
    exe.with_file_name(name)
}

pub fn skipped_version_path() -> PathBuf {
    let root = projects::projects_root_dir();
    root.parent()
        .map(|p| p.join("skipped_update.txt"))
        .unwrap_or_else(|| root.join("skipped_update.txt"))
}

pub fn read_skipped_version() -> Option<String> {
    let s = fs::read_to_string(skipped_version_path()).ok()?;
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn write_skipped_version(tag: &str) {
    let path = skipped_version_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, tag.trim());
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw.trim().trim_start_matches(['v', 'V']);
    let core = cleaned.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let major: u64 = parts.next()?.parse().ok()?;
    let minor: u64 = parts.next().unwrap_or("0").parse().ok()?;
    let patch: u64 = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer(remote: &str, current: &str) -> bool {
    match (parse_semver(remote), parse_semver(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn open_url_in_browser(url: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

fn validate_executable_header(prefix: &[u8]) -> bool {
    #[cfg(windows)]
    {
        prefix.len() >= 2 && prefix[0] == b'M' && prefix[1] == b'Z'
    }
    #[cfg(not(windows))]
    {
        prefix.len() >= 4 && &prefix[0..4] == b"\x7fELF"
    }
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .user_agent(&format!("AutoThumbnailMaker/{CURRENT_VERSION}"))
        .build()
}

fn check_latest_release() -> Result<Option<ReleaseUpdate>, String> {
    let url = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest");
    let agent = http_agent();
    let resp = agent
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Network error: {e}"))?;

    let release: GithubRelease = resp
        .into_json()
        .map_err(|e| format!("Invalid GitHub response: {e}"))?;

    if release.draft || release.prerelease {
        return Ok(None);
    }

    if !is_newer(&release.tag_name, CURRENT_VERSION) {
        return Ok(None);
    }

    let asset = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(ASSET_NAME))
        .or_else(|| {
            #[cfg(windows)]
            {
                release
                    .assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
            }
            #[cfg(not(windows))]
            {
                release
                    .assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().contains("linux"))
            }
        })
        .ok_or_else(|| format!("Release {} has no {ASSET_NAME} binary yet", release.tag_name))?;

    let clean_ver = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let title = if release.name.trim().is_empty() {
        format!("Version {}", release.tag_name)
    } else {
        release.name.trim().to_string()
    };

    Ok(Some(ReleaseUpdate {
        tag: release.tag_name,
        version: clean_ver,
        title,
        notes: release.body.trim().to_string(),
        html_url: if release.html_url.is_empty() {
            format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/releases/latest")
        } else {
            release.html_url
        },
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        asset_size: asset.size,
    }))
}

pub fn spawn_check(ctx: egui::Context, manual: bool) -> mpsc::Receiver<UpdateEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = check_latest_release();
        let _ = tx.send(UpdateEvent::CheckResult { manual, result });
        ctx.request_repaint();
    });
    rx
}

pub fn spawn_download_and_install(
    ctx: egui::Context,
    update: ReleaseUpdate,
) -> mpsc::Receiver<UpdateEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        match download_and_replace(&ctx, &tx, &update) {
            Ok(()) => {
                let _ = tx.send(UpdateEvent::InstallReady);
            }
            Err(e) => {
                let _ = tx.send(UpdateEvent::InstallError(e));
            }
        }
        ctx.request_repaint();
    });
    rx
}

fn download_and_replace(
    ctx: &egui::Context,
    tx: &mpsc::Sender<UpdateEvent>,
    update: &ReleaseUpdate,
) -> Result<(), String> {
    let current_exe =
        std::env::current_exe().map_err(|e| format!("Cannot locate running executable: {e}"))?;
    let tmp_path = temp_download_path(&current_exe);
    let _ = fs::remove_file(&tmp_path);

    let agent = http_agent();
    let resp = agent
        .get(&update.download_url)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    let content_len = resp
        .header("Content-Length")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(update.asset_size);

    let mut reader = resp.into_reader();
    let mut file = File::create(&tmp_path).map_err(|e| {
        format!(
            "Cannot write update next to app ({}): {e}",
            tmp_path.display()
        )
    })?;

    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut header = [0u8; 4];
    let mut header_filled = 0usize;

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        if header_filled < 4 {
            let take = (4 - header_filled).min(n);
            header[header_filled..header_filled + take].copy_from_slice(&buf[..take]);
            header_filled += take;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Failed writing update file: {e}"))?;
        downloaded += n as u64;
        let _ = tx.send(UpdateEvent::DownloadProgress {
            downloaded,
            total: content_len.max(downloaded),
        });
        ctx.request_repaint();
    }
    file.flush()
        .map_err(|e| format!("Failed flushing update file: {e}"))?;
    drop(file);

    if downloaded < 512 * 1024 || !validate_executable_header(&header[..header_filled]) {
        let _ = fs::remove_file(&tmp_path);
        return Err("Downloaded file is not a valid executable binary".to_string());
    }

    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&tmp_path, perms)
            .map_err(|e| format!("Failed setting executable permissions: {e}"))?;
        fs::rename(&tmp_path, &current_exe).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("Failed replacing executable: {e}")
        })?;
    }

    #[cfg(windows)]
    {
        let old_path = old_backup_path(&current_exe);
        let _ = fs::remove_file(&old_path);
        fs::rename(&current_exe, &old_path).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("Cannot replace running .exe (try moving it out of a protected folder): {e}")
        })?;
        if let Err(e) = fs::rename(&tmp_path, &current_exe) {
            let _ = fs::rename(&old_path, &current_exe);
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("Failed finalizing update: {e}"));
        }
    }

    std::process::Command::new(&current_exe)
        .spawn()
        .map_err(|e| format!("Updated successfully, but failed to relaunch: {e}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison() {
        assert_eq!(parse_semver("v1.4.0"), Some((1, 4, 0)));
        assert_eq!(parse_semver("1.3.12-beta.1"), Some((1, 3, 12)));
        assert!(is_newer("v1.4.0", "1.3.0"));
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(is_newer("v2.0.0", "1.99.99"));
        assert!(!is_newer("v1.4.0", "1.4.0"));
        assert!(!is_newer("v1.3.9", "1.4.0"));
    }

    #[test]
    fn test_executable_header_check() {
        #[cfg(windows)]
        {
            assert!(validate_executable_header(b"MZ\x90\x00"));
            assert!(!validate_executable_header(b"<!DO"));
        }
        #[cfg(not(windows))]
        {
            assert!(validate_executable_header(b"\x7fELF"));
            assert!(!validate_executable_header(b"<!DO"));
        }
    }
}
