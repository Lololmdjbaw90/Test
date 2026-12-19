//! The refresh token, kept in the iOS Keychain (readable after first unlock,
//! never backed up to other devices), like the Swift app's Keychain enum.
use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
use objc2_foundation::{NSData, NSString};
use std::ffi::c_void;

type Id = *const AnyObject;

#[link(name = "Security", kind = "framework")]
extern "C" {
    static kSecClass: Id;
    static kSecClassGenericPassword: Id;
    static kSecAttrService: Id;
    static kSecAttrAccount: Id;
    static kSecValueData: Id;
    static kSecAttrAccessible: Id;
    static kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly: Id;
    static kSecReturnData: Id;
    static kSecMatchLimit: Id;
    static kSecMatchLimitOne: Id;
    fn SecItemAdd(attributes: Id, result: *mut *const c_void) -> i32;
    fn SecItemDelete(query: Id) -> i32;
    fn SecItemCopyMatching(query: Id, result: *mut *const c_void) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: Id;
}

const SERVICE: &str = "com.mimilocks.sugerly.rust.session";
const ACCOUNT: &str = "refresh";

/// An NSMutableDictionary (toll-free bridged to CFDictionary) with the
/// item's service and account plus `extra` pairs.
fn query(extra: &[(Id, &AnyObject)]) -> Retained<AnyObject> {
    let service = NSString::from_str(SERVICE);
    let account = NSString::from_str(ACCOUNT);
    // The kSec* constants are immutable CFStrings owned by Security.framework.
    unsafe {
        let d: Retained<AnyObject> = msg_send![class!(NSMutableDictionary), new];
        let base: [(Id, &AnyObject); 3] = [
            (kSecClass, &*kSecClassGenericPassword),
            (kSecAttrService, &service),
            (kSecAttrAccount, &account),
        ];
        for (key, value) in base.iter().chain(extra) {
            let _: () = msg_send![&*d, setObject: *value, forKey: &**key];
        }
        d
    }
}

pub fn set(value: Option<&str>) {
    unsafe {
        SecItemDelete(Retained::as_ptr(&query(&[])));
        let Some(value) = value.filter(|v| !v.is_empty()) else {
            return;
        };
        let data = NSData::with_bytes(value.as_bytes());
        let add = query(&[
            (kSecValueData, &data),
            (
                kSecAttrAccessible,
                &*kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            ),
        ]);
        SecItemAdd(Retained::as_ptr(&add), std::ptr::null_mut());
    }
}

pub fn get() -> Option<String> {
    unsafe {
        let q = query(&[
            (kSecReturnData, &*kCFBooleanTrue),
            (kSecMatchLimit, &*kSecMatchLimitOne),
        ]);
        let mut out: *const c_void = std::ptr::null();
        if SecItemCopyMatching(Retained::as_ptr(&q), &mut out) != 0 || out.is_null() {
            return None;
        }
        // "Copy" rule: the returned CFData is owned by us.
        let data = Retained::from_raw(out as *mut NSData)?;
        String::from_utf8(data.to_vec())
            .ok()
            .filter(|s| !s.is_empty())
    }
}
