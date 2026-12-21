//! プラットフォーム固有処理: 割当サイズ、ハードリンク判定、ボリューム識別、
//! プロセス優先度・I/O 優先度の適用。

use std::ffi::OsStr;
#[cfg(any(windows, target_os = "macos", not(unix)))]
use std::fs::Metadata;
use std::path::Path;

use super::meta::MetaKind;
#[cfg(unix)]
use super::meta::UnixMeta;
use super::node::{FileId, IdentitySource};

#[cfg(windows)]
use crate::cli::IoPriority;
#[cfg(unix)]
use crate::cli::IoPriority;
#[cfg(windows)]
use windows_sys::Win32::Foundation::HANDLE;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::BY_HANDLE_FILE_INFORMATION;

/// ローカルファイルシステムの種別。
///
/// OS が返すファイルシステム名を字句的に分類し、割当サイズ取得や削除方針の
/// 分岐をここへ集約する。未知の名前は `Other` として安全側に倒す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalFsKind {
    Ntfs,
    Refs,
    ExFat,
    Fat32,
    Other,
}

impl LocalFsKind {
    /// OS が返すファイルシステム名から種別を判定する (大文字小文字を区別しない)。
    pub fn from_name(name: &str) -> Self {
        if name.eq_ignore_ascii_case("NTFS") {
            Self::Ntfs
        } else if name.eq_ignore_ascii_case("ReFS") {
            Self::Refs
        } else if name.eq_ignore_ascii_case("exFAT") {
            Self::ExFat
        } else if name.eq_ignore_ascii_case("FAT32") {
            Self::Fat32
        } else {
            Self::Other
        }
    }

    /// NTFS か。NTFS 固有の割当サイズ取得やネイティブ列挙に使う。
    pub fn is_ntfs(self) -> bool {
        self == Self::Ntfs
    }

    /// ReFS か。ローカル ReFS は 128-bit FileId を要求する。
    pub fn is_refs(self) -> bool {
        self == Self::Refs
    }

    /// ローカルのハンドルベース削除を許可するか。
    ///
    /// exFAT / FAT32 はファイル / 空ディレクトリの削除に対応する。ただし
    /// 取得できる識別子は 64-bit file index のみで、リンクは対象外。
    pub fn supports_local_handle_delete(self) -> bool {
        matches!(self, Self::Ntfs | Self::Refs | Self::ExFat | Self::Fat32)
    }

    /// ネットワーク共有のハンドルベース削除を許可するか。
    pub fn supports_network_handle_delete(self) -> bool {
        matches!(self, Self::Ntfs)
    }

    /// ローカルのリンク削除を許可するか。
    pub fn supports_local_link_delete(self) -> bool {
        matches!(self, Self::Ntfs | Self::Refs)
    }

    /// 表示用の正規化されたファイルシステム名。未知の種別は None。
    pub fn canonical_name(self) -> Option<&'static str> {
        match self {
            Self::Ntfs => Some("NTFS"),
            Self::Refs => Some("ReFS"),
            Self::ExFat => Some("exFAT"),
            Self::Fat32 => Some("FAT32"),
            Self::Other => None,
        }
    }
}

/// 走査ルートが属するボリュームの表示用情報。
///
/// ファイルシステム名や容量を取得できない環境では、各フィールドが `None` に
/// なります。ネットワークパスは追加の通信を避けるため対象外です。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeInfo {
    /// OS が返すファイルシステム名 (既知の Windows FS は正規化)。
    pub filesystem: Option<String>,
    /// ボリューム全体の容量 (バイト)。
    pub total_bytes: Option<u64>,
    /// 現在の利用者が利用できる空き容量 (バイト)。
    pub available_bytes: Option<u64>,
}

impl VolumeInfo {
    /// 表示できる情報が何もないか。
    pub fn is_empty(&self) -> bool {
        self.filesystem.is_none() && self.total_bytes.is_none() && self.available_bytes.is_none()
    }
}

/// パスが属するローカルボリュームの情報を取得する。
///
/// Windows は UNC / ネットワークドライブでは `None` を返します。Unix は
/// `statvfs` から容量を取得し、ファイルシステム名は取得しません。
#[cfg(windows)]
pub fn volume_info(path: &Path) -> Option<VolumeInfo> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    if is_network_path(path) {
        return None;
    }
    if !path.exists() {
        return None;
    }
    let check_path = local_volume_path_for_check(path)?;
    let filesystem = filesystem_name(&check_path).map(|name| {
        LocalFsKind::from_name(&name)
            .canonical_name()
            .map(str::to_string)
            .unwrap_or(name)
    });
    let wide = to_wide(&check_path);
    let mut available = 0u64;
    let mut total = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            &mut total,
            std::ptr::null_mut(),
        )
    };
    let (total_bytes, available_bytes) = if ok != 0 {
        (Some(total), Some(available))
    } else {
        (None, None)
    };
    let info = VolumeInfo {
        filesystem,
        total_bytes,
        available_bytes,
    };
    if info.is_empty() {
        None
    } else {
        Some(info)
    }
}

#[cfg(unix)]
pub fn volume_info(path: &Path) -> Option<VolumeInfo> {
    use std::os::unix::ffi::OsStrExt;

    if !path.exists() {
        return None;
    }
    let cpath = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(cpath.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let block_size = if st.f_frsize > 0 {
        st.f_frsize as u64
    } else {
        st.f_bsize as u64
    };
    let total = (st.f_blocks as u64).saturating_mul(block_size);
    let available = (st.f_bavail as u64).saturating_mul(block_size);
    Some(VolumeInfo {
        filesystem: None,
        total_bytes: Some(total),
        available_bytes: Some(available),
    })
}

#[cfg(not(any(unix, windows)))]
pub fn volume_info(_path: &Path) -> Option<VolumeInfo> {
    None
}

/// ファイル自体のサイズ情報。割当サイズとハードリンク重複排除用のキー。
///
/// Windows では 1 回のハンドルオープンで両方を取得する (F3 最適化)。
pub struct FileSizeInfo {
    /// ディスク上の占有量 (割当サイズ)。
    pub alloc: u64,
    /// `alloc` が実際の割当サイズとして取得できたか。
    /// false のときは見かけのサイズなどで代替している。
    pub alloc_exact: bool,
    /// 同一実体の判定キー。ハードリンク数が 2 以上のファイルのみ設定される。
    /// 取得できない、または重複排除が不要な場合は None。
    /// Windows ReFS は 128-bit FileId、その他は 64-bit file index を u128 に
    /// 格納する。
    pub hardlink: Option<(u64, u128)>,
    /// 削除時の同一性検証用の ID。要求されない、または取得できない場合は None。
    pub id: Option<FileId>,
}

/// ファイルの割当サイズとハードリンクキーを取得する。
///
/// - Unix: メタデータのみ (追加のシステムコールなし)。`st_blocks × 512`。
/// - Windows: 割当サイズとハードリンクキーを 1 回の `CreateFileW` で取得し、
///   失敗時・不審な値時は別ハンドルの `AllocationSize` にフォールバックする。
///   `DSKR_NO_MERGED_HANDLE` を設定すると常にフォールバック経路を使う。
#[cfg(unix)]
pub fn file_size_info<M: UnixMeta + ?Sized>(
    md: &M,
    path: &Path,
    want_alloc: bool,
    want_hardlink: bool,
    want_identity: bool,
) -> FileSizeInfo {
    let _ = path;
    let _ = want_alloc;
    FileSizeInfo {
        alloc: md.blocks().saturating_mul(512),
        alloc_exact: true,
        // リンク数 1 のファイルは重複排除の対象外。キーを保持しないことで
        // スキャン後のハードリンクグループも実際の重複だけに限定する。
        hardlink: if want_hardlink && md.is_file() && md.nlink() > 1 {
            Some((md.dev(), md.ino() as u128))
        } else {
            None
        },
        id: if want_identity {
            file_id(md, path, false)
        } else {
            None
        },
    }
}

/// ファイルの割当サイズとハードリンクキーを取得する。
///
/// - Unix: メタデータのみ (追加のシステムコールなし)。`st_blocks × 512`。
/// - Windows: 割当サイズとハードリンクキーを 1 回の `CreateFileW` で取得し、
///   失敗時・不審な値時は別ハンドルの `AllocationSize` にフォールバックする。
///   `DSKR_NO_MERGED_HANDLE` を設定すると常にフォールバック経路を使う。
#[cfg(windows)]
pub fn file_size_info(
    md: &Metadata,
    path: &Path,
    want_alloc: bool,
    want_hardlink: bool,
    want_identity: bool,
) -> FileSizeInfo {
    if !want_alloc && !want_hardlink && !want_identity {
        return FileSizeInfo {
            alloc: md.len(),
            alloc_exact: false,
            hardlink: None,
            id: None,
        };
    }
    if merged_handle_disabled() {
        return fallback_size_info(md, path, want_alloc, want_hardlink, want_identity);
    }
    match file_size_info_by_handle(md, path, want_alloc, want_hardlink, want_identity) {
        Some(info) => info,
        None => fallback_size_info(md, path, want_alloc, want_hardlink, want_identity),
    }
}

/// フォールバック経路 (別ハンドルで AllocationSize を取得)。
#[cfg(windows)]
fn fallback_size_info(
    md: &Metadata,
    path: &Path,
    want_alloc: bool,
    want_hardlink: bool,
    want_identity: bool,
) -> FileSizeInfo {
    let (alloc, alloc_exact) = if want_alloc {
        match allocation_size_by_path(path, md.len()) {
            Some(a) => (a, true),
            None => (md.len(), false),
        }
    } else {
        (md.len(), false)
    };
    FileSizeInfo {
        alloc,
        alloc_exact,
        hardlink: if want_hardlink {
            hardlink_info_by_handle(path)
        } else {
            None
        },
        id: if want_identity {
            file_id(md, path, false)
        } else {
            None
        },
    }
}

/// 統合ハンドル経路を無効化するフィールドテスト用の逃し道。
#[cfg(windows)]
fn merged_handle_disabled() -> bool {
    static DISABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DISABLED.get_or_init(|| std::env::var_os("DSKR_NO_MERGED_HANDLE").is_some())
}

/// Windows のメタデータ取得用に開いたハンドル。
///
/// `file_size_info` と共有ブロック収集で同じハンドルを再利用できるよう、
/// 取得済みの `BY_HANDLE_FILE_INFORMATION` もキャッシュする。
#[cfg(windows)]
pub(crate) struct OpenedMetadataFile {
    handle: HANDLE,
    file_info: Option<BY_HANDLE_FILE_INFORMATION>,
}

#[cfg(windows)]
impl OpenedMetadataFile {
    pub(crate) fn handle(&self) -> HANDLE {
        self.handle
    }

    pub(crate) fn file_info(&mut self) -> Option<&BY_HANDLE_FILE_INFORMATION> {
        if self.file_info.is_none() {
            use windows_sys::Win32::Storage::FileSystem::GetFileInformationByHandle;

            let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
            let ok = unsafe { GetFileInformationByHandle(self.handle, &mut info) };
            if ok == 0 || info.dwVolumeSerialNumber == 0 {
                return None;
            }
            self.file_info = Some(info);
        }
        self.file_info.as_ref()
    }
}

#[cfg(windows)]
impl Drop for OpenedMetadataFile {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;

        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

/// 属性問い合わせ用のハンドルを 1 つ開く。
#[cfg(windows)]
fn open_metadata_file(path: &Path) -> Option<OpenedMetadataFile> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    // 属性問い合わせのみ。FILE_READ_ATTRIBUTES はデータ読み出しを含まないため
    // クラウド プレースホルダを水和させない。
    let wide = to_wide(path);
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
    Some(OpenedMetadataFile {
        handle,
        file_info: None,
    })
}

/// ReFS のハードリンクキー。`FILE_ID_INFO` の volume / index に統一する。
#[cfg(windows)]
fn select_hardlink_key(
    volume: u64,
    index: u64,
    refs: bool,
    file_id_128: Option<FileId>,
) -> Option<(u64, u128)> {
    if refs {
        file_id_128.map(|id| (id.volume, id.index))
    } else {
        Some((volume, index as u128))
    }
}

#[cfg(windows)]
fn file_size_info_from_open(
    md: &Metadata,
    file: &mut OpenedMetadataFile,
    want_alloc: bool,
    want_hardlink: bool,
    want_identity: bool,
) -> Option<FileSizeInfo> {
    let mut hardlink = None;
    let mut id = None;
    let mut volume_serial = None;
    if want_hardlink || want_identity {
        let info = *file.file_info()?;
        let volume = info.dwVolumeSerialNumber as u64;
        let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
        if index == 0 {
            return None;
        }
        volume_serial = Some(volume);
        let links = want_hardlink && info.nNumberOfLinks > 1;
        let refs = links && volume_fs_kind(file.handle, volume) == Some(LocalFsKind::Refs);
        let file_id_128 = if want_identity || refs {
            file_id_128_from_handle(file.handle).ok()
        } else {
            None
        };
        if want_identity {
            // 128 ビット FileId を優先し、取得できない場合だけ 64 ビットへ
            // フォールバックする。取得源は FileId に保持する。
            id = file_id_128.or_else(|| file_id_64_from_info(&info));
        }
        // リンク数 1 のファイルは重複排除の対象外。
        if links {
            // ReFS は FILE_ID_INFO の volume / index をキーに統一する。
            // BY_HANDLE の 32-bit volume serial とは値が異なる場合がある。
            hardlink = Some(select_hardlink_key(volume, index, refs, file_id_128)?);
        }
    }

    let mut alloc = md.len();
    let mut alloc_exact = false;
    if want_alloc {
        alloc = allocation_size_from_handle(file.handle, volume_serial, md.len())?;
        alloc_exact = true;
    }

    Some(FileSizeInfo {
        alloc,
        alloc_exact,
        hardlink,
        id,
    })
}

#[cfg(windows)]
fn file_size_info_by_handle(
    md: &Metadata,
    path: &Path,
    want_alloc: bool,
    want_hardlink: bool,
    want_identity: bool,
) -> Option<FileSizeInfo> {
    let mut file = open_metadata_file(path)?;
    file_size_info_from_open(md, &mut file, want_alloc, want_hardlink, want_identity)
}

/// Windows: 1 回のハンドルオープンで `FileSizeInfo` を取得し、同じハンドルを
/// `with_open` に渡す。統合ハンドル経路が使えない場合は従来のフォールバックを
/// 返し、第 2 要素を `None` にして呼び出し側に別ハンドル経路を使わせる。
#[cfg(windows)]
pub(crate) fn file_size_info_with_open<T>(
    md: &Metadata,
    path: &Path,
    want_alloc: bool,
    want_hardlink: bool,
    want_identity: bool,
    with_open: impl FnOnce(&FileSizeInfo, &mut OpenedMetadataFile) -> T,
) -> (FileSizeInfo, Option<T>) {
    if !want_alloc && !want_hardlink && !want_identity {
        return (
            FileSizeInfo {
                alloc: md.len(),
                alloc_exact: false,
                hardlink: None,
                id: None,
            },
            None,
        );
    }
    if !merged_handle_disabled() {
        if let Some(mut file) = open_metadata_file(path) {
            if let Some(info) =
                file_size_info_from_open(md, &mut file, want_alloc, want_hardlink, want_identity)
            {
                let value = with_open(&info, &mut file);
                return (info, Some(value));
            }
        }
    }
    (
        fallback_size_info(md, path, want_alloc, want_hardlink, want_identity),
        None,
    )
}

#[cfg(windows)]
fn file_info_by_handle(path: &Path) -> Option<(u64, u64)> {
    handle_file_info(path)
}

/// ハードリンクの重複排除用キー。リンク数 1 のファイルは None。
#[cfg(windows)]
fn hardlink_info_by_handle(path: &Path) -> Option<(u64, u128)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    let wide = to_wide(path);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0,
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
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetFileInformationByHandle(handle, &mut info) };
    let volume = info.dwVolumeSerialNumber as u64;
    let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
    let key = if ok == 0 || volume == 0 || index == 0 || info.nNumberOfLinks <= 1 {
        None
    } else if volume_fs_kind(handle, volume) == Some(LocalFsKind::Refs) {
        file_id_128_from_handle(handle)
            .ok()
            .map(|id| (id.volume, id.index))
    } else {
        Some((volume, index as u128))
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    key
}

#[cfg(windows)]
fn handle_file_info(path: &Path) -> Option<(u64, u64)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    let wide = to_wide(path);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0,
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
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetFileInformationByHandle(handle, &mut info) };
    unsafe {
        let _ = CloseHandle(handle);
    }
    if ok == 0 || info.dwVolumeSerialNumber == 0 {
        return None;
    }
    let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
    if index == 0 {
        return None;
    }
    Some((info.dwVolumeSerialNumber as u64, index))
}

/// 削除時の同一性検証に使うファイル ID を取得する。
///
/// Unix は `symlink_metadata` 相当の `md` から `(device, inode)` を返す。
/// Windows は `path` を開いて `(volume serial, file index)` を返す。
/// `link_like` が true のときはリンク先を辿らず、リンク自身の ID を返す。
#[cfg(unix)]
pub fn file_id<M: UnixMeta + ?Sized>(md: &M, _path: &Path, _link_like: bool) -> Option<FileId> {
    let (volume, index) = (md.dev(), md.ino());
    if volume == 0 || index == 0 {
        return None;
    }
    Some(FileId::unix(volume, index))
}

/// 指定した取得源でファイル ID を取得する。
///
/// 削除時は走査時に記録した取得源と同じ方法で再取得して照合する。
/// 取得源が現在のプラットフォームで利用できない場合は `None` を返す。
#[cfg(unix)]
pub fn file_id_with_source<M: UnixMeta + ?Sized>(
    md: &M,
    path: &Path,
    link_like: bool,
    source: IdentitySource,
) -> Option<FileId> {
    if source != IdentitySource::UnixDevIno {
        return None;
    }
    file_id(md, path, link_like)
}

#[cfg(windows)]
pub fn file_id_with_source(
    _md: &Metadata,
    path: &Path,
    link_like: bool,
    source: IdentitySource,
) -> Option<FileId> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };

    let handle = open_file_id_handle(path, link_like)?;
    let result = match source {
        IdentitySource::WindowsFileId128 => file_id_128_from_handle(handle).ok(),
        IdentitySource::WindowsFileIndex64 => {
            let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
            if unsafe { GetFileInformationByHandle(handle, &mut info) } == 0 {
                None
            } else {
                file_id_64_from_info(&info)
            }
        }
        IdentitySource::UnixDevIno | IdentitySource::Unknown => None,
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    result
}

#[cfg(windows)]
pub fn file_id(_md: &Metadata, path: &Path, link_like: bool) -> Option<FileId> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };

    let handle = open_file_id_handle(path, link_like)?;
    let mut result = file_id_128_from_handle(handle).ok();
    if result.is_none() {
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(handle, &mut info) } != 0 {
            result = file_id_64_from_info(&info);
        }
    }
    unsafe {
        let _ = CloseHandle(handle);
    }
    result
}

#[cfg(windows)]
fn open_file_id_handle(path: &Path, link_like: bool) -> Option<HANDLE> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    let mut flags = FILE_FLAG_BACKUP_SEMANTICS;
    if link_like {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT;
    }
    let wide = to_wide(path);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            flags,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        None
    } else {
        Some(handle)
    }
}

/// `GetFileInformationByHandle` の 64 ビット file index から ID を作る。
#[cfg(windows)]
pub(crate) fn file_id_64_from_info(
    info: &windows_sys::Win32::Storage::FileSystem::BY_HANDLE_FILE_INFORMATION,
) -> Option<FileId> {
    let volume = info.dwVolumeSerialNumber as u64;
    let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
    if volume == 0 || index == 0 {
        return None;
    }
    Some(FileId::windows_index_64(volume, index))
}

/// 同一ハンドルから `FILE_ID_INFO` の 128 ビット FileId を取得する。
///
/// 失敗時は OS エラーコードを返す。値が 0 の場合は `ERROR_INVALID_DATA` として扱う。
#[cfg(windows)]
pub(crate) fn file_id_128_from_handle(
    handle: windows_sys::Win32::Foundation::HANDLE,
) -> Result<FileId, u32> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_INVALID_DATA};
    use windows_sys::Win32::Storage::FileSystem::{
        FileIdInfo, GetFileInformationByHandleEx, FILE_ID_INFO,
    };

    let mut info: FILE_ID_INFO = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileIdInfo,
            &mut info as *mut _ as *mut c_void,
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if ok == 0 {
        return Err(unsafe { GetLastError() });
    }
    if info.VolumeSerialNumber == 0 || info.FileId.Identifier.iter().all(|b| *b == 0) {
        return Err(ERROR_INVALID_DATA);
    }
    Ok(FileId::windows_id_128(
        info.VolumeSerialNumber,
        info.FileId.Identifier,
    ))
}

/// ディレクトリが属するボリュームの識別子 (--one-file-system 用)。
#[cfg(unix)]
pub fn volume_of(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|md| UnixMeta::dev(&md))
}

#[cfg(windows)]
pub fn volume_of(path: &Path) -> Option<u64> {
    volume_serial_by_handle(path)
}

/// ディレクトリ実体の識別キー (リンク追従時のループ検出用)。
#[cfg(unix)]
pub fn dir_key<M: UnixMeta + ?Sized>(md: &M, _path: &Path) -> Option<(u64, u64)> {
    Some((md.dev(), md.ino()))
}

#[cfg(windows)]
pub fn dir_key(_md: &Metadata, path: &Path) -> Option<(u64, u64)> {
    file_info_by_handle(path)
}

/// 再解析ポイント (ジャンクション / マウントポイント / クラウドフォルダ) か。
#[cfg(windows)]
pub fn is_reparse_point(md: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
pub fn is_reparse_point<M: MetaKind + ?Sized>(_md: &M) -> bool {
    false
}

/// ファイルシステムの安全性分類。
///
/// `Unknown` は「ローカルと確認できない」ことを表し、削除用 ID の収集を
/// 禁止する。`--local-only` の既存挙動とは別に扱う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsClass {
    Local,
    Network,
    Unknown,
}

/// 1 回の `statfs` から得る分類結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FsInfo {
    /// 削除用 ID を収集してよいかの分類。
    pub class: FsClass,
    /// 既存 `--local-only` の `is_network_fs()` と同じ判定。
    pub local_only_network: bool,
}

impl FsInfo {
    const fn new(class: FsClass, local_only_network: bool) -> Self {
        FsInfo {
            class,
            local_only_network,
        }
    }
}

/// メタデータからファイルシステムの識別子 (Unix の st_dev) を取り出す。
/// 追加の stat は行わない。Windows では None。
#[cfg(unix)]
pub fn metadata_volume<M: UnixMeta + ?Sized>(md: &M) -> Option<u64> {
    Some(md.dev())
}

#[cfg(not(unix))]
pub fn metadata_volume(_md: &Metadata) -> Option<u64> {
    None
}

/// Linux の mount ID。取得できない場合は `None`。
#[cfg(target_os = "linux")]
pub(crate) fn mount_id(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;

    let cpath = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stx: libc::statx = unsafe { std::mem::zeroed() };
    // SAFETY: cpath は NUL 終端の有効なパスで、stx は書き込み可能な
    // statx 領域を指す。失敗時は戻り値と stx_mask で判定する。
    let rc = unsafe {
        libc::statx(
            libc::AT_FDCWD,
            cpath.as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
            libc::STATX_MNT_ID,
            &mut stx,
        )
    };
    if rc != 0 || stx.stx_mask & libc::STATX_MNT_ID == 0 {
        return None;
    }
    Some(stx.stx_mnt_id)
}

/// パス自身がマウントポイントか。Unix のベストエフォート判定。
///
/// Linux では `statx` の mount ID を優先する。bind mount も検出できるが、
/// カーネルやファイルシステムが mount ID を返さない場合は `st_dev` に
/// フォールバックし、検出できない場合がある。
#[cfg(unix)]
pub fn is_mount_point(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    #[cfg(target_os = "linux")]
    if let (Some(id), Some(parent_id)) = (mount_id(path), mount_id(parent)) {
        return id != parent_id;
    }
    let Ok(md) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(parent_md) = std::fs::metadata(parent) else {
        return false;
    };
    UnixMeta::dev(&md) != UnixMeta::dev(&parent_md)
}

/// Windows では削除前にマウントポイントを判定しない。
/// OS の `RemoveDirectoryW` が返す使用中エラーで扱う。
#[cfg(not(unix))]
pub fn is_mount_point(_path: &Path) -> bool {
    false
}

/// 読み取り専用でマウントされたファイルシステムか。
///
/// 削除前の判定に使う。判定できない場合は false を返し、実際の削除 API の
/// エラー (EROFS など) に委ねる。
#[cfg(unix)]
pub fn is_read_only_fs(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;

    if let Ok(cpath) = std::ffi::CString::new(path.as_os_str().as_bytes()) {
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(cpath.as_ptr(), &mut st) } == 0
            && statvfs_flags_are_read_only(st.f_flag)
        {
            return true;
        }
    }

    // bind mount を `remount,ro,bind` した場合、superblock は書き込み可能の
    // ままでもマウント単位で ro になる。mountinfo の per-mount options を見る。
    #[cfg(target_os = "linux")]
    if let Some(id) = mount_id(path) {
        if let Ok(text) = std::fs::read_to_string("/proc/self/mountinfo") {
            if text
                .lines()
                .find_map(|line| mountinfo_mount_is_read_only(line, id))
                .unwrap_or(false)
            {
                return true;
            }
        }
    }

    false
}

#[cfg(unix)]
fn statvfs_flags_are_read_only(flags: libc::c_ulong) -> bool {
    flags & (libc::ST_RDONLY as libc::c_ulong) != 0
}

/// `mountinfo` の 1 行が指定した mount ID で、マウント単位の ro かを返す。
/// ID が一致しない行は `None`。
#[cfg(target_os = "linux")]
fn mountinfo_mount_is_read_only(line: &str, id: u64) -> Option<bool> {
    let parts: Vec<&str> = line.split(' ').collect();
    let line_id = parts.first()?.parse::<u64>().ok()?;
    if line_id != id {
        return None;
    }
    let options = parts.get(5)?;
    Some(options.split(',').any(|opt| opt == "ro"))
}

/// Windows のローカルボリュームが読み取り専用か。
///
/// UNC とネットワークドライブは、判定のための通信を避けるため対象外とする。
/// 判定できない場合は false を返し、実際の削除 API の書き込み保護エラーに
/// 委ねる。
#[cfg(windows)]
pub fn is_read_only_fs(path: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetVolumeInformationW, GetVolumePathNameW,
    };

    const DRIVE_REMOTE: u32 = 4;
    const MAX_PATH: usize = 260;

    let Some(check_path) = local_volume_path_for_check(path) else {
        return false;
    };

    let wide = to_wide(&check_path);
    let mut root = [0u16; MAX_PATH];
    // SAFETY: wide は NUL 終端、root は書き込み可能な固定長バッファ。
    let ok = unsafe { GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) };
    if ok == 0 {
        return false;
    }
    // マップされたネットワークドライブは通信せず除外する。
    if unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_REMOTE {
        return false;
    }
    let mut flags = 0u32;
    // SAFETY: root は NUL 終端のボリュームパス。名前バッファは不要なので null。
    let ok = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut flags,
            std::ptr::null_mut(),
            0,
        )
    };
    ok != 0 && volume_flags_are_read_only(flags)
}

#[cfg(windows)]
fn volume_flags_are_read_only(flags: u32) -> bool {
    const FILE_READ_ONLY_VOLUME: u32 = 0x0008_0000;
    flags & FILE_READ_ONLY_VOLUME != 0
}

/// 読み取り専用ボリューム判定に渡すローカルパスを返す。
///
/// ネットワークパス (UNC・拡張 UNC・マップ済みネットワークドライブ) は
/// 通信を避けるため `None`。ドライブの拡張長表記 (`\\?\C:\...`) は
/// `GetVolumePathNameW` が扱える通常表記へ戻す。
#[cfg(windows)]
fn local_volume_path_for_check(path: &Path) -> Option<std::path::PathBuf> {
    if is_network_path(path) {
        return None;
    }
    let text = path.as_os_str().to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if rest.as_bytes().get(1) == Some(&b':') {
            return Some(std::path::PathBuf::from(rest));
        }
    }
    Some(path.to_path_buf())
}

/// Unix / Windows 以外では読み取り専用ボリュームを判定しない。
#[cfg(not(any(unix, windows)))]
pub fn is_read_only_fs(_path: &Path) -> bool {
    false
}

/// ローカルパスが属するボリュームのクラスタサイズ (バイト) を返す。
///
/// 共有ブロック集計で VCN / LCN を物理バイト範囲へ変換するために使う。
/// ネットワークパスや取得失敗時は `None`。
#[cfg(windows)]
pub(crate) fn allocation_unit_bytes(path: &Path) -> Option<u32> {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceW, GetVolumePathNameW};

    const VOLUME_PATH_MAX: usize = 1024;
    let check_path = local_volume_path_for_check(path)?;
    let wide = to_wide(&check_path);
    let mut root = [0u16; VOLUME_PATH_MAX];
    let ok = unsafe { GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) };
    if ok == 0 {
        return None;
    }
    let mut sectors_per_cluster = 0u32;
    let mut bytes_per_sector = 0u32;
    let mut free_clusters = 0u32;
    let mut total_clusters = 0u32;
    let ok = unsafe {
        GetDiskFreeSpaceW(
            root.as_ptr(),
            &mut sectors_per_cluster,
            &mut bytes_per_sector,
            &mut free_clusters,
            &mut total_clusters,
        )
    };
    if ok == 0 || sectors_per_cluster == 0 || bytes_per_sector == 0 {
        return None;
    }
    let bytes = (sectors_per_cluster as u64).checked_mul(bytes_per_sector as u64)?;
    if bytes > u32::MAX as u64 {
        return None;
    }
    Some(bytes as u32)
}

/// FUSE の `statfs` magic。
#[cfg(target_os = "linux")]
const FUSE_SUPER_MAGIC: u64 = 0x6573_5546;

/// パスのファイルシステムを分類する。
///
/// `statfs` 失敗、未知の種別、その他の Unix は `Unknown` を返す。
/// これは削除用 ID を収集しない安全側の判定であり、`--local-only` の
/// ネットワーク判定とは独立している。
///
/// Linux の FUSE は、ローカルのブロックデバイスを裏付けとする場合
/// (ntfs-3g など) だけ `Local` とする。sshfs / rclone などのネットワーク
/// FUSE は従来どおり `Unknown` のままにする。
#[cfg(target_os = "linux")]
pub fn classify_fs(path: &Path) -> FsInfo {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = match CString::new(path.as_os_str().as_bytes()) {
        Ok(c) => c,
        Err(_) => return FsInfo::new(FsClass::Unknown, false),
    };
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut st) } != 0 {
        return FsInfo::new(FsClass::Unknown, false);
    }
    let magic = st.f_type as u64;
    if magic == FUSE_SUPER_MAGIC && linux_fuse_is_local_block(path) {
        return FsInfo::new(FsClass::Local, false);
    }
    linux_fs_info(magic)
}

/// FUSE マウントがローカルのブロックデバイスを裏付けとしているか。
///
/// `/proc/self/mountinfo` の mount ID と source を使う。mountinfo が読めない、
/// mount ID が取れない、source がブロックデバイスでない場合は false を返し、
/// 呼び出し側は `Unknown` の安全側に倒す。
#[cfg(target_os = "linux")]
fn linux_fuse_is_local_block(path: &Path) -> bool {
    let Some(id) = mount_id(path) else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string("/proc/self/mountinfo") else {
        return false;
    };
    text.lines()
        .find_map(|line| {
            let (line_id, local) = parse_mountinfo_fuse_backing(line)?;
            (line_id == id).then_some(local)
        })
        .unwrap_or(false)
}

/// `mountinfo` の 1 行から (mount ID, ローカル block device 上の FUSE か) を返す。
/// FUSE 以外の行は `None`。
#[cfg(target_os = "linux")]
fn parse_mountinfo_fuse_backing(line: &str) -> Option<(u64, bool)> {
    use std::os::unix::fs::FileTypeExt;

    parse_mountinfo_fuse_backing_with(line, |source| {
        source.starts_with("/dev/")
            && std::fs::metadata(source)
                .map(|md| md.file_type().is_block_device())
                .unwrap_or(false)
    })
}

/// `parse_mountinfo_fuse_backing` の判定部分。テストから source の判定を差し替える。
#[cfg(target_os = "linux")]
fn parse_mountinfo_fuse_backing_with(
    line: &str,
    is_local_block: impl Fn(&str) -> bool,
) -> Option<(u64, bool)> {
    let parts: Vec<&str> = line.split(' ').collect();
    let id = parts.first()?.parse::<u64>().ok()?;
    let sep = parts.iter().position(|&p| p == "-")?;
    let fstype = *parts.get(sep + 1)?;
    let source = *parts.get(sep + 2)?;
    let is_fuse = fstype == "fuseblk" || fstype == "fuse" || fstype.starts_with("fuse.");
    if !is_fuse {
        return None;
    }
    Some((id, is_local_block(source)))
}

#[cfg(target_os = "linux")]
fn linux_fs_info(magic: u64) -> FsInfo {
    // 既存の --local-only 判定を維持するためのネットワーク一覧。
    let local_only_network = matches!(
        magic,
        0x6969          // NFS
            | 0xFF53_4D42   // CIFS
            | 0xFE53_4D42   // SMB2
            | 0x517B        // SMB
            | 0x0102_1997   // 9p (WSL の /mnt/c など)
            | 0x6573_5546   // FUSE (sshfs, rclone 等)
            | 0x5346_414F   // AFS
            | 0x7375_7245   // CODA
            | 0x564C        // NCP
            | 0x00C3_6400   // CEPH
            | 0x4750_4653   // GPFS
            | 0x6165_676C   // LUSTRE (値の由来が不明瞭なため ID 分類では Unknown)
            | 0x0187 // AUTOFS
    );

    let class = match magic {
        // 明確なネットワークファイルシステム。
        0x6969 | 0xFF53_4D42 | 0xFE53_4D42 | 0x517B | 0x0102_1997 | 0x5346_414F
        | 0x7375_7245 | 0x564C | 0x00C3_6400 | 0x4750_4653 => FsClass::Network,
        // FUSE / autofs / 由来が不明瞭なものは、種別だけではローカルと
        // 断定できないため Unknown。
        0x6573_5546 | 0x0187 | 0x6165_676C => FsClass::Unknown,
        // 明確なローカルファイルシステムのホワイトリスト。
        0xEF53          // ext2/3/4
        | 0x58465342    // XFS
        | 0x9123683E    // Btrfs
        | 0x2FC12FC1    // ZFS
        | 0xF2F52010    // F2FS
        | 0x2011BAB0    // exFAT
        | 0x4D44        // FAT / vfat
        | 0x5346544E    // NTFS
        | 0x9660        // ISO9660
        | 0x15013346    // UDF
        | 0x73717368    // SquashFS
        | 0x3434        // NILFS2
        | 0x3153464A    // JFS
        | 0x52654973    // ReiserFS
        | 0x7461636F    // OCFS2
        | 0x01161970    // GFS2
        | 0xCA451A4E    // bcachefs
        | 0x01021994    // tmpfs
        | 0x858458F6    // ramfs / rootfs
        | 0x794C7630    // overlayfs
        | 0xF15F        // eCryptfs
        | 0x137F        // Minix v1
        | 0x2468        // Minix v2
        | 0x4D5A        // Minix v3
        => FsClass::Local,
        _ => FsClass::Unknown,
    };
    FsInfo::new(class, local_only_network)
}

#[cfg(target_os = "macos")]
pub fn classify_fs(path: &Path) -> FsInfo {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    let c = match CString::new(path.as_os_str().as_bytes()) {
        Ok(c) => c,
        Err(_) => return FsInfo::new(FsClass::Unknown, false),
    };
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut st) } != 0 {
        return FsInfo::new(FsClass::Unknown, false);
    }
    let name = unsafe { CStr::from_ptr(st.f_fstypename.as_ptr()) }.to_string_lossy();
    let source = unsafe { CStr::from_ptr(st.f_mntfromname.as_ptr()) }.to_string_lossy();
    macos_fs_info(st.f_flags, name.as_ref(), source.as_ref())
}

#[cfg(target_os = "macos")]
fn macos_fs_info(flags: u32, fstypename: &str, source: &str) -> FsInfo {
    let is_fuse = matches!(fstypename, "macfuse" | "osxfuse" | "fuse");
    let is_network = matches!(
        fstypename,
        "nfs" | "smbfs" | "afpfs" | "webdav" | "ftp" | "cddafs"
    );
    let fuse_local = is_fuse && source.starts_with("/dev/");

    // 既存の --local-only 判定を維持しつつ、ローカルと確認できない FUSE は
    // 除外する。macFUSE は MNT_LOCAL を立てる場合があるため、source で判断する。
    let local_only_network = is_network || fstypename == "autofs" || (is_fuse && !fuse_local);

    // 明確なネットワーク名を最優先する。
    let class = if is_network {
        FsClass::Network
    } else if fstypename == "autofs" {
        // autofs はトリガであり、マウント先の種別を保証しない。
        FsClass::Unknown
    } else if is_fuse {
        if fuse_local {
            FsClass::Local
        } else {
            FsClass::Unknown
        }
    } else if flags & (libc::MNT_LOCAL as u32) != 0 {
        FsClass::Local
    } else {
        FsClass::Unknown
    };
    FsInfo::new(class, local_only_network)
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
pub fn classify_fs(_path: &Path) -> FsInfo {
    FsInfo::new(FsClass::Unknown, false)
}

/// Windows ではネットワーク判定をボリューム一致で行うため、ここでは Unknown。
#[cfg(windows)]
pub fn classify_fs(_path: &Path) -> FsInfo {
    FsInfo::new(FsClass::Unknown, false)
}

/// ネットワークファイルシステムか (既存 `--local-only` 用)。
pub fn is_network_fs(path: &Path) -> bool {
    classify_fs(path).local_only_network
}

/// リンク先が明らかにルートと別のボリューム/サーバーを指すか (Windows)。
///
/// `read_link` は再解析ポイント自体を読むだけでリンク先へはアクセスしないため、
/// 判定時点で外部へ通信することはない。
#[cfg(windows)]
pub fn link_leaves_volume(link: &Path, root_drive: Option<u8>) -> bool {
    let target = match std::fs::read_link(link) {
        Ok(t) => t,
        // 判定できない再解析ポイントは辿らない (安全側)
        Err(_) => return true,
    };
    let raw = target.to_string_lossy().into_owned();
    // "\??\" (NT オブジェクト名前空間) と "\\?\" (拡張長) の両方を除去
    let s = raw
        .strip_prefix("\\??\\")
        .or_else(|| raw.strip_prefix("\\\\?\\"))
        .unwrap_or(&raw);
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        let d = bytes[0].to_ascii_uppercase();
        return match root_drive {
            Some(r) => d != r.to_ascii_uppercase(),
            None => true,
        };
    }
    // UNC / デバイス UNC はネットワーク先
    if s.starts_with("UNC\\")
        || s.starts_with("unc\\")
        || s.starts_with("\\\\")
        || s.starts_with("//")
    {
        return true;
    }
    // ボリューム GUID 指定は同一ボリュームか判定できないため辿らない
    s.starts_with("Volume{") || s.starts_with("volume{")
}

#[cfg(not(windows))]
pub fn link_leaves_volume(_link: &Path, _root_drive: Option<u8>) -> bool {
    false
}

/// 名前ベースの隠し判定。Unix のドットファイルに加え、Windows 上でも
/// `.env` のようなドット始まりを隠しファイル / フォルダとして扱う。
pub fn is_hidden_name(name: &OsStr) -> bool {
    name.as_encoded_bytes().first() == Some(&b'.')
}

/// OS の属性による隠し / システムファイル判定。
///
/// Windows は HIDDEN / SYSTEM 属性、macOS は UF_HIDDEN フラグを見る。
/// それ以外の OS には対応する属性がないため false。
#[cfg(windows)]
pub fn has_hidden_or_system_attribute(md: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    attributes_have_hidden_or_system(md.file_attributes())
}

/// 属性値から隠し / システムファイルかを判定する。
#[cfg(windows)]
pub(crate) fn attributes_have_hidden_or_system(attributes: u32) -> bool {
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    attributes & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
}

/// 属性値から NTFS の圧縮 / スパースファイルかを判定する。
#[cfg(windows)]
pub(crate) fn attributes_are_compressed_or_sparse(attributes: u32) -> bool {
    const FILE_ATTRIBUTE_SPARSE_FILE: u32 = 0x200;
    const FILE_ATTRIBUTE_COMPRESSED: u32 = 0x800;
    attributes & (FILE_ATTRIBUTE_SPARSE_FILE | FILE_ATTRIBUTE_COMPRESSED) != 0
}

#[cfg(target_os = "macos")]
pub fn has_hidden_or_system_attribute(md: &Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const UF_HIDDEN: u32 = 0x8000;
    md.st_flags() & UF_HIDDEN != 0
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn has_hidden_or_system_attribute<M: MetaKind + ?Sized>(_md: &M) -> bool {
    false
}

/// クラウド プレースホルダ (OneDrive 等) の属性を持つか。
#[cfg(windows)]
pub fn is_cloud_placeholder(md: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    attributes_are_cloud_placeholder(md.file_attributes())
}

/// 属性値からクラウド プレースホルダかを判定する。
#[cfg(windows)]
pub(crate) fn attributes_are_cloud_placeholder(attributes: u32) -> bool {
    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x1000;
    const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x40000;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    attributes
        & (FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
        != 0
}

#[cfg(not(windows))]
pub fn is_cloud_placeholder<M: MetaKind + ?Sized>(_md: &M) -> bool {
    false
}

/// mtime をエポック秒へ (取得できない場合は 0。JSON では null になる)。
pub fn mtime_secs<M: MetaKind + ?Sized>(md: &M) -> i64 {
    md.mtime_secs()
}

// ---------------------------------------------------------------------------
// 優先度の適用 (ベストエフォート)。警告は型付きで返す (L1.5-C)。
// ---------------------------------------------------------------------------

/// 優先度適用のユーザー向け警告。
///
/// reason code とパラメータだけを持ち、正本 (日本語) の文言は `message()` が
/// 生成する。Locale 別の表示は l10n (`crate::l10n`) が担当する。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriorityWarning {
    /// nice 値を適用できなかった (権限不足)。
    NiceApplyFailed,
    /// ioprio による I/O 優先度の適用に失敗した。
    IoPriorityApplyFailed,
    /// macOS では I/O 優先度の制御に対応していない (nice のみ適用)。
    IoPriorityUnsupportedOnMacos,
    /// このプラットフォームでは I/O 優先度の制御に対応していない。
    IoPriorityUnsupportedOnPlatform,
    /// プロセス優先度を下げられなかった。
    LowerPriorityFailed,
}

impl PriorityWarning {
    /// 安定した reason code (英語のスネークケース)。
    pub fn code(&self) -> &'static str {
        match self {
            PriorityWarning::NiceApplyFailed => "nice_apply_failed",
            PriorityWarning::IoPriorityApplyFailed => "io_priority_apply_failed",
            PriorityWarning::IoPriorityUnsupportedOnMacos => "io_priority_unsupported_on_macos",
            PriorityWarning::IoPriorityUnsupportedOnPlatform => "io_priority_unsupported",
            PriorityWarning::LowerPriorityFailed => "lower_priority_failed",
        }
    }

    /// 正本 (日本語) の文言。Locale に依存しない固定文言。
    pub fn message(&self) -> &'static str {
        match self {
            PriorityWarning::NiceApplyFailed => "nice 値を適用できませんでした (権限不足)",
            PriorityWarning::IoPriorityApplyFailed => "I/O 優先度 (ioprio) を適用できませんでした",
            PriorityWarning::IoPriorityUnsupportedOnMacos => {
                "macOS では I/O 優先度の制御に未対応です (nice のみ適用)"
            }
            PriorityWarning::IoPriorityUnsupportedOnPlatform => {
                "このプラットフォームでは I/O 優先度の制御に対応していません"
            }
            PriorityWarning::LowerPriorityFailed => "プロセス優先度を下げられませんでした",
        }
    }
}

pub fn apply_priority(nice: Option<i32>, io: Option<IoPriority>) -> Vec<PriorityWarning> {
    let mut warnings = Vec::new();
    #[cfg(unix)]
    {
        if let Some(n) = nice {
            if let Err(w) = unix_set_nice(n) {
                warnings.push(w);
            }
        }
        if let Some(p) = io {
            if let Ok(Some(w)) = unix_set_io_priority(p) {
                warnings.push(w)
            }
        }
    }
    #[cfg(windows)]
    {
        let _ = nice; // Windows では nice 値は使用しない (プリセット側でも渡さない)
        if io.is_some() {
            if let Some(w) = windows_lower_priority() {
                warnings.push(w);
            }
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (nice, io);
    }
    warnings
}

#[cfg(unix)]
fn unix_set_nice(n: i32) -> Result<(), PriorityWarning> {
    use std::os::raw::c_int;
    let n = n.clamp(0, 19) as c_int;
    let ret = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, n) };
    if ret != 0 {
        return Err(PriorityWarning::NiceApplyFailed);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn unix_set_io_priority(p: IoPriority) -> Result<Option<PriorityWarning>, PriorityWarning> {
    // ioprio_set(2): which=IOPRIO_WHO_PROCESS(1), who=0 (自分)
    // class: BEST_EFFORT=2 (level 7), IDLE=3 (level 0)
    let (class, level) = match p {
        IoPriority::Idle => (3u64, 0u64),
        IoPriority::Low => (2u64, 7u64),
        IoPriority::Normal => return Ok(None),
    };
    let data = (class << 13) | level;
    let which: libc::c_ulong = 1;
    let who: libc::c_ulong = 0;
    let ret = unsafe { ioprio_set_syscall(which, who, data) };
    if ret != 0 {
        return Ok(Some(PriorityWarning::IoPriorityApplyFailed));
    }
    Ok(None)
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
unsafe fn ioprio_set_syscall(which: libc::c_ulong, who: libc::c_ulong, data: u64) -> libc::c_long {
    libc::syscall(libc::SYS_ioprio_set, which, who, data as libc::c_ulong)
}

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
unsafe fn ioprio_set_syscall(which: libc::c_ulong, who: libc::c_ulong, data: u64) -> libc::c_long {
    libc::syscall(libc::SYS_ioprio_set, which, who, data as libc::c_ulong)
}

#[cfg(all(
    target_os = "linux",
    not(any(target_arch = "x86_64", target_arch = "aarch64"))
))]
unsafe fn ioprio_set_syscall(
    _which: libc::c_ulong,
    _who: libc::c_ulong,
    _data: u64,
) -> libc::c_long {
    -1 // 未対応アーキテクチャでは何もしない
}

#[cfg(target_os = "macos")]
fn unix_set_io_priority(_p: IoPriority) -> Result<Option<PriorityWarning>, PriorityWarning> {
    // macOS の setiopolicy_np は定数値が公開ヘッダに依存し、検証できないまま
    // 推測値で呼ぶと意図しないポリシーを設定する恐れがあるため使用しない。
    // nice (setpriority) のみを適用する。
    Ok(Some(PriorityWarning::IoPriorityUnsupportedOnMacos))
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn unix_set_io_priority(_p: IoPriority) -> Result<Option<PriorityWarning>, PriorityWarning> {
    Ok(Some(PriorityWarning::IoPriorityUnsupportedOnPlatform))
}

#[cfg(windows)]
fn windows_lower_priority() -> Option<PriorityWarning> {
    use windows_sys::Win32::System::Threading::PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentThread, ProcessPowerThrottling, SetPriorityClass,
        SetProcessInformation, SetThreadPriority, BELOW_NORMAL_PRIORITY_CLASS,
        PROCESS_POWER_THROTTLING_STATE, THREAD_PRIORITY_BELOW_NORMAL,
    };
    unsafe {
        let p = GetCurrentProcess();
        if SetPriorityClass(p, BELOW_NORMAL_PRIORITY_CLASS) == 0 {
            return Some(PriorityWarning::LowerPriorityFailed);
        }
        let t = GetCurrentThread();
        let _ = SetThreadPriority(t, THREAD_PRIORITY_BELOW_NORMAL);
        // EcoQoS (Process Power Throttling) を要求。未対応環境では無視される。
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: 1,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        };
        let _ = SetProcessInformation(
            p,
            ProcessPowerThrottling,
            &state as *const PROCESS_POWER_THROTTLING_STATE as *const core::ffi::c_void,
            core::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
    }
    None
}

// ---------------------------------------------------------------------------
// Windows API ヘルパ
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub(crate) fn to_wide(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// ハンドルのファイルシステム名からローカル FS 種別を判定する。
#[cfg(windows)]
fn filesystem_kind_from_handle(handle: HANDLE) -> Option<LocalFsKind> {
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationByHandleW;

    let mut name = [0u16; 32];
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            handle,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            name.as_mut_ptr(),
            name.len() as u32,
        )
    };
    if ok == 0 {
        return None;
    }
    let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    Some(LocalFsKind::from_name(&String::from_utf16_lossy(
        &name[..len],
    )))
}

/// ハンドルが属するボリュームのローカル FS 種別を返す。
/// 結果はボリューム単位でキャッシュする。判定できない場合は None。
#[cfg(windows)]
pub(crate) fn volume_fs_kind(handle: HANDLE, volume: u64) -> Option<LocalFsKind> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    static CACHE: OnceLock<Mutex<HashMap<u64, LocalFsKind>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(value) = map.get(&volume) {
            return Some(*value);
        }
    }

    let kind = filesystem_kind_from_handle(handle)?;
    if let Ok(mut map) = cache.lock() {
        map.insert(volume, kind);
    }
    Some(kind)
}

/// FileCompressionInfo.CompressedFileSize による従来の割当サイズ。
///
/// NTFS の圧縮 / スパースを反映する。非 NTFS では論理サイズを返すことがある。
#[cfg(windows)]
fn compressed_file_size_from_handle(handle: HANDLE, logical: u64) -> Option<u64> {
    use windows_sys::Win32::Storage::FileSystem::{
        FileCompressionInfo, GetFileInformationByHandleEx, FILE_COMPRESSION_INFO,
    };

    let mut info: FILE_COMPRESSION_INFO = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileCompressionInfo,
            &mut info as *mut FILE_COMPRESSION_INFO as *mut core::ffi::c_void,
            std::mem::size_of::<FILE_COMPRESSION_INFO>() as u32,
        )
    };
    if ok == 0 {
        return None;
    }
    let size = info.CompressedFileSize.max(0) as u64;
    if (logical == 0 && size != 0) || size > logical.saturating_add(4 << 20) {
        return None;
    }
    Some(size)
}

/// FILE_STANDARD_INFO.AllocationSize による割当サイズ。
///
/// FAT / exFAT でもクラスタ丸め後の実割当を返す。
#[cfg(windows)]
fn standard_allocation_from_handle(handle: HANDLE, logical: u64) -> Option<u64> {
    use windows_sys::Win32::Storage::FileSystem::{
        FileStandardInfo, GetFileInformationByHandleEx, FILE_STANDARD_INFO,
    };

    let mut info: FILE_STANDARD_INFO = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileStandardInfo,
            &mut info as *mut FILE_STANDARD_INFO as *mut core::ffi::c_void,
            std::mem::size_of::<FILE_STANDARD_INFO>() as u32,
        )
    };
    if ok == 0 || info.AllocationSize < 0 {
        return None;
    }
    let size = info.AllocationSize as u64;
    // AllocationSize は OS が返す実割当なので、空ファイル以外はそのまま使う。
    if logical == 0 && size != 0 {
        return None;
    }
    Some(size)
}

/// ハンドルからファイルシステムに適した割当サイズを取得する。
///
/// NTFS は従来の FileCompressionInfo、それ以外は AllocationSize を使う。
/// ファイルシステムを判定できない場合は従来経路にフォールバックする。
#[cfg(windows)]
fn allocation_size_from_handle(handle: HANDLE, volume: Option<u64>, logical: u64) -> Option<u64> {
    let kind = match volume {
        Some(serial) => volume_fs_kind(handle, serial),
        None => filesystem_kind_from_handle(handle),
    };
    match kind {
        Some(kind) if kind.is_ntfs() => compressed_file_size_from_handle(handle, logical),
        Some(_) => standard_allocation_from_handle(handle, logical),
        None => compressed_file_size_from_handle(handle, logical),
    }
}

/// 別ハンドルで割当サイズを取得する (フォールバック経路)。
#[cfg(windows)]
fn allocation_size_by_path(path: &Path, logical: u64) -> Option<u64> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    let wide = to_wide(path);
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
    let mut basic: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    let volume = if unsafe { GetFileInformationByHandle(handle, &mut basic) } != 0
        && basic.dwVolumeSerialNumber != 0
    {
        Some(basic.dwVolumeSerialNumber as u64)
    } else {
        None
    };
    let size = allocation_size_from_handle(handle, volume, logical);
    unsafe {
        let _ = CloseHandle(handle);
    }
    size
}

/// GetCompressedFileSizeW による占有サイズ (スパース/圧縮を反映)。
///
/// 非 NTFS では論理サイズを返すことがあるため、本番の割当サイズには
/// [`allocation_size_from_handle`] / [`allocation_size_by_path`] を使う。
/// この関数は旧経路との比較テスト用。
#[cfg(windows)]
pub fn get_compressed_size(path: &Path) -> Option<u64> {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_SUCCESS};
    use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};
    let wide = to_wide(path);
    let mut high: u32 = 0;
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    if low == INVALID_FILE_SIZE {
        // INVALID_FILE_SIZE は正当な値のこともあるため GetLastError を確認
        if unsafe { GetLastError() } != ERROR_SUCCESS {
            return None;
        }
    }
    Some(((high as u64) << 32) | low as u64)
}

/// ボリュームシリアル番号を取得 (ネットワークドライブ判定 / -x 用)。
#[cfg(windows)]
fn volume_serial_by_handle(path: &Path) -> Option<u64> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetVolumeInformationByHandleW, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    let wide = to_wide(path);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0, // 属性問い合わせのみ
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
    let mut serial: u32 = 0;
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            handle,
            std::ptr::null_mut(),
            0,
            &mut serial,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    if ok != 0 {
        Some(serial as u64)
    } else {
        None
    }
}

/// ドライブがネットワークドライブ (DRIVE_REMOTE) かどうか。
#[cfg(windows)]
pub fn drive_is_remote(drive: u8) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_REMOTE: u32 = 4;
    let root = format!("{}:\\", drive as char);
    let mut wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
    let t = unsafe { GetDriveTypeW(wide.as_mut_ptr()) };
    t == DRIVE_REMOTE
}

#[cfg(not(windows))]
pub fn drive_is_remote(_drive: u8) -> bool {
    false
}

/// パスがネットワーク上 (UNC / ネットワークドライブ) を指すか。
///
/// 実際の共有へアクセスせず、パスの形とドライブ種別だけで判定する。
/// `\\?\UNC\...` と `\\?\C:\...` を区別する。
#[cfg(windows)]
pub fn is_network_path(path: &Path) -> bool {
    let text = path.as_os_str().to_string_lossy();
    let text = text.as_ref();
    if text.starts_with(r"\\?\UNC\") || text.starts_with(r"\\.\") {
        return true;
    }
    if text.starts_with(r"\\") && !text.starts_with(r"\\?\") {
        return true;
    }
    let text = text.strip_prefix(r"\\?\").unwrap_or(text);
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        return drive_is_remote(bytes[0]);
    }
    false
}

/// パスが属するファイルシステム名を取得する (Windows)。
///
/// ローカルの能力選択にだけ使う。ネットワーク上では呼び出さない。
/// 取得できない場合は `None` を返し、呼び出し側が既存の経路を維持する。
#[cfg(windows)]
pub fn filesystem_name(path: &Path) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};

    const VOLUME_PATH_MAX: usize = 1024;
    let wide = to_wide(path);
    let mut root = [0u16; VOLUME_PATH_MAX];
    let ok = unsafe { GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) };
    if ok == 0 {
        return None;
    }

    let mut flags = 0u32;
    let mut fs_name = [0u16; 64];
    let ok = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut flags,
            fs_name.as_mut_ptr(),
            fs_name.len() as u32,
        )
    };
    if ok == 0 {
        return None;
    }
    let len = fs_name
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(fs_name.len());
    Some(String::from_utf16_lossy(&fs_name[..len]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn hardlink_key_uses_file_id_volume_and_index_for_refs() {
        let id = FileId::new(0x1234_5678, 0xdead_beef, IdentitySource::WindowsFileId128);
        assert_eq!(
            select_hardlink_key(10, 20, true, Some(id)),
            Some((0x1234_5678, 0xdead_beef))
        );
        assert_eq!(select_hardlink_key(10, 20, true, None), None);
        assert_eq!(select_hardlink_key(10, 20, false, Some(id)), Some((10, 20)));
    }

    #[test]
    fn hidden_names_are_dot_prefixed() {
        assert!(is_hidden_name(OsStr::new(".env")));
        assert!(is_hidden_name(OsStr::new(".git")));
        assert!(!is_hidden_name(OsStr::new("env")));
        assert!(!is_hidden_name(OsStr::new("a.env")));
    }

    #[test]
    fn local_fs_kind_classifies_names_and_capabilities() {
        assert_eq!(LocalFsKind::from_name("NTFS"), LocalFsKind::Ntfs);
        assert_eq!(LocalFsKind::from_name("ntfs"), LocalFsKind::Ntfs);
        assert_eq!(LocalFsKind::from_name("ReFS"), LocalFsKind::Refs);
        assert_eq!(LocalFsKind::from_name("refs"), LocalFsKind::Refs);
        assert_eq!(LocalFsKind::from_name("exFAT"), LocalFsKind::ExFat);
        assert_eq!(LocalFsKind::from_name("FAT32"), LocalFsKind::Fat32);
        assert_eq!(LocalFsKind::from_name("FAT"), LocalFsKind::Other);
        assert_eq!(LocalFsKind::from_name(""), LocalFsKind::Other);
        assert!(LocalFsKind::Ntfs.is_ntfs() && !LocalFsKind::Refs.is_ntfs());
        assert!(LocalFsKind::Refs.is_refs() && !LocalFsKind::Ntfs.is_refs());
        for kind in [
            LocalFsKind::Ntfs,
            LocalFsKind::Refs,
            LocalFsKind::ExFat,
            LocalFsKind::Fat32,
        ] {
            assert!(kind.supports_local_handle_delete());
        }
        for kind in [LocalFsKind::Ntfs, LocalFsKind::Refs] {
            assert!(kind.supports_local_link_delete());
        }
        for kind in [LocalFsKind::ExFat, LocalFsKind::Fat32, LocalFsKind::Other] {
            assert!(!kind.supports_local_link_delete());
        }
        assert!(!LocalFsKind::Other.supports_local_handle_delete());
        assert!(LocalFsKind::Ntfs.supports_network_handle_delete());
        assert!(!LocalFsKind::Refs.supports_network_handle_delete());
        assert_eq!(LocalFsKind::Ntfs.canonical_name(), Some("NTFS"));
        assert_eq!(LocalFsKind::Refs.canonical_name(), Some("ReFS"));
        assert_eq!(LocalFsKind::ExFat.canonical_name(), Some("exFAT"));
        assert_eq!(LocalFsKind::Fat32.canonical_name(), Some("FAT32"));
        assert_eq!(LocalFsKind::Other.canonical_name(), None);
    }

    #[cfg(windows)]
    #[test]
    fn volume_info_reports_local_volume_and_skips_network_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let info = volume_info(dir.path()).expect("local volume info");
        let filesystem = info.filesystem.expect("filesystem name");
        assert!(!filesystem.is_empty());
        let total = info.total_bytes.expect("total bytes");
        let available = info.available_bytes.expect("available bytes");
        assert!(total > 0, "total bytes must be positive");
        assert!(available <= total, "available bytes exceed total");
        assert_eq!(volume_info(Path::new(r"\\server\share\dir")), None);
        assert_eq!(
            volume_info(Path::new(r"C:\dskr-volume-info-missing-path")),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn volume_info_reports_unix_capacity() {
        let info = volume_info(Path::new("/")).expect("unix volume info");
        assert!(info.total_bytes.unwrap_or(0) > 0);
        assert!(info.available_bytes.is_some());
    }

    #[cfg(windows)]
    #[test]
    fn network_paths_are_recognized_without_access() {
        assert!(is_network_path(Path::new(r"\\server\share\file")));
        assert!(is_network_path(Path::new(r"\\?\UNC\server\share\file")));
        assert!(!is_network_path(Path::new("relative")));
    }

    #[cfg(unix)]
    #[test]
    fn unix_allocation_is_exact_and_hardlink_key_requires_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a");
        std::fs::write(&file, b"x").unwrap();
        let md = std::fs::metadata(&file).unwrap();
        let info = file_size_info(&md, &file, true, true, true);
        assert!(info.alloc_exact);
        assert_eq!(info.hardlink, None, "リンク数1ではキーを作らない");
        assert!(info.id.is_some(), "ID を要求したら取得する");

        let twin = dir.path().join("b");
        std::fs::hard_link(&file, &twin).unwrap();
        let md = std::fs::metadata(&file).unwrap();
        let info = file_size_info(&md, &file, true, true, true);
        assert!(info.alloc_exact);
        assert!(info.hardlink.is_some(), "ハードリンクではキーを作る");
        assert_eq!(info.id, file_id(&md, &file, false));
    }

    #[test]
    fn file_id_is_stable_and_hardlinks_share_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a");
        std::fs::write(&file, b"x").unwrap();
        let twin = dir.path().join("b");
        std::fs::hard_link(&file, &twin).unwrap();

        let md = std::fs::symlink_metadata(&file).unwrap();
        let id = file_id(&md, &file, false).expect("ID を取得できる");
        assert!(id.is_known());
        assert_eq!(Some(id), file_id(&md, &file, false));

        let twin_md = std::fs::symlink_metadata(&twin).unwrap();
        assert_eq!(Some(id), file_id(&twin_md, &twin, false));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn mountinfo_fuse_backing_recognizes_local_block_and_network_fuse() {
        let is_block = |source: &str| source.starts_with("/dev/");
        let ntfs = "238 140 7:6 / /mnt/ntfs rw,relatime - fuseblk /dev/loop6 rw,user_id=0";
        assert_eq!(
            parse_mountinfo_fuse_backing_with(ntfs, is_block),
            Some((238, true))
        );
        let sshfs = "300 140 0:50 / /mnt/ssh rw,nosuid,nodev - fuse.sshfs user@host:/path rw";
        assert_eq!(
            parse_mountinfo_fuse_backing_with(sshfs, is_block),
            Some((300, false))
        );
        let image = "301 140 0:51 / /mnt/img rw - fuseblk /tmp/disk.img rw";
        assert_eq!(
            parse_mountinfo_fuse_backing_with(image, is_block),
            Some((301, false))
        );
        let generic_block = "302 140 0:52 / /mnt/gen rw - fuse /dev/loop7 rw";
        assert_eq!(
            parse_mountinfo_fuse_backing_with(generic_block, is_block),
            Some((302, true))
        );
        let generic_image = "303 140 0:53 / /mnt/gen rw - fuse /tmp/image.img rw";
        assert_eq!(
            parse_mountinfo_fuse_backing_with(generic_image, is_block),
            Some((303, false))
        );
        let ext4 = "400 140 8:1 / / rw - ext4 /dev/sda1 rw";
        assert_eq!(parse_mountinfo_fuse_backing_with(ext4, is_block), None);
        let malformed = "not-a-number 140 0:1 / /mnt rw - fuseblk /dev/loop0 rw";
        assert_eq!(parse_mountinfo_fuse_backing_with(malformed, is_block), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_volume_read_only_flag_is_detected() {
        const FILE_READ_ONLY_VOLUME: u32 = 0x0008_0000;
        assert!(!volume_flags_are_read_only(0));
        assert!(volume_flags_are_read_only(FILE_READ_ONLY_VOLUME));
        assert!(volume_flags_are_read_only(FILE_READ_ONLY_VOLUME | 1));
    }

    #[cfg(windows)]
    #[test]
    fn windows_read_only_volume_check_normalizes_local_paths() {
        assert_eq!(
            local_volume_path_for_check(Path::new(r"C:\data\file.txt")),
            Some(std::path::PathBuf::from(r"C:\data\file.txt"))
        );
        assert_eq!(
            local_volume_path_for_check(Path::new(r"\\?\C:\data\file.txt")),
            Some(std::path::PathBuf::from(r"C:\data\file.txt"))
        );
        assert_eq!(
            local_volume_path_for_check(Path::new(r"\\server\share\file.txt")),
            None
        );
        assert_eq!(
            local_volume_path_for_check(Path::new(r"\\?\UNC\server\share\file.txt")),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_only_flag_is_detected_from_statvfs_flags() {
        assert!(!statvfs_flags_are_read_only(0));
        assert!(statvfs_flags_are_read_only(
            libc::ST_RDONLY as libc::c_ulong
        ));
        assert!(statvfs_flags_are_read_only(
            (libc::ST_RDONLY | libc::ST_NOSUID) as libc::c_ulong
        ));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn mountinfo_per_mount_read_only_is_detected() {
        let ro = "250 140 0:60 / /mnt/ro ro,relatime - tmpfs tmpfs rw";
        assert_eq!(mountinfo_mount_is_read_only(ro, 250), Some(true));
        let rw = "251 140 0:61 / /mnt/rw rw,relatime - tmpfs tmpfs rw";
        assert_eq!(mountinfo_mount_is_read_only(rw, 251), Some(false));
        assert_eq!(mountinfo_mount_is_read_only(ro, 251), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_fs_classes_are_tri_state_and_preserve_local_only() {
        let network = [
            0x6969,
            0xFF53_4D42,
            0xFE53_4D42,
            0x517B,
            0x0102_1997,
            0x5346_414F,
            0x7375_7245,
            0x564C,
            0x00C3_6400,
            0x4750_4653,
        ];
        for magic in network {
            let info = linux_fs_info(magic);
            assert_eq!(info.class, FsClass::Network, "{magic:#x}");
            assert!(info.local_only_network, "{magic:#x}");
        }

        for magic in [0x6573_5546, 0x0187, 0x6165_676C] {
            let info = linux_fs_info(magic);
            assert_eq!(info.class, FsClass::Unknown, "{magic:#x}");
            assert!(info.local_only_network, "{magic:#x}");
        }

        for magic in [
            0xEF53, 0x58465342, 0x9123683E, 0x2FC12FC1, 0xF2F52010, 0x2011BAB0, 0x4D44, 0x5346544E,
            0x9660, 0x15013346, 0x73717368, 0x3434, 0x3153464A, 0x52654973, 0x7461636F, 0x01161970,
            0xCA451A4E, 0x01021994, 0x858458F6, 0x794C7630, 0xF15F,
        ] {
            let info = linux_fs_info(magic);
            assert_eq!(info.class, FsClass::Local, "{magic:#x}");
            assert!(!info.local_only_network, "{magic:#x}");
        }

        let unknown = linux_fs_info(0xDEAD_BEEF);
        assert_eq!(unknown.class, FsClass::Unknown);
        assert!(!unknown.local_only_network);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_fs_classes_use_network_names_then_mnt_local() {
        let local = libc::MNT_LOCAL as u32;
        for name in ["apfs", "hfs", "exfat", "msdos"] {
            let info = macos_fs_info(local, name, "/dev/disk1s1");
            assert_eq!(info.class, FsClass::Local, "{name}");
            assert!(!info.local_only_network, "{name}");
        }

        for name in ["nfs", "smbfs", "afpfs", "webdav", "ftp", "cddafs"] {
            let info = macos_fs_info(0, name, "server:/path");
            assert_eq!(info.class, FsClass::Network, "{name}");
            assert!(info.local_only_network, "{name}");
        }

        let autofs = macos_fs_info(local, "autofs", "map");
        assert_eq!(autofs.class, FsClass::Unknown);
        assert!(autofs.local_only_network);

        let unknown = macos_fs_info(0, "unknownfs", "/dev/disk9");
        assert_eq!(unknown.class, FsClass::Unknown);
        assert!(!unknown.local_only_network);

        for name in ["macfuse", "osxfuse", "fuse"] {
            let block = macos_fs_info(local, name, "/dev/disk4s1");
            assert_eq!(block.class, FsClass::Local, "{name}");
            assert!(!block.local_only_network, "{name}");

            let network = macos_fs_info(local, name, "user@host:/path");
            assert_eq!(network.class, FsClass::Unknown, "{name}");
            assert!(network.local_only_network, "{name}");

            let image = macos_fs_info(local, name, "/tmp/disk.img");
            assert_eq!(image.class, FsClass::Unknown, "{name}");
            assert!(image.local_only_network, "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn metadata_volume_matches_metadata_device() {
        let dir = tempfile::tempdir().unwrap();
        let md = std::fs::metadata(dir.path()).unwrap();
        assert_eq!(
            metadata_volume(&md),
            Some(std::os::unix::fs::MetadataExt::dev(&md))
        );
    }
}

/// Windows 実機検証 (プラン Phase 3 / F3 のチェックリスト)。
///
/// Windows の通常 PowerShell で次を実行し、出力をそのまま共有してください。
///
/// ```powershell
/// cargo test --release -- --nocapture
///
/// # OneDrive プレースホルダ / UNC / 実 4GiB も確認する場合 (任意):
/// $env:DSKR_WINTEST_DIR = "C:\Users\<user>\OneDrive"   # または "\\localhost\C$\Users"
/// $env:DSKR_WINTEST_BIG = "1"                          # 実 4GiB ファイルを作成 (数秒)
/// cargo test --release -- --nocapture
/// ```
///
/// 検証内容:
/// 1. 各種ファイル (通常 / NTFS圧縮 / スパース / 空 / 1バイト / 4GiB超) で、
///    統合ハンドル経路の割当サイズが従来の GetCompressedFileSizeW と一致するか
/// 2. ハードリンク2件のキー一致 (重複排除の前提)
/// 3. ハンドル数の増加がないこと (開放漏れ)
/// 4. 処理速度の比較 (旧: GetCompressedFileSizeW+別ハンドル / 新: 統合ハンドル)
/// 5. DSKR_WINTEST_DIR で実ディレクトリ (OneDrive・UNC 含む) を全件比較し、
///    プレースホルダが水和 (ダウンロード) されていないことも確認
#[cfg(all(test, windows))]
mod win_real_env_tests {
    use super::*;
    use std::fs::{self, File};
    use std::io::{Seek, SeekFrom, Write};
    use std::os::windows::fs::MetadataExt;
    use std::path::PathBuf;
    use std::time::Instant;

    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x1000;
    const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x4_0000;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    /// 上記 3 属性のマスク (クラウド プレースホルダ)。
    const PLACEHOLDER_MASK: u32 = FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

    /// 擬似乱数 (圧縮されにくいデータ)。外部クレートを使わないため簡易 LCG。
    fn fill_pseudo_random(buf: &mut [u8]) {
        let mut x: u64 = 0x243F_6A88_85A3_08D3;
        for b in buf.iter_mut() {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            *b = (x >> 33) as u8;
        }
    }

    fn run_simple(cmd: &str, args: &[&str]) -> bool {
        std::process::Command::new(cmd)
            .args(args)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    /// NTFS 圧縮を設定する。失敗 (FAT32 など) は false。
    fn try_compress(path: &Path) -> bool {
        run_simple("compact", &["/c", &path.display().to_string()])
    }

    /// スパース化して中央 1MiB を穴 (未割当) にする。失敗は false。
    fn try_make_sparse(path: &Path) -> bool {
        let p = path.display().to_string();
        if !run_simple("fsutil", &["sparse", "setflag", &p]) {
            return false;
        }
        run_simple("fsutil", &["sparse", "setrange", &p, "1048576", "1048576"])
    }

    struct Case {
        name: &'static str,
        path: PathBuf,
    }

    /// 検証用フィクスチャを作る。作れない種別は出力して省略する。
    /// 戻り値は (ケース一覧, ハードリンク2件のパス対)。
    fn build_fixtures(dir: &Path) -> (Vec<Case>, Option<(PathBuf, PathBuf)>) {
        let mut cases = Vec::new();
        let mut hardlinks = None;

        // 通常ファイル (1MiB, 圧縮されないデータ)
        let p = dir.join("normal.bin");
        let mut buf = vec![0u8; 1 << 20];
        fill_pseudo_random(&mut buf);
        if File::create(&p).and_then(|mut f| f.write_all(&buf)).is_ok() {
            cases.push(Case {
                name: "通常 (1MiB)",
                path: p,
            });
        } else {
            println!("  スキップ: 通常ファイルを作成できません");
        }

        // NTFS 圧縮ファイル (2MiB のゼロ → 圧縮で激減するはず)
        let p = dir.join("compressed.bin");
        if File::create(&p)
            .and_then(|mut f| f.write_all(&vec![0u8; 2 << 20]))
            .is_ok()
        {
            if try_compress(&p) {
                cases.push(Case {
                    name: "NTFS圧縮 (2MiBゼロ)",
                    path: p,
                });
            } else {
                println!("  スキップ: compact が失敗 (ボリュームが圧縮非対応の可能性)");
                let _ = fs::remove_file(&p);
            }
        } else {
            println!("  スキップ: 圧縮用ファイルを作成できません");
        }

        // スパースファイル (2MiB 書き込み後、中央 1MiB を穴にする)
        let p = dir.join("sparse.bin");
        let mut buf = vec![0u8; 2 << 20];
        fill_pseudo_random(&mut buf);
        if File::create(&p).and_then(|mut f| f.write_all(&buf)).is_ok() {
            if try_make_sparse(&p) {
                cases.push(Case {
                    name: "スパース (2MiB, 穴1MiB)",
                    path: p,
                });
            } else {
                println!("  スキップ: fsutil sparse が失敗 (権限の可能性)");
                let _ = fs::remove_file(&p);
            }
        } else {
            println!("  スキップ: スパース用ファイルを作成できません");
        }

        // 空ファイル / 1 バイト
        let p = dir.join("empty.txt");
        if File::create(&p).is_ok() {
            cases.push(Case {
                name: "空 (0バイト)",
                path: p,
            });
        }
        let p = dir.join("tiny.txt");
        if File::create(&p).and_then(|mut f| f.write_all(b"x")).is_ok() {
            cases.push(Case {
                name: "1バイト",
                path: p,
            });
        }

        // 4GiB 超 (シークで論理サイズだけ作る。NTFS では即時・実ディスク消費なし)
        let p = dir.join("large_gap.bin");
        let big = File::create(&p).and_then(|mut f| {
            f.seek(SeekFrom::Start(0x1_0000_0000))?;
            f.write_all(b"x")
        });
        if big.is_ok() {
            cases.push(Case {
                name: "4GiB超 (gap)",
                path: p,
            });
        } else {
            println!("  スキップ: 4GiB超ファイルを作成できません (FAT32 の可能性)");
            let _ = fs::remove_file(&p);
        }

        // ハードリンク 2 件
        let base = dir.join("hardlink_base.bin");
        let twin = dir.join("hardlink_twin.bin");
        if File::create(&base)
            .and_then(|mut f| f.write_all(&[7u8; 4096]))
            .is_ok()
            && fs::hard_link(&base, &twin).is_ok()
        {
            cases.push(Case {
                name: "ハードリンク1",
                path: base.clone(),
            });
            cases.push(Case {
                name: "ハードリンク2",
                path: twin.clone(),
            });
            hardlinks = Some((base, twin));
        } else {
            println!("  スキップ: ハードリンクを作成できません");
            let _ = fs::remove_file(&base);
            let _ = fs::remove_file(&twin);
        }

        (cases, hardlinks)
    }

    /// 1 ファイルの新旧比較結果。
    /// (名前, 論理, 旧alloc, 新alloc, 旧key, 新key, 直接経路成功)。
    type Comparison = (
        String,
        u64,
        u64,
        u64,
        Option<(u64, u128)>,
        Option<(u64, u128)>,
        bool,
    );

    fn compare_one(case: &Case) -> Comparison {
        let md = fs::symlink_metadata(&case.path).unwrap();
        let old_alloc = get_compressed_size(&case.path);
        let old_key = hardlink_info_by_handle(&case.path);
        let new = file_size_info(&md, &case.path, true, true, false);
        let direct_ok = file_size_info_by_handle(&md, &case.path, true, true, false).is_some();
        (
            case.name.to_string(),
            md.len(),
            old_alloc.unwrap_or(u64::MAX),
            new.alloc,
            old_key,
            new.hardlink,
            direct_ok,
        )
    }

    #[test]
    fn merged_handle_matches_legacy_on_fixtures() {
        let dir = tempfile::tempdir().unwrap();
        let (cases, hardlinks) = build_fixtures(dir.path());
        assert!(
            cases.len() >= 4,
            "基本フィクスチャ (通常/空/1バイト) が作成できません"
        );

        println!("=== Windows 実機検証: 統合ハンドル vs 従来経路 (GetCompressedFileSizeW) ===");
        if cfg!(debug_assertions) {
            println!("(注意: デバッグビルドのため速度比は参考値です)");
        }
        println!(
            "{:<24} {:>14} {:>14} {:>14}  結果",
            "種別", "見かけ", "旧alloc", "新alloc"
        );

        let mut ok = true;
        for case in &cases {
            let (name, logical, old_alloc, new_alloc, old_key, new_key, direct_ok) =
                compare_one(case);
            let alloc_ok = old_alloc == new_alloc;
            let key_ok = old_key == new_key;
            ok &= alloc_ok && key_ok && direct_ok;
            println!(
                "{:<24} {:>14} {:>14} {:>14}  {}",
                name,
                logical,
                old_alloc,
                new_alloc,
                if alloc_ok && key_ok && direct_ok {
                    "PASS"
                } else {
                    "FAIL"
                }
            );
            if !direct_ok {
                println!("    → 統合ハンドル経路が使えずフォールバックしています (要報告)");
            }
            if !alloc_ok {
                println!("    → 割当サイズ不一致: 旧={old_alloc} 新={new_alloc} (要報告)");
            }
            if !key_ok {
                println!("    → ハードリンクキー不一致: 旧={old_key:?} 新={new_key:?} (要報告)");
            }
            assert!(alloc_ok, "{name}: 割当サイズが従来と不一致");
            assert!(key_ok, "{name}: ハードリンクキーが従来と不一致");
            assert!(direct_ok, "{name}: 統合ハンドル経路が使用できませんでした");
        }

        // ハードリンクの 2 パスが同一キーを持つこと (重複排除の前提)
        if let Some((base, twin)) = &hardlinks {
            let k1 = hardlink_info_by_handle(base);
            let k2 = hardlink_info_by_handle(twin);
            assert_eq!(k1, k2, "ハードリンク2件のキーが一致しません");
            assert!(k1.is_some(), "ハードリンクキーが取得できません");
            println!("ハードリンク重複排除用キー: 一致 (キー={k1:?})");
        }

        // 処理速度比較
        let rounds = 2000u32;
        let mut old_elapsed = std::time::Duration::ZERO;
        let mut new_elapsed = std::time::Duration::ZERO;
        let names: Vec<PathBuf> = cases.iter().map(|c| c.path.clone()).collect();
        let mds: Vec<_> = names
            .iter()
            .map(|p| fs::symlink_metadata(p).unwrap())
            .collect();
        for _ in 0..rounds {
            for (p, md) in names.iter().zip(&mds) {
                let t0 = Instant::now();
                let _ = get_compressed_size(p);
                let _ = file_info_by_handle(p);
                old_elapsed += t0.elapsed();
                let t1 = Instant::now();
                let _ = file_size_info(md, p, true, true, false);
                new_elapsed += t1.elapsed();
            }
        }
        println!(
            "速度 ({rounds}回×{}ファイル): 旧 {:?} / 新 {:?} / {:.2}倍",
            names.len(),
            old_elapsed,
            new_elapsed,
            old_elapsed.as_secs_f64() / new_elapsed.as_secs_f64().max(1e-9)
        );

        // ハンドル開放漏れチェック
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
        let count = |mut n: u32| -> u32 {
            unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut n) };
            n
        };
        let before = count(0);
        for _ in 0..3000 {
            for (p, md) in names.iter().zip(&mds) {
                let _ = file_size_info(md, p, true, true, false);
            }
        }
        let after = count(0);
        println!("ハンドル数: {before} → {after}");
        assert!(
            after <= before + 16,
            "ハンドル開放漏れの疑い: {before} → {after}"
        );
        if ok {
            println!("=== 全ケース PASS ===");
        }
    }

    /// 実 4GiB のファイル (検証に時間がかかるため DSKR_WINTEST_BIG=1 のときのみ)。
    #[test]
    fn merged_handle_matches_legacy_on_real_4gib() {
        if std::env::var_os("DSKR_WINTEST_BIG").is_none() {
            println!("(スキップ: DSKR_WINTEST_BIG=1 を設定すると実 4GiB ファイルで検証します)");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("real_4gib.bin");
        let chunk = vec![0xA5u8; 4 << 20];
        let mut f = File::create(&path).unwrap();
        for _ in 0..1024 {
            f.write_all(&chunk).unwrap();
        }
        f.write_all(b"tail").unwrap();
        drop(f);
        let md = fs::symlink_metadata(&path).unwrap();
        let old_alloc = get_compressed_size(&path).unwrap();
        let new = file_size_info(&md, &path, true, true, false);
        println!(
            "実4GiBファイル: 見かけ={} 旧alloc={old_alloc} 新alloc={} → {}",
            md.len(),
            new.alloc,
            if old_alloc == new.alloc {
                "PASS"
            } else {
                "FAIL"
            }
        );
        assert_eq!(new.alloc, old_alloc, "実4GiBで割当サイズが不一致");
    }

    /// DSKR_WINTEST_DIR で指定した実ディレクトリ (OneDrive・UNC 可) を
    /// 最大 10,000 ファイル比較する。
    #[test]
    fn live_directory_matches_legacy() {
        let Some(root) = std::env::var_os("DSKR_WINTEST_DIR").map(PathBuf::from) else {
            println!("(スキップ: DSKR_WINTEST_DIR を設定すると実ディレクトリを全件比較します)");
            println!(
                "例: $env:DSKR_WINTEST_DIR = \"C:\\Windows\\System32\" (OneDrive や UNC も可)"
            );
            return;
        };

        println!("=== 実ディレクトリ検証: {} ===", root.display());
        let mut stack = vec![root.clone()];
        let mut files: Vec<PathBuf> = Vec::new();
        let cap = 10_000usize;
        while let Some(d) = stack.pop() {
            if files.len() >= cap {
                break;
            }
            let rd = match fs::read_dir(&d) {
                Ok(rd) => rd,
                Err(_) => continue, // 権限なし等は無視
            };
            for e in rd.flatten() {
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_symlink() {
                    continue;
                }
                let p = e.path();
                if ft.is_dir() {
                    stack.push(p);
                } else if files.len() < cap {
                    files.push(p);
                }
            }
        }
        println!("比較ファイル数: {} (上限 {cap})", files.len());

        // プレースホルダ属性を比較前に記録し、検証後に変化していないことを確認する
        let mut placeholders: Vec<(PathBuf, u32)> = Vec::new();
        for p in &files {
            if let Ok(md) = fs::symlink_metadata(p) {
                let a = md.file_attributes() & PLACEHOLDER_MASK;
                if a != 0 {
                    placeholders.push((p.clone(), a));
                }
            }
        }
        println!(
            "クラウド プレースホルダ: {} 件 (検証後に水和していないことを確認)",
            placeholders.len()
        );

        let mut mismatches = 0usize;
        let mut alloc_ok = 0usize;
        let mut old_elapsed = std::time::Duration::ZERO;
        let mut new_elapsed = std::time::Duration::ZERO;
        for p in &files {
            let Ok(md) = fs::symlink_metadata(p) else {
                continue;
            };
            let t0 = Instant::now();
            let old_alloc = get_compressed_size(p).unwrap_or(md.len());
            old_elapsed += t0.elapsed();
            let t1 = Instant::now();
            let new = file_size_info(&md, p, true, true, false);
            new_elapsed += t1.elapsed();
            if old_alloc == new.alloc {
                alloc_ok += 1;
            } else if mismatches < 10 {
                println!(
                    "  不一致: {} 見かけ={} 旧={old_alloc} 新={}",
                    p.display(),
                    md.len(),
                    new.alloc
                );
                mismatches += 1;
            } else {
                mismatches += 1;
            }
        }
        println!(
            "割当サイズ一致: {alloc_ok} / {} 件、不一致: {mismatches} 件",
            files.len()
        );
        println!("速度: 旧 {old_elapsed:?} / 新 {new_elapsed:?}");

        // プレースホルダの水和チェック (属性が RECALL から通常に変わったら水和済み)
        let mut hydrated = 0usize;
        for (p, before) in &placeholders {
            if let Ok(md) = fs::symlink_metadata(p) {
                let after = md.file_attributes() & PLACEHOLDER_MASK;
                if after != *before {
                    hydrated += 1;
                }
            }
        }
        println!("水和されたプレースホルダ: {hydrated} 件");
        assert_eq!(mismatches, 0, "割当サイズの不一致があります (詳細は上記)");
        assert_eq!(hydrated, 0, "検証中にプレースホルダが水和されました");
    }
}
