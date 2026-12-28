//! Stable releases only. Signatures cover the version, platform and archive.
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    io::{self, Cursor, Read},
    path::Path,
    time::Duration,
};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

#[cfg(windows)]
const FILE: &str = "TwinKey-Windows-x64.zip";
#[cfg(target_os = "macos")]
const FILE: &str = "TwinKey-macOS-Universal.zip";
const KEY: &[u8; 32] = include_bytes!("../assets/update.pub");
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    immutable: bool,
    prerelease: bool,
    draft: bool,
}

impl Release {
    fn newer(&self, current: &Version) -> Result<bool> {
        let version = Version::parse(self.tag_name.strip_prefix('v').ok_or("Некорректный тег")?)?;
        Ok(self.immutable
            && !self.prerelease
            && !self.draft
            && version.pre.is_empty()
            && version.build.is_empty()
            && version > *current)
    }
}

fn verify(key: &[u8; 32], tag: &str, file: &str, data: &[u8], signature: &[u8]) -> Result<()> {
    let message = format!("{tag} {file} {:x}", Sha256::digest(data));
    VerifyingKey::from_bytes(key)?
        .verify_strict(message.as_bytes(), &Signature::from_slice(signature)?)?;
    Ok(())
}

pub fn check(enabled: impl Fn() -> bool) -> Result<Option<String>> {
    let agent = ureq::config::Config::builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .https_only(true)
        .max_redirects(4)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .new_agent();
    let get = |url: &str, limit| {
        agent
            .get(url)
            .header("User-Agent", "TwinKey-Updater")
            .call()?
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
    };
    let release: Release = serde_json::from_slice(&get(
        "https://api.github.com/repos/Desai0/TwinKey/releases/latest",
        512 * 1024,
    )?)?;
    if !release.newer(&Version::parse(env!("CARGO_PKG_VERSION"))?)? || !enabled() {
        return Ok(None);
    }
    let tag = release.tag_name;
    let url = format!("https://github.com/Desai0/TwinKey/releases/download/{tag}/{FILE}");
    let sig = get(&format!("{url}.sig"), 128)?;
    let bytes = get(&url, 96 * 1024 * 1024)?;
    verify(KEY, &tag, FILE, &bytes, &sig).map_err(|_| "Неверная подпись обновления")?;
    if !enabled() {
        return Ok(None);
    }
    install(bytes)?;
    Ok(Some(tag))
}

fn unpack(bytes: Vec<u8>, dest: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut remaining = 256u64 * 1024 * 1024;
    if archive.len() > 128 {
        return Err("Слишком много файлов".into());
    }
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.enclosed_name().ok_or("Недопустимый путь")?;
        if entry.is_symlink()
            || name
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err("Недопустимый объект".into());
        }
        let path = dest.join(name);
        if entry.is_dir() {
            std::fs::create_dir_all(path)?;
            continue;
        }
        std::fs::create_dir_all(path.parent().ok_or("Недопустимый путь")?)?;
        let mut file = std::fs::File::create_new(&path)?;
        let size = io::copy(&mut entry.by_ref().take(remaining + 1), &mut file)?;
        remaining = remaining
            .checked_sub(size)
            .ok_or("Превышен размер пакета")?;
        if size != entry.size() {
            return Err("Неполный файл".into());
        }
        file.sync_all()?;
    }
    Ok(())
}

#[cfg(windows)]
fn install(bytes: Vec<u8>) -> Result<()> {
    let temp = tempfile::tempdir()?;
    unpack(bytes, temp.path())?;
    self_replace::self_replace(temp.path().join("TwinKey.exe"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn install(bytes: Vec<u8>) -> Result<()> {
    use std::{ffi::CString, os::unix::fs::PermissionsExt};
    let exe = std::env::current_exe()?;
    let app = exe.ancestors().nth(3).ok_or("Приложение не установлено")?;
    if app.extension().is_none_or(|ext| ext != "app") || !exe.ends_with("Contents/MacOS/TwinKey") {
        return Err("Перенесите TwinKey.app в папку программ".into());
    }
    let temp = tempfile::tempdir_in(app.parent().ok_or("Нет папки приложения")?)?;
    unpack(bytes, temp.path())?;
    let new = temp.path().join("TwinKey.app");
    std::fs::set_permissions(
        new.join("Contents/MacOS/TwinKey"),
        std::fs::Permissions::from_mode(0o755),
    )?;
    if !std::process::Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict"])
        .arg(&new)
        .status()?
        .success()
    {
        return Err("Проверка приложения не прошла".into());
    }
    let a = CString::new(app.as_os_str().as_encoded_bytes())?;
    let b = CString::new(new.as_os_str().as_encoded_bytes())?;
    unsafe extern "C" {
        fn renamex_np(a: *const std::ffi::c_char, b: *const std::ffi::c_char, flags: u32) -> i32;
    }
    // Darwin RENAME_SWAP exchanges both bundles atomically on the same volume.
    if unsafe { renamex_np(a.as_ptr(), b.as_ptr(), 2) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_immutable_newer_stable_versions_can_install() {
        let current = Version::new(1, 9, 3);
        let mut r = Release {
            tag_name: "v1.10.0".into(),
            immutable: true,
            draft: false,
            prerelease: false,
        };
        assert!(r.newer(&current).unwrap());
        r.immutable = false;
        assert!(!r.newer(&current).unwrap());
        r.immutable = true;
        for tag in ["v1.9.3", "v1.2.0", "v2.0.0-beta.1", "v2.0.0+build"] {
            r.tag_name = tag.into();
            assert!(!r.newer(&current).unwrap());
        }
    }

    #[test]
    fn signatures_bind_platform_version_and_contents() {
        use ed25519_dalek::{Signer, SigningKey};
        let key = SigningKey::from_bytes(&[17; 32]);
        let public = key.verifying_key().to_bytes();
        let data = b"package";
        let sig = key
            .sign(format!("v2.0.0 {FILE} {:x}", Sha256::digest(data)).as_bytes())
            .to_bytes();
        assert!(verify(&public, "v2.0.0", FILE, data, &sig).is_ok());
        assert!(verify(&public, "v2.0.1", FILE, data, &sig).is_err());
        assert!(verify(&public, "v2.0.0", "other", data, &sig).is_err());
        assert!(verify(&public, "v2.0.0", FILE, b"changed", &sig).is_err());
        assert!(verify(KEY, "v2.0.0", FILE, data, &sig).is_err());
    }
}
