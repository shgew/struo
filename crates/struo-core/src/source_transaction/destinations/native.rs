use std::fs::File;
use std::os::fd::AsRawFd;

use super::NamePolicy;

#[cfg(target_vendor = "apple")]
mod unicode;
#[cfg(target_vendor = "apple")]
pub(super) use unicode::canonical;

#[cfg(target_os = "linux")]
pub(super) fn policy(parent: &File) -> NamePolicy {
    let stat = match rustix::fs::fstatfs(parent) {
        Ok(stat) => stat,
        Err(error) => return NamePolicy::Unknown(format!("cannot query filesystem type: {error}")),
    };
    let kind = stat.f_type as u32;
    let supported = [
        libc::EXT4_SUPER_MAGIC as u32,
        libc::F2FS_SUPER_MAGIC as u32,
        libc::BTRFS_SUPER_MAGIC as u32,
        libc::TMPFS_MAGIC as u32,
    ];
    if !supported.contains(&kind) {
        return NamePolicy::Unknown(format!("unsupported Linux filesystem type {kind:#x}"));
    }
    let mut flags: libc::c_int = 0;
    #[allow(unsafe_code)]
    // FS_IOC_GETFLAGS writes an int to the caller-provided writable buffer.
    let result = unsafe { libc::ioctl(parent.as_raw_fd(), libc::FS_IOC_GETFLAGS, &mut flags) };
    if result != 0 {
        return NamePolicy::Unknown(format!(
            "cannot query directory casefold flags on Linux filesystem {kind:#x}: {}",
            std::io::Error::last_os_error()
        ));
    }
    const FS_CASEFOLD_FL: libc::c_int = 0x4000_0000;
    if flags & FS_CASEFOLD_FL == 0 {
        NamePolicy::ByteExact
    } else {
        NamePolicy::AsciiCaseFold
    }
}

#[cfg(target_vendor = "apple")]
pub(super) fn policy(parent: &File) -> NamePolicy {
    let stat = match rustix::fs::fstatfs(parent) {
        Ok(stat) => stat,
        Err(error) => return NamePolicy::Unknown(format!("cannot query filesystem type: {error}")),
    };
    let name: Vec<u8> = stat
        .f_fstypename
        .iter()
        .take_while(|byte| **byte != 0)
        .map(|byte| *byte as u8)
        .collect();
    if name != b"apfs" && name != b"hfs" {
        return NamePolicy::Unknown(format!(
            "unsupported Apple filesystem type {}",
            String::from_utf8_lossy(&name)
        ));
    }
    #[allow(unsafe_code)]
    // fpathconf only reads the open directory's native name-comparison capability.
    let sensitivity = unsafe { libc::fpathconf(parent.as_raw_fd(), libc::_PC_CASE_SENSITIVE) };
    match sensitivity {
        0 => NamePolicy::Apple {
            case_sensitive: false,
        },
        1 => NamePolicy::Apple {
            case_sensitive: true,
        },
        _ => NamePolicy::Unknown("native directory case sensitivity is unavailable".into()),
    }
}
