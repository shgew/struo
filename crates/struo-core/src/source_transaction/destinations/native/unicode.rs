#![allow(unsafe_code)]

use std::ffi::{c_char, c_void};

type StringRef = *const c_void;
const UTF8: u32 = 0x0800_0100;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithBytes(
        allocator: *const c_void,
        bytes: *const u8,
        length: isize,
        encoding: u32,
        external: u8,
    ) -> StringRef;
    fn CFStringCreateMutableCopy(
        allocator: *const c_void,
        capacity: isize,
        original: StringRef,
    ) -> *mut c_void;
    fn CFStringNormalize(string: *mut c_void, form: isize);
    fn CFStringGetLength(string: StringRef) -> isize;
    fn CFStringGetMaximumSizeForEncoding(length: isize, encoding: u32) -> isize;
    fn CFStringGetCString(string: StringRef, buffer: *mut c_char, size: isize, encoding: u32)
        -> u8;
    fn CFRelease(object: *const c_void);
}

struct OwnedString(StringRef);

impl Drop for OwnedString {
    fn drop(&mut self) {
        // Every owner is a non-null Create-rule reference, released exactly once.
        unsafe { CFRelease(self.0) }
    }
}

pub(crate) fn canonical(name: &str) -> Result<String, String> {
    let length = isize::try_from(name.len()).map_err(|_| "name is too long")?;
    // The input is live UTF-8; the Create functions copy their inputs.
    let original =
        unsafe { CFStringCreateWithBytes(std::ptr::null(), name.as_ptr(), length, UTF8, 0) };
    if original.is_null() {
        return Err("cannot allocate native Unicode string".into());
    }
    let original = OwnedString(original);
    let normalized = unsafe { CFStringCreateMutableCopy(std::ptr::null(), 0, original.0) };
    if normalized.is_null() {
        return Err("cannot allocate native normalized string".into());
    }
    let normalized_owner = OwnedString(normalized);
    // Form D is canonical decomposition, not compatibility or case folding.
    unsafe { CFStringNormalize(normalized, 0) };
    let maximum =
        unsafe { CFStringGetMaximumSizeForEncoding(CFStringGetLength(normalized_owner.0), UTF8) };
    let capacity = maximum
        .checked_add(1)
        .filter(|size| *size > 0)
        .ok_or("native Unicode conversion size is invalid")?;
    let mut bytes =
        vec![0u8; usize::try_from(capacity).map_err(|_| "native Unicode conversion is too large")?];
    let converted = unsafe {
        CFStringGetCString(
            normalized_owner.0,
            bytes.as_mut_ptr().cast(),
            capacity,
            UTF8,
        )
    };
    if converted == 0 {
        return Err("native Unicode conversion failed".into());
    }
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .ok_or("native Unicode conversion is not terminated")?;
    bytes.truncate(end);
    String::from_utf8(bytes).map_err(|_| "native Unicode conversion is not UTF-8".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_normalization_equates_canonical_but_not_compatibility_forms() {
        assert_eq!(canonical("é").unwrap(), canonical("e\u{301}").unwrap());
        assert_ne!(canonical("A").unwrap(), canonical("a").unwrap());
        assert_ne!(canonical("Ａ").unwrap(), canonical("A").unwrap());
    }
}
