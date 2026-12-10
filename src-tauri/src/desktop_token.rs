//! Claude Desktop OAuth token (Electron/Chromium os_crypt). Windows (DPAPI + AES-GCM) and macOS
//! (Keychain safeStorage + AES-128-CBC) last-resort source.
//! Crypto and parsing are platform-independent so they can be unit-tested anywhere.

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};
use zeroize::Zeroizing;

const V10: &[u8] = b"v10";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

/// Decrypt an os_crypt `v10` blob (base64): `v10` + 12-byte nonce + ciphertext + 16-byte tag.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn decrypt_v10(key: &[u8], blob_b64: &str) -> Option<Vec<u8>> {
    let blob = STANDARD.decode(blob_b64.trim()).ok()?;
    let rest = blob.strip_prefix(V10)?;
    if rest.len() < NONCE_LEN + TAG_LEN {
        return None;
    }
    let (nonce, ciphertext) = rest.split_at(NONCE_LEN);
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    cipher.decrypt(Nonce::from_slice(nonce), ciphertext).ok()
}

/// macOS Chromium safeStorage key: PBKDF2-HMAC-SHA1(password, "saltysalt", 1003 rounds) -> 16 bytes.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn mac_key_from_password(password: &[u8]) -> [u8; 16] {
    let mut key = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, b"saltysalt", 1003, &mut key);
    key
}

/// Decrypt a macOS os_crypt `v10` blob (base64): `v10` + AES-128-CBC (IV = 16 spaces, PKCS7).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn decrypt_v10_cbc(key: &[u8], blob_b64: &str) -> Option<Vec<u8>> {
    use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};

    let blob = STANDARD.decode(blob_b64.trim()).ok()?;
    let ciphertext = blob.strip_prefix(V10)?;
    if ciphertext.is_empty() || ciphertext.len() % 16 != 0 {
        return None;
    }
    cbc::Decryptor::<aes::Aes128>::new_from_slices(key, &[0x20; 16])
        .ok()?
        .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
        .ok()
}

struct TokenCandidate {
    token: String,
    expires_ms: Option<i64>,
    preferred: bool,
}

/// `expiresAt` / `expires_at` as epoch ms (values above 1e12 are ms, else seconds).
fn expires_ms(map: &serde_json::Map<String, Value>) -> Option<i64> {
    let raw = ["expiresAt", "expires_at"]
        .into_iter()
        .find_map(|k| map.get(k))?;
    let n = raw
        .as_f64()
        .or_else(|| raw.as_str().and_then(|s| s.trim().parse::<f64>().ok()))?;
    Some(if n > 1e12 {
        n as i64
    } else {
        (n * 1000.0) as i64
    })
}

fn collect_tokens(value: &Value, key: &str, out: &mut Vec<TokenCandidate>) {
    match value {
        Value::Object(map) => {
            let has_expiry = map.contains_key("expiresAt") || map.contains_key("expires_at");
            let scopes = match map.get("scopes") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" "),
                _ => String::new(),
            };
            let context = format!("{key} {scopes}");
            let preferred = context.contains("user:profile") || context.contains("user:inference");
            let names: &[&str] = if has_expiry {
                &["accessToken", "access_token", "token"]
            } else {
                &["accessToken", "access_token"]
            };
            if let Some(token) = names
                .iter()
                .filter_map(|n| map.get(*n).and_then(Value::as_str))
                .find(|t| !t.is_empty())
            {
                out.push(TokenCandidate {
                    token: token.to_string(),
                    expires_ms: expires_ms(map),
                    preferred,
                });
            }
            for (k, v) in map {
                collect_tokens(v, k, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| collect_tokens(v, key, out)),
        _ => {}
    }
}

/// Best token and whether it is expired: live tokens first (those with `user:profile` /
/// `user:inference` scope preferred, else first found); if all are expired, the newest.
fn pick_token(cands: &[TokenCandidate], now_ms: i64) -> Option<(String, bool)> {
    let live = || {
        cands
            .iter()
            .filter(|c| c.expires_ms.is_none_or(|e| e > now_ms))
    };
    if let Some(c) = live().find(|c| c.preferred).or_else(|| live().next()) {
        return Some((c.token.clone(), false));
    }
    cands
        .iter()
        .rev()
        .max_by_key(|c| c.expires_ms)
        .map(|c| (c.token.clone(), true))
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn find_token_at(value: &Value, now_ms: i64) -> Option<(String, bool)> {
    let mut cands = Vec::new();
    // `claudeAiOauth` first so it wins ties.
    if let Some(oauth) = value.get("claudeAiOauth") {
        collect_tokens(oauth, "claudeAiOauth", &mut cands);
    }
    collect_tokens(value, "", &mut cands);
    pick_token(&cands, now_ms)
}

#[cfg(test)]
pub(crate) fn find_access_token(value: &Value) -> Option<String> {
    find_token_at(value, now_ms()).map(|(t, _)| t)
}

/// Result of scanning a Desktop `config.json`: the token plus non-secret diagnostic notes.
pub(crate) struct ConfigScan {
    pub token: Option<String>,
    pub notes: Vec<String>,
}

fn blob_prefix(blob_b64: &str) -> String {
    STANDARD
        .decode(blob_b64.trim())
        .ok()
        .and_then(|b| b.get(..3).map(<[u8]>::to_vec))
        .filter(|p| p.iter().all(u8::is_ascii_alphanumeric))
        .and_then(|p| String::from_utf8(p).ok())
        .unwrap_or_else(|| "?".to_string())
}

/// Scan `oauth:tokenCacheV2`, then `oauth:tokenCache`, with a platform blob decryptor.
/// Notes never contain token, key or plaintext material.
pub(crate) fn scan_config(
    config_json: &str,
    decrypt: impl Fn(&str) -> Option<Vec<u8>>,
) -> ConfigScan {
    let mut notes = Vec::new();
    let Ok(config) = serde_json::from_str::<Value>(config_json) else {
        notes.push("config.json invalid json".to_string());
        return ConfigScan { token: None, notes };
    };
    let names = ["oauth:tokenCacheV2", "oauth:tokenCache"];
    let found: Vec<&str> = names
        .into_iter()
        .filter(|n| config.get(*n).is_some_and(Value::is_string))
        .collect();
    if found.is_empty() {
        let related: Vec<&str> = config
            .as_object()
            .map(|m| {
                m.keys()
                    .map(String::as_str)
                    .filter(|k| k.contains("oauth") || k.contains("token"))
                    .collect()
            })
            .unwrap_or_default();
        notes.push(format!(
            "config oauth keys missing; related keys={related:?}"
        ));
        return ConfigScan { token: None, notes };
    }
    notes.push(format!("config keys found={found:?}"));
    let now = now_ms();
    let mut expired: Option<String> = None;
    for name in found {
        let blob = config[name].as_str().unwrap_or_default();
        let prefix = blob_prefix(blob);
        if prefix == "v20" {
            notes.push(format!(
                "{name} prefix=v20 unsupported (app-bound encryption)"
            ));
            continue;
        }
        let Some(plain) = decrypt(blob).map(Zeroizing::new) else {
            notes.push(format!("{name} decrypt failed prefix={prefix}"));
            continue;
        };
        let Ok(json) = serde_json::from_slice::<Value>(&plain) else {
            notes.push(format!("{name} decrypted but not json"));
            continue;
        };
        match find_token_at(&json, now) {
            None => notes.push(format!("{name} no token field")),
            Some((token, false)) => {
                return ConfigScan {
                    token: Some(token),
                    notes,
                }
            }
            Some((token, true)) => {
                notes.push(format!("{name} token expired"));
                expired.get_or_insert(token);
            }
        }
    }
    ConfigScan {
        token: expired,
        notes,
    }
}

/// Token from Claude Desktop `config.json` text: `oauth:tokenCacheV2`, then `oauth:tokenCache`.
#[cfg(test)]
pub(crate) fn token_from_config(config_json: &str, key: &[u8]) -> Option<String> {
    token_from_config_with(config_json, |blob| decrypt_v10(key, blob))
}

/// Same as `token_from_config` with a platform-specific blob decryptor.
#[cfg(test)]
pub(crate) fn token_from_config_with(
    config_json: &str,
    decrypt: impl Fn(&str) -> Option<Vec<u8>>,
) -> Option<String> {
    scan_config(config_json, decrypt).token
}

/// Non-secret notes about a Chromium `Local State` file (key presence, app-bound encryption).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn local_state_notes(local_state_json: &str) -> Vec<String> {
    let Ok(ls) = serde_json::from_str::<Value>(local_state_json) else {
        return vec!["local_state=invalid json".to_string()];
    };
    let crypt = &ls["os_crypt"];
    let mut notes = Vec::new();
    if !crypt.is_object() {
        notes.push("local_state os_crypt=missing".to_string());
        return notes;
    }
    if !crypt["encrypted_key"].is_string() {
        notes.push("local_state encrypted_key=missing".to_string());
    }
    if crypt.get("app_bound_encrypted_key").is_some() {
        notes.push(
            "local_state os_crypt.app_bound_encrypted_key=present (Chromium app-bound v20, unsupported)"
                .to_string(),
        );
    }
    notes
}

/// Ordered candidate Claude Desktop data dirs on Windows: `%APPDATA%\Claude`, then each Store/MSIX
/// package (`%LOCALAPPDATA%\Packages\<pkg containing "claude">\LocalCache\Roaming\Claude`).
/// `packages` are the entry names under `%LOCALAPPDATA%\Packages`.
pub(crate) fn claude_data_dirs(
    appdata: Option<&Path>,
    localappdata: Option<&Path>,
    packages: &[String],
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(appdata) = appdata {
        dirs.push(appdata.join("Claude"));
    }
    if let Some(local) = localappdata {
        let mut names: Vec<&String> = packages
            .iter()
            .filter(|n| n.to_ascii_lowercase().contains("claude"))
            .collect();
        names.sort();
        for name in names {
            dirs.push(
                local
                    .join("Packages")
                    .join(name)
                    .join("LocalCache")
                    .join("Roaming")
                    .join("Claude"),
            );
        }
    }
    dirs
}

/// `claude_data_dirs` from the environment and the real `Packages` directory listing.
pub(crate) fn windows_claude_dirs() -> Vec<PathBuf> {
    let env = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let appdata = env("APPDATA").or_else(dirs::config_dir);
    let local = env("LOCALAPPDATA");
    let packages: Vec<String> = local
        .as_ref()
        .and_then(|l| std::fs::read_dir(l.join("Packages")).ok())
        .map(|rd| {
            rd.filter_map(Result::ok)
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    claude_data_dirs(appdata.as_deref(), local.as_deref(), &packages)
}

/// `Application Support` subpath of the Claude Desktop data dir, relative to the home dir (macOS).
pub(crate) const MAC_CLAUDE_DIR: &str = "Library/Application Support/Claude";

/// Result of one platform read of the Desktop token.
enum Read {
    Done(Option<String>),
    /// Another read (a pending Keychain dialog) is in flight; nothing learned, do not cache.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Busy,
}

/// Candidate Claude Desktop `config.json` files for this platform.
fn config_paths() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        windows_claude_dirs()
            .into_iter()
            .map(|d| d.join("config.json"))
            .collect()
    }
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir()
            .map(|h| vec![h.join(MAC_CLAUDE_DIR).join("config.json")])
            .unwrap_or_default()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Vec::new()
    }
}

/// Cheap check (no decrypt, no Keychain) that Claude Desktop left a `config.json`.
pub(crate) fn desktop_config_present() -> bool {
    config_paths().iter().any(|p| p.exists())
}

/// Candidate config files with their mtimes; Desktop rewrites `config.json` when it refreshes the token.
pub(crate) type Fingerprint = Vec<(PathBuf, Option<SystemTime>)>;

fn config_fingerprint() -> Fingerprint {
    config_paths()
        .into_iter()
        .map(|p| {
            let mtime = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
            (p, mtime)
        })
        .collect()
}

/// How long a failed read (Keychain denied, no token) is not retried while the files are unchanged.
const NEGATIVE_TTL: Duration = Duration::from_secs(10 * 60);

struct CacheEntry {
    fingerprint: Fingerprint,
    at: Instant,
    token: Option<String>,
    rejected: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Cached {
    Miss,
    Hit(Option<String>),
}

/// Memo of the last Desktop token read. Pure: clock and file stamps are injected.
pub(crate) struct TokenCache {
    entry: Option<CacheEntry>,
}

impl TokenCache {
    pub(crate) const fn new() -> Self {
        Self { entry: None }
    }

    /// Positive token: valid until the fingerprint changes. Rejected token: none until it changes.
    /// Negative result: none until the fingerprint changes or `NEGATIVE_TTL` passes.
    pub(crate) fn lookup(&self, fingerprint: &Fingerprint, now: Instant) -> Cached {
        let Some(entry) = self
            .entry
            .as_ref()
            .filter(|e| &e.fingerprint == fingerprint)
        else {
            return Cached::Miss;
        };
        match (&entry.token, entry.rejected) {
            (Some(_), true) => Cached::Hit(None),
            (Some(token), false) => Cached::Hit(Some(token.clone())),
            (None, _) if now.saturating_duration_since(entry.at) < NEGATIVE_TTL => {
                Cached::Hit(None)
            }
            (None, _) => Cached::Miss,
        }
    }

    pub(crate) fn store(&mut self, fingerprint: Fingerprint, now: Instant, token: Option<String>) {
        self.entry = Some(CacheEntry {
            fingerprint,
            at: now,
            token,
            rejected: false,
        });
    }

    /// The API refused this token (401): stop reusing it until the fingerprint changes.
    pub(crate) fn reject(&mut self, token: &str) {
        if let Some(entry) = self.entry.as_mut() {
            if entry.token.as_deref() == Some(token) {
                entry.rejected = true;
            }
        }
    }
}

static TOKEN_CACHE: Mutex<TokenCache> = Mutex::new(TokenCache::new());

fn token_cache() -> std::sync::MutexGuard<'static, TokenCache> {
    TOKEN_CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Claude Desktop token, memoized per `config.json` mtime so the Keychain / DPAPI is not hit every poll.
/// The lock is not held during the (possibly slow) read.
pub(crate) fn cached_desktop_token() -> Option<String> {
    let fingerprint = config_fingerprint();
    if let Cached::Hit(token) = token_cache().lookup(&fingerprint, Instant::now()) {
        return token;
    }
    match read_desktop_token() {
        Read::Busy => None,
        Read::Done(token) => {
            token_cache().store(fingerprint, Instant::now(), token.clone());
            token
        }
    }
}

/// Mark the cached Desktop token as refused by the API.
pub(crate) fn reject_desktop_token(token: &str) {
    token_cache().reject(token);
}

const LOG_CAP_BYTES: u64 = 256 * 1024;
const LOG_DIR_ID: &str = "com.duchacekjan.tokentracker";

/// `<local data dir>/<app identifier>/logs/claude-quota.log`.
pub(crate) fn log_path() -> Option<PathBuf> {
    Some(
        dirs::data_local_dir()?
            .join(LOG_DIR_ID)
            .join("logs")
            .join("claude-quota.log"),
    )
}

/// Append one line; truncate the file first when it already exceeds `cap` bytes.
fn append_capped(path: &Path, line: &str, cap: u64) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let too_big = std::fs::metadata(path).is_ok_and(|m| m.len() > cap);
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(!too_big)
        .truncate(too_big)
        .open(path)?;
    writeln!(file, "{line}")
}

static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

/// Log one non-secret diagnostic line (identical lines only once per app run). Never pass secrets.
/// No-op in tests.
pub(crate) fn diag(line: &str) {
    if cfg!(test) {
        return;
    }
    let line = line.replace(['\r', '\n'], " ");
    let seen = SEEN.get_or_init(|| Mutex::new(HashSet::new()));
    if !seen
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(line.clone())
    {
        return;
    }
    if let Some(path) = log_path() {
        let stamp = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
        let _ = append_capped(&path, &format!("{stamp} {line}"), LOG_CAP_BYTES);
    }
}

#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn diag_notes(prefix: &str, notes: &[String]) {
    for note in notes {
        diag(&format!("{prefix}: {note}"));
    }
}

/// Master key from Chromium `Local State` text: `os_crypt.encrypted_key` is base64 of `DPAPI` + blob.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn key_from_local_state(
    local_state_json: &str,
    unprotect: impl Fn(&[u8]) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let local_state: Value = serde_json::from_str(local_state_json).ok()?;
    let encrypted = Zeroizing::new(
        STANDARD
            .decode(local_state["os_crypt"]["encrypted_key"].as_str()?)
            .ok()?,
    );
    unprotect(encrypted.strip_prefix(b"DPAPI")?)
}

#[cfg(target_os = "windows")]
struct LocalAlloc(*mut u8, usize);

#[cfg(target_os = "windows")]
impl Drop for LocalAlloc {
    fn drop(&mut self) {
        // SAFETY: pointer came from CryptUnprotectData (LocalAlloc) and is freed exactly once.
        unsafe {
            std::ptr::write_bytes(self.0, 0, self.1);
            windows_sys::Win32::Foundation::LocalFree(self.0 as _);
        }
    }
}

#[cfg(target_os = "windows")]
fn dpapi_unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).ok()?,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: input points to a live buffer for the call; output is zeroed and freed by LocalAlloc.
    unsafe {
        let ok = CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &mut output,
        );
        if ok == 0 || output.pbData.is_null() {
            return None;
        }
        let guard = LocalAlloc(output.pbData, output.cbData as usize);
        Some(std::slice::from_raw_parts(guard.0, guard.1).to_vec())
    }
}

#[cfg(target_os = "windows")]
fn read_desktop_token() -> Read {
    let dirs = windows_claude_dirs();
    if dirs.is_empty() {
        diag("desktop: no candidate data dirs (APPDATA unset)");
    }
    Read::Done(dirs.iter().find_map(|dir| token_from_dir(dir)))
}

#[cfg(target_os = "windows")]
fn token_from_dir(dir: &Path) -> Option<String> {
    let shown = dir.display();
    let Ok(config) = std::fs::read_to_string(dir.join("config.json")) else {
        diag(&format!("desktop: dir={shown} config=missing"));
        return None;
    };
    let Ok(local_state) = std::fs::read_to_string(dir.join("Local State")) else {
        diag(&format!("desktop: dir={shown} local_state=missing"));
        return None;
    };
    diag_notes(
        &format!("desktop: dir={shown}"),
        &local_state_notes(&local_state),
    );
    let Some(key) = key_from_local_state(&local_state, dpapi_unprotect).map(Zeroizing::new) else {
        diag(&format!(
            "desktop: dir={shown} dpapi failed or key unreadable"
        ));
        return None;
    };
    let scan = scan_config(&config, |blob| decrypt_v10(&key, blob));
    diag_notes(&format!("desktop: dir={shown}"), &scan.notes);
    scan.token
}

/// Longest wait for the user to answer the macOS Keychain dialog.
#[cfg(target_os = "macos")]
const KEYCHAIN_TIMEOUT: Duration = Duration::from_secs(30);

/// Single in-flight guard: a pending Keychain dialog must not get a second one from a concurrent poll.
#[cfg(target_os = "macos")]
static KEYCHAIN_READING: Mutex<()> = Mutex::new(());

#[cfg(target_os = "macos")]
fn read_desktop_token() -> Read {
    let _guard = match KEYCHAIN_READING.try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            diag("desktop: keychain read already in flight, skipped");
            return Read::Busy;
        }
    };
    let Some(config) = dirs::home_dir()
        .and_then(|h| std::fs::read_to_string(h.join(MAC_CLAUDE_DIR).join("config.json")).ok())
    else {
        diag("desktop: config=missing");
        return Read::Done(None);
    };
    let mut command = std::process::Command::new("security");
    command.args(["find-generic-password", "-s", "Claude Safe Storage", "-w"]);
    let Some(stdout) = crate::claude_install::run_capture(command, KEYCHAIN_TIMEOUT) else {
        diag("desktop: keychain Claude Safe Storage unavailable");
        return Read::Done(None);
    };
    let password = Zeroizing::new(stdout);
    let key = Zeroizing::new(mac_key_from_password(password.trim_ascii()));
    let scan = scan_config(&config, |blob| decrypt_v10_cbc(&*key, blob));
    diag_notes("desktop", &scan.notes);
    Read::Done(scan.token)
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn read_desktop_token() -> Read {
    Read::Done(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cache_logic() {
        let t0 = Instant::now();
        let fp = |m: u64| -> Fingerprint {
            vec![(
                PathBuf::from("/c/config.json"),
                Some(SystemTime::UNIX_EPOCH + Duration::from_secs(m)),
            )]
        };
        let mut cache = TokenCache::new();
        assert_eq!(cache.lookup(&fp(1), t0), Cached::Miss);

        // Negative result (Keychain denied): no retry until TTL or mtime change.
        cache.store(fp(1), t0, None);
        assert_eq!(
            cache.lookup(&fp(1), t0 + Duration::from_secs(599)),
            Cached::Hit(None)
        );
        assert_eq!(cache.lookup(&fp(1), t0 + NEGATIVE_TTL), Cached::Miss);
        assert_eq!(cache.lookup(&fp(2), t0), Cached::Miss);

        // Positive token: kept regardless of age until mtime changes.
        cache.store(fp(1), t0, Some("tok".into()));
        let late = t0 + Duration::from_secs(86_400);
        assert_eq!(cache.lookup(&fp(1), late), Cached::Hit(Some("tok".into())));
        assert_eq!(cache.lookup(&fp(2), late), Cached::Miss);

        // Rejected (401): not reused until mtime changes; other tokens do not match.
        cache.reject("other");
        assert_eq!(cache.lookup(&fp(1), t0), Cached::Hit(Some("tok".into())));
        cache.reject("tok");
        assert_eq!(cache.lookup(&fp(1), late), Cached::Hit(None));
        assert_eq!(cache.lookup(&fp(2), late), Cached::Miss);

        // Missing file stamp is a stable fingerprint too.
        let none: Fingerprint = vec![(PathBuf::from("/c/config.json"), None)];
        cache.store(none.clone(), t0, None);
        assert_eq!(cache.lookup(&none, t0), Cached::Hit(None));
    }

    const KEY: [u8; 32] = [7; 32];

    fn enc(key: &[u8], plain: &str) -> String {
        let nonce = [3u8; NONCE_LEN];
        let ct = Aes256Gcm::new_from_slice(key)
            .unwrap()
            .encrypt(Nonce::from_slice(&nonce), plain.as_bytes())
            .unwrap();
        let mut blob = V10.to_vec();
        blob.extend_from_slice(&nonce);
        blob.extend_from_slice(&ct);
        STANDARD.encode(blob)
    }

    fn cfg(entries: &[(&str, String)]) -> String {
        let map: serde_json::Map<String, Value> = entries
            .iter()
            .map(|(k, v)| (k.to_string(), Value::String(v.clone())))
            .collect();
        Value::Object(map).to_string()
    }

    #[test]
    fn finds_flat_access_token() {
        let c = cfg(&[("oauth:tokenCacheV2", enc(&KEY, r#"{"accessToken":"tok"}"#))]);
        assert_eq!(token_from_config(&c, &KEY).as_deref(), Some("tok"));
    }

    #[test]
    fn finds_nested_token() {
        let c = cfg(&[(
            "oauth:tokenCacheV2",
            enc(&KEY, r#"{"claudeAiOauth":{"accessToken":"nested"}}"#),
        )]);
        assert_eq!(token_from_config(&c, &KEY).as_deref(), Some("nested"));
    }

    #[test]
    fn finds_snake_case_token() {
        let c = cfg(&[("oauth:tokenCache", enc(&KEY, r#"{"access_token":"snake"}"#))]);
        assert_eq!(token_from_config(&c, &KEY).as_deref(), Some("snake"));
    }

    #[test]
    fn v2_preferred_over_v1() {
        let c = cfg(&[
            ("oauth:tokenCache", enc(&KEY, r#"{"accessToken":"one"}"#)),
            ("oauth:tokenCacheV2", enc(&KEY, r#"{"accessToken":"two"}"#)),
        ]);
        assert_eq!(token_from_config(&c, &KEY).as_deref(), Some("two"));
    }

    #[test]
    fn v1_used_when_v2_missing_or_garbage() {
        let v1 = enc(&KEY, r#"{"accessToken":"one"}"#);
        let missing = cfg(&[("oauth:tokenCache", v1.clone())]);
        assert_eq!(token_from_config(&missing, &KEY).as_deref(), Some("one"));
        let garbage = cfg(&[
            ("oauth:tokenCacheV2", "!!not-base64!!".to_string()),
            ("oauth:tokenCache", v1),
        ]);
        assert_eq!(token_from_config(&garbage, &KEY).as_deref(), Some("one"));
    }

    #[test]
    fn no_token_is_none() {
        let c = cfg(&[("oauth:tokenCacheV2", enc(&KEY, r#"{"other":"x"}"#))]);
        assert_eq!(token_from_config(&c, &KEY), None);
        let empty = cfg(&[("oauth:tokenCacheV2", enc(&KEY, r#"{"accessToken":""}"#))]);
        assert_eq!(token_from_config(&empty, &KEY), None);
        let not_json = cfg(&[("oauth:tokenCacheV2", enc(&KEY, "plain text"))]);
        assert_eq!(token_from_config(&not_json, &KEY), None);
        assert_eq!(token_from_config("{}", &KEY), None);
        assert_eq!(token_from_config("nope", &KEY), None);
    }

    #[test]
    fn bad_prefix_or_key_is_none() {
        let good = enc(&KEY, r#"{"accessToken":"t"}"#);
        let mut raw = STANDARD.decode(&good).unwrap();
        raw[..3].copy_from_slice(b"v11");
        assert_eq!(decrypt_v10(&KEY, &STANDARD.encode(raw)), None);
        assert_eq!(decrypt_v10(&[9; 32], &good), None);
        assert_eq!(decrypt_v10(&KEY, &STANDARD.encode(b"v10short")), None);
    }

    #[test]
    fn find_token_in_array() {
        let v = json!({"a":[{"x":1},{"access_token":"arr"}]});
        assert_eq!(find_access_token(&v).as_deref(), Some("arr"));
    }

    #[test]
    fn claude_ai_oauth_token_wins() {
        let v = json!({"aaa":{"accessToken":"other"},"claudeAiOauth":{"accessToken":"right"}});
        assert_eq!(find_access_token(&v).as_deref(), Some("right"));
    }

    fn local_state(field: Option<&str>) -> String {
        match field {
            Some(f) => json!({"os_crypt":{"encrypted_key":f}}).to_string(),
            None => json!({"os_crypt":{}}).to_string(),
        }
    }

    #[test]
    fn local_state_key_happy_path() {
        let mut raw = b"DPAPI".to_vec();
        raw.extend_from_slice(b"blob");
        let ls = local_state(Some(&STANDARD.encode(raw)));
        let key = key_from_local_state(&ls, |b| {
            assert_eq!(b, b"blob");
            Some(vec![1, 2, 3])
        });
        assert_eq!(key, Some(vec![1, 2, 3]));
    }

    #[test]
    fn local_state_key_rejects_bad_input() {
        let ok = |_: &[u8]| Some(vec![1]);
        let no_prefix = local_state(Some(&STANDARD.encode(b"blob")));
        assert_eq!(key_from_local_state(&no_prefix, ok), None);
        assert_eq!(key_from_local_state(&local_state(None), ok), None);
        assert_eq!(
            key_from_local_state(&local_state(Some("!!bad!!")), ok),
            None
        );
        assert_eq!(key_from_local_state("nope", ok), None);
    }

    #[test]
    fn decrypt_rejects_short_key() {
        let blob = enc(&KEY, "x");
        assert_eq!(decrypt_v10(&[7; 16], &blob), None);
    }

    #[test]
    fn decrypt_rejects_tampering() {
        let mut raw = STANDARD.decode(enc(&KEY, "secret")).unwrap();
        let last = raw.len() - 1;
        raw[last] ^= 1; // tag
        assert_eq!(decrypt_v10(&KEY, &STANDARD.encode(&raw)), None);
        raw[last] ^= 1;
        raw[V10.len() + NONCE_LEN] ^= 1; // ciphertext
        assert_eq!(decrypt_v10(&KEY, &STANDARD.encode(&raw)), None);
    }

    #[test]
    fn decrypt_empty_plaintext() {
        let blob = enc(&KEY, "");
        assert_eq!(
            STANDARD.decode(&blob).unwrap().len(),
            3 + NONCE_LEN + TAG_LEN
        );
        assert_eq!(decrypt_v10(&KEY, &blob), Some(Vec::new()));
    }

    fn enc_cbc(key: &[u8], plain: &str) -> String {
        use cbc::cipher::{block_padding::Pkcs7, BlockEncryptMut, KeyIvInit};
        let ct = cbc::Encryptor::<aes::Aes128>::new_from_slices(key, &[0x20; 16])
            .unwrap()
            .encrypt_padded_vec_mut::<Pkcs7>(plain.as_bytes());
        let mut blob = V10.to_vec();
        blob.extend_from_slice(&ct);
        STANDARD.encode(blob)
    }

    #[test]
    fn mac_cbc_roundtrip_with_pbkdf2_key() {
        let key = mac_key_from_password(b"hunter2");
        assert_eq!(key, mac_key_from_password(b"hunter2"));
        assert_ne!(key, mac_key_from_password(b"other"));
        let c = cfg(&[(
            "oauth:tokenCacheV2",
            enc_cbc(&key, r#"{"claudeAiOauth":{"accessToken":"mac-tok"}}"#),
        )]);
        let got = token_from_config_with(&c, |b| decrypt_v10_cbc(&key, b));
        assert_eq!(got.as_deref(), Some("mac-tok"));
    }

    #[test]
    fn mac_cbc_rejects_bad_input() {
        let key = mac_key_from_password(b"pw");
        let good = enc_cbc(&key, "{\"accessToken\":\"t\"}");
        let wrong = mac_key_from_password(b"nope");
        assert_ne!(
            decrypt_v10_cbc(&wrong, &good).as_deref(),
            Some(br#"{"accessToken":"t"}"#.as_slice())
        );
        assert_eq!(decrypt_v10_cbc(&key, &STANDARD.encode(b"v10")), None);
        assert_eq!(decrypt_v10_cbc(&key, &STANDARD.encode(b"v10abc")), None);
        assert_eq!(
            decrypt_v10_cbc(&key, &STANDARD.encode(b"v11aaaaaaaaaaaaaaaa")),
            None
        );
        assert_eq!(decrypt_v10_cbc(&key, "!!bad!!"), None);
        assert_eq!(decrypt_v10_cbc(&[1; 5], &good), None);
    }

    const NOW: i64 = 1_800_000_000_000;

    #[test]
    fn token_field_needs_expiry_sibling() {
        let with = json!({"k":{"token":"t1","expiresAt":NOW + 1000}});
        assert_eq!(find_token_at(&with, NOW), Some(("t1".into(), false)));
        let without = json!({"k":{"token":"random"}});
        assert_eq!(find_token_at(&without, NOW), None);
        let snake = json!({"k":{"token":"t2","expires_at":(NOW / 1000) + 100}});
        assert_eq!(find_token_at(&snake, NOW), Some(("t2".into(), false)));
    }

    #[test]
    fn expiry_ms_vs_seconds_and_strings() {
        let past_s = json!({"a":{"accessToken":"old","expiresAt":(NOW / 1000) - 10}});
        assert_eq!(find_token_at(&past_s, NOW), Some(("old".into(), true)));
        let past_ms = json!({"a":{"accessToken":"old","expiresAt":NOW - 10}});
        assert_eq!(find_token_at(&past_ms, NOW), Some(("old".into(), true)));
        let s = json!({"a":{"accessToken":"str","expiresAt":format!("{}", NOW + 5000)}});
        assert_eq!(find_token_at(&s, NOW), Some(("str".into(), false)));
    }

    #[test]
    fn live_token_beats_expired() {
        let v = json!({
            "a":{"accessToken":"old","expiresAt":NOW - 1000},
            "b":{"accessToken":"fresh","expiresAt":NOW + 1000}
        });
        assert_eq!(find_token_at(&v, NOW), Some(("fresh".into(), false)));
    }

    #[test]
    fn all_expired_returns_newest() {
        let v = json!({
            "a":{"accessToken":"older","expiresAt":NOW - 5000},
            "b":{"accessToken":"newer","expiresAt":NOW - 1000}
        });
        assert_eq!(find_token_at(&v, NOW), Some(("newer".into(), true)));
    }

    #[test]
    fn scope_preferred_by_key_or_scopes() {
        let by_key = json!({
            "a:other":{"accessToken":"plain","expiresAt":NOW + 1},
            "id:acct:url:user:profile user:inference":{"token":"scoped","expiresAt":NOW + 1}
        });
        assert_eq!(find_token_at(&by_key, NOW), Some(("scoped".into(), false)));
        let by_scopes = json!({
            "a":{"accessToken":"plain"},
            "b":{"accessToken":"scoped","scopes":["user:inference"]}
        });
        assert_eq!(
            find_token_at(&by_scopes, NOW),
            Some(("scoped".into(), false))
        );
    }

    #[test]
    fn scan_notes_v20_and_missing_keys() {
        let mut raw = b"v20".to_vec();
        raw.extend_from_slice(&[1u8; 40]);
        let c = cfg(&[("oauth:tokenCacheV2", STANDARD.encode(raw))]);
        let scan = scan_config(&c, |_| panic!("must not decrypt v20"));
        assert_eq!(scan.token, None);
        assert!(scan
            .notes
            .iter()
            .any(|n| n.contains("prefix=v20 unsupported")));
        let none = scan_config(r#"{"oauth:other":"x","theme":"dark"}"#, |_| None);
        assert!(none.notes[0].contains("oauth keys missing"));
        assert!(!none.notes[0].contains("dark"));
        let bad = scan_config("nope", |_| None);
        assert!(bad.notes[0].contains("invalid json"));
    }

    #[test]
    fn scan_reports_expired_and_no_field() {
        let exp = format!(r#"{{"a":{{"accessToken":"x","expiresAt":{}}}}}"#, 1000);
        let c = cfg(&[("oauth:tokenCacheV2", enc(&KEY, &exp))]);
        let scan = scan_config(&c, |b| decrypt_v10(&KEY, b));
        assert_eq!(scan.token.as_deref(), Some("x"));
        assert!(scan.notes.iter().any(|n| n.contains("token expired")));
        let c = cfg(&[("oauth:tokenCacheV2", enc(&KEY, r#"{"a":1}"#))]);
        let scan = scan_config(&c, |b| decrypt_v10(&KEY, b));
        assert!(scan.notes.iter().any(|n| n.contains("no token field")));
        let secret = scan.notes.join(" ");
        assert!(!secret.contains("7777"));
    }

    #[test]
    fn expired_v2_falls_back_to_live_v1() {
        let c = cfg(&[
            (
                "oauth:tokenCacheV2",
                enc(&KEY, r#"{"a":{"accessToken":"old","expiresAt":1000}}"#),
            ),
            ("oauth:tokenCache", enc(&KEY, r#"{"accessToken":"live"}"#)),
        ]);
        assert_eq!(token_from_config(&c, &KEY).as_deref(), Some("live"));
    }

    #[test]
    fn local_state_notes_flag_app_bound() {
        let ls =
            json!({"os_crypt":{"encrypted_key":"x","app_bound_encrypted_key":"y"}}).to_string();
        let notes = local_state_notes(&ls);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("app_bound_encrypted_key=present"));
        assert!(local_state_notes(&local_state(None))[0].contains("encrypted_key=missing"));
        assert!(local_state_notes("{}")[0].contains("os_crypt=missing"));
        assert!(local_state_notes("x")[0].contains("invalid"));
    }

    #[test]
    fn data_dirs_appdata_then_matching_packages() {
        let pk = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let dirs = claude_data_dirs(
            Some(Path::new("/r")),
            Some(Path::new("/l")),
            &pk(&[
                "Microsoft.Foo",
                "Claude_pzs8",
                "AnthropicPBC.Claude_x",
                "othercLAUDEapp",
            ]),
        );
        let sub = |n: &str| {
            PathBuf::from("/l/Packages")
                .join(n)
                .join("LocalCache/Roaming/Claude")
        };
        assert_eq!(
            dirs,
            vec![
                PathBuf::from("/r/Claude"),
                sub("AnthropicPBC.Claude_x"),
                sub("Claude_pzs8"),
                sub("othercLAUDEapp"),
            ]
        );
        assert!(claude_data_dirs(None, None, &pk(&["Claude_a"])).is_empty());
        assert_eq!(claude_data_dirs(Some(Path::new("/r")), None, &[]).len(), 1);
    }

    #[test]
    fn log_append_truncates_over_cap() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs/claude-quota.log");
        append_capped(&path, "aaaa", 20).unwrap();
        append_capped(&path, "bbbb", 20).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "aaaa\nbbbb\n");
        for _ in 0..4 {
            append_capped(&path, "cccc", 20).unwrap();
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.len() <= 25, "{text:?}");
        assert!(text.ends_with("cccc\n"));
    }
}
