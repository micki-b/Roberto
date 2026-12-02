//! What to redact, remembered between sessions if the person wants that.
//! Encrypted; the key is in the Keychain (Mac) or Credential Manager (Windows).

use std::path::PathBuf;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use redactor_core::session::Settings;

type Fail = String;

/// Where the key is, for messages.
const STORE: &str = if cfg!(windows) { "Credential Manager" } else { "Keychain" };

/// Tests and demonstrations must not see what the person saved.
fn off() -> bool {
    std::env::var_os("REDACTOR_NO_SAVED").is_some()
}

fn file() -> Option<PathBuf> {
    if off() {
        return None;
    }
    let dir = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support")
    };
    Some(dir.join("Redactor").join("saved.bin"))
}

fn entry() -> Result<keyring::Entry, Fail> {
    if off() {
        return Err("Saving is turned off in this copy.".into());
    }
    let sandbox = std::env::var("APP_SANDBOX_CONTAINER_ID").ok();
    keyring::Entry::new(&service(sandbox.as_deref()), "saved-lists")
        .map_err(|e| format!("{STORE}: {e}"))
}

/// A sandboxed copy has its own saved list, so it needs its own key: forgetting
/// there must not delete the key of the other copy's list.
fn service(sandbox: Option<&str>) -> String {
    sandbox.map_or_else(|| "Redactor".into(), |id| format!("Redactor ({id})"))
}

fn key(create: bool) -> Result<[u8; 32], Fail> {
    let e = entry()?;
    match e.get_secret() {
        Ok(k) => k.try_into().map_err(|_| "The saved key is damaged.".into()),
        Err(keyring::Error::NoEntry) if create => {
            let mut k = [0u8; 32];
            getrandom::fill(&mut k).map_err(|e| e.to_string())?;
            e.set_secret(&k).map_err(|e| format!("{STORE}: {e}"))?;
            Ok(k)
        }
        Err(e) => Err(format!("{STORE}: {e}")),
    }
}

pub fn exists() -> bool {
    file().is_some_and(|f| f.is_file())
}

pub fn seal(key: &[u8; 32], plain: &[u8]) -> Result<Vec<u8>, Fail> {
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let sealed = ChaCha20Poly1305::new(&Key::from(*key))
        .encrypt(&Nonce::from(nonce), plain)
        .map_err(|_| "Encrypting failed.".to_string())?;
    Ok([nonce.to_vec(), sealed].concat())
}

pub fn open(key: &[u8; 32], data: &[u8]) -> Result<Vec<u8>, Fail> {
    if data.len() < 12 {
        return Err("The saved list is damaged.".into());
    }
    let (nonce, sealed) = data.split_at(12);
    let nonce = Nonce::try_from(nonce).map_err(|_| "The saved list is damaged.")?;
    ChaCha20Poly1305::new(&Key::from(*key))
        .decrypt(&nonce, sealed)
        .map_err(|_| "The saved list can't be decrypted.".into())
}

pub fn save(s: &Settings) -> Result<(), Fail> {
    let f = file().ok_or("No folder for the saved list.")?;
    let plain = serde_json::to_vec(s).map_err(|e| e.to_string())?;
    let data = seal(&key(true)?, &plain)?;
    if let Some(dir) = f.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = f.with_extension("tmp");
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &f).map_err(|e| e.to_string())
}

pub fn load() -> Result<Option<Settings>, Fail> {
    let Some(f) = file().filter(|f| f.is_file()) else {
        return Ok(None);
    };
    let data = std::fs::read(f).map_err(|e| e.to_string())?;
    let plain = open(&key(false)?, &data)?;
    serde_json::from_slice(&plain)
        .map(Some)
        .map_err(|_| "The saved list is from another version.".into())
}

pub fn forget() -> Result<(), Fail> {
    if let Some(f) = file().filter(|f| f.is_file()) {
        std::fs::remove_file(f).map_err(|e| e.to_string())?;
    }
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("{STORE}: {e}")),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_key_for_each_copy() {
        assert_eq!(super::service(None), "Redactor");
        assert_eq!(super::service(Some("a.b")), "Redactor (a.b)");
    }

    #[test]
    fn sealed_and_opened() {
        let k = [7; 32];
        let s = super::seal(&k, b"219-09-9999").unwrap();
        assert!(!s.windows(6).any(|w| w == b"219-09"));
        assert_eq!(super::open(&k, &s).unwrap(), b"219-09-9999");
        assert!(super::open(&[8; 32], &s).is_err());
    }
}
