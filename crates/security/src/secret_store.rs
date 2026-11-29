//! At-rest protection for private keys and pairing keys.
//!
//! On Windows secrets are wrapped with DPAPI (`CryptProtectData`, current-user scope), so a
//! copied config folder is useless on another account/machine. Elsewhere (tests, CI) the
//! bytes are stored as-is with a marker prefix.

use crate::SecurityError;

const PLAIN_MAGIC: &[u8] = b"FKVMPLN1";
const DPAPI_MAGIC: &[u8] = b"FKVMDPA1";

pub fn protect(data: &[u8]) -> Result<Vec<u8>, SecurityError> {
    #[cfg(windows)]
    {
        let mut out = DPAPI_MAGIC.to_vec();
        out.extend(dpapi::protect(data)?);
        Ok(out)
    }
    #[cfg(not(windows))]
    {
        let _ = DPAPI_MAGIC;
        let mut out = PLAIN_MAGIC.to_vec();
        out.extend_from_slice(data);
        Ok(out)
    }
}

pub fn unprotect(blob: &[u8]) -> Result<Vec<u8>, SecurityError> {
    if let Some(rest) = blob.strip_prefix(PLAIN_MAGIC) {
        return Ok(rest.to_vec());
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
