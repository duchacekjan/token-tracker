//! Claude Desktop OAuth token (Electron/Chromium os_crypt). Windows (DPAPI + AES-GCM) and macOS
//! (Keychain safeStorage + AES-128-CBC) last-resort source.
//! Crypto and parsing are platform-independent so they can be unit-tested anywhere.

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;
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

/// `claudeAiOauth.accessToken` if non-empty, else first non-empty `accessToken`/`access_token`, searched recursively.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn find_access_token(value: &Value) -> Option<String> {
    if let Some(token) = value["claudeAiOauth"]["accessToken"]
        .as_str()
        .filter(|t| !t.is_empty())
    {
        return Some(token.to_string());
    }
    find_access_token_any(value)
}

fn find_access_token_any(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            for name in ["accessToken", "access_token"] {
                if let Some(token) = map.get(name).and_then(Value::as_str) {
                    if !token.is_empty() {
                        return Some(token.to_string());
                    }
                }
            }
            map.values().find_map(find_access_token_any)
        }
        Value::Array(items) => items.iter().find_map(find_access_token_any),
        _ => None,
    }
}

/// Token from Claude Desktop `config.json` text: `oauth:tokenCacheV2`, then `oauth:tokenCache`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn token_from_config(config_json: &str, key: &[u8]) -> Option<String> {
    token_from_config_with(config_json, |blob| decrypt_v10(key, blob))
}

/// Same as `token_from_config` with a platform-specific blob decryptor.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) fn token_from_config_with(
    config_json: &str,
    decrypt: impl Fn(&str) -> Option<Vec<u8>>,
) -> Option<String> {
    let config: Value = serde_json::from_str(config_json).ok()?;
    ["oauth:tokenCacheV2", "oauth:tokenCache"]
        .into_iter()
        .find_map(|name| {
            let blob = config.get(name)?.as_str()?;
            let plain = Zeroizing::new(decrypt(blob)?);
            find_access_token(&serde_json::from_slice::<Value>(&plain).ok()?)
        })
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
pub(crate) fn claude_desktop_token() -> Option<String> {
    let dir = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .or_else(dirs::config_dir)?
        .join("Claude");
    let local_state = std::fs::read_to_string(dir.join("Local State")).ok()?;
    let key = Zeroizing::new(key_from_local_state(&local_state, dpapi_unprotect)?);
    let config = std::fs::read_to_string(dir.join("config.json")).ok()?;
    token_from_config(&config, &key)
}

#[cfg(target_os = "macos")]
pub(crate) fn claude_desktop_token() -> Option<String> {
    let config = std::fs::read_to_string(
        dirs::home_dir()?.join("Library/Application Support/Claude/config.json"),
    )
    .ok()?;
    let output = std::process::Command::new("security")
        .args(["find-generic-password", "-s", "Claude Safe Storage", "-w"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let password = Zeroizing::new(output.stdout);
    let key = Zeroizing::new(mac_key_from_password(password.trim_ascii()));
    token_from_config_with(&config, |blob| decrypt_v10_cbc(&*key, blob))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
}
