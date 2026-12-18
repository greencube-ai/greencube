//! Secrets the app keeps for the person (an email app password): encrypted with Windows'
//! own per-user protection (DPAPI), so only this Windows account on this PC can read
//! them back, and never written anywhere in plain text.

use base64::Engine;

/// The secret, encrypted for this Windows user, as text that is safe to store.
#[cfg(windows)]
pub fn protect(plain: &str) -> Result<String, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let bytes = plain.as_bytes();
    let input = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&input, windows::core::PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)
            .map_err(|e| format!("Windows could not protect the secret: {e}"))?;
        let sealed = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut core::ffi::c_void)));
        Ok(base64::engine::general_purpose::STANDARD.encode(sealed))
    }
}

/// The secret back, for this Windows user only.
#[cfg(windows)]
pub fn reveal(sealed: &str) -> Result<String, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let bytes = base64::engine::general_purpose::STANDARD.decode(sealed).map_err(|_| "The saved secret is damaged.".to_string())?;
    let input = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)
            .map_err(|e| format!("Windows could not open the saved secret: {e}"))?;
        let plain = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut core::ffi::c_void)));
        String::from_utf8(plain).map_err(|_| "The saved secret is damaged.".to_string())
    }
}

#[cfg(not(windows))]
pub fn protect(_plain: &str) -> Result<String, String> {
    Err("Saving this secret is not available on this system yet.".to_string())
}

#[cfg(not(windows))]
pub fn reveal(_sealed: &str) -> Result<String, String> {
    Err("Saving this secret is not available on this system yet.".to_string())
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn a_secret_comes_back_and_is_not_stored_in_plain_text() {
        let sealed = super::protect("abcd efgh ijkl mnop").unwrap();
        assert!(!sealed.contains("abcd"));
        assert_eq!(super::reveal(&sealed).unwrap(), "abcd efgh ijkl mnop");
        assert!(super::reveal("not a sealed secret").is_err());
    }
}
