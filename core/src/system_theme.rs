// Whether the desktop is in light mode, for thumbnails: Explorer and file
// managers show them on the system's colours, so a light theme gets white
// thumbnails and a dark one the viewer's dark grey. Read on every request
// (it is cheap), so switching the theme needs no restart of the thumbnail
// server. Unknown (no setting found, e.g. inside a file manager's sandbox):
// light, the default of every desktop.

/// The system theme is light.
pub fn is_light() -> bool {
    imp::is_light().unwrap_or(true)
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Settings > Personalization > Colors > "Choose your default app mode".
    pub fn is_light() -> Option<bool> {
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let name = wide("AppsUseLightTheme");
        let mut value: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut value as *mut u32).cast(), &mut size)
        };
        (status == 0).then_some(value != 0)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    /// AppleInterfaceStyle is "Dark" in dark mode and absent in light mode.
    pub fn is_light() -> Option<bool> {
        let out = std::process::Command::new("defaults").args(["read", "-g", "AppleInterfaceStyle"]).output().ok()?;
        Some(!String::from_utf8_lossy(&out.stdout).to_ascii_lowercase().contains("dark"))
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::path::PathBuf;

    pub fn is_light() -> Option<bool> {
        gnome().or_else(kde).or_else(gtk)
    }

    /// GNOME 42+ (and Cinnamon, Budgie...): the dark style preference.
    fn gnome() -> Option<bool> {
        let out = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let v = String::from_utf8_lossy(&out.stdout);
        if v.contains("prefer-dark") {
            Some(false)
        } else if v.contains("prefer-light") {
            Some(true)
        } else {
            // 'default': the GTK theme decides (older GNOME, MATE, Xfce).
            None
        }
    }

    fn config_dir() -> Option<PathBuf> {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    }

    /// KDE Plasma: the window background of the colour scheme.
    fn kde() -> Option<bool> {
        let text = std::fs::read_to_string(config_dir()?.join("kdeglobals")).ok()?;
        let mut in_window = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_window = line == "[Colors:Window]";
            } else if in_window {
                if let Some(rgb) = line.strip_prefix("BackgroundNormal=") {
                    let c: Vec<f32> = rgb.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    if c.len() >= 3 {
                        return Some(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] > 128.0);
                    }
                }
            }
        }
        None
    }

    /// GTK settings: a dark preference or a theme named "...dark".
    fn gtk() -> Option<bool> {
        let env_theme = std::env::var("GTK_THEME").unwrap_or_default().to_ascii_lowercase();
        if !env_theme.is_empty() {
            return Some(!env_theme.contains("dark"));
        }
        let text = std::fs::read_to_string(config_dir()?.join("gtk-3.0/settings.ini")).ok()?;
        let mut found = None;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim().to_ascii_lowercase());
            if k == "gtk-application-prefer-dark-theme" && (v == "1" || v == "true") {
                return Some(false);
            }
            if k == "gtk-theme-name" {
                found = Some(!v.contains("dark"));
            }
        }
        found
    }
}
