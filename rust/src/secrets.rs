//! Secret storage that reads and writes the same Fernet-encrypted file the
//! Python backend uses (`data/.secrets.enc` + `data/.secret.key`), mirrored in
//! the OS keychain (macOS Keychain / Windows Credential Manager / SecretService).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use aes::Aes128;
use base64::engine::general_purpose::URL_SAFE;
use base64::Engine;
use block_padding::Pkcs7;
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;

type Aes128CbcEnc = cbc::Encryptor<Aes128>;
type Aes128CbcDec = cbc::Decryptor<Aes128>;
type HmacSha256 = Hmac<Sha256>;

const TRADIING212_KEY: &str = "trading212_api_key";
const TRADING212_SECRET: &str = "trading212_api_secret";
const TRADING212_ENV: &str = "trading212_environment";
const APP_PASSWORD: &str = "app_password";

const KEYRING_SERVICE: &str = "divyield";

/// Keychain access can be switched off for headless runs and tests
/// (the Python equivalent is PYTHON_KEYRING_BACKEND=null.Keyring).
fn keyring_enabled() -> bool {
    match std::env::var("DIVYIELD_NO_KEYRING") {
        Ok(value) => value.is_empty() || value == "0",
        Err(_) => true,
    }
}

fn keyring_set(key: &str, value: &str) {
    if !keyring_enabled() {
        return;
    }
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, key) {
        let _ = entry.set_password(value);
    }
}

fn keyring_get(key: &str) -> Option<String> {
    if !keyring_enabled() {
        return None;
    }
    let entry = keyring::Entry::new(KEYRING_SERVICE, key).ok()?;
    entry.get_password().ok()
}

fn keyring_delete(key: &str) {
    if !keyring_enabled() {
        return;
    }
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, key) {
        let _ = entry.delete_credential();
    }
}

fn key_path() -> PathBuf {
    crate::config::data_dir().join(".secret.key")
}

fn store_path() -> PathBuf {
    crate::config::data_dir().join(".secrets.enc")
}

/// Reads the Fernet key, creating one when it is missing.
fn fernet_key() -> Vec<u8> {
    let path = key_path();
    if let Ok(bytes) = fs::read(&path) {
        let text = String::from_utf8_lossy(&bytes).trim().to_string();
        if let Ok(key) = URL_SAFE.decode(text.as_bytes()) {
            if key.len() == 32 {
                return key;
            }
        }
    }

    let mut key = vec![0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);
    let _ = fs::create_dir_all(crate::config::data_dir());
    let _ = fs::write(&path, URL_SAFE.encode(&key));
    restrict_permissions(&path);
    key
}

#[cfg(unix)]
fn restrict_permissions(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &std::path::Path) {}

/// Encrypts data the way Python's `Fernet.encrypt` does.
fn encrypt(key: &[u8], plaintext: &[u8]) -> String {
    let mut iv = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut iv);

    let mut buffer = vec![0u8; plaintext.len() + 16];
    buffer[..plaintext.len()].copy_from_slice(plaintext);
    let length = plaintext.len();
    let ciphertext = Aes128CbcEnc::new_from_slices(&key[16..], &iv)
        .expect("valid key and iv")
        .encrypt_padded_mut::<Pkcs7>(&mut buffer, length)
        .expect("padding fits")
        .to_vec();

    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut token = Vec::with_capacity(1 + 8 + 16 + ciphertext.len() + 32);
    token.push(0x80);
    token.extend_from_slice(&timestamp.to_be_bytes());
    token.extend_from_slice(&iv);
    token.extend_from_slice(&ciphertext);

    let mut mac = HmacSha256::new_from_slice(&key[..16]).expect("hmac accepts any key length");
    mac.update(&token);
    token.extend_from_slice(&mac.finalize().into_bytes());

    URL_SAFE.encode(token)
}

/// Decrypts data the way Python's `Fernet.decrypt` does.
fn decrypt(key: &[u8], token: &[u8]) -> Option<Vec<u8>> {
    let data = URL_SAFE.decode(token).ok()?;
    if data.len() < 57 || data[0] != 0x80 {
        return None;
    }

    let (body, tag) = data.split_at(data.len() - 32);
    let mut mac = HmacSha256::new_from_slice(&key[..16]).ok()?;
    mac.update(body);
    mac.verify_slice(tag).ok()?;

    let iv = &body[9..25];
    let mut ciphertext = body[25..].to_vec();
    let plaintext = Aes128CbcDec::new_from_slices(&key[16..], iv)
        .ok()?
        .decrypt_padded_mut::<Pkcs7>(&mut ciphertext)
        .ok()?;
    Some(plaintext.to_vec())
}

/// Reads the decrypted secret store; unreadable stores come back empty.
fn read_store() -> BTreeMap<String, String> {
    let Ok(bytes) = fs::read(store_path()) else {
        return BTreeMap::new();
    };
    let key = fernet_key();
    let Some(plaintext) = decrypt(&key, &bytes) else {
        return BTreeMap::new();
    };
    serde_json::from_slice(&plaintext).unwrap_or_default()
}

fn write_store(store: &BTreeMap<String, String>) {
    let key = fernet_key();
    let plaintext = serde_json::to_vec(store).unwrap_or_default();
    let token = encrypt(&key, &plaintext);
    let path = store_path();
    let _ = fs::create_dir_all(crate::config::data_dir());
    let _ = fs::write(&path, token.as_bytes());
    restrict_permissions(&path);
}

/// Masks a secret, showing only the last four characters.
pub fn mask_secret(secret: Option<&str>) -> Option<String> {
    let secret = secret?;
    if secret.is_empty() {
        return None;
    }
    if secret.chars().count() <= 4 {
        return Some("••••••••".to_string());
    }
    let tail: String = secret
        .chars()
        .skip(secret.chars().count() - 4)
        .collect();
    Some(format!("••••••••{tail}"))
}

/// Reads a secret: OS keychain first, then the encrypted fallback file.
pub fn get_secret(key: &str) -> Option<String> {
    if let Some(value) = keyring_get(key) {
        return Some(value);
    }
    read_store().get(key).cloned()
}

/// Writes a secret to the OS keychain and mirrors it into the encrypted file.
pub fn set_secret(key: &str, value: &str) {
    keyring_set(key, value);
    let mut store = read_store();
    store.insert(key.to_string(), value.to_string());
    write_store(&store);
}

/// Removes a secret from the OS keychain and the encrypted file.
pub fn delete_secret(key: &str) {
    keyring_delete(key);
    let mut store = read_store();
    if store.remove(key).is_some() {
        write_store(&store);
    }
}

pub struct Trading212Credentials {
    pub api_key: String,
    pub api_secret: String,
    pub environment: String,
}

pub fn save_trading212_credentials(api_key: &str, api_secret: Option<&str>, environment: &str) {
    set_secret(TRADIING212_KEY, api_key.trim());
    match api_secret {
        Some(secret) if !secret.trim().is_empty() => set_secret(TRADING212_SECRET, secret.trim()),
        _ => delete_secret(TRADING212_SECRET),
    }
    set_secret(TRADING212_ENV, &environment.trim().to_lowercase());
}

pub fn get_trading212_credentials() -> Option<Trading212Credentials> {
    let api_key = get_secret(TRADIING212_KEY)?;
    if api_key.is_empty() {
        return None;
    }
    Some(Trading212Credentials {
        api_key,
        api_secret: get_secret(TRADING212_SECRET).unwrap_or_default(),
        environment: get_secret(TRADING212_ENV)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "live".to_string()),
    })
}

pub fn delete_trading212_credentials() {
    delete_secret(TRADIING212_KEY);
    delete_secret(TRADING212_SECRET);
    delete_secret(TRADING212_ENV);
}

pub fn set_app_password(password: &str) {
    set_secret(APP_PASSWORD, password);
}

pub fn has_app_password() -> bool {
    get_secret(APP_PASSWORD)
        .map(|password| !password.trim().is_empty())
        .unwrap_or(false)
}

pub fn verify_app_password(password: &str) -> bool {
    match get_secret(APP_PASSWORD) {
        Some(stored) => stored == password,
        None => true,
    }
}

pub fn delete_app_password() {
    delete_secret(APP_PASSWORD);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_a_fernet_token() {
        let key = vec![7u8; 32];
        let token = encrypt(&key, b"hello world");
        assert_eq!(decrypt(&key, token.as_bytes()).as_deref(), Some(&b"hello world"[..]));
    }

    #[test]
    fn decrypts_the_python_secrets_file() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
        let Ok(key_bytes) = fs::read(dir.join(".secret.key")) else {
            return;
        };
        let key = URL_SAFE
            .decode(String::from_utf8_lossy(&key_bytes).trim().as_bytes())
            .expect("key decodes");
        assert_eq!(key.len(), 32);
        let token = fs::read(dir.join(".secrets.enc")).expect("token exists");
        let plain = decrypt(&key, &token);
        assert!(plain.is_some(), "token should decrypt");
        let plain = String::from_utf8_lossy(&plain.unwrap()).to_string();
        assert!(plain.contains("trading212_api_key"), "store should hold the key");
    }
}
