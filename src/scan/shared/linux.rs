//! Linux の共有ブロック検出。
//!
//! Btrfs の single-device / data single / mixed なしを確認できた場合だけ
//! FIEMAP の物理範囲を比較対象にする。extent の取得と丸めだけを行い、
//! namespace の重複排除は [`super::compute_namespace`] が担当する。

use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use super::{
    normalize_ranges, union_len, AddressSpaceComparability, PhysicalNamespace, SharedBlockStatus,
    SharedCapability, SharedRange,
};
use crate::scan::meta::UnixMeta;

const EXT2_SUPER_MAGIC: u64 = 0xEF53;
const XFS_SUPER_MAGIC: u64 = 0x5846_5342;
const BTRFS_SUPER_MAGIC: u64 = 0x9123_683E;
const TMPFS_MAGIC: u64 = 0x0102_1994;
const F2FS_SUPER_MAGIC: u64 = 0xF2F5_2010;
const EXFAT_SUPER_MAGIC: u64 = 0x2011_BAB0;
const MSDOS_SUPER_MAGIC: u64 = 0x4D44;
const NTFS_SB_MAGIC: u64 = 0x5346_544E;
const ISOFS_SUPER_MAGIC: u64 = 0x9660;
const UDF_SUPER_MAGIC: u64 = 0x1501_3346;
const SQUASHFS_MAGIC: u64 = 0x7371_7368;
const ZFS_SUPER_MAGIC: u64 = 0x2FC1_2FC1;
const OVERLAYFS_SUPER_MAGIC: u64 = 0x794C_7630;

const BTRFS_IOCTL_MAGIC: u32 = 0x94;
const BTRFS_FSID_SIZE: usize = 16;
/// 検証済みの Btrfs sectorsize。mkfs.btrfs の既定値で、WSL2 / CI の
/// loop image と実機検証で使った値。16 KiB などは未検証として扱う。
const BTRFS_VERIFIED_SECTORSIZE: u32 = 4096;
const BTRFS_FEATURE_INCOMPAT_MIXED_GROUPS: u64 = 1 << 2;
const BTRFS_FEATURE_INCOMPAT_ZONED: u64 = 1 << 12;
const BTRFS_BLOCK_GROUP_DATA: u64 = 1 << 0;
const BTRFS_BLOCK_GROUP_PROFILE_MASK: u64 =
    (1 << 3) | (1 << 4) | (1 << 5) | (1 << 6) | (1 << 7) | (1 << 8) | (1 << 9) | (1 << 10);

const FIEMAP_EXTENT_LAST: u32 = 0x1;
const FIEMAP_EXTENT_UNKNOWN: u32 = 0x2;
const FIEMAP_EXTENT_DELALLOC: u32 = 0x4;
const FIEMAP_EXTENT_ENCODED: u32 = 0x8;
const FIEMAP_EXTENT_DATA_ENCRYPTED: u32 = 0x80;
const FIEMAP_EXTENT_NOT_ALIGNED: u32 = 0x100;
const FIEMAP_EXTENT_DATA_INLINE: u32 = 0x200;
const FIEMAP_EXTENT_DATA_TAIL: u32 = 0x400;
const FIEMAP_EXTENT_UNWRITTEN: u32 = 0x800;
const FIEMAP_EXTENT_MERGED: u32 = 0x1000;
const FIEMAP_EXTENT_SHARED: u32 = 0x2000;

const DATA_FLAG_MASK: u32 = FIEMAP_EXTENT_UNKNOWN
    | FIEMAP_EXTENT_DELALLOC
    | FIEMAP_EXTENT_ENCODED
    | FIEMAP_EXTENT_DATA_ENCRYPTED
    | FIEMAP_EXTENT_NOT_ALIGNED
    | FIEMAP_EXTENT_DATA_INLINE
    | FIEMAP_EXTENT_DATA_TAIL
    | FIEMAP_EXTENT_UNWRITTEN
    | FIEMAP_EXTENT_MERGED
    | FIEMAP_EXTENT_SHARED;
const KNOWN_FLAG_MASK: u32 = FIEMAP_EXTENT_LAST | DATA_FLAG_MASK;
const UNSUPPORTED_DATA_MASK: u32 = DATA_FLAG_MASK & !FIEMAP_EXTENT_SHARED;

#[repr(C)]
#[allow(dead_code)]
#[derive(Clone, Copy)]
struct Fiemap {
    fm_start: u64,
    fm_length: u64,
    fm_flags: u32,
    fm_mapped_extents: u32,
    fm_extent_count: u32,
    fm_reserved: u32,
}

#[repr(C)]
#[allow(dead_code)]
#[derive(Clone, Copy, Default)]
struct FiemapExtent {
    fe_logical: u64,
    fe_physical: u64,
    fe_length: u64,
    fe_reserved64: [u64; 2],
    fe_flags: u32,
    fe_reserved: [u32; 3],
}

#[repr(C)]
struct FiemapBuffer {
    header: Fiemap,
    extents: [FiemapExtent; 32],
}

#[repr(C)]
#[allow(dead_code)]
#[derive(Clone, Copy)]
struct BtrfsFsInfoArgs {
    max_id: u64,
    num_devices: u64,
    fsid: [u8; BTRFS_FSID_SIZE],
    nodesize: u32,
    sectorsize: u32,
    clone_alignment: u32,
    csum_type: u16,
    csum_size: u16,
    flags: u64,
    generation: u64,
    metadata_uuid: [u8; BTRFS_FSID_SIZE],
    reserved: [u8; 944],
}

#[repr(C)]
#[allow(dead_code)]
#[derive(Clone, Copy, Default)]
struct BtrfsFeatureFlags {
    compat_flags: u64,
    compat_ro_flags: u64,
    incompat_flags: u64,
}

#[repr(C)]
#[allow(dead_code)]
struct BtrfsSpaceArgs {
    space_slots: u64,
    total_spaces: u64,
}

const FS_IOC_FIEMAP: libc::Ioctl = libc::_IOWR::<Fiemap>(b'f' as u32, 11);
const BTRFS_IOC_FS_INFO: libc::Ioctl = libc::_IOR::<BtrfsFsInfoArgs>(BTRFS_IOCTL_MAGIC, 31);
const BTRFS_IOC_SPACE_INFO: libc::Ioctl = libc::_IOWR::<BtrfsSpaceArgs>(BTRFS_IOCTL_MAGIC, 20);
const BTRFS_IOC_GET_FEATURES: libc::Ioctl = libc::_IOR::<BtrfsFeatureFlags>(BTRFS_IOCTL_MAGIC, 57);

/// Linux のファイルシステム判定結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinuxFsInfo {
    pub namespace: PhysicalNamespace,
    pub capability: SharedCapability,
    pub comparability: AddressSpaceComparability,
    /// Btrfs の sectorsize。CannotShare / Unknown では 0 のことがある。
    pub sectorsize: u32,
}

/// FIEMAP で取得したファイルの範囲。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectedFileRanges {
    pub ranges: Vec<SharedRange>,
    /// `FIEMAP_EXTENT_SHARED` が付いた extent があったか (診断用)。
    pub shared_flag_seen: bool,
}

/// パスのファイルシステムを判定する。
pub fn classify_fs<M: UnixMeta + ?Sized>(path: &Path, md: &M) -> Option<LinuxFsInfo> {
    let cpath = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(cpath.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let magic = st.f_type as u64;
    // `libc::fsid_t` の内部表現は公開されていない。Linux では 2 × u32 の
    // 固定長なので、レイアウトをそのまま読み出す。
    let fsid: [u32; 2] =
        unsafe { std::ptr::read_unaligned((&st.f_fsid as *const libc::fsid_t).cast::<[u32; 2]>()) };
    let namespace = PhysicalNamespace::Linux {
        st_dev: md.dev(),
        fsid,
    };
    let fallback_block = u32::try_from(st.f_bsize).unwrap_or(0);

    let mut info = LinuxFsInfo {
        namespace,
        capability: SharedCapability::Unknown,
        comparability: AddressSpaceComparability::Unverified,
        sectorsize: 0,
    };

    match magic {
        BTRFS_SUPER_MAGIC => {
            info.capability = SharedCapability::CanShare;
            if let Some(profile) = btrfs_profile(path) {
                info.sectorsize = profile.sectorsize;
                info.namespace = PhysicalNamespace::LinuxBtrfs {
                    btrfs_fsid: profile.fsid,
                };
                if profile.is_verified() {
                    info.comparability = AddressSpaceComparability::Verified;
                }
            }
        }
        XFS_SUPER_MAGIC => {
            info.capability = SharedCapability::Optional;
            info.sectorsize = fallback_block;
        }
        EXT2_SUPER_MAGIC | TMPFS_MAGIC | F2FS_SUPER_MAGIC | EXFAT_SUPER_MAGIC
        | MSDOS_SUPER_MAGIC | ISOFS_SUPER_MAGIC | UDF_SUPER_MAGIC => {
            info.capability = SharedCapability::CannotShare;
            info.comparability = AddressSpaceComparability::Verified;
            info.sectorsize = fallback_block;
        }
        // SquashFS の重複ファイル除去や NTFS のサーバ側 dedup のように、
        // ファイルシステム内部でブロックを共有し得るものは baseline にする。
        NTFS_SB_MAGIC | SQUASHFS_MAGIC => {
            info.capability = SharedCapability::Optional;
            info.sectorsize = fallback_block;
        }
        ZFS_SUPER_MAGIC | OVERLAYFS_SUPER_MAGIC => {
            info.capability = SharedCapability::Unknown;
        }
        _ => {
            info.capability = SharedCapability::Unknown;
        }
    }
    Some(info)
}

/// Btrfs の profile を確認する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BtrfsProfile {
    num_devices: u64,
    sectorsize: u32,
    fsid: [u8; BTRFS_FSID_SIZE],
    data_single: bool,
    mixed: bool,
    zoned: bool,
}

impl BtrfsProfile {
    /// 検証済みの profile か。
    ///
    /// WSL2 / CI の 1 GiB loop image と実機検証で確認した条件だけを対象にする。
    /// 未検証の構成は FIEMAP を収集せず baseline にする。
    fn is_verified(&self) -> bool {
        self.num_devices == 1
            && self.data_single
            && !self.mixed
            && !self.zoned
            && self.sectorsize == BTRFS_VERIFIED_SECTORSIZE
    }
}

fn btrfs_profile(path: &Path) -> Option<BtrfsProfile> {
    let file = File::open(path).ok()?;
    let fd = std::os::fd::AsRawFd::as_raw_fd(&file);

    let mut info: BtrfsFsInfoArgs = unsafe { std::mem::zeroed() };
    info.flags = 0;
    if unsafe { libc::ioctl(fd, BTRFS_IOC_FS_INFO, &mut info) } != 0 {
        return None;
    }

    let mut features = BtrfsFeatureFlags::default();
    if unsafe { libc::ioctl(fd, BTRFS_IOC_GET_FEATURES, &mut features) } != 0 {
        return None;
    }

    let data_single = btrfs_space_data_single(fd)?;
    Some(BtrfsProfile {
        num_devices: info.num_devices,
        sectorsize: info.sectorsize,
        fsid: info.fsid,
        data_single,
        mixed: features.incompat_flags & BTRFS_FEATURE_INCOMPAT_MIXED_GROUPS != 0,
        zoned: features.incompat_flags & BTRFS_FEATURE_INCOMPAT_ZONED != 0,
    })
}

fn btrfs_space_data_single(fd: i32) -> Option<bool> {
    let mut slots = 64usize;
    for _ in 0..2 {
        let mut buf = vec![0u8; 16usize.checked_add(slots.checked_mul(24)?)?];
        write_u64(&mut buf[0..8], slots as u64);
        let rc = unsafe { libc::ioctl(fd, BTRFS_IOC_SPACE_INFO, buf.as_mut_ptr()) };
        if rc != 0 {
            return None;
        }
        let total = read_u64(&buf[8..16])? as usize;
        if total > slots {
            slots = total;
            continue;
        }
        let mut found_data = false;
        let mut single = true;
        for i in 0..total {
            let offset = 16usize.checked_add(i.checked_mul(24)?)?;
            let flags = read_u64(buf.get(offset..offset + 8)?)?;
            if flags & BTRFS_BLOCK_GROUP_DATA != 0 {
                found_data = true;
                if flags & BTRFS_BLOCK_GROUP_PROFILE_MASK != 0 {
                    single = false;
                }
            }
        }
        return found_data.then_some(single);
    }
    None
}

fn read_u64(bytes: &[u8]) -> Option<u64> {
    Some(u64::from_ne_bytes(bytes.get(..8)?.try_into().ok()?))
}

fn write_u64(bytes: &mut [u8], value: u64) {
    if let Some(dst) = bytes.get_mut(..8) {
        dst.copy_from_slice(&value.to_ne_bytes());
    }
}

/// 1 ファイルの FIEMAP を取得し、sectorsize 単位の範囲を返す。
pub fn collect_file_ranges<M: UnixMeta + ?Sized>(
    path: &Path,
    md: &M,
    fs: &LinuxFsInfo,
    own_alloc: u64,
    max_ranges: usize,
) -> Result<CollectedFileRanges, SharedBlockStatus> {
    if fs.capability != SharedCapability::CanShare
        || fs.comparability != AddressSpaceComparability::Verified
    {
        return Err(SharedBlockStatus::UnverifiedAddressSpace);
    }
    if fs.sectorsize == 0 || own_alloc % u64::from(fs.sectorsize) != 0 {
        return Err(SharedBlockStatus::UnsupportedExtent);
    }

    let file = open_file(path).map_err(|_| SharedBlockStatus::QueryFailed)?;
    let before = file
        .metadata()
        .map_err(|_| SharedBlockStatus::QueryFailed)?;
    if !same_identity(md, &before) {
        return Err(SharedBlockStatus::QueryFailed);
    }
    let file_size = before.len();
    let block = u64::from(fs.sectorsize);

    let mut ranges = Vec::new();
    let mut shared_flag_seen = false;
    let mut start = 0u64;
    let mut previous_page_last: Option<ExtentIdentity> = None;

    loop {
        if start >= file_size {
            break;
        }
        if start == u64::MAX {
            return Err(SharedBlockStatus::QueryFailed);
        }

        let mut buffer = FiemapBuffer {
            header: Fiemap {
                fm_start: start,
                fm_length: u64::MAX - start,
                fm_flags: 0,
                fm_mapped_extents: 0,
                fm_extent_count: 32,
                fm_reserved: 0,
            },
            extents: [FiemapExtent::default(); 32],
        };
        let rc = unsafe {
            libc::ioctl(
                std::os::fd::AsRawFd::as_raw_fd(&file),
                FS_IOC_FIEMAP,
                &mut buffer,
            )
        };
        if rc != 0 {
            return Err(SharedBlockStatus::QueryFailed);
        }
        let mapped = buffer.header.fm_mapped_extents as usize;
        if mapped > buffer.extents.len() {
            return Err(SharedBlockStatus::QueryFailed);
        }
        if mapped == 0 {
            break;
        }

        let mut page_last_identity = None;
        let mut page_last_end = start;
        for extent in &buffer.extents[..mapped] {
            let identity = ExtentIdentity::from(extent);
            let logical_end = extent
                .fe_logical
                .checked_add(extent.fe_length)
                .ok_or(SharedBlockStatus::QueryFailed)?;

            if logical_end < start {
                continue;
            }
            if logical_end == start {
                if previous_page_last == Some(identity) {
                    continue;
                }
                return Err(SharedBlockStatus::QueryFailed);
            }
            if extent.fe_logical < start {
                if previous_page_last == Some(identity) {
                    continue;
                }
                return Err(SharedBlockStatus::QueryFailed);
            }

            if extent.fe_length == 0 {
                return Err(SharedBlockStatus::UnsupportedExtent);
            }
            if extent.fe_flags & !KNOWN_FLAG_MASK != 0
                || extent.fe_flags & UNSUPPORTED_DATA_MASK != 0
            {
                return Err(SharedBlockStatus::UnsupportedExtent);
            }
            if logical_end > file_size {
                return Err(SharedBlockStatus::UnsupportedExtent);
            }
            if extent.fe_physical == 0 || extent.fe_physical % block != 0 {
                return Err(SharedBlockStatus::UnsupportedExtent);
            }
            if extent.fe_length % block != 0 && logical_end != file_size {
                return Err(SharedBlockStatus::UnsupportedExtent);
            }

            if ranges.len() >= max_ranges {
                return Err(SharedBlockStatus::ResourceLimitExceeded);
            }
            let range = round_physical_range(extent.fe_physical, extent.fe_length, block)
                .ok_or(SharedBlockStatus::UnsupportedExtent)?;
            ranges.push(range);
            shared_flag_seen |= extent.fe_flags & FIEMAP_EXTENT_SHARED != 0;
            page_last_identity = Some(identity);
            page_last_end = page_last_end.max(logical_end);
        }

        let last_logical_end = page_last_end;
        if buffer.extents[mapped - 1].fe_flags & FIEMAP_EXTENT_LAST != 0 {
            break;
        }
        if mapped < 32 {
            break;
        }
        if last_logical_end <= start {
            return Err(SharedBlockStatus::QueryFailed);
        }
        previous_page_last = page_last_identity;
        start = last_logical_end;
    }

    let after = file
        .metadata()
        .map_err(|_| SharedBlockStatus::QueryFailed)?;
    if !same_size_and_time(&before, &after) {
        return Err(SharedBlockStatus::ChangedDuringScan);
    }

    normalize_ranges(&mut ranges);
    let Some(union) = union_len(&ranges) else {
        return Err(SharedBlockStatus::SharedOnceOverflow);
    };
    if union != own_alloc {
        return Err(SharedBlockStatus::UnsupportedExtent);
    }
    Ok(CollectedFileRanges {
        ranges,
        shared_flag_seen,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExtentIdentity {
    logical: u64,
    physical: u64,
    length: u64,
    flags: u32,
}

impl From<&FiemapExtent> for ExtentIdentity {
    fn from(extent: &FiemapExtent) -> Self {
        ExtentIdentity {
            logical: extent.fe_logical,
            physical: extent.fe_physical,
            length: extent.fe_length,
            // LAST はページング制御なので identity から除外する。
            flags: extent.fe_flags & DATA_FLAG_MASK,
        }
    }
}

fn open_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options
        .read(true)
        .custom_flags(libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NOATIME);
    match options.open(path) {
        Ok(file) => Ok(file),
        Err(error) if error.raw_os_error() == Some(libc::EPERM) => {
            let mut fallback = OpenOptions::new();
            fallback
                .read(true)
                .custom_flags(libc::O_CLOEXEC | libc::O_NOFOLLOW);
            fallback.open(path)
        }
        Err(error) => Err(error),
    }
}

fn same_identity<A: UnixMeta + ?Sized, B: UnixMeta + ?Sized>(a: &A, b: &B) -> bool {
    a.dev() == b.dev()
        && a.ino() == b.ino()
        && a.len() == b.len()
        && a.mtime() == b.mtime()
        && a.mtime_nsec() == b.mtime_nsec()
        && a.ctime() == b.ctime()
        && a.ctime_nsec() == b.ctime_nsec()
}

fn same_size_and_time<A: UnixMeta + ?Sized, B: UnixMeta + ?Sized>(a: &A, b: &B) -> bool {
    a.len() == b.len()
        && a.mtime() == b.mtime()
        && a.mtime_nsec() == b.mtime_nsec()
        && a.ctime() == b.ctime()
        && a.ctime_nsec() == b.ctime_nsec()
}

fn round_physical_range(physical: u64, length: u64, block: u64) -> Option<SharedRange> {
    if block == 0 || length == 0 {
        return None;
    }
    let end = physical.checked_add(length)?;
    let start = physical - physical % block;
    let remainder = end % block;
    let end = if remainder == 0 {
        end
    } else {
        end.checked_add(block - remainder)?
    };
    SharedRange::new(start, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verified_profile() -> BtrfsProfile {
        BtrfsProfile {
            num_devices: 1,
            sectorsize: BTRFS_VERIFIED_SECTORSIZE,
            fsid: [0; BTRFS_FSID_SIZE],
            data_single: true,
            mixed: false,
            zoned: false,
        }
    }

    #[test]
    fn btrfs_verified_profile_requires_every_condition() {
        assert!(verified_profile().is_verified());

        let mut profile = verified_profile();
        profile.num_devices = 2;
        assert!(!profile.is_verified(), "multi-device must be unverified");

        let mut profile = verified_profile();
        profile.data_single = false;
        assert!(!profile.is_verified(), "non-single data must be unverified");

        let mut profile = verified_profile();
        profile.mixed = true;
        assert!(!profile.is_verified(), "mixed groups must be unverified");

        let mut profile = verified_profile();
        profile.zoned = true;
        assert!(!profile.is_verified(), "zoned must be unverified");

        let mut profile = verified_profile();
        profile.sectorsize = 16 * 1024;
        assert!(
            !profile.is_verified(),
            "16 KiB sectorsize must be unverified"
        );
    }

    #[test]
    fn physical_ranges_are_rounded_to_blocks() {
        let range = round_physical_range(4096, 100, 4096).unwrap();
        assert_eq!(range, SharedRange::new(4096, 8192).unwrap());
        let range = round_physical_range(4096, 4097, 4096).unwrap();
        assert_eq!(range, SharedRange::new(4096, 12288).unwrap());
    }

    #[test]
    fn physical_range_overflow_is_rejected() {
        assert!(round_physical_range(u64::MAX - 1, 10, 4096).is_none());
        assert!(round_physical_range(0, 0, 4096).is_none());
        assert!(round_physical_range(0, 1, 0).is_none());
    }

    #[test]
    fn identity_ignores_last_flag() {
        let extent = FiemapExtent {
            fe_logical: 0,
            fe_physical: 4096,
            fe_length: 4096,
            fe_reserved64: [0; 2],
            fe_flags: FIEMAP_EXTENT_LAST | FIEMAP_EXTENT_SHARED,
            fe_reserved: [0; 3],
        };
        let identity = ExtentIdentity::from(&extent);
        assert_eq!(identity.flags, FIEMAP_EXTENT_SHARED);
    }

    #[test]
    fn encrypted_and_unknown_flags_are_unsupported() {
        assert_ne!(UNSUPPORTED_DATA_MASK & FIEMAP_EXTENT_DATA_ENCRYPTED, 0);
        assert_ne!(UNSUPPORTED_DATA_MASK & FIEMAP_EXTENT_ENCODED, 0);
        assert_ne!(UNSUPPORTED_DATA_MASK & FIEMAP_EXTENT_NOT_ALIGNED, 0);
        assert_eq!(UNSUPPORTED_DATA_MASK & FIEMAP_EXTENT_SHARED, 0);
        assert_ne!(KNOWN_FLAG_MASK & 0x4000_0000, 0x4000_0000);
    }

    #[test]
    fn space_buffer_helpers_round_trip() {
        let mut bytes = [0u8; 16];
        write_u64(&mut bytes[0..8], 42);
        assert_eq!(read_u64(&bytes[0..8]), Some(42));
    }

    #[test]
    fn extent_identity_keeps_shared_but_not_last() {
        let a = FiemapExtent {
            fe_logical: 10,
            fe_physical: 20,
            fe_length: 30,
            fe_reserved64: [0; 2],
            fe_flags: FIEMAP_EXTENT_SHARED | FIEMAP_EXTENT_LAST,
            fe_reserved: [0; 3],
        };
        let b = FiemapExtent {
            fe_flags: FIEMAP_EXTENT_SHARED,
            ..a
        };
        assert_eq!(ExtentIdentity::from(&a), ExtentIdentity::from(&b));
    }

    #[test]
    fn file_range_limit_is_enforced_during_collection() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.bin");
        std::fs::write(&path, vec![0x5au8; 4096]).unwrap();
        let md = std::fs::metadata(&path).unwrap();
        let own_alloc = crate::scan::meta::UnixMeta::blocks(&md).saturating_mul(512);
        if own_alloc == 0 {
            return;
        }
        let fs = LinuxFsInfo {
            namespace: PhysicalNamespace::Linux {
                st_dev: crate::scan::meta::UnixMeta::dev(&md),
                fsid: [0; 2],
            },
            capability: SharedCapability::CanShare,
            comparability: AddressSpaceComparability::Verified,
            sectorsize: 4096,
        };
        match collect_file_ranges(&path, &md, &fs, own_alloc, 0) {
            Err(SharedBlockStatus::ResourceLimitExceeded) => {}
            // FIEMAP が使えない環境では上限以前に失敗するため対象外。
            Err(_) => {}
            Ok(_) => panic!("range limit was not enforced"),
        }
    }
}
