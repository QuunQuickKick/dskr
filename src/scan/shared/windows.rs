//! Windows の共有ブロック検出。
//!
//! ローカル ReFS だけで `FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT` を使い、
//! ファイルの LCN (論理クラスタ番号) を物理バイト範囲へ変換する。参照カウントは
//! 共有フラグの診断用にだけ使い、重複排除は LCN 範囲の交差で行う。
//!
//! ローカル NTFS とネットワークパスは内部で共有され得るため baseline にする。
//! exFAT / FAT32 は共有機能を持たないため `CannotShare` として厳密に集計する。

use std::ffi::c_void;
use std::fs::Metadata;
use std::os::windows::fs::MetadataExt;
use std::path::Path;

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_BUFFER_OVERFLOW, ERROR_HANDLE_EOF, ERROR_INSUFFICIENT_BUFFER,
    ERROR_MORE_DATA, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FileBasicInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
    BY_HANDLE_FILE_INFORMATION, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Ioctl::{
    FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT, STARTING_VCN_INPUT_BUFFER,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

use super::{
    normalize_ranges, union_len, PhysicalNamespace, SharedBlockStatus, SharedCapability,
    SharedRange,
};
use crate::scan::node::{FileId, IdentitySource};
use crate::scan::platform::{self, LocalFsKind};

/// 1 回の FSCTL で受け取る出力バッファのサイズ。
const OUTPUT_BUFFER_BYTES: usize = 64 * 1024;
/// `RETRIEVAL_POINTERS_AND_REFCOUNT_BUFFER` のヘッダ長。
const HEADER_BYTES: usize = 16;
/// `EXTENT_AND_REFCOUNTS` のサイズ (8 バイト境界で padding を含む 24 バイト)。
const EXTENT_BYTES: usize = 24;

/// 1 ファイル分の共有ブロック収集結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowsCollected {
    pub namespace: PhysicalNamespace,
    pub capability: SharedCapability,
    pub ranges: Vec<SharedRange>,
    pub status: Option<SharedBlockStatus>,
    /// 参照カウントが 2 以上だった extent があったか (診断用)。
    #[allow(dead_code)]
    pub shared_flag_seen: bool,
}

/// `FILE_BASIC_INFO` の比較用スナップショット。
///
/// 同じハンドルでは volume serial / file index は変わらないため、FSCTL 中の
/// 変更検出は属性・作成/更新/変更時刻で行う。ChangeTime は内容やメタデータの
/// 変更で更新され、`SetFileTime` で戻せないため、サイズや内容の変更も検出できる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BasicSnapshot {
    attributes: u32,
    creation_time: u64,
    last_write_time: u64,
    change_time: u64,
}

impl BasicSnapshot {
    fn read(handle: HANDLE) -> Option<Self> {
        let mut basic: FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            GetFileInformationByHandleEx(
                handle,
                FileBasicInfo,
                &mut basic as *mut FILE_BASIC_INFO as *mut c_void,
                std::mem::size_of::<FILE_BASIC_INFO>() as u32,
            )
        };
        if ok == 0 || basic.CreationTime < 0 || basic.LastWriteTime < 0 || basic.ChangeTime < 0 {
            return None;
        }
        Some(Self {
            attributes: basic.FileAttributes,
            creation_time: basic.CreationTime as u64,
            last_write_time: basic.LastWriteTime as u64,
            change_time: basic.ChangeTime as u64,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HandleSnapshot {
    file_id: FileId,
    size: u64,
    basic: BasicSnapshot,
}

impl HandleSnapshot {
    /// 走査時のメタデータと同じファイルを指しているか。
    ///
    /// File ID は走査時とハンドルの取得源が一致することを含めて照合する。
    /// サイズ・属性・作成 / 最終更新時刻も従来どおり確認する。
    fn validate_scanned(
        &self,
        md: &Metadata,
        scan_id: Option<FileId>,
    ) -> Result<(), SharedBlockStatus> {
        refs_identity_validates(scan_id, Some(self.file_id))?;
        if self.size == md.len()
            && self.basic.attributes == md.file_attributes()
            && self.basic.creation_time == md.creation_time()
            && self.basic.last_write_time == md.last_write_time()
        {
            Ok(())
        } else {
            Err(SharedBlockStatus::QueryFailed)
        }
    }
}

/// 走査時の File ID がハンドルの File ID と一致するか確認する。
///
/// ローカル ReFS は 128-bit `FILE_ID_INFO` FileId (`WindowsFileId128`) を必須とし、
/// 走査時・ハンドルのどちらかで取得できない場合や取得源が異なる場合も照合不可とする。
/// 照合不可は `QueryFailed`、両方取得できて値が異なる場合は `ChangedDuringScan`。
fn refs_identity_validates(
    scan_id: Option<FileId>,
    handle_id: Option<FileId>,
) -> Result<(), SharedBlockStatus> {
    let valid_refs_id = |id: Option<FileId>| {
        id.filter(|id| id.is_known() && id.source == IdentitySource::WindowsFileId128)
    };
    let Some(scan_id) = valid_refs_id(scan_id) else {
        return Err(SharedBlockStatus::QueryFailed);
    };
    let Some(handle_id) = valid_refs_id(handle_id) else {
        return Err(SharedBlockStatus::QueryFailed);
    };
    if scan_id != handle_id {
        return Err(SharedBlockStatus::ChangedDuringScan);
    }
    Ok(())
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn default_namespace() -> PhysicalNamespace {
    PhysicalNamespace::Windows {
        volume_serial: 0,
        cluster_size: 0,
    }
}

/// 1 ファイルの共有ブロック情報を収集する。
///
/// ハンドルを開けない場合も呼び出し側が baseline に含められるよう、
/// `volume_serial = 0` のフォールバック namespace とエラー状態を返す。
pub fn collect_shared_file(
    path: &Path,
    md: &Metadata,
    scan_id: Option<FileId>,
    own_alloc: u64,
    max_ranges: usize,
) -> WindowsCollected {
    let Some(handle) = open_metadata_handle(path) else {
        return failed(
            default_namespace(),
            SharedCapability::Optional,
            SharedBlockStatus::QueryFailed,
        );
    };
    let Some(file_info) = read_file_info(handle.0) else {
        return failed(
            default_namespace(),
            SharedCapability::Optional,
            SharedBlockStatus::QueryFailed,
        );
    };
    collect_shared_file_from_parts(
        path, md, scan_id, own_alloc, max_ranges, handle.0, &file_info,
    )
}

/// メタデータ取得用に開いたハンドルを再利用して共有ブロックを収集する。
///
/// `file` は呼び出し側が所有し、この関数の実行中は開いたままにする。
pub(crate) fn collect_shared_file_with_open(
    path: &Path,
    md: &Metadata,
    scan_id: Option<FileId>,
    own_alloc: u64,
    max_ranges: usize,
    file: &mut platform::OpenedMetadataFile,
) -> WindowsCollected {
    let Some(file_info) = file.file_info().copied() else {
        return failed(
            default_namespace(),
            SharedCapability::Optional,
            SharedBlockStatus::QueryFailed,
        );
    };
    let handle = file.handle();
    collect_shared_file_from_parts(path, md, scan_id, own_alloc, max_ranges, handle, &file_info)
}

#[allow(clippy::too_many_arguments)]
fn collect_shared_file_from_parts(
    path: &Path,
    md: &Metadata,
    scan_id: Option<FileId>,
    own_alloc: u64,
    max_ranges: usize,
    handle: HANDLE,
    file_info: &BY_HANDLE_FILE_INFORMATION,
) -> WindowsCollected {
    let volume_serial = file_info.dwVolumeSerialNumber as u64;

    if platform::is_network_path(path) {
        return WindowsCollected {
            namespace: PhysicalNamespace::Windows {
                volume_serial,
                cluster_size: 0,
            },
            capability: SharedCapability::Optional,
            ranges: Vec::new(),
            status: Some(SharedBlockStatus::UnverifiedAddressSpace),
            shared_flag_seen: false,
        };
    }

    let cluster_size = cached_cluster_size(path, volume_serial).unwrap_or(0);
    let namespace = PhysicalNamespace::Windows {
        volume_serial,
        cluster_size,
    };
    let kind = platform::volume_fs_kind(handle, volume_serial);

    let (capability, ranges, status, shared_flag_seen) = match kind {
        Some(LocalFsKind::Refs) if cluster_size > 0 => {
            if own_alloc % u64::from(cluster_size) != 0 {
                // 小さな resident ファイルなどは AllocationSize がクラスタ境界に
                // ならない。extent と一致しないため baseline にする。
                return failed(
                    namespace,
                    SharedCapability::CanShare,
                    SharedBlockStatus::UnsupportedExtent,
                );
            }
            let Some(before) = snapshot_from_file_info(handle, file_info) else {
                return failed(
                    namespace,
                    SharedCapability::CanShare,
                    SharedBlockStatus::QueryFailed,
                );
            };
            if let Err(status) = before.validate_scanned(md, scan_id) {
                return failed(namespace, SharedCapability::CanShare, status);
            }
            match query_refs_ranges(handle, own_alloc, cluster_size, max_ranges) {
                Ok(collected) => {
                    // 同じハンドルなので ID は変わらない。ChangeTime は内容・
                    // サイズ・属性の変更で更新されるため、FSCTL 後の確認は
                    // FileBasicInfo 1 回に絞る。
                    let Some(after) = BasicSnapshot::read(handle) else {
                        return failed(
                            namespace,
                            SharedCapability::CanShare,
                            SharedBlockStatus::QueryFailed,
                        );
                    };
                    if after != before.basic {
                        return failed(
                            namespace,
                            SharedCapability::CanShare,
                            SharedBlockStatus::ChangedDuringScan,
                        );
                    }
                    (
                        SharedCapability::CanShare,
                        collected.ranges,
                        None,
                        collected.shared_flag_seen,
                    )
                }
                Err(status) => (SharedCapability::CanShare, Vec::new(), Some(status), false),
            }
        }
        Some(LocalFsKind::Refs) => (
            SharedCapability::Optional,
            Vec::new(),
            Some(SharedBlockStatus::UnverifiedAddressSpace),
            false,
        ),
        Some(LocalFsKind::Ntfs) => (
            SharedCapability::Optional,
            Vec::new(),
            Some(SharedBlockStatus::UnverifiedAddressSpace),
            false,
        ),
        Some(LocalFsKind::ExFat) | Some(LocalFsKind::Fat32) => {
            (SharedCapability::CannotShare, Vec::new(), None, false)
        }
        Some(LocalFsKind::Other) | None => (
            SharedCapability::Optional,
            Vec::new(),
            Some(SharedBlockStatus::UnsupportedFilesystem),
            false,
        ),
    };

    WindowsCollected {
        namespace,
        capability,
        ranges,
        status,
        shared_flag_seen,
    }
}

fn failed(
    namespace: PhysicalNamespace,
    capability: SharedCapability,
    status: SharedBlockStatus,
) -> WindowsCollected {
    WindowsCollected {
        namespace,
        capability,
        ranges: Vec::new(),
        status: Some(status),
        shared_flag_seen: false,
    }
}

fn open_metadata_handle(path: &Path) -> Option<OwnedHandle> {
    let wide = platform::to_wide(path);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return None;
    }
    Some(OwnedHandle(handle))
}

fn read_file_info(handle: HANDLE) -> Option<BY_HANDLE_FILE_INFORMATION> {
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(handle, &mut info) } == 0
        || info.dwVolumeSerialNumber == 0
    {
        return None;
    }
    Some(info)
}

fn snapshot_from_file_info(
    handle: HANDLE,
    info: &BY_HANDLE_FILE_INFORMATION,
) -> Option<HandleSnapshot> {
    let volume_serial = info.dwVolumeSerialNumber as u64;
    let file_index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
    if volume_serial == 0 || file_index == 0 {
        return None;
    }
    // ローカル ReFS は 128-bit `FILE_ID_INFO` FileId を必須とする。
    // 取得できない場合は照合不能として baseline に戻す。
    let file_id = platform::file_id_128_from_handle(handle).ok()?;
    if !file_id.is_known() || file_id.source != IdentitySource::WindowsFileId128 {
        return None;
    }
    let size = ((info.nFileSizeHigh as u64) << 32) | info.nFileSizeLow as u64;
    let basic = BasicSnapshot::read(handle)?;
    Some(HandleSnapshot {
        file_id,
        size,
        basic,
    })
}

/// ボリューム単位でクラスタサイズをキャッシュする。
fn cached_cluster_size(path: &Path, volume_serial: u64) -> Option<u32> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    static CACHE: OnceLock<Mutex<HashMap<u64, Option<u32>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(value) = map.get(&volume_serial) {
            return *value;
        }
    }
    let value = platform::allocation_unit_bytes(path);
    if let Ok(mut map) = cache.lock() {
        map.insert(volume_serial, value);
    }
    value
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ExtentEntry {
    next_vcn: i64,
    lcn: i64,
    reference_count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ExtentPage {
    starting_vcn: i64,
    entries: Vec<ExtentEntry>,
}

fn parse_page(bytes: &[u8]) -> Result<ExtentPage, SharedBlockStatus> {
    if bytes.len() < HEADER_BYTES {
        return Err(SharedBlockStatus::QueryFailed);
    }
    let extent_count = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let starting_vcn = i64::from_le_bytes([
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
    ]);
    if starting_vcn < 0 {
        return Err(SharedBlockStatus::QueryFailed);
    }
    let needed = extent_count
        .checked_mul(EXTENT_BYTES)
        .and_then(|value| value.checked_add(HEADER_BYTES))
        .ok_or(SharedBlockStatus::QueryFailed)?;
    if needed > bytes.len() {
        return Err(SharedBlockStatus::QueryFailed);
    }
    let mut entries = Vec::with_capacity(extent_count);
    for i in 0..extent_count {
        let offset = HEADER_BYTES + i * EXTENT_BYTES;
        let next_vcn = i64::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]);
        let lcn = i64::from_le_bytes([
            bytes[offset + 8],
            bytes[offset + 9],
            bytes[offset + 10],
            bytes[offset + 11],
            bytes[offset + 12],
            bytes[offset + 13],
            bytes[offset + 14],
            bytes[offset + 15],
        ]);
        let reference_count = u32::from_le_bytes([
            bytes[offset + 16],
            bytes[offset + 17],
            bytes[offset + 18],
            bytes[offset + 19],
        ]);
        entries.push(ExtentEntry {
            next_vcn,
            lcn,
            reference_count,
        });
    }
    Ok(ExtentPage {
        starting_vcn,
        entries,
    })
}

fn apply_page(
    page: &ExtentPage,
    expected_start_vcn: i64,
    cluster_size: u32,
    ranges: &mut Vec<SharedRange>,
    max_ranges: usize,
    shared_flag_seen: &mut bool,
) -> Result<i64, SharedBlockStatus> {
    if page.starting_vcn != expected_start_vcn || cluster_size == 0 {
        return Err(SharedBlockStatus::QueryFailed);
    }
    let cluster = u64::from(cluster_size);
    let mut current_vcn = page.starting_vcn;
    for entry in &page.entries {
        if entry.next_vcn <= current_vcn || entry.reference_count == 0 {
            return Err(SharedBlockStatus::QueryFailed);
        }
        let clusters = (entry.next_vcn - current_vcn) as u64;
        if entry.lcn >= 0 {
            let lcn = entry.lcn as u64;
            let start = lcn
                .checked_mul(cluster)
                .ok_or(SharedBlockStatus::UnsupportedExtent)?;
            let length = clusters
                .checked_mul(cluster)
                .ok_or(SharedBlockStatus::UnsupportedExtent)?;
            let end = start
                .checked_add(length)
                .ok_or(SharedBlockStatus::UnsupportedExtent)?;
            let range = SharedRange::new(start, end).ok_or(SharedBlockStatus::UnsupportedExtent)?;
            if ranges.len() >= max_ranges {
                return Err(SharedBlockStatus::ResourceLimitExceeded);
            }
            ranges.push(range);
            if entry.reference_count > 1 {
                *shared_flag_seen = true;
            }
        } else if entry.lcn != -1 {
            return Err(SharedBlockStatus::UnsupportedExtent);
        }
        current_vcn = entry.next_vcn;
    }
    Ok(current_vcn)
}

fn query_refs_ranges(
    handle: HANDLE,
    own_alloc: u64,
    cluster_size: u32,
    max_ranges: usize,
) -> Result<WindowsCollectedRanges, SharedBlockStatus> {
    use std::cell::RefCell;
    thread_local! {
        /// FSCTL の応答バッファ。ワーカースレッドごとに再利用し、
        /// ファイルごとの 64 KiB 確保・ゼロ埋めを避ける。
        static EXTENT_BUFFER: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    }

    let words = OUTPUT_BUFFER_BYTES / std::mem::size_of::<u64>();
    EXTENT_BUFFER.with(|cell| {
        let mut buffer = cell.borrow_mut();
        if buffer.len() < words {
            buffer.resize(words, 0);
        }
        query_refs_ranges_with_buffer(
            handle,
            own_alloc,
            cluster_size,
            max_ranges,
            &mut buffer[..words],
        )
    })
}

fn query_refs_ranges_with_buffer(
    handle: HANDLE,
    own_alloc: u64,
    cluster_size: u32,
    max_ranges: usize,
    buffer: &mut [u64],
) -> Result<WindowsCollectedRanges, SharedBlockStatus> {
    if cluster_size == 0 || own_alloc % u64::from(cluster_size) != 0 {
        return Err(SharedBlockStatus::UnsupportedExtent);
    }
    let mut start_vcn = 0i64;
    let mut ranges = Vec::new();
    let mut shared_flag_seen = false;
    let mut total_extents = 0usize;

    loop {
        let input = STARTING_VCN_INPUT_BUFFER {
            StartingVcn: start_vcn,
        };
        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                FSCTL_GET_RETRIEVAL_POINTERS_AND_REFCOUNT,
                &input as *const STARTING_VCN_INPUT_BUFFER as *const c_void,
                std::mem::size_of::<STARTING_VCN_INPUT_BUFFER>() as u32,
                buffer.as_mut_ptr() as *mut c_void,
                OUTPUT_BUFFER_BYTES as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        let error = if ok == 0 {
            unsafe { GetLastError() }
        } else {
            0
        };
        let overflow = if ok != 0 {
            false
        } else if error == ERROR_MORE_DATA
            || error == ERROR_BUFFER_OVERFLOW
            || error == ERROR_INSUFFICIENT_BUFFER
        {
            true
        } else if error == ERROR_HANDLE_EOF {
            return Err(SharedBlockStatus::UnsupportedExtent);
        } else {
            return Err(SharedBlockStatus::QueryFailed);
        };
        let returned_bytes = returned as usize;
        if returned_bytes > OUTPUT_BUFFER_BYTES {
            return Err(SharedBlockStatus::QueryFailed);
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(buffer.as_ptr() as *const u8, returned_bytes) };
        let page = parse_page(bytes)?;
        total_extents = total_extents
            .checked_add(page.entries.len())
            .ok_or(SharedBlockStatus::ResourceLimitExceeded)?;
        if total_extents > max_ranges {
            return Err(SharedBlockStatus::ResourceLimitExceeded);
        }
        let last_vcn = apply_page(
            &page,
            start_vcn,
            cluster_size,
            &mut ranges,
            max_ranges,
            &mut shared_flag_seen,
        )?;
        if !overflow {
            break;
        }
        if page.entries.is_empty() || last_vcn <= start_vcn {
            return Err(SharedBlockStatus::QueryFailed);
        }
        start_vcn = last_vcn;
    }

    normalize_ranges(&mut ranges);
    let Some(union) = union_len(&ranges) else {
        return Err(SharedBlockStatus::SharedOnceOverflow);
    };
    if union != own_alloc {
        return Err(SharedBlockStatus::UnsupportedExtent);
    }
    Ok(WindowsCollectedRanges {
        ranges,
        shared_flag_seen,
    })
}

struct WindowsCollectedRanges {
    ranges: Vec<SharedRange>,
    shared_flag_seen: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(count: u32, starting_vcn: i64) -> Vec<u8> {
        let mut bytes = vec![0u8; HEADER_BYTES];
        bytes[0..4].copy_from_slice(&count.to_le_bytes());
        bytes[8..16].copy_from_slice(&starting_vcn.to_le_bytes());
        bytes
    }

    fn extent(next_vcn: i64, lcn: i64, reference_count: u32) -> [u8; EXTENT_BYTES] {
        let mut bytes = [0u8; EXTENT_BYTES];
        bytes[0..8].copy_from_slice(&next_vcn.to_le_bytes());
        bytes[8..16].copy_from_slice(&lcn.to_le_bytes());
        bytes[16..20].copy_from_slice(&reference_count.to_le_bytes());
        bytes
    }

    fn page_bytes(starting_vcn: i64, extents: &[(i64, i64, u32)]) -> Vec<u8> {
        let mut bytes = header(extents.len() as u32, starting_vcn);
        for &(next_vcn, lcn, reference_count) in extents {
            bytes.extend_from_slice(&extent(next_vcn, lcn, reference_count));
        }
        bytes
    }

    #[test]
    fn parses_empty_and_single_extent_pages() {
        let empty = parse_page(&header(0, 0)).unwrap();
        assert_eq!(empty.starting_vcn, 0);
        assert!(empty.entries.is_empty());

        let bytes = page_bytes(0, &[(256, 1_453_568, 2)]);
        let page = parse_page(&bytes).unwrap();
        assert_eq!(page.starting_vcn, 0);
        assert_eq!(
            page.entries,
            vec![ExtentEntry {
                next_vcn: 256,
                lcn: 1_453_568,
                reference_count: 2,
            }]
        );
    }

    #[test]
    fn rejects_truncated_or_inconsistent_pages() {
        assert_eq!(
            parse_page(&[0u8; 15]).unwrap_err(),
            SharedBlockStatus::QueryFailed
        );
        let mut bytes = header(2, 0);
        bytes.extend_from_slice(&extent(1, 10, 1));
        assert_eq!(
            parse_page(&bytes).unwrap_err(),
            SharedBlockStatus::QueryFailed
        );
        let mut negative = header(0, 0);
        negative[8..16].copy_from_slice(&(-1i64).to_le_bytes());
        assert_eq!(
            parse_page(&negative).unwrap_err(),
            SharedBlockStatus::QueryFailed
        );
    }

    #[test]
    fn maps_lcn_clusters_to_byte_ranges() {
        let page = parse_page(&page_bytes(0, &[(4, 10, 1), (6, 20, 3)])).unwrap();
        let mut ranges = Vec::new();
        let mut shared = false;
        let last = apply_page(&page, 0, 4096, &mut ranges, 16, &mut shared).unwrap();
        assert_eq!(last, 6);
        assert!(shared);
        assert_eq!(
            ranges,
            vec![
                SharedRange::new(10 * 4096, 14 * 4096).unwrap(),
                SharedRange::new(20 * 4096, 22 * 4096).unwrap(),
            ]
        );
    }

    #[test]
    fn skips_sparse_holes_but_validates_lcn() {
        let page = parse_page(&page_bytes(0, &[(128, -1, 1), (129, 50, 1), (256, -1, 1)])).unwrap();
        let mut ranges = Vec::new();
        let mut shared = false;
        apply_page(&page, 0, 4096, &mut ranges, 16, &mut shared).unwrap();
        assert_eq!(
            ranges,
            vec![SharedRange::new(50 * 4096, 51 * 4096).unwrap()]
        );

        let bad = parse_page(&page_bytes(0, &[(1, -2, 1)])).unwrap();
        assert_eq!(
            apply_page(&bad, 0, 4096, &mut Vec::new(), 16, &mut false).unwrap_err(),
            SharedBlockStatus::UnsupportedExtent
        );
    }

    #[test]
    fn rejects_invalid_vcn_and_reference_counts() {
        let page = parse_page(&page_bytes(0, &[(1, 10, 1), (1, 20, 1)])).unwrap();
        assert_eq!(
            apply_page(&page, 0, 4096, &mut Vec::new(), 16, &mut false).unwrap_err(),
            SharedBlockStatus::QueryFailed
        );

        let page = parse_page(&page_bytes(0, &[(1, 10, 0)])).unwrap();
        assert_eq!(
            apply_page(&page, 0, 4096, &mut Vec::new(), 16, &mut false).unwrap_err(),
            SharedBlockStatus::QueryFailed
        );
        assert_eq!(
            apply_page(
                &parse_page(&page_bytes(0, &[])).unwrap(),
                1,
                4096,
                &mut Vec::new(),
                16,
                &mut false
            )
            .unwrap_err(),
            SharedBlockStatus::QueryFailed
        );
    }

    #[test]
    fn rejects_range_limit_and_overflow() {
        let page = parse_page(&page_bytes(0, &[(1, 10, 1), (2, 20, 1)])).unwrap();
        assert_eq!(
            apply_page(&page, 0, 4096, &mut Vec::new(), 1, &mut false).unwrap_err(),
            SharedBlockStatus::ResourceLimitExceeded
        );

        let overflow = parse_page(&page_bytes(0, &[(1, i64::MAX, 1)])).unwrap();
        assert_eq!(
            apply_page(&overflow, 0, 4096, &mut Vec::new(), 16, &mut false).unwrap_err(),
            SharedBlockStatus::UnsupportedExtent
        );
    }

    #[test]
    fn snapshot_matches_only_matching_metadata_on_windows() {
        // Windows のメタデータ比較は実ファイルで統合テストから確認する。
        // ここでは構造体の同値条件を単体で確認する。
        let basic = BasicSnapshot {
            attributes: 4,
            creation_time: 5,
            last_write_time: 6,
            change_time: 7,
        };
        let refs_id = |volume, index| FileId::new(volume, index, IdentitySource::WindowsFileId128);
        let file_id = refs_id(9, 10);
        let snapshot = HandleSnapshot {
            file_id,
            size: 3,
            basic,
        };
        assert_eq!(
            snapshot,
            HandleSnapshot {
                file_id,
                basic: BasicSnapshot {
                    change_time: 7,
                    ..basic
                },
                ..snapshot
            }
        );
        assert_ne!(
            snapshot,
            HandleSnapshot {
                file_id: refs_id(9, 11),
                ..snapshot
            }
        );
    }

    #[test]
    fn refs_identity_requires_matching_128_bit_file_id() {
        let refs_id = |volume, index| FileId::new(volume, index, IdentitySource::WindowsFileId128);
        let scan = refs_id(7, 0x1234);
        let same = refs_id(7, 0x1234);
        assert_eq!(refs_identity_validates(Some(scan), Some(same)), Ok(()));

        let other_index = refs_id(7, 0x5678);
        assert_eq!(
            refs_identity_validates(Some(scan), Some(other_index)),
            Err(SharedBlockStatus::ChangedDuringScan)
        );
        let other_volume = refs_id(8, 0x1234);
        assert_eq!(
            refs_identity_validates(Some(scan), Some(other_volume)),
            Err(SharedBlockStatus::ChangedDuringScan)
        );

        // 取得不能・取得源不明・64-bit のみは照合不可として拒否する。
        assert_eq!(
            refs_identity_validates(None, Some(scan)),
            Err(SharedBlockStatus::QueryFailed)
        );
        assert_eq!(
            refs_identity_validates(Some(scan), None),
            Err(SharedBlockStatus::QueryFailed)
        );
        assert_eq!(
            refs_identity_validates(None, None),
            Err(SharedBlockStatus::QueryFailed)
        );
        assert_eq!(
            refs_identity_validates(Some(FileId::UNKNOWN), Some(scan)),
            Err(SharedBlockStatus::QueryFailed)
        );
        assert_eq!(
            refs_identity_validates(Some(scan), Some(FileId::UNKNOWN)),
            Err(SharedBlockStatus::QueryFailed)
        );
        let scan_64 = FileId::windows_index_64(7, 0x1234);
        let handle_64 = FileId::windows_index_64(7, 0x1234);
        assert_eq!(
            refs_identity_validates(Some(scan_64), Some(handle_64)),
            Err(SharedBlockStatus::QueryFailed)
        );
        assert_eq!(
            refs_identity_validates(Some(scan), Some(handle_64)),
            Err(SharedBlockStatus::QueryFailed)
        );
    }
}
