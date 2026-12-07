use crate::model::ThumbnailProject;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub id: String,
    pub name: String,
    pub updated_unix: u64,
    pub has_bg: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedProjectFile {
    meta: ProjectMeta,
    project: ThumbnailProject,
}

#[derive(Debug, Clone)]
pub struct ProjectSummary {
    pub meta: ProjectMeta,
    pub dir: PathBuf,
    pub thumb_path: PathBuf,
}

pub fn projects_root_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata)
                .join("AutoThumbnailMaker")
                .join("projects");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg)
                    .join("AutoThumbnailMaker")
                    .join("projects");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("AutoThumbnailMaker")
                .join("projects");
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        exe.parent()
            .unwrap_or_else(|| Path::new("."))
            .join("projects")
    } else {
        PathBuf::from("projects")
    }
}

pub fn open_folder_in_file_manager(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(dir).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn make_project_id(name: &str) -> String {
    let ts = now_unix();
    let slug: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(24)
        .collect();
    let slug = if slug.is_empty() {
        "thumb".to_string()
    } else {
        slug.to_lowercase()
    };
    format!("{ts}_{slug}")
}

pub fn list_projects() -> Vec<ProjectSummary> {
    let root = projects_root_dir();
    let Ok(rd) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let json_path = dir.join("project.json");
        if let Ok(s) = std::fs::read_to_string(&json_path) {
            if let Ok(saved) = serde_json::from_str::<SavedProjectFile>(&s) {
                let thumb_path = dir.join("thumb.png");
                items.push(ProjectSummary {
                    meta: saved.meta,
                    dir,
                    thumb_path,
                });
            }
        }
    }
    // Most recently updated first
    items.sort_by(|a, b| b.meta.updated_unix.cmp(&a.meta.updated_unix));
    items
}

pub fn save_project(
    existing_id: Option<&str>,
    name: &str,
    project: &ThumbnailProject,
    source_bg: Option<&RgbaImage>,
    preview_img: &RgbaImage,
) -> Result<ProjectMeta, String> {
    let root = projects_root_dir();
    std::fs::create_dir_all(&root).map_err(|e| format!("Failed creating projects folder: {e}"))?;

    let clean_name = if name.trim().is_empty() {
        "Untitled Thumbnail".to_string()
    } else {
        name.trim().to_string()
    };
    let id = existing_id
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| make_project_id(&clean_name));

    let dir = root.join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Failed creating project dir: {e}"))?;

    // Save background PNG so clipboard-pasted or moved screenshots always reopen cleanly
    let bg_path = dir.join("bg.png");
    let has_bg = if let Some(bg) = source_bg {
        bg.save(&bg_path)
            .map_err(|e| format!("Failed saving project background: {e}"))?;
        true
    } else {
        let _ = std::fs::remove_file(&bg_path);
        false
    };

    // Save crisp 480x270 gallery thumbnail preview
    let thumb = image::imageops::resize(
        preview_img,
        480,
        270,
        image::imageops::FilterType::Triangle,
    );
    thumb
        .save(dir.join("thumb.png"))
        .map_err(|e| format!("Failed saving project thumbnail: {e}"))?;

    let meta = ProjectMeta {
        id,
        name: clean_name,
        updated_unix: now_unix(),
        has_bg,
    };

    let saved = SavedProjectFile {
        meta: meta.clone(),
        project: project.clone(),
    };
    let json = serde_json::to_string_pretty(&saved).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("project.json"), json)
        .map_err(|e| format!("Failed writing project.json: {e}"))?;

    Ok(meta)
}

pub fn load_project(dir: &Path) -> Result<(ProjectMeta, ThumbnailProject, Option<RgbaImage>), String> {
    let s = std::fs::read_to_string(dir.join("project.json"))
        .map_err(|e| format!("Failed reading project.json: {e}"))?;
    let saved: SavedProjectFile =
        serde_json::from_str(&s).map_err(|e| format!("Corrupt project.json: {e}"))?;

    let bg_path = dir.join("bg.png");
    let bg = if saved.meta.has_bg && bg_path.is_file() {
        Some(
            image::open(&bg_path)
                .map_err(|e| format!("Failed loading project background: {e}"))?
                .to_rgba8(),
        )
    } else {
        None
    };

    Ok((saved.meta, saved.project, bg))
}

pub fn rename_project(dir: &Path, new_name: &str) -> Result<(), String> {
    let clean = new_name.trim();
    if clean.is_empty() {
        return Err("Project name cannot be empty".to_string());
    }
    let json_path = dir.join("project.json");
    let s = std::fs::read_to_string(&json_path).map_err(|e| e.to_string())?;
    let mut saved: SavedProjectFile = serde_json::from_str(&s).map_err(|e| e.to_string())?;
    saved.meta.name = clean.to_string();
    saved.meta.updated_unix = now_unix();
    let out = serde_json::to_string_pretty(&saved).map_err(|e| e.to_string())?;
    std::fs::write(&json_path, out).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn duplicate_project(dir: &Path) -> Result<ProjectMeta, String> {
    let (meta, proj, bg) = load_project(dir)?;
    let new_name = format!("{} (Copy)", meta.name);
    let thumb_img = image::open(dir.join("thumb.png"))
        .map(|i| i.to_rgba8())
        .unwrap_or_else(|_| RgbaImage::new(480, 270));
    save_project(None, &new_name, &proj, bg.as_ref(), &thumb_img)
}

pub fn delete_project(dir: &Path) -> Result<(), String> {
    std::fs::remove_dir_all(dir).map_err(|e| format!("Failed deleting project: {e}"))
}

pub fn format_relative_time(updated_unix: u64) -> String {
    let now = now_unix();
    let diff = now.saturating_sub(updated_unix);
    if diff < 60 {
        "Just now".to_string()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
    }
}
