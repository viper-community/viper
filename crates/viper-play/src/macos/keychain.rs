//! Keep the marketplace credential in the login keychain, outside the game and Wine prefix.
use std::ffi::c_void;
use std::ptr::{null, null_mut};

const SERVICE: &[u8] = b"VIper/marketplace-developer";
const ACCOUNT: &[u8] = b"developer";
const NOT_FOUND: i32 = -25300;
type Item = *mut c_void;

#[link(name = "Security", kind = "framework")]
extern "C" {
    fn SecKeychainFindGenericPassword(
        chain: Item,
        sl: u32,
        service: *const u8,
        al: u32,
        account: *const u8,
        len: *mut u32,
        data: *mut *mut u8,
        item: *mut Item,
    ) -> i32;
    fn SecKeychainAddGenericPassword(
        chain: Item,
        sl: u32,
        service: *const u8,
        al: u32,
        account: *const u8,
        len: u32,
        data: *const u8,
        item: *mut Item,
    ) -> i32;
    fn SecKeychainItemModifyAttributesAndData(item: Item, attrs: *const c_void, len: u32, data: *const u8) -> i32;
    fn SecKeychainItemFreeContent(attrs: Item, data: *mut u8) -> i32;
    fn SecKeychainItemDelete(item: Item) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(item: Item);
}

fn check(code: i32) -> Result<(), String> {
    if code == 0 {
        Ok(())
    } else {
        Err(format!("Keychain error {code}"))
    }
}

fn credential(change: Option<&str>) -> Result<Option<String>, String> {
    let mut item = null_mut();
    let mut len = 0;
    let mut bytes = null_mut();
    // SAFETY: lengths match the live buffers. A successful lookup owns both results
    // until FreeContent and CFRelease below, including when a change fails.
    unsafe {
        let code = SecKeychainFindGenericPassword(
            null_mut(),
            SERVICE.len() as u32,
            SERVICE.as_ptr(),
            ACCOUNT.len() as u32,
            ACCOUNT.as_ptr(),
            &mut len,
            &mut bytes,
            &mut item,
        );
        if code == NOT_FOUND {
            if let Some(token) = change.filter(|t| !t.is_empty()) {
                check(SecKeychainAddGenericPassword(
                    null_mut(),
                    SERVICE.len() as u32,
                    SERVICE.as_ptr(),
                    ACCOUNT.len() as u32,
                    ACCOUNT.as_ptr(),
                    token.len() as u32,
                    token.as_ptr(),
                    null_mut(),
                ))?;
            }
            return Ok(None);
        }
        check(code)?;
        let token = if bytes.is_null() {
            None
        } else {
            let text = String::from_utf8_lossy(std::slice::from_raw_parts(bytes, len as usize)).into_owned();
            SecKeychainItemFreeContent(null_mut(), bytes);
            Some(text).filter(|s| crate::dev_account::is_token(s))
        };
        let result = match change {
            None => 0,
            Some("") => SecKeychainItemDelete(item),
            Some(t) => SecKeychainItemModifyAttributesAndData(item, null(), t.len() as u32, t.as_ptr()),
        };
        CFRelease(item);
        check(result)?;
        Ok(token)
    }
}

pub fn save_token(token: &str) -> Result<(), String> {
    if !crate::dev_account::is_token(token) {
        return Err(tr!("native.devAccount.notToken"));
    }
    credential(Some(token)).map(drop)
}

pub fn load() -> Result<Option<String>, String> {
    credential(None)
}
pub fn clear() -> Result<(), String> {
    credential(Some("")).map(drop)
}
