use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "dark" => Self::Dark,
            "light" => Self::Light,
            _ => Self::System,
        }
    }

    pub fn resolve_dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Dark => true,
            Self::Light => false,
        }
    }
}

/// Non-secret client UI preferences persisted locally at `~/.config/ocdesk/prefs.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prefs {
    pub theme: ThemeMode,
    pub send_on_cmd_enter: bool,
    pub prevent_sleep: bool,
    pub menu_bar_tray: bool,
}

fn prefs_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("ocdesk").join("prefs.json"))
}

impl Prefs {
    pub fn load() -> Self {
        let Some(path) = prefs_path() else {
            return Self::default();
        };
        let Ok(bytes) = std::fs::read(path) else {
            return Self::default();
        };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            return Self::default();
        };
        Self {
            theme: v["theme"]
                .as_str()
                .map(ThemeMode::from_str_lossy)
                .unwrap_or_default(),
            send_on_cmd_enter: v["send_on_cmd_enter"].as_bool().unwrap_or(false),
            prevent_sleep: v["prevent_sleep"].as_bool().unwrap_or(false),
            menu_bar_tray: v["menu_bar_tray"].as_bool().unwrap_or(false),
        }
    }

    pub fn save(&self) {
        let Some(path) = prefs_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let payload = json!({
            "theme": self.theme.as_str(),
            "send_on_cmd_enter": self.send_on_cmd_enter,
            "prevent_sleep": self.prevent_sleep,
            "menu_bar_tray": self.menu_bar_tray,
        });
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, payload.to_string()).is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }
}

#[derive(Default)]
pub struct OsHandles {
    keep_awake: Option<rune::KeepAwakeGuard>,
    tray: Option<rune::Tray>,
}

impl OsHandles {
    pub fn sync(&mut self, prefs: &Prefs, headless: bool) {
        if headless {
            return;
        }
        if prefs.prevent_sleep {
            if self.keep_awake.is_none() && rune::keep_awake_supported(rune::KeepAwakeScope::System)
            {
                self.keep_awake =
                    rune::KeepAwakeGuard::acquire(rune::KeepAwakeScope::System, "ocdesk active")
                        .ok();
            }
        } else {
            self.keep_awake = None;
        }
        if prefs.menu_bar_tray {
            if self.tray.is_none() {
                let icon = default_tray_icon();
                let spec = rune::TraySpec::new("ocdesk", "ocdesk", icon)
                    .tooltip("ocdesk — OpenCode client");
                self.tray = rune::Tray::new(spec, |_| {}).ok();
            }
        } else {
            self.tray = None;
        }
    }
}

fn default_tray_icon() -> rune::TrayIcon {
    const S: u32 = 18;
    let mut rgba = vec![0u8; (S * S * 4) as usize];
    for y in 0..S {
        for x in 0..S {
            let dx = x as f32 + 0.5 - (S as f32) * 0.5;
            let dy = y as f32 + 0.5 - (S as f32) * 0.5;
            if (dx * dx + dy * dy).sqrt() <= 6.0 {
                let i = ((y * S + x) * 4) as usize;
                rgba[i] = 255;
                rgba[i + 1] = 255;
                rgba[i + 2] = 255;
                rgba[i + 3] = 255;
            }
        }
    }
    rune::TrayIcon::rgba(S, S, rgba)
}
