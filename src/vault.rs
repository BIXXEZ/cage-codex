use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use rand::RngCore;
use std::fs;
use std::path::Path;

use crate::models::VaultSecretPayload;

/// Encrypted secret envelope persisted in SQLite (`vault_secrets`).
#[derive(Debug, Clone)]
pub struct EncryptedEnvelope {
    pub scope: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
}

/// DPAPI-backed local secret vault using AES-256-GCM per-record encryption with AAD binding.
pub struct Vault {
    cipher: Aes256Gcm,
}

impl Vault {
    /// Load or create the DPAPI-protected 256-bit master key at `master_key_path`.
    pub fn open_or_init(master_key_path: &Path) -> Result<Self> {
        if let Some(parent) = master_key_path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("create vault dir {}", parent.display()))?;
        }

        let master_key: [u8; 32] = if master_key_path.exists() {
            let wrapped = fs::read(master_key_path)
                .with_context(|| format!("read DPAPI master key {}", master_key_path.display()))?;
            let raw = dpapi_unprotect(&wrapped).context("DPAPI unwrap vault master key")?;
            if raw.len() != 32 {
                bail!("corrupted vault master key length: {}", raw.len());
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(&raw);
            key
        } else {
            let mut key = [0u8; 32];
            rand::thread_rng().fill_bytes(&mut key);
            let wrapped = dpapi_protect(&key).context("DPAPI protect new vault master key")?;
            let tmp = master_key_path.with_extension("dpapi.tmp");
            fs::write(&tmp, &wrapped)
                .with_context(|| format!("write temp master key {}", tmp.display()))?;
            fs::rename(&tmp, master_key_path)
                .with_context(|| format!("commit master key {}", master_key_path.display()))?;
            key
        };

        let cipher = Aes256Gcm::new_from_slice(&master_key).expect("256-bit key length");
        Ok(Self { cipher })
    }

    /// Create an ephemeral in-memory vault for deterministic tests.
    pub fn ephemeral_for_test() -> Self {
        let mut key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        let cipher = Aes256Gcm::new_from_slice(&key).expect("256-bit key length");
        Self { cipher }
    }

    /// Encrypt a secret payload bound to `(secret_id, scope)` via AAD.
    pub fn seal(&self, secret_id: &str, scope: &str, payload: &VaultSecretPayload) -> Result<EncryptedEnvelope> {
        let plaintext = serde_json::to_vec(payload).context("serialize vault secret")?;
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let aad = format!("{scope}:{secret_id}");
        let ciphertext = self
            .cipher
            .encrypt(
                nonce,
                Payload {
                    msg: &plaintext,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| anyhow::anyhow!("AES-GCM encryption failure"))?;

        Ok(EncryptedEnvelope {
            scope: scope.to_string(),
            nonce_b64: B64.encode(nonce_bytes),
            ciphertext_b64: B64.encode(ciphertext),
        })
    }

    /// Decrypt an encrypted secret envelope and verify AAD binding.
    pub fn unseal(&self, secret_id: &str, env: &EncryptedEnvelope) -> Result<VaultSecretPayload> {
        let nonce_raw = B64.decode(&env.nonce_b64).context("decode vault nonce")?;
        if nonce_raw.len() != 12 {
            bail!("invalid AES-GCM nonce length");
        }
        let ct = B64.decode(&env.ciphertext_b64).context("decode vault ciphertext")?;
        let nonce = Nonce::from_slice(&nonce_raw);
        let aad = format!("{}:{secret_id}", env.scope);
        let pt = self
            .cipher
            .decrypt(
                nonce,
                Payload {
                    msg: &ct,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| anyhow::anyhow!("AES-GCM authentication failed for secret {secret_id}"))?;

        serde_json::from_slice(&pt).context("deserialize vault secret")
    }
}

#[cfg(windows)]
fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };

    let mut in_blob = CRYPT_INTEGER_BLOB {
        cbData: plaintext.len() as u32,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &mut in_blob,
            null(),
            null(),
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        bail!("CryptProtectData failed with win32 error");
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let result = slice.to_vec();
    unsafe {
        LocalFree(out_blob.pbData as _);
    }
    Ok(result)
}

#[cfg(windows)]
fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };

    let mut in_blob = CRYPT_INTEGER_BLOB {
        cbData: ciphertext.len() as u32,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &mut in_blob,
            null_mut(),
            null(),
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        bail!("CryptUnprotectData failed (wrong Windows user or corrupted key)");
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let result = slice.to_vec();
    unsafe {
        LocalFree(out_blob.pbData as _);
    }
    Ok(result)
}

#[cfg(not(windows))]
fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>> {
    Ok(plaintext.to_vec())
}

#[cfg(not(windows))]
fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>> {
    Ok(ciphertext.to_vec())
}
