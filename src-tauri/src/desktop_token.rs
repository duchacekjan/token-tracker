//! Claude Desktop OAuth token (Electron/Chromium os_crypt). Windows-only last-resort source.
//! Crypto and parsing are platform-independent so they can be unit-tested anywhere.

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;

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

/// First non-empty string under key `accessToken` or `access_token`, searched recursively.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn find_access_token(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            for name in ["accessToken", "access_token"] {
                if let Some(token) = map.get(name).and_then(Value::as_str) {
                    if !token.is_empty() {
                        return Some(token.to_string());
                    }
                }
            }
            map.values().find_map(find_access_token)
        }
        Value::Array(items) => items.iter().find_map(find_access_token),
        _ => None,
    }
}

/// Token from Claude Desktop `config.json` text: `oauth:tokenCacheV2`, then `oauth:tokenCache`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn token_from_config(config_json: &str, key: &[u8]) -> Option<String> {
    let config: Value = serde_json::from_str(config_json).ok()?;
    ["oauth:tokenCacheV2", "oauth:tokenCache"]
        .into_iter()
        .find_map(|name| {
            let blob = config.get(name)?.as_str()?;
            let plain = decrypt_v10(key, blob)?;
            find_access_token(&serde_json::from_slice::<Value>(&plain).ok()?)
        })
}

#[cfg(target_os = "windows")]
fn dpapi_unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).ok()?,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: input points to a live buffer for the call; output is freed with LocalFree.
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
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData as _);
        Some(bytes)
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn claude_desktop_token() -> Option<String> {
    let dir = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .or_else(dirs::config_dir)?
        .join("Claude");
    let local_state: Value =
        serde_json::from_slice(&std::fs::read(dir.join("Local State")).ok()?).ok()?;
    let encrypted = STANDARD
        .decode(local_state["os_crypt"]["encrypted_key"].as_str()?)
        .ok()?;
    let key = dpapi_unprotect(encrypted.strip_prefix(b"DPAPI")?)?;
    let config = std::fs::read_to_string(dir.join("config.json")).ok()?;
    token_from_config(&config, &key)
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
}
