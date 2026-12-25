use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct FontEntry {
    pub display_name: String,
    pub path: PathBuf,
    pub is_user_font: bool,
}

pub struct FontLibrary {
    pub entries: Vec<FontEntry>,
    cache: HashMap<String, Arc<fontdue::Font>>,
    pub default_font_name: String,
}

impl FontLibrary {
    pub fn scan_system() -> Self {
        let mut entries = Vec::new();
        let mut seen = std::collections::HashSet::new();

        #[cfg(windows)]
        {
            // 1. User-installed Windows fonts first (contains proximanova_black, Morrison, RF Tone, etc.)
            if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                let user_fonts = PathBuf::from(local_app_data)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Fonts");
                scan_dir_recursive(&user_fonts, true, 2, &mut entries, &mut seen);
            }

            // 2. System Windows fonts
            if let Ok(windir) = std::env::var("WINDIR") {
                let sys_fonts = PathBuf::from(windir).join("Fonts");
                scan_dir_recursive(&sys_fonts, false, 2, &mut entries, &mut seen);
            } else {
                scan_dir_recursive(Path::new(r"C:\Windows\Fonts"), false, 2, &mut entries, &mut seen);
            }
        }

        #[cfg(not(windows))]
        {
            if let Ok(home) = std::env::var("HOME") {
                let h = PathBuf::from(home);
                scan_dir_recursive(&h.join(".local/share/fonts"), true, 4, &mut entries, &mut seen);
                scan_dir_recursive(&h.join(".fonts"), true, 4, &mut entries, &mut seen);
            }
            scan_dir_recursive(Path::new("/usr/local/share/fonts"), false, 4, &mut entries, &mut seen);
            scan_dir_recursive(Path::new("/usr/share/fonts"), false, 4, &mut entries, &mut seen);
        }

        // Sort: user fonts first, then alphabetically
        entries.sort_by(|a, b| {
            b.is_user_font
                .cmp(&a.is_user_font)
                .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
        });

        // Pick bold geometric sans fonts first (matches Windows & Linux!)
        let preferred = [
            "proximanova_black",
            "proximanova_extrabold",
            "RF Tone Black",
            "Morrison-Black",
            "proximanova_bold",
            "Product Sans Bold",
            "Montserrat",
            "SFPRODISPLAYBOLD",
            "DejaVuSans-Bold",
            "LiberationSans-Bold",
            "NotoSans-Bold",
            "Ubuntu-B",
            "Inter-Bold",
            "ariblk",
            "arialbd",
            "segoeuib",
            "impact",
        ];

        let mut default_font_name = String::new();
        for pref in preferred {
            let pref_l = pref.to_lowercase();
            if let Some(found) = entries
                .iter()
                .find(|e| e.display_name.to_lowercase().contains(&pref_l))
            {
                default_font_name = found.display_name.clone();
                break;
            }
        }
        if default_font_name.is_empty() {
            if let Some(first) = entries.first() {
                default_font_name = first.display_name.clone();
            }
        }

        Self {
            entries,
            cache: HashMap::new(),
            default_font_name,
        }
    }

    /// Best installed heavy/chunky display font for 3D extruded YouTube titles.
    pub fn preferred_chunky_3d_font(&self) -> String {
        let preferred = [
            "proximanova_black",
            "RF Tone Black",
            "Morrison-Black",
            "Product Sans Bold",
            "Montserrat",
            "Plumpfull",
            "ariblk",
            "impact",
            "DejaVuSans-Bold",
            "LiberationSans-Bold",
            "NotoSans-Bold",
        ];
        for pref in preferred {
            let pref_l = pref.to_lowercase();
            if let Some(found) = self
                .entries
                .iter()
                .find(|e| e.display_name.to_lowercase().contains(&pref_l))
            {
                return found.display_name.clone();
            }
        }
        self.default_font_name.clone()
    }

    /// Best installed Minecraft pixel / monospace font for authentic nametag plates (e.g. "Opus 5.6").
    pub fn preferred_minecraft_font(&self) -> String {
        let preferred = [
            "Minecraftia-Regular",
            "Minecraftia",
            "MultiTypePixel",
            "Minercraftory",
            "Minecrafter.Reg",
            "consolab",
            "consola",
            "DejaVuSansMono-Bold",
            "LiberationMono-Bold",
            "courbd",
        ];
        for pref in preferred {
            let pref_l = pref.to_lowercase();
            if let Some(found) = self
                .entries
                .iter()
                .find(|e| e.display_name.to_lowercase().contains(&pref_l))
            {
                return found.display_name.clone();
            }
        }
        self.default_font_name.clone()
    }

    pub fn load_font(&mut self, name: &str) -> Option<Arc<fontdue::Font>> {
        if let Some(f) = self.cache.get(name) {
            return Some(Arc::clone(f));
        }

        // Exact match first, then case-insensitive substring match
        let entry = self
            .entries
            .iter()
            .find(|e| e.display_name == name)
            .or_else(|| {
                let nl = name.to_lowercase();
                self.entries
                    .iter()
                    .find(|e| e.display_name.to_lowercase().contains(&nl))
            })
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|e| e.display_name == self.default_font_name)
            })
            .or_else(|| self.entries.first())?;

        let key = entry.display_name.clone();
        if let Some(f) = self.cache.get(&key) {
            return Some(Arc::clone(f));
        }

        let bytes = std::fs::read(&entry.path).ok()?;
        let settings = fontdue::FontSettings {
            scale: 120.0,
            ..Default::default()
        };
        let font = fontdue::Font::from_bytes(bytes, settings).ok()?;
        let arc = Arc::new(font);
        self.cache.insert(key, Arc::clone(&arc));
        if name != entry.display_name {
            self.cache.insert(name.to_string(), Arc::clone(&arc));
        }
        Some(arc)
    }
}

fn scan_dir_recursive(
    dir: &Path,
    is_user_font: bool,
    depth: u32,
    entries: &mut Vec<FontEntry>,
    seen: &mut std::collections::HashSet<String>,
) {
    if depth == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_dir_recursive(&path, is_user_font, depth - 1, entries, seen);
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase());
        if !matches!(ext.as_deref(), Some("ttf") | Some("otf")) {
            continue;
        }
        let stem = match path.file_stem().and_then(|s| s.to_str()) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => continue,
        };
        let key = stem.to_lowercase();
        if seen.insert(key) {
            entries.push(FontEntry {
                display_name: stem,
                path,
                is_user_font,
            });
        }
    }
}
