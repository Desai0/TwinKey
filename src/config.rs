use crate::platform::Trigger;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Allow,
    Manual,
    Off,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sound {
    #[default]
    Silent,
    Click,
    Bell,
    Alert,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub dark_theme: bool,
    pub reduce_motion: bool,
    pub automatic: bool,
    pub instant: bool,
    pub typos: bool,
    pub capitals: bool,
    pub yo: bool,
    pub typography: bool,
    pub single: bool,
    pub double: bool,
    pub escape: bool,
    pub chord: bool,
    pub learning: bool,
    pub skip_games: bool,
    pub plain_paste: bool,
    pub mac_keys: bool,
    pub startup: bool,
    pub updates: bool,
    pub app_updates: bool,
    pub switch_sound: Sound,
    pub typo_sound: Sound,
    pub words: BTreeSet<String>,
    pub apps: BTreeMap<String, Mode>,
    pub replacements: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            dark_theme: true,
            reduce_motion: false,
            automatic: true,
            instant: true,
            typos: true,
            capitals: true,
            yo: true,
            typography: false,
            single: true,
            double: true,
            escape: true,
            chord: true,
            learning: true,
            skip_games: true,
            plain_paste: false,
            mac_keys: cfg!(target_os = "macos"),
            startup: false,
            updates: false,
            app_updates: true,
            switch_sound: Sound::Silent,
            typo_sound: Sound::Silent,
            words: Default::default(),
            apps: Default::default(),
            replacements: Default::default(),
        }
    }
}

pub fn normalize_app(app: &str) -> String {
    app.trim()
        .trim_matches('"')
        .replace('\\', "/")
        .to_lowercase()
}

impl Settings {
    pub fn mode(&self, app: &str) -> Mode {
        let path = normalize_app(app);
        let name = path.rsplit('/').next().unwrap_or("");
        if matches!(
            name,
            "" | "twinkey"
                | "twinkey.exe"
                | "app.twinkey.switcher"
                | "lado"
                | "lado.exe"
                | "app.lado.switcher"
                | "keepass.exe"
                | "keepassxc.exe"
                | "1password.exe"
                | "bitwarden.exe"
                | "com.bitwarden.desktop"
                | "com.agilebits.onepassword7"
                | "com.1password.1password"
                | "credentialuibroker.exe"
                | "logonui.exe"
                | "consent.exe"
                | "mstsc.exe"
                | "com.microsoft.rdc.macos"
        ) {
            return Mode::Off;
        }
        if let Some(&m) = self.apps.get(&path).or_else(|| self.apps.get(name)) {
            return m;
        }
        if self.skip_games
            && (path.contains("/games/")
                || path.contains("/steamapps/")
                || name.starts_with("com.jetbrains.")
                || name.starts_with("com.valvesoftware.")
                || matches!(
                    name,
                    "cmd.exe"
                        | "powershell.exe"
                        | "pwsh.exe"
                        | "windowsterminal.exe"
                        | "wezterm-gui.exe"
                        | "code.exe"
                        | "code - insiders.exe"
                        | "cursor.exe"
                        | "devenv.exe"
                        | "rider64.exe"
                        | "idea64.exe"
                        | "pycharm64.exe"
                        | "rustrover64.exe"
                        | "studio64.exe"
                        | "webstorm64.exe"
                        | "clion64.exe"
                        | "goland64.exe"
                        | "phpstorm64.exe"
                        | "sublime_text.exe"
                        | "vim.exe"
                        | "nvim.exe"
                        | "unity.exe"
                        | "unrealeditor.exe"
                        | "steam.exe"
                        | "cs2.exe"
                        | "dota2.exe"
                        | "valorant-win64-shipping.exe"
                        | "com.microsoft.vscode"
                        | "com.apple.dt.xcode"
                        | "com.apple.terminal"
                        | "com.googlecode.iterm2"
                        | "com.sublimetext.4"
                        | "dev.zed.zed"
                        | "com.todesktop.230313mzl4w4u92"
                ))
        {
            return Mode::Manual;
        }
        Mode::Allow
    }

    pub fn allows(&self, app: &str, trigger: Trigger) -> bool {
        if !self.enabled {
            return false;
        }
        let mode = self.mode(app);
        if mode == Mode::Off {
            return false;
        }
        match trigger {
            Trigger::Switch => self.single,
            Trigger::Reject => self.escape && mode == Mode::Allow,
            Trigger::Convert | Trigger::DoubleShift => self.double,
            Trigger::Toggle => self.chord,
            Trigger::Erase => mode == Mode::Allow && self.automatic && self.learning,
            Trigger::Input => {
                mode == Mode::Allow
                    && self.automatic
                    && (self.instant || self.learning || self.typography)
            }
            Trigger::Boundary => mode == Mode::Allow && self.automatic,
        }
    }
}

pub fn directory() -> io::Result<PathBuf> {
    // Keep existing profiles in place so personal rules survive the rename.
    if let Some(old) = directories::ProjectDirs::from("app", "Lado", "Lado")
        && old.config_local_dir().join("settings.json").is_file()
    {
        return Ok(old.config_local_dir().to_owned());
    }
    let path = directories::ProjectDirs::from("app", "TwinKey", "TwinKey")
        .ok_or_else(|| io::Error::other("У пользователя нет каталога настроек"))?
        .config_local_dir()
        .to_owned();
    std::fs::create_dir_all(&path)?;
    Ok(path)
}

pub fn read_settings(dir: &Path) -> io::Result<Settings> {
    match std::fs::read(dir.join("settings.json")) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(e),
    }
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub fn save(dir: &Path, config: &Settings) -> io::Result<()> {
    atomic_write(
        &dir.join("settings.json"),
        &serde_json::to_vec_pretty(config)?,
    )
}

#[cfg(windows)]
pub fn startup(enabled: bool) -> io::Result<()> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
    let id = if key.get_value::<String, _>("Lado").is_ok() {
        "Lado"
    } else {
        "TwinKey"
    };
    if enabled {
        let exe = std::env::current_exe()?;
        key.set_value(id, &format!("\"{}\" --background", exe.display()))
    } else {
        match key.delete_value(id) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}

#[cfg(target_os = "macos")]
pub fn startup(enabled: bool) -> io::Result<()> {
    let dir = directories::BaseDirs::new()
        .ok_or_else(|| io::Error::other("Нет домашней папки"))?
        .home_dir()
        .join("Library/LaunchAgents");
    let label = if dir.join("app.lado.switcher.plist").exists() {
        "app.lado.switcher"
    } else {
        "app.twinkey.switcher"
    };
    let path = dir.join(format!("{label}.plist"));
    if enabled {
        std::fs::create_dir_all(&dir)?;
        let exe = std::env::current_exe()?
            .to_string_lossy()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        atomic_write(
            &path,
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>{label}</string>
<key>ProgramArguments</key><array><string>{exe}</string><string>--background</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>"#
            )
            .as_bytes(),
        )
    } else {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}
