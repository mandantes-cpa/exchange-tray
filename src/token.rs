//! Where the Wise token lives.
//!
//! Windows Credential Manager is the OS store other Windows apps use for API
//! tokens and passwords: the blob is encrypted for this user account by DPAPI,
//! it never lands in a settings file, and it can be inspected or revoked in
//! Control Panel -> Credential Manager -> Windows Credentials. `WISE_TOKEN` in
//! the environment still wins, so a token can be supplied without storing it.
//!
//! Anything already running as this user can read the entry, so this keeps the
//! token out of config.toml, backups and stray copies; it is not a defence
//! against local malware.

use std::ffi::c_void;

use crate::widget::wide;
use crate::win32::*;

const TARGET: &str = "ExchangeTray/WiseToken";
const USER: &str = "ExchangeTray";

/// The token to use: the environment first, then the credential store.
pub fn current() -> Option<String> {
    std::env::var("WISE_TOKEN")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| load_at(TARGET))
}

/// Store the token, or delete the entry when `token` is blank. False means the
/// store refused and the caller should say so.
pub fn save(token: &str) -> bool {
    save_at(TARGET, token)
}

fn load_at(target: &str) -> Option<String> {
    let name = wide(target);
    let mut raw: *mut CREDENTIALW = std::ptr::null_mut();
    if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) } == 0 || raw.is_null() {
        return None;
    }

    let text = unsafe {
        let cred = &*raw;
        let bytes: &[u8] = if cred.CredentialBlobSize == 0 || cred.CredentialBlob.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
        };
        let text = String::from_utf8_lossy(bytes).trim().to_string();
        CredFree(raw as *mut c_void);
        text
    };

    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn save_at(target: &str, token: &str) -> bool {
    let token = token.trim();
    if token.is_empty() {
        return remove_at(target);
    }

    let mut name = wide(target);
    let mut user = wide(USER);
    let mut blob = token.as_bytes().to_vec();
    let mut cred: CREDENTIALW = unsafe { std::mem::zeroed() };
    cred.Type = CRED_TYPE_GENERIC;
    cred.TargetName = name.as_mut_ptr();
    cred.CredentialBlobSize = blob.len() as u32;
    cred.CredentialBlob = blob.as_mut_ptr();
    cred.Persist = CRED_PERSIST_LOCAL_MACHINE;
    cred.UserName = user.as_mut_ptr();

    unsafe { CredWriteW(&cred, 0) != 0 }
}

fn remove_at(target: &str) -> bool {
    let name = wide(target);
    unsafe {
        if CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) != 0 {
            return true;
        }
        // Nothing stored is the state that was asked for.
        GetLastError() == ERROR_NOT_FOUND
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exercises the real store, under its own target name so a developer's
    /// token is never touched, and removes it again afterwards.
    #[test]
    fn round_trips_through_windows_credential_manager() {
        let target = "ExchangeTray/TokenStoreTest";

        assert!(save_at(target, "  a.b.c  "));
        assert_eq!(load_at(target).as_deref(), Some("a.b.c"));

        assert!(save_at(target, ""));
        assert!(load_at(target).is_none());
        // Removing a token that is not there is still success.
        assert!(remove_at(target));
    }
}
