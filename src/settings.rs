use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub language: String,
    pub format: String,
    pub last_project: String,
    pub first_run: bool,
}
impl Default for Settings {
    fn default() -> Self {
        let locale = detected_locale().to_lowercase();
        let language = if locale.starts_with("es") {
            "es"
        } else if locale.starts_with("pt") {
            "pt"
        } else if locale.starts_with("en") {
            "en"
        } else {
            "en"
        };
        Self {
            theme: "system".into(),
            language: language.into(),
            format: "WAV".into(),
            last_project: String::new(),
            first_run: true,
        }
    }
}

fn detected_locale() -> String {
    if let Ok(locale) = std::env::var("LANG") {
        return locale;
    }
    #[cfg(target_os = "windows")]
    {
        let mut name = [0u16; 85];
        let len = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut name) };
        if len > 0 {
            return String::from_utf16_lossy(&name[..len as usize]);
        }
    }
    "pt-BR".into()
}
impl Settings {
    fn path() -> PathBuf {
        let root = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        root.join("NarraRust").join("settings.json")
    }
    pub fn load() -> Self {
        let path = Self::path();
        let mut settings: Self = fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if settings.language == "auto" {
            settings.language = Self::default().language;
        }
        settings
    }
    pub fn save(&self) {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(data) = serde_json::to_vec_pretty(self) {
            let _ = fs::write(path, data);
        }
    }
    pub fn light_mode(&self) -> bool {
        self.theme == "light" || (self.theme == "system" && system_light_mode())
    }
    pub fn text(&self, pt: &str, en: &str, es: &str) -> String {
        crate::strings::lookup(&self.language, pt).unwrap_or_else(|| match self.language.as_str() {
            "pt" => pt.to_owned(),
            "es" => es.to_owned(),
            _ => en.to_owned(),
        })
    }
    pub fn theme_label(&self) -> String {
        let pt = match self.theme.as_str() {
            "light" => "Claro",
            "dark" => "Escuro",
            _ => "Seguir sistema",
        };
        let en = match self.theme.as_str() {
            "light" => "Light",
            "dark" => "Dark",
            _ => "Follow system",
        };
        let es = match self.theme.as_str() {
            "light" => "Claro",
            "dark" => "Oscuro",
            _ => "Seguir sistema",
        };
        self.text(pt, en, es)
    }
    pub fn language_label(&self) -> &str {
        match self.language.as_str() {
            "en" => "English",
            "es" => "Español",
            "pt" => "Português",
            _ => "English",
        }
    }
}

fn system_light_mode() -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows::{core::PCWSTR, Win32::System::Registry::*};
        let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
            .encode_utf16()
            .collect();
        let value_name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
        let mut value = 1u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(value_name.as_ptr()),
                RRF_RT_REG_DWORD,
                None,
                Some((&mut value as *mut u32).cast()),
                Some(&mut size),
            )
        };
        return result.is_ok() && value != 0;
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}
