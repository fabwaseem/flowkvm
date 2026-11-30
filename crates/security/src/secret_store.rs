//! At-rest protection for private keys and pairing keys.
//!
//! * Windows: DPAPI (`CryptProtectData`, current-user scope), so a copied config folder is
//!   useless on another account or machine.
//! * macOS and Linux: ChaCha20-Poly1305 with a random 32-byte key kept in `secret.key` (mode
//!   0600) in FlowKVM's data folder, so the settings files never hold a secret in clear and
//!   other users can't read the key. (The OS keychain is the next step once builds are signed:
//!   unsigned builds would be asked for keychain access after every update.)
//!
//! Each [`SecretStore`] holds the key for its own data folder, so two stores (or two tests) in
//! one process never share or swap keys.

use crate::SecurityError;
use std::path::Path;

const PLAIN_MAGIC: &[u8] = b"FKVMPLN1";
const DPAPI_MAGIC: &[u8] = b"FKVMDPA1";
const LOCAL_MAGIC: &[u8] = b"FKVMLKF1";

/// Protects secrets for one data folder.
pub struct SecretStore {
    #[cfg(not(windows))]
    key: [u8; 32],
}

impl std::fmt::Debug for SecretStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretStore")
    }
}

impl SecretStore {
    /// Open the store for `dir`: on macOS and Linux this loads `dir/secret.key`, creating it
    /// (mode 0600) the first time. Nothing is read on Windows.
    pub fn open(dir: &Path) -> Result<Self, SecurityError> {
        #[cfg(windows)]
        {
            let _ = dir;
            Ok(Self {})
        }
        #[cfg(not(windows))]
        {
            Ok(Self {
                key: local::load_key(dir)?,
            })
        }
    }

    pub fn protect(&self, data: &[u8]) -> Result<Vec<u8>, SecurityError> {
        #[cfg(windows)]
        {
            let mut out = DPAPI_MAGIC.to_vec();
            out.extend(dpapi::protect(data)?);
            Ok(out)
        }
        #[cfg(not(windows))]
        {
            let _ = DPAPI_MAGIC;
            let mut out = LOCAL_MAGIC.to_vec();
            out.extend(local::seal(&self.key, data)?);
            Ok(out)
        }
    }

    pub fn unprotect(&self, blob: &[u8]) -> Result<Vec<u8>, SecurityError> {
        if let Some(rest) = blob.strip_prefix(PLAIN_MAGIC) {
            return Ok(rest.to_vec());
        }
        if let Some(rest) = blob.strip_prefix(LOCAL_MAGIC) {
            #[cfg(not(windows))]
            return local::open(&self.key, rest);
            #[cfg(windows)]
            {
                let _ = rest;
                return Err(SecurityError::SecretStore(
                    "macOS/Linux secret on Windows".into(),
                ));
            }
        }
        if let Some(rest) = blob.strip_prefix(DPAPI_MAGIC) {
            #[cfg(windows)]
            return dpapi::unprotect(rest);
            #[cfg(not(windows))]
            {
                let _ = rest;
                return Err(SecurityError::SecretStore(
                    "DPAPI blob on non-Windows".into(),
                ));
            }
        }
        Err(SecurityError::SecretStore("unknown secret format".into()))
    }
}

#[cfg(windows)]
mod dpapi {
    use crate::SecurityError;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn run(data: &[u8], protect: bool) -> Result<Vec<u8>, SecurityError> {
        let input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: input points to valid memory for the call duration; output is freed below.
        let res = unsafe {
            if protect {
                CryptProtectData(
                    &input,
                    windows::core::w!("FlowKVM secret"),
                    None,
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            } else {
                CryptUnprotectData(
                    &input,
                    None,
                    None,
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            }
        };
        res.map_err(|e| SecurityError::SecretStore(e.to_string()))?;
        // SAFETY: DPAPI returned a LocalAlloc'd buffer of cbData bytes.
        let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
        unsafe {
            let _ = LocalFree(HLOCAL(out.pbData as *mut core::ffi::c_void));
        }
        Ok(v)
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, SecurityError> {
        run(data, true)
    }
    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, SecurityError> {
        run(data, false)
    }
}

#[cfg(not(windows))]
mod local {
    use crate::SecurityError;
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305, NONCE_LEN};
    use ring::rand::{SecureRandom, SystemRandom};
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::path::Path;

    fn err(e: impl std::fmt::Display) -> SecurityError {
        SecurityError::SecretStore(e.to_string())
    }

    pub fn load_key(dir: &Path) -> Result<[u8; 32], SecurityError> {
        let path = dir.join("secret.key");
        match std::fs::read(&path) {
            Ok(bytes) if bytes.len() == 32 => {
                // Tighten permissions if someone loosened them.
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                let mut k = [0u8; 32];
                k.copy_from_slice(&bytes);
                Ok(k)
            }
            Ok(_) => Err(err("secret.key is damaged")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut k = [0u8; 32];
                SystemRandom::new()
                    .fill(&mut k)
                    .map_err(|_| err("no randomness"))?;
                std::fs::create_dir_all(dir).map_err(err)?;
                let mut f = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&path)
                    .map_err(err)?;
                f.write_all(&k).map_err(err)?;
                f.sync_all().map_err(err)?;
                Ok(k)
            }
            Err(e) => Err(err(e)),
        }
    }

    fn cipher(key: &[u8; 32]) -> Result<LessSafeKey, SecurityError> {
        Ok(LessSafeKey::new(
            UnboundKey::new(&CHACHA20_POLY1305, key).map_err(|_| err("bad key"))?,
        ))
    }

    /// nonce ‖ ciphertext ‖ tag
    pub fn seal(key: &[u8; 32], data: &[u8]) -> Result<Vec<u8>, SecurityError> {
        let mut nonce = [0u8; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| err("no randomness"))?;
        let mut buf = data.to_vec();
        cipher(key)?
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut buf)
            .map_err(|_| err("encryption failed"))?;
        let mut out = nonce.to_vec();
        out.extend(buf);
        Ok(out)
    }

    pub fn open(key: &[u8; 32], blob: &[u8]) -> Result<Vec<u8>, SecurityError> {
        if blob.len() < NONCE_LEN {
            return Err(err("secret too short"));
        }
        let (n, ct) = blob.split_at(NONCE_LEN);
        let mut nonce = [0u8; NONCE_LEN];
        nonce.copy_from_slice(n);
        let mut buf = ct.to_vec();
        let plain = cipher(key)?
            .open_in_place(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut buf)
            .map_err(|_| err("secret can't be decrypted (secret.key changed?)"))?;
        Ok(plain.to_vec())
    }
}
