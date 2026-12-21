//! ディレクトリ列挙の薄い抽象。
//!
//! Linux では `getdents64` を直接使い、64 KiB のバッファを再利用する。
//! Windows はローカル NTFS / ReFS / exFAT / FAT32 でハンドルベースの
//! ネイティブ列挙を使い、それ以外は `std::fs::read_dir` を使う。
//!
//! Linux では名前を getdents64 バッファから借用する。呼び出し側は
//! 次のエントリを読む前に、必要な名前を worker-local arena へコピーする。

use std::borrow::Cow;
#[cfg(target_os = "linux")]
use std::ffi::CStr;
use std::ffi::OsStr;
#[cfg(not(target_os = "linux"))]
use std::fs;
use std::io;
#[cfg(target_os = "linux")]
use std::os::fd::RawFd;
use std::path::Path;

use super::meta::{EntryMetadata, MetaKind};
#[cfg(windows)]
use crate::scan::platform::LocalFsKind;

/// ディレクトリエントリの種別。
///
/// `d_type` が `DT_UNKNOWN` の場合は `Unknown` を返し、呼び出し側が
/// metadata から種別を確定する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntryKind {
    File,
    Dir,
    Symlink,
    Other,
    Unknown,
}

impl EntryKind {
    pub(crate) fn is_dir(self) -> bool {
        self == Self::Dir
    }

    pub(crate) fn is_file(self) -> bool {
        self == Self::File
    }

    pub(crate) fn is_symlink(self) -> bool {
        self == Self::Symlink
    }
}

/// 1 件分のディレクトリエントリ。
///
/// Linux では getdents64 バッファを借用し、Windows の高速経路では
/// ネイティブ列挙の情報を所有する。それ以外は std の `DirEntry` を使う。
pub(crate) struct DirEntryItem<'a> {
    name: Cow<'a, OsStr>,
    kind: EntryKind,
    #[cfg(target_os = "linux")]
    c_name: &'a CStr,
    #[cfg(target_os = "linux")]
    dir_fd: RawFd,
    #[cfg(windows)]
    native: Option<windows::NativeEntry>,
    /// std 経路では `DirEntry::metadata()` をそのまま使う。
    #[cfg(not(target_os = "linux"))]
    std_entry: Option<fs::DirEntry>,
}

impl<'a> DirEntryItem<'a> {
    pub(crate) fn name(&self) -> &OsStr {
        #[cfg(windows)]
        if let Some(native) = &self.native {
            return native.name.as_os_str();
        }
        self.name.as_ref()
    }

    pub(crate) fn kind(&self) -> EntryKind {
        #[cfg(windows)]
        if let Some(native) = &self.native {
            return native.kind;
        }
        self.kind
    }

    #[cfg(windows)]
    pub(crate) fn native(&self) -> Option<&windows::NativeEntry> {
        self.native.as_ref()
    }

    pub(crate) fn metadata(&self, path: &Path) -> io::Result<EntryMetadata> {
        #[cfg(target_os = "linux")]
        {
            let _ = path;
            let mut st: libc::stat = unsafe { std::mem::zeroed() };
            loop {
                let rc = unsafe {
                    libc::fstatat(
                        self.dir_fd,
                        self.c_name.as_ptr(),
                        &mut st,
                        libc::AT_SYMLINK_NOFOLLOW,
                    )
                };
                if rc == 0 {
                    return Ok(EntryMetadata::from_stat(&st));
                }
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e);
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            #[cfg(windows)]
            if self.native.is_some() {
                // ディレクトリ / リンク / 圧縮・スパースだけがここへ来る。
                // 通常ファイルはネイティブ情報だけで処理する。
                return fs::symlink_metadata(path);
            }
            #[cfg(not(windows))]
            let _ = path;
            self.std_entry
                .as_ref()
                .expect("std directory entry is missing")
                .metadata()
        }
    }

    #[cfg(target_os = "linux")]
    fn from_linux(name_c: &'a CStr, kind: EntryKind, dir_fd: RawFd) -> Self {
        // SAFETY: `name_c` は getdents64 が返した名前の NUL 終端バイト列で、
        // `OsStr::as_encoded_bytes()` と同じ表現として扱える。
        let name = unsafe { OsStr::from_encoded_bytes_unchecked(name_c.to_bytes()) };
        Self {
            name: Cow::Borrowed(name),
            kind,
            c_name: name_c,
            dir_fd,
        }
    }

    #[cfg(windows)]
    fn from_native(entry: windows::NativeEntry) -> Self {
        Self {
            name: Cow::Borrowed(OsStr::new("")),
            kind: entry.kind,
            native: Some(entry),
            std_entry: None,
        }
    }
}

/// ディレクトリ列挙のイテレータ。
///
/// Linux ではワーカーごとに再利用する `getdents64` バッファを借りる。
/// Windows ではローカル NTFS / ReFS / exFAT / FAT32 のとき
/// `NativeDirReader` を使い、それ以外は std の `read_dir` を使う。
/// macOS は std の `read_dir` を使う。
#[cfg(windows)]
enum WindowsInner<'a> {
    Native(windows::NativeDirReader<'a>),
    Std(Box<fs::ReadDir>),
}

#[cfg(target_os = "linux")]
type Inner<'a> = linux::LinuxDirReader<'a>;
#[cfg(all(not(windows), not(target_os = "linux")))]
type Inner<'a> = fs::ReadDir;
#[cfg(windows)]
type Inner<'a> = WindowsInner<'a>;

pub(crate) struct DirReader<'a> {
    inner: Inner<'a>,
    /// macOS / Linux 以外の std 経路では `Inner` が lifetime を使わないため、
    /// `DirReader<'a>` の lifetime を保持する。
    #[cfg(all(not(windows), not(target_os = "linux")))]
    _buf: std::marker::PhantomData<&'a mut Vec<u8>>,
}

impl<'a> DirReader<'a> {
    #[cfg(not(windows))]
    pub(crate) fn open(path: &Path, buf: &'a mut Vec<u8>) -> io::Result<Self> {
        #[cfg(target_os = "linux")]
        {
            Ok(Self {
                inner: linux::LinuxDirReader::open(path, buf)?,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = buf;
            Ok(Self {
                inner: fs::read_dir(path)?,
                _buf: std::marker::PhantomData,
            })
        }
    }

    /// Windows のローカル NTFS / ReFS / exFAT / FAT32 高速経路。
    /// 最初の問い合わせまで済ませる。
    ///
    /// ReFS は `FILE_ID_EXTD_DIR_INFO` から 128-bit FileId を取得するため、
    /// 削除用 ID の収集時もネイティブ経路を使える。exFAT / FAT32 は
    /// 64-bit file index を削除に使う。
    #[cfg(windows)]
    pub(crate) fn open_native(path: &Path, buf: &'a mut Vec<u64>) -> io::Result<Self> {
        let mut reader = match windows::NativeDirReader::open(path, buf) {
            Ok(reader) => reader,
            Err(e)
                if e.kind() == io::ErrorKind::Unsupported || windows::is_unsupported_error(&e) =>
            {
                return Err(io::Error::new(io::ErrorKind::Unsupported, e.to_string()));
            }
            Err(e) => return Err(e),
        };
        let supported = matches!(
            reader.fs_kind(),
            Some(LocalFsKind::Ntfs | LocalFsKind::Refs | LocalFsKind::ExFat | LocalFsKind::Fat32)
        );
        if !supported {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "directory is not on a supported local NTFS/ReFS/exFAT/FAT32 volume",
            ));
        }
        match reader.start() {
            Ok(()) => Ok(Self {
                inner: WindowsInner::Native(reader),
            }),
            Err(e) if windows::is_unsupported_error(&e) => {
                Err(io::Error::new(io::ErrorKind::Unsupported, e.to_string()))
            }
            Err(e) => Err(e),
        }
    }

    /// Windows の従来経路。
    #[cfg(windows)]
    pub(crate) fn open_std(path: &Path) -> io::Result<Self> {
        Ok(Self {
            inner: WindowsInner::Std(Box::new(fs::read_dir(path)?)),
        })
    }

    pub(crate) fn next(&mut self) -> Option<io::Result<DirEntryItem<'_>>> {
        #[cfg(windows)]
        {
            match &mut self.inner {
                WindowsInner::Native(reader) => reader
                    .next()
                    .map(|result| result.map(DirEntryItem::from_native)),
                WindowsInner::Std(reader) => {
                    let entry = match reader.next()? {
                        Ok(entry) => entry,
                        Err(e) => return Some(Err(e)),
                    };
                    let name = entry.file_name();
                    let kind = match entry.file_type() {
                        Ok(ft) => EntryKind::from_file_type(ft),
                        Err(e) => return Some(Err(e)),
                    };
                    Some(Ok(DirEntryItem {
                        name: Cow::Owned(name),
                        kind,
                        native: None,
                        std_entry: Some(entry),
                    }))
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            let dir_fd = self.inner.dir_fd();
            self.inner.next().map(|result| {
                result.map(|(name_c, kind)| DirEntryItem::from_linux(name_c, kind, dir_fd))
            })
        }
        #[cfg(all(not(windows), not(target_os = "linux")))]
        {
            let entry = match self.inner.next()? {
                Ok(entry) => entry,
                Err(e) => return Some(Err(e)),
            };
            let name = entry.file_name();
            let kind = match entry.file_type() {
                Ok(ft) => EntryKind::from_file_type(ft),
                Err(e) => return Some(Err(e)),
            };
            Some(Ok(DirEntryItem {
                name: Cow::Owned(name),
                kind,
                std_entry: Some(entry),
            }))
        }
    }
}

#[cfg(not(target_os = "linux"))]
impl EntryKind {
    fn from_file_type(ft: fs::FileType) -> Self {
        if ft.is_dir() {
            Self::Dir
        } else if ft.is_file() {
            Self::File
        } else if ft.is_symlink() {
            Self::Symlink
        } else {
            Self::Other
        }
    }
}

impl EntryKind {
    /// metadata から種別を確定する (`DT_UNKNOWN` の fallback 用)。
    pub(crate) fn from_metadata<M: MetaKind + ?Sized>(md: &M) -> Self {
        if md.is_dir() {
            Self::Dir
        } else if md.is_file() {
            Self::File
        } else if md.is_symlink() {
            Self::Symlink
        } else {
            Self::Other
        }
    }
}

/// Windows のディレクトリ一括列挙。
///
/// `GetFileInformationByHandleEx(FileIdBothDirectoryInfo)` を使い、名前・
/// 属性・論理/割当サイズ・更新時刻・FileId を 1 レコードで取得する。
/// ファイル単位の `CreateFileW` を避けるための独立コンポーネントであり、
/// エンジンへの接続は別フェーズで行う。
#[cfg(windows)]
mod windows {
    use super::EntryKind;
    use crate::scan::node::IdentitySource;
    use crate::scan::platform::{self, LocalFsKind};
    use std::ffi::{OsStr, OsString};
    use std::io;
    use std::os::windows::ffi::OsStringExt;
    use std::path::Path;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo,
        FileIdExtdDirectoryInfo, FileIdExtdDirectoryRestartInfo, GetFileInformationByHandle,
        GetFileInformationByHandleEx, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_ID_BOTH_DIR_INFO, FILE_ID_EXTD_DIR_INFO, FILE_LIST_DIRECTORY, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    /// インラインバッファに格納する ASCII 名の最大バイト数。
    const INLINE_NAME_MAX: usize = 23;

    /// ディレクトリ列挙で得たファイル名。
    ///
    /// NTFS の短い ASCII 名 (一般的なファイル名) はヒープ確保を避けて
    /// インラインに WTF-8 (ASCII) で保持する。それ以外は `OsString` に
    /// フォールバックする。
    #[derive(Debug)]
    pub(crate) enum NativeName {
        Inline {
            len: u8,
            bytes: [u8; INLINE_NAME_MAX],
        },
        Heap(OsString),
    }

    impl NativeName {
        fn from_wide(wide: &[u16]) -> Self {
            if wide.len() <= INLINE_NAME_MAX && wide.iter().all(|&unit| unit < 0x80) {
                let mut bytes = [0u8; INLINE_NAME_MAX];
                for (dst, &src) in bytes.iter_mut().zip(wide) {
                    *dst = src as u8;
                }
                NativeName::Inline {
                    len: wide.len() as u8,
                    bytes,
                }
            } else {
                NativeName::Heap(OsString::from_wide(wide))
            }
        }

        pub(crate) fn as_os_str(&self) -> &OsStr {
            match self {
                NativeName::Inline { len, bytes } => {
                    let bytes = &bytes[..*len as usize];
                    // SAFETY: ASCII のみを格納しており WTF-8 として妥当。
                    unsafe { OsStr::from_encoded_bytes_unchecked(bytes) }
                }
                NativeName::Heap(name) => name.as_os_str(),
            }
        }
    }

    /// 名前・属性・サイズ・時刻・FileId を 1 件分保持する。
    #[derive(Debug)]
    pub(crate) struct NativeEntry {
        pub name: NativeName,
        pub kind: EntryKind,
        pub attributes: u32,
        pub logical_size: u64,
        /// クラスタ丸めを含む標準の割当サイズ。
        pub allocation_size: u64,
        pub mtime: i64,
        pub volume: u64,
        /// ReFS は 128-bit FileId、その他は 64-bit file index を u128 に格納する。
        pub file_id: u128,
        pub file_id_source: IdentitySource,
        /// NTFS 以外の対応 FS (ReFS / exFAT / FAT32) では列挙時の実割当サイズを使う。
        pub uses_enumerated_allocation: bool,
    }

    impl NativeEntry {
        pub(crate) fn is_reparse(&self) -> bool {
            self.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        }

        /// ディスク占有量。NTFS の従来高速経路は論理サイズを維持し、
        /// ReFS / exFAT / FAT32 はクラスタ丸めを含む実割当サイズを使う。
        pub(crate) fn allocated_size(&self) -> u64 {
            if self.uses_enumerated_allocation {
                self.allocation_size
            } else {
                self.logical_size
            }
        }
    }

    /// 8 byte 整列を保証する列挙バッファの既定サイズ。
    const DEFAULT_BUFFER_BYTES: usize = 256 * 1024;

    /// `FILE_ID_BOTH_DIR_INFO` の固定ヘッダ長 (FileName の先頭まで)。
    const HEADER_LEN: usize = std::mem::offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
    /// `FILE_ID_EXTD_DIR_INFO` の固定ヘッダ長 (FileName の先頭まで)。
    const EXTD_HEADER_LEN: usize = std::mem::offset_of!(FILE_ID_EXTD_DIR_INFO, FileName);

    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

    /// FILETIME (1601-01-01 からの 100ns) を Unix エポック秒へ変換する。
    /// エポック前は `Metadata::modified()` と同様に 0 を返す。
    fn filetime_to_unix_secs(ft: i64) -> i64 {
        const WINDOWS_TO_UNIX_EPOCH: i64 = 116_444_736_000_000_000;
        if ft <= WINDOWS_TO_UNIX_EPOCH {
            0
        } else {
            (ft - WINDOWS_TO_UNIX_EPOCH) / 10_000_000
        }
    }

    fn invalid_data(message: &'static str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, message)
    }

    /// ディレクトリ列挙 API 自体が未対応のときの Win32 エラーか。
    pub(crate) fn is_unsupported_error(error: &io::Error) -> bool {
        matches!(
            error.raw_os_error(),
            // ERROR_INVALID_FUNCTION / ERROR_NOT_SUPPORTED /
            // ERROR_INVALID_PARAMETER / ERROR_CALL_NOT_IMPLEMENTED /
            // ERROR_NOT_IMPLEMENTED
            Some(1 | 50 | 78 | 87 | 120)
        )
    }

    /// 1 レコード分の解析結果。`next_offset` は次のレコードまでの相対位置。
    struct Record<'a> {
        next_offset: usize,
        name: &'a [u16],
        attributes: u32,
        logical_size: u64,
        allocation_size: u64,
        mtime: i64,
        /// ReFS は 128-bit FileId、その他は 64-bit file index (u128 に格納)。
        file_id: u128,
    }

    /// バッファの `offset` から `FILE_ID_BOTH_DIR_INFO` 1 レコードを解析する。
    ///
    /// `offset == buf.len()` は「このバッファにレコードが残っていない」を表す。
    /// それ以外の範囲外・不整合は `InvalidData` として返す。
    #[cfg_attr(not(test), allow(dead_code))]
    fn parse_record(buf: &[u8], offset: usize) -> io::Result<Option<Record<'_>>> {
        parse_record_with(buf, offset, false)
    }

    /// `FILE_ID_BOTH_DIR_INFO` / `FILE_ID_EXTD_DIR_INFO` を解析する。
    ///
    /// `extd == true` のとき `FILE_ID_EXTD_DIR_INFO` (ReFS の 128-bit FileId) を
    /// 読み取る。共通フィールドのオフセットは同じで、ヘッダ長と FileId の位置が
    /// 異なる。
    fn parse_record_with(buf: &[u8], offset: usize, extd: bool) -> io::Result<Option<Record<'_>>> {
        if offset == buf.len() {
            return Ok(None);
        }
        if offset > buf.len() {
            return Err(invalid_data("directory record offset is beyond buffer"));
        }
        if offset % 8 != 0 {
            return Err(invalid_data("directory record is not 8-byte aligned"));
        }
        let (header_len, record_min_len) = if extd {
            (
                EXTD_HEADER_LEN,
                std::mem::size_of::<FILE_ID_EXTD_DIR_INFO>(),
            )
        } else {
            (HEADER_LEN, std::mem::size_of::<FILE_ID_BOTH_DIR_INFO>())
        };
        if buf.len() - offset < record_min_len {
            return Err(invalid_data("directory record header is truncated"));
        }

        // SAFETY: offset は 8 byte 整列で、header_len 以上の領域がある。
        // 各構造体は i64 を含むため 8 byte 整列が必要で、呼び出し側の
        // バッファは Vec<u64> で整列を保証している。
        let (next_raw, name_len, attributes, logical_size, allocation_size, mtime, file_id) =
            if extd {
                let info = unsafe { &*(buf.as_ptr().add(offset) as *const FILE_ID_EXTD_DIR_INFO) };
                (
                    info.NextEntryOffset,
                    info.FileNameLength as usize,
                    info.FileAttributes,
                    info.EndOfFile,
                    info.AllocationSize,
                    filetime_to_unix_secs(info.LastWriteTime),
                    u128::from_le_bytes(info.FileId.Identifier),
                )
            } else {
                let info = unsafe { &*(buf.as_ptr().add(offset) as *const FILE_ID_BOTH_DIR_INFO) };
                (
                    info.NextEntryOffset,
                    info.FileNameLength as usize,
                    info.FileAttributes,
                    info.EndOfFile,
                    info.AllocationSize,
                    filetime_to_unix_secs(info.LastWriteTime),
                    // FileId は符号付き数値ではなく 64 bit の識別値。上位ビットが
                    // 立つ値もそのまま保持する。
                    info.FileId as u64 as u128,
                )
            };

        if name_len == 0 || name_len % 2 != 0 {
            return Err(invalid_data("directory entry name length is invalid"));
        }
        if logical_size < 0 || allocation_size < 0 {
            return Err(invalid_data("directory entry has a negative size"));
        }

        let name_offset = offset + header_len;
        let name_end = name_offset
            .checked_add(name_len)
            .ok_or_else(|| invalid_data("directory entry name length overflows"))?;

        let next = next_raw as usize;
        let end = if next == 0 {
            buf.len()
        } else {
            if next % 8 != 0 {
                return Err(invalid_data("next directory record is not 8-byte aligned"));
            }
            if next < header_len + name_len {
                return Err(invalid_data("next directory record overlaps the name"));
            }
            let next_offset = offset
                .checked_add(next)
                .ok_or_else(|| invalid_data("next directory record offset overflows"))?;
            if next_offset > buf.len() {
                return Err(invalid_data("next directory record is beyond buffer"));
            }
            // バッファ末尾ちょうどを指す場合は、このバッファに次のレコードが
            // ないだけなので、次の問い合わせへ進む。
            if next_offset < buf.len() && buf.len() - next_offset < record_min_len {
                return Err(invalid_data("next directory record header is truncated"));
            }
            next_offset
        };
        if name_end > end {
            return Err(invalid_data("directory entry name exceeds record bounds"));
        }

        // SAFETY: name_end <= end <= buf.len() で、name_offset は 2 byte 整列。
        let name = unsafe {
            std::slice::from_raw_parts(buf.as_ptr().add(name_offset) as *const u16, name_len / 2)
        };
        Ok(Some(Record {
            next_offset: next,
            name,
            attributes,
            logical_size: logical_size as u64,
            allocation_size: allocation_size as u64,
            mtime,
            file_id,
        }))
    }

    /// Windows のディレクトリを 1 ハンドルで列挙する。
    ///
    /// バッファは呼び出し側が再利用する `Vec<u64>`。`Vec<u8>` と違い
    /// 8 byte 整列が保証される。
    pub(crate) struct NativeDirReader<'a> {
        handle: HANDLE,
        volume: u64,
        fs_kind: Option<LocalFsKind>,
        /// ReFS では `FILE_ID_EXTD_DIR_INFO` を使って 128-bit FileId を得る。
        use_extd: bool,
        /// ReFS の `FILE_ID_INFO.VolumeSerialNumber`。128-bit FileId の
        /// volume として削除検証・ハードリンクキーに使う。
        file_id_volume: u64,
        #[cfg_attr(not(test), allow(dead_code))]
        dir_file_id: u64,
        buffer: &'a mut Vec<u64>,
        pos: usize,
        len: usize,
        started: bool,
        eof: bool,
    }

    impl<'a> NativeDirReader<'a> {
        pub(crate) fn open(path: &Path, buffer: &'a mut Vec<u64>) -> io::Result<Self> {
            if buffer.is_empty() {
                buffer.resize(DEFAULT_BUFFER_BYTES / std::mem::size_of::<u64>(), 0);
            }
            // 子パスはルートが短い場合に 260 文字を超え得る。std の read_dir と
            // 同様に、長いパスは拡張長表記で開く。
            let extended = crate::path::to_extended(path);
            let wide = platform::to_wide(&extended);
            // SAFETY: wide は NUL 終端。ハンドルは Drop で閉じる。
            let handle = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    FILE_LIST_DIRECTORY,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS,
                    std::ptr::null_mut(),
                )
            };
            if handle == INVALID_HANDLE_VALUE || handle.is_null() {
                return Err(io::Error::last_os_error());
            }

            let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
            let ok = unsafe { GetFileInformationByHandle(handle, &mut info) };
            if ok == 0 {
                let err = io::Error::last_os_error();
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Err(err);
            }
            if info.dwVolumeSerialNumber == 0 {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "volume serial is unavailable",
                ));
            }
            let dir_file_id = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
            let volume = info.dwVolumeSerialNumber as u64;
            let fs_kind = platform::volume_fs_kind(handle, volume);
            let (use_extd, file_id_volume) = if fs_kind == Some(LocalFsKind::Refs) {
                match platform::file_id_128_from_handle(handle) {
                    Ok(id) => (true, id.volume),
                    Err(code) => {
                        unsafe {
                            let _ = CloseHandle(handle);
                        }
                        return Err(io::Error::new(
                            io::ErrorKind::Unsupported,
                            format!("ReFS file id is unavailable: {code}"),
                        ));
                    }
                }
            } else {
                (false, 0)
            };
            Ok(Self {
                handle,
                volume,
                fs_kind,
                use_extd,
                file_id_volume,
                dir_file_id,
                buffer,
                pos: 0,
                len: 0,
                started: false,
                eof: false,
            })
        }

        #[cfg(test)]
        pub(crate) fn volume(&self) -> u64 {
            self.volume
        }

        #[cfg(test)]
        pub(crate) fn dir_file_id(&self) -> u64 {
            self.dir_file_id
        }

        /// ボリュームのローカル FS 種別。判定できない場合は None。
        pub(crate) fn fs_kind(&self) -> Option<LocalFsKind> {
            self.fs_kind
        }

        /// 最初の問い合わせを行う。API 非対応はここで判明する。
        pub(crate) fn start(&mut self) -> io::Result<()> {
            if self.started || self.eof {
                return Ok(());
            }
            self.fill().map(|_| ())
        }

        pub(crate) fn next(&mut self) -> Option<io::Result<NativeEntry>> {
            loop {
                if self.pos < self.len {
                    let parsed = {
                        let len = self.len;
                        let buf = unsafe {
                            std::slice::from_raw_parts(
                                self.buffer.as_ptr() as *const u8,
                                self.buffer.len() * std::mem::size_of::<u64>(),
                            )
                        };
                        parse_record_with(&buf[..len], self.pos, self.use_extd)
                    };
                    match parsed {
                        Ok(Some(record)) => {
                            let next = record.next_offset;
                            // FileIdBothDirectoryInfo / FileIdExtdDirectoryInfo は
                            // "." と ".." も返す。std::fs::read_dir と同じ列挙結果に
                            // するため除外する。
                            let is_dot = (record.name.len() == 1 && record.name[0] == b'.' as u16)
                                || (record.name.len() == 2
                                    && record.name[0] == b'.' as u16
                                    && record.name[1] == b'.' as u16);
                            let kind = if record.attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
                                EntryKind::Dir
                            } else if record.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                                // 再解析ポイントは呼び出し側が既存経路で種別を確定する。
                                EntryKind::Other
                            } else {
                                EntryKind::File
                            };
                            let entry = NativeEntry {
                                name: NativeName::from_wide(record.name),
                                kind,
                                attributes: record.attributes,
                                logical_size: record.logical_size,
                                allocation_size: record.allocation_size,
                                mtime: record.mtime,
                                volume: if self.use_extd {
                                    self.file_id_volume
                                } else {
                                    self.volume
                                },
                                file_id: record.file_id,
                                file_id_source: if self.use_extd {
                                    IdentitySource::WindowsFileId128
                                } else {
                                    IdentitySource::WindowsFileIndex64
                                },
                                uses_enumerated_allocation: matches!(
                                    self.fs_kind,
                                    Some(
                                        LocalFsKind::Refs | LocalFsKind::ExFat | LocalFsKind::Fat32
                                    )
                                ),
                            };
                            self.pos = if next == 0 { self.len } else { self.pos + next };
                            if is_dot {
                                continue;
                            }
                            return Some(Ok(entry));
                        }
                        Ok(None) => self.pos = self.len,
                        Err(e) => {
                            self.eof = true;
                            return Some(Err(e));
                        }
                    }
                    continue;
                }
                if self.eof {
                    return None;
                }
                match self.fill() {
                    Ok(true) => {}
                    Ok(false) => return None,
                    Err(e) => {
                        self.eof = true;
                        return Some(Err(e));
                    }
                }
            }
        }

        /// バッファを 1 回分埋める。`Ok(false)` は列挙終了。
        fn fill(&mut self) -> io::Result<bool> {
            let bytes = self
                .buffer
                .len()
                .checked_mul(std::mem::size_of::<u64>())
                .filter(|&n| n <= u32::MAX as usize)
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "buffer is too large")
                })?;
            if bytes == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "buffer is empty",
                ));
            }
            let class = match (self.use_extd, self.started) {
                (true, true) => FileIdExtdDirectoryInfo,
                (true, false) => FileIdExtdDirectoryRestartInfo,
                (false, true) => FileIdBothDirectoryInfo,
                (false, false) => FileIdBothDirectoryRestartInfo,
            };
            // SAFETY: buffer は 8 byte 整列で、bytes 分書き込み可能。
            let ok = unsafe {
                GetFileInformationByHandleEx(
                    self.handle,
                    class,
                    self.buffer.as_mut_ptr() as *mut core::ffi::c_void,
                    bytes as u32,
                )
            };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                if err == ERROR_NO_MORE_FILES {
                    self.eof = true;
                    return Ok(false);
                }
                return Err(io::Error::from_raw_os_error(err as i32));
            }
            self.started = true;
            self.pos = 0;
            self.len = bytes;
            Ok(true)
        }
    }

    impl Drop for NativeDirReader<'_> {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::scan::node::IdentitySource;
        use std::collections::BTreeSet;
        use std::ffi::OsStr;
        use std::fs;

        fn read_all(path: &Path, words: usize) -> Vec<NativeEntry> {
            let mut buffer = vec![0u64; words];
            let mut reader = NativeDirReader::open(path, &mut buffer).expect("open native reader");
            let mut entries = Vec::new();
            while let Some(entry) = reader.next() {
                entries.push(entry.expect("read native entry"));
            }
            entries
        }

        #[test]
        fn unsupported_errors_are_classified() {
            for code in [1, 50, 78, 87, 120] {
                assert!(
                    is_unsupported_error(&io::Error::from_raw_os_error(code)),
                    "error {code} should be unsupported"
                );
            }
            for code in [5, 32, 123] {
                assert!(
                    !is_unsupported_error(&io::Error::from_raw_os_error(code)),
                    "error {code} should not be unsupported"
                );
            }
        }

        #[test]
        fn filetime_conversion_matches_unix_epoch() {
            const EPOCH: i64 = 116_444_736_000_000_000;
            assert_eq!(filetime_to_unix_secs(EPOCH - 1), 0);
            assert_eq!(filetime_to_unix_secs(EPOCH), 0);
            assert_eq!(filetime_to_unix_secs(EPOCH + 9_999_999), 0);
            assert_eq!(filetime_to_unix_secs(EPOCH + 10_000_000), 1);
            assert_eq!(filetime_to_unix_secs(EPOCH + 15_000_000), 1);
        }

        #[test]
        fn native_name_uses_inline_for_short_ascii_and_falls_back_to_heap() {
            let short: Vec<u16> = "short.txt".encode_utf16().collect();
            let name = NativeName::from_wide(&short);
            assert!(matches!(name, NativeName::Inline { .. }));
            assert_eq!(name.as_os_str(), OsStr::new("short.txt"));

            let boundary: Vec<u16> = vec![b'a' as u16; INLINE_NAME_MAX];
            assert!(matches!(
                NativeName::from_wide(&boundary),
                NativeName::Inline { .. }
            ));

            let too_long: Vec<u16> = vec![b'a' as u16; INLINE_NAME_MAX + 1];
            assert!(matches!(
                NativeName::from_wide(&too_long),
                NativeName::Heap(_)
            ));

            let non_ascii: Vec<u16> = "日本語.txt".encode_utf16().collect();
            let name = NativeName::from_wide(&non_ascii);
            assert!(matches!(name, NativeName::Heap(_)));
            assert_eq!(name.as_os_str(), OsStr::new("日本語.txt"));
        }

        #[test]
        fn native_reader_matches_std_metadata() {
            let dir = tempfile::tempdir().unwrap();
            fs::write(dir.path().join("empty"), b"").unwrap();
            fs::write(dir.path().join("small"), b"x").unwrap();
            fs::write(dir.path().join("fivek"), vec![0u8; 5000]).unwrap();
            fs::write(dir.path().join("日本語.txt"), b"z").unwrap();
            fs::create_dir(dir.path().join("subdir")).unwrap();
            let long = "x".repeat(200);
            fs::write(dir.path().join(&long), b"y").unwrap();

            let entries = read_all(dir.path(), 0);
            assert_eq!(entries.len(), 6);

            let root_id_64 = platform::file_id_with_source(
                &fs::symlink_metadata(dir.path()).unwrap(),
                dir.path(),
                false,
                IdentitySource::WindowsFileIndex64,
            )
            .expect("root id 64");
            let mut buffer = Vec::new();
            let reader = NativeDirReader::open(dir.path(), &mut buffer).expect("reopen");
            assert_eq!(reader.volume(), root_id_64.volume);
            assert_eq!(reader.dir_file_id(), root_id_64.index as u64);
            drop(reader);

            for entry in entries {
                let entry_name = entry.name.as_os_str();
                assert!(!entry.is_reparse());
                let path = dir.path().join(entry_name);
                let md = fs::symlink_metadata(&path).unwrap();
                assert_eq!(entry.logical_size, md.len(), "logical size: {entry_name:?}");
                assert!(
                    entry.allocation_size >= entry.logical_size,
                    "allocation size: {entry_name:?}"
                );
                if entry.logical_size == 0 {
                    assert_eq!(entry.allocation_size, 0, "empty file allocation");
                }
                assert_eq!(
                    entry.mtime,
                    platform::mtime_secs(&md),
                    "mtime: {entry_name:?}"
                );
                assert_eq!(
                    entry.kind,
                    EntryKind::from_metadata(&md),
                    "kind: {entry_name:?}"
                );
                let id = platform::file_id_with_source(&md, &path, false, entry.file_id_source)
                    .expect("file id");
                assert_eq!(entry.volume, id.volume, "volume: {entry_name:?}");
                assert_eq!(entry.file_id, id.index, "file id: {entry_name:?}");
                assert_ne!(entry.file_id, 0, "file id must be known: {entry_name:?}");
            }
        }

        #[test]
        fn native_reader_multiple_buffer_fills_do_not_lose_entries() {
            let dir = tempfile::tempdir().unwrap();
            let suffix = "x".repeat(40);
            let expected: BTreeSet<OsString> = (0..250)
                .map(|i| {
                    let name = format!("f{i:04}_{suffix}");
                    fs::write(dir.path().join(&name), b"z").unwrap();
                    OsString::from(name)
                })
                .collect();

            // 1 KiB バッファで複数回の問い合わせを強制する。
            let entries = read_all(dir.path(), 128);
            let actual: BTreeSet<OsString> = entries
                .into_iter()
                .map(|entry| entry.name.as_os_str().to_os_string())
                .collect();
            assert_eq!(actual.len(), 250);
            assert_eq!(actual, expected);
        }

        #[test]
        fn native_reader_opens_long_child_path() {
            let dir = tempfile::tempdir().unwrap();
            let mut long = dir.path().to_path_buf();
            for i in 0..10 {
                long.push(format!("segment-{i}-{}", "x".repeat(20)));
            }
            assert!(long.to_string_lossy().len() > 260, "path must be long");
            let extended = format!("\\\\?\\{}", long.display());
            fs::create_dir_all(&extended).unwrap();
            fs::write(format!("{extended}\\leaf.txt"), b"x").unwrap();

            let entries = read_all(&long, 0);
            assert!(
                entries
                    .iter()
                    .any(|e| e.name.as_os_str() == OsStr::new("leaf.txt")),
                "long child path must be enumerable"
            );
        }

        #[test]
        fn native_reader_handles_empty_and_single_entry_directories() {
            let empty = tempfile::tempdir().unwrap();
            assert!(read_all(empty.path(), 128).is_empty());

            let one = tempfile::tempdir().unwrap();
            fs::write(one.path().join("only"), b"x").unwrap();
            let entries = read_all(one.path(), 128);
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].name.as_os_str(), OsStr::new("only"));
        }

        fn record_words(name: &[u16], next: u32) -> Vec<u64> {
            let name_bytes = std::mem::size_of_val(name);
            let size = (HEADER_LEN + name_bytes + 7) & !7;
            let mut words = vec![0u64; size.div_ceil(std::mem::size_of::<u64>())];
            let ptr = words.as_mut_ptr() as *mut u8;
            // SAFETY: words は 8 byte 整列で size 以上の領域を持つ。
            unsafe {
                let info = ptr as *mut FILE_ID_BOTH_DIR_INFO;
                (*info).NextEntryOffset = next;
                (*info).FileNameLength = name_bytes as u32;
                (*info).FileAttributes = 0;
                (*info).EndOfFile = 1024;
                (*info).AllocationSize = 4096;
                (*info).LastWriteTime = 116_444_736_000_000_000;
                (*info).FileId = 42;
                let dst = ptr.add(HEADER_LEN) as *mut u16;
                std::ptr::copy_nonoverlapping(name.as_ptr(), dst, name.len());
            }
            words
        }

        fn extended_record_words(name: &[u16], identifier: [u8; 16]) -> Vec<u64> {
            let name_bytes = std::mem::size_of_val(name);
            let size = (EXTD_HEADER_LEN + name_bytes + 7) & !7;
            let mut words = vec![0u64; size.div_ceil(std::mem::size_of::<u64>())];
            let ptr = words.as_mut_ptr() as *mut u8;
            // SAFETY: words は 8 byte 整列で size 以上の領域を持つ。
            unsafe {
                let info = ptr as *mut FILE_ID_EXTD_DIR_INFO;
                (*info).NextEntryOffset = 0;
                (*info).FileNameLength = name_bytes as u32;
                (*info).FileAttributes = 0;
                (*info).EndOfFile = 2048;
                (*info).AllocationSize = 8192;
                (*info).LastWriteTime = 116_444_736_000_000_000;
                (*info).FileId.Identifier = identifier;
                let dst = ptr.add(EXTD_HEADER_LEN) as *mut u16;
                std::ptr::copy_nonoverlapping(name.as_ptr(), dst, name.len());
            }
            words
        }

        fn words_bytes(words: &[u64]) -> &[u8] {
            // SAFETY: Vec<u64> の領域を読み取り専用のバイト列として見る。
            unsafe {
                std::slice::from_raw_parts(
                    words.as_ptr() as *const u8,
                    std::mem::size_of_val(words),
                )
            }
        }

        #[test]
        fn parse_record_accepts_single_and_multiple_records() {
            let single = record_words(&[b'a' as u16], 0);
            let record = parse_record(words_bytes(&single), 0).unwrap().unwrap();
            assert_eq!(record.name, &[b'a' as u16]);
            assert_eq!(record.next_offset, 0);
            assert_eq!(record.logical_size, 1024);
            assert_eq!(record.allocation_size, 4096);
            assert_eq!(record.file_id, 42);

            let mut both = record_words(&[b'a' as u16], 0);
            let first_len = both.len() * std::mem::size_of::<u64>();
            let second = record_words(&[b'b' as u16], 0);
            both.extend(second);
            // SAFETY: 先頭レコードは 8 byte 整列されている。
            unsafe {
                (both.as_mut_ptr() as *mut FILE_ID_BOTH_DIR_INFO)
                    .as_mut()
                    .unwrap()
                    .NextEntryOffset = first_len as u32;
            }
            let first = parse_record(words_bytes(&both), 0).unwrap().unwrap();
            assert_eq!(first.next_offset, first_len);
            let second = parse_record(words_bytes(&both), first_len)
                .unwrap()
                .unwrap();
            assert_eq!(second.name, &[b'b' as u16]);
            assert_eq!(second.next_offset, 0);

            // バッファ末尾ちょうどを指す next offset は、次の問い合わせへ進む。
            let mut boundary = record_words(&[b'c' as u16], 0);
            let boundary_len = boundary.len() * std::mem::size_of::<u64>();
            unsafe {
                (boundary.as_mut_ptr() as *mut FILE_ID_BOTH_DIR_INFO)
                    .as_mut()
                    .unwrap()
                    .NextEntryOffset = boundary_len as u32;
            }
            let record = parse_record(words_bytes(&boundary), 0).unwrap().unwrap();
            assert_eq!(record.next_offset, boundary_len);
            assert!(parse_record(words_bytes(&boundary), boundary_len)
                .unwrap()
                .is_none());
        }

        #[test]
        fn parse_extended_record_preserves_128_bit_file_id() {
            let identifier = [
                0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x15, 0xF7, 0x00, 0x00, 0x00, 0x00,
                0x00, 0x00,
            ];
            let words = extended_record_words(&[b'a' as u16, b'.' as u16], identifier);
            let record = parse_record_with(words_bytes(&words), 0, true)
                .unwrap()
                .unwrap();
            assert_eq!(record.name, &[b'a' as u16, b'.' as u16]);
            assert_eq!(record.logical_size, 2048);
            assert_eq!(record.allocation_size, 8192);
            assert_eq!(record.file_id, u128::from_le_bytes(identifier));
            // 旧レイアウトとして読むとヘッダ長が異なるため失敗する。
            assert!(parse_record_with(words_bytes(&words), 0, false).is_err());
        }

        #[test]
        fn parse_extended_records_allows_short_final_record_at_buffer_end() {
            let identifier = [7u8; 16];
            let first = extended_record_words(&[b'a' as u16], identifier);
            let first_len = first.len() * std::mem::size_of::<u64>();
            let second = extended_record_words(&[b'b' as u16], identifier);
            let mut both = first;
            both.extend(second);
            // SAFETY: 先頭レコードは 8 byte 境界と構造体サイズを満たす。
            unsafe {
                (both.as_mut_ptr() as *mut FILE_ID_EXTD_DIR_INFO)
                    .as_mut()
                    .unwrap()
                    .NextEntryOffset = first_len as u32;
            }
            let bytes = words_bytes(&both);
            let first_record = parse_record_with(bytes, 0, true).unwrap().unwrap();
            assert_eq!(first_record.next_offset, first_len);
            let second_record = parse_record_with(bytes, first_len, true).unwrap().unwrap();
            assert_eq!(second_record.name, &[b'b' as u16]);
            assert_eq!(second_record.next_offset, 0);
        }

        #[test]
        fn parse_record_preserves_high_bit_file_id() {
            let mut words = record_words(&[b'a' as u16], 0);
            unsafe {
                (words.as_mut_ptr() as *mut FILE_ID_BOTH_DIR_INFO)
                    .as_mut()
                    .unwrap()
                    .FileId = i64::MIN;
            }
            let record = parse_record(words_bytes(&words), 0).unwrap().unwrap();
            assert_eq!(record.file_id, (1u64 << 63) as u128);

            let mut words = record_words(&[b'a' as u16], 0);
            unsafe {
                (words.as_mut_ptr() as *mut FILE_ID_BOTH_DIR_INFO)
                    .as_mut()
                    .unwrap()
                    .FileId = -1;
            }
            let record = parse_record(words_bytes(&words), 0).unwrap().unwrap();
            assert_eq!(record.file_id, u64::MAX as u128);
        }

        #[test]
        fn parse_record_rejects_invalid_records() {
            let mut words = record_words(&[b'a' as u16], 0);
            let bytes_len = words.len() * std::mem::size_of::<u64>();
            let bytes = words_bytes(&words);
            assert!(parse_record(&bytes[..HEADER_LEN], 0).is_err());
            assert!(parse_record(words_bytes(&words), bytes_len)
                .unwrap()
                .is_none());
            assert!(parse_record(words_bytes(&words), bytes_len + 1).is_err());
            assert!(parse_record(words_bytes(&words), 1).is_err());

            // 次のレコードがバッファ外。
            // SAFETY: 先頭レコードは 8 byte 整列されている。
            unsafe {
                (words.as_mut_ptr() as *mut FILE_ID_BOTH_DIR_INFO)
                    .as_mut()
                    .unwrap()
                    .NextEntryOffset = (bytes_len + 8) as u32;
            }
            assert!(parse_record(words_bytes(&words), 0).is_err());

            // 次のレコードが名前と重なる。
            let mut words = record_words(&[b'a' as u16], 0);
            unsafe {
                (words.as_mut_ptr() as *mut FILE_ID_BOTH_DIR_INFO)
                    .as_mut()
                    .unwrap()
                    .NextEntryOffset = 8;
            }
            assert!(parse_record(words_bytes(&words), 0).is_err());

            // 名前長が奇数。
            let mut words = record_words(&[b'a' as u16], 0);
            unsafe {
                (words.as_mut_ptr() as *mut FILE_ID_BOTH_DIR_INFO)
                    .as_mut()
                    .unwrap()
                    .FileNameLength = 1;
            }
            assert!(parse_record(words_bytes(&words), 0).is_err());

            // 名前長がバッファを超える。
            let mut words = record_words(&[b'a' as u16], 0);
            unsafe {
                (words.as_mut_ptr() as *mut FILE_ID_BOTH_DIR_INFO)
                    .as_mut()
                    .unwrap()
                    .FileNameLength = 0xFFFF_FFFE;
            }
            assert!(parse_record(words_bytes(&words), 0).is_err());

            // 負のサイズ。
            let mut words = record_words(&[b'a' as u16], 0);
            unsafe {
                (words.as_mut_ptr() as *mut FILE_ID_BOTH_DIR_INFO)
                    .as_mut()
                    .unwrap()
                    .AllocationSize = -1;
            }
            assert!(parse_record(words_bytes(&words), 0).is_err());
        }
    }
}

#[cfg(windows)]
pub(crate) use windows::NativeEntry;

#[cfg(target_os = "linux")]
mod linux {
    use super::EntryKind;
    use std::ffi::{CStr, OsStr};
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::fd::{AsRawFd, RawFd};
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::Path;

    /// `linux_dirent64` の固定ヘッダ長。
    ///
    /// d_ino: u64 (8)
    /// d_off: i64 (8)
    /// d_reclen: u16 (2)
    /// d_type: u8 (1)
    const DIRENT_HEADER: usize = 19;
    const BUFFER_BYTES: usize = 64 * 1024;

    pub(super) struct LinuxDirReader<'a> {
        file: File,
        buf: &'a mut Vec<u8>,
        pos: usize,
        len: usize,
        eof: bool,
    }

    impl<'a> LinuxDirReader<'a> {
        pub(super) fn open(path: &Path, buf: &'a mut Vec<u8>) -> io::Result<Self> {
            if buf.len() < BUFFER_BYTES {
                buf.resize(BUFFER_BYTES, 0);
            }
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NONBLOCK | libc::O_CLOEXEC)
                .open(path)?;
            Ok(Self {
                file,
                buf,
                pos: 0,
                len: 0,
                eof: false,
            })
        }

        pub(super) fn dir_fd(&self) -> RawFd {
            self.file.as_raw_fd()
        }

        pub(super) fn next(&mut self) -> Option<io::Result<(&CStr, EntryKind)>> {
            loop {
                if self.pos < self.len {
                    match parse_next(&self.buf[self.pos..self.len]) {
                        Ok(Parsed::Skip(advance)) => {
                            self.pos += advance;
                        }
                        Ok(Parsed::Entry {
                            advance,
                            name: _,
                            name_c,
                            kind,
                        }) => {
                            self.pos += advance;
                            // SAFETY: バッファは次に `next` を呼ぶまで上書き
                            // されない。返す参照は `&mut self` の借用を保持する
                            // ため、呼び出し側は参照が生きている間に `next` を
                            // 呼べない。
                            let name_c: &CStr = unsafe { std::mem::transmute(name_c) };
                            return Some(Ok((name_c, kind)));
                        }
                        Err(e) => {
                            self.eof = true;
                            return Some(Err(e));
                        }
                    }
                    continue;
                }

                if self.eof {
                    return None;
                }

                let n = unsafe {
                    libc::syscall(
                        libc::SYS_getdents64,
                        self.file.as_raw_fd(),
                        self.buf.as_mut_ptr().cast::<libc::c_void>(),
                        self.buf.len(),
                    )
                };
                if n < 0 {
                    let e = io::Error::last_os_error();
                    if e.kind() == io::ErrorKind::Interrupted {
                        continue;
                    }
                    self.eof = true;
                    return Some(Err(e));
                }
                if n == 0 {
                    self.eof = true;
                    return None;
                }
                self.pos = 0;
                self.len = n as usize;
            }
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Parsed<'a> {
        Skip(usize),
        Entry {
            advance: usize,
            name: &'a OsStr,
            name_c: &'a CStr,
            kind: EntryKind,
        },
    }

    fn parse_next(buf: &[u8]) -> io::Result<Parsed<'_>> {
        if buf.len() < DIRENT_HEADER {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "getdents64: record shorter than header",
            ));
        }

        let reclen = u16::from_ne_bytes([buf[16], buf[17]]) as usize;
        if reclen <= DIRENT_HEADER {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "getdents64: invalid record length",
            ));
        }
        if reclen > buf.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "getdents64: record exceeds buffer",
            ));
        }

        let dtype = buf[18];
        let raw_name = &buf[DIRENT_HEADER..reclen];
        let nul = raw_name.iter().position(|&b| b == 0).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "getdents64: unterminated entry name",
            )
        })?;
        let name_bytes = &raw_name[..nul];
        if name_bytes.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "getdents64: empty entry name",
            ));
        }

        if name_bytes == b"." || name_bytes == b".." {
            return Ok(Parsed::Skip(reclen));
        }

        let name_c = CStr::from_bytes_with_nul(&raw_name[..=nul]).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "getdents64: invalid entry name")
        })?;
        // SAFETY: `name_c` のバイト列は getdents64 が返した名前で、
        // `OsStr::as_encoded_bytes()` と同じ表現として扱える。
        let name = unsafe { OsStr::from_encoded_bytes_unchecked(name_c.to_bytes()) };
        Ok(Parsed::Entry {
            advance: reclen,
            name,
            name_c,
            kind: kind_from_dtype(dtype),
        })
    }

    fn kind_from_dtype(dtype: u8) -> EntryKind {
        if dtype == libc::DT_DIR {
            EntryKind::Dir
        } else if dtype == libc::DT_REG {
            EntryKind::File
        } else if dtype == libc::DT_LNK {
            EntryKind::Symlink
        } else if dtype == libc::DT_UNKNOWN {
            EntryKind::Unknown
        } else {
            EntryKind::Other
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn record(name: &[u8], dtype: u8) -> Vec<u8> {
            let mut raw = Vec::new();
            raw.extend_from_slice(&1u64.to_ne_bytes());
            raw.extend_from_slice(&0i64.to_ne_bytes());
            let mut body = name.to_vec();
            body.push(0);
            let padded = (DIRENT_HEADER + body.len() + 7) & !7;
            let reclen = padded as u16;
            raw.extend_from_slice(&reclen.to_ne_bytes());
            raw.push(dtype);
            raw.extend_from_slice(&body);
            raw.resize(padded, 0);
            raw
        }

        #[test]
        fn parses_regular_file() {
            let raw = record(b"file.txt", libc::DT_REG);
            assert_eq!(
                parse_next(&raw).unwrap(),
                Parsed::Entry {
                    advance: raw.len(),
                    name: OsStr::new("file.txt"),
                    name_c: c"file.txt",
                    kind: EntryKind::File,
                }
            );
        }

        #[test]
        fn skips_dot_entries() {
            let raw = record(b".", libc::DT_DIR);
            assert_eq!(parse_next(&raw).unwrap(), Parsed::Skip(raw.len()));
            let raw = record(b"..", libc::DT_DIR);
            assert_eq!(parse_next(&raw).unwrap(), Parsed::Skip(raw.len()));
        }

        #[test]
        fn parses_directory_and_symlink() {
            let raw = record(b"dir", libc::DT_DIR);
            assert!(matches!(
                parse_next(&raw).unwrap(),
                Parsed::Entry {
                    kind: EntryKind::Dir,
                    ..
                }
            ));
            let raw = record(b"link", libc::DT_LNK);
            assert!(matches!(
                parse_next(&raw).unwrap(),
                Parsed::Entry {
                    kind: EntryKind::Symlink,
                    ..
                }
            ));
        }

        #[test]
        fn parses_unknown_and_other_types() {
            let raw = record(b"unknown", libc::DT_UNKNOWN);
            assert!(matches!(
                parse_next(&raw).unwrap(),
                Parsed::Entry {
                    kind: EntryKind::Unknown,
                    ..
                }
            ));
            let raw = record(b"fifo", libc::DT_FIFO);
            assert!(matches!(
                parse_next(&raw).unwrap(),
                Parsed::Entry {
                    kind: EntryKind::Other,
                    ..
                }
            ));
        }

        #[test]
        fn preserves_non_utf8_name() {
            let raw = record(&[0xff, 0xfe, b'a'], libc::DT_REG);
            match parse_next(&raw).unwrap() {
                Parsed::Entry { name, .. } => {
                    assert_eq!(name.as_encoded_bytes(), &[0xff, 0xfe, b'a']);
                }
                Parsed::Skip(_) => panic!("expected entry"),
            }
        }

        #[test]
        fn rejects_invalid_records() {
            assert!(parse_next(&[]).is_err());
            assert!(parse_next(&[0; DIRENT_HEADER]).is_err());
            assert!(parse_next(&[0; DIRENT_HEADER - 1]).is_err());

            let mut raw = record(b"x", libc::DT_REG);
            raw[16..18].copy_from_slice(&(DIRENT_HEADER as u16).to_ne_bytes());
            assert!(parse_next(&raw).is_err());

            let mut raw = record(b"x", libc::DT_REG);
            let too_long = (raw.len() + 8) as u16;
            raw[16..18].copy_from_slice(&too_long.to_ne_bytes());
            assert!(parse_next(&raw).is_err());

            let mut raw = record(b"x", libc::DT_REG);
            raw[DIRENT_HEADER] = b'x';
            for byte in raw.iter_mut().skip(DIRENT_HEADER) {
                *byte = b'x';
            }
            assert!(parse_next(&raw).is_err());
        }

        #[test]
        fn parses_multiple_records() {
            let mut raw = record(b"a", libc::DT_REG);
            raw.extend_from_slice(&record(b"b", libc::DT_DIR));
            let first = match parse_next(&raw).unwrap() {
                Parsed::Entry { advance, name, .. } => {
                    assert_eq!(name, OsStr::new("a"));
                    advance
                }
                Parsed::Skip(_) => panic!("expected entry"),
            };
            assert!(matches!(
                parse_next(&raw[first..]).unwrap(),
                Parsed::Entry {
                    kind: EntryKind::Dir,
                    ..
                }
            ));
        }

        #[test]
        fn parses_long_name() {
            let name = vec![b'x'; 255];
            let raw = record(&name, libc::DT_REG);
            match parse_next(&raw).unwrap() {
                Parsed::Entry { name: parsed, .. } => {
                    assert_eq!(parsed.as_encoded_bytes(), name);
                }
                Parsed::Skip(_) => panic!("expected entry"),
            }
        }

        #[test]
        fn entry_metadata_matches_std_metadata() {
            use crate::scan::meta::{MetaKind, UnixMeta};
            use std::fs;
            use std::os::unix::ffi::OsStrExt;
            use std::os::unix::fs::symlink;

            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            fs::write(root.join("file"), b"hello").unwrap();
            fs::create_dir(root.join("subdir")).unwrap();
            fs::write(root.join("target"), b"world").unwrap();
            symlink("target", root.join("link")).unwrap();

            let mut buf = Vec::new();
            let mut reader = LinuxDirReader::open(root, &mut buf).unwrap();
            let dir_fd = reader.dir_fd();
            let mut seen = 0;
            while let Some(entry) = reader.next() {
                let (name_c, _) = entry.unwrap();
                let item =
                    super::super::DirEntryItem::from_linux(name_c, EntryKind::Unknown, dir_fd);
                let got = item.metadata(root).unwrap();
                let name = std::ffi::OsStr::from_bytes(name_c.to_bytes());
                let expected = fs::symlink_metadata(root.join(name)).unwrap();
                assert_eq!(got.len(), expected.len(), "{name:?}");
                assert_eq!(got.blocks(), UnixMeta::blocks(&expected), "{name:?}");
                assert_eq!(got.dev(), UnixMeta::dev(&expected), "{name:?}");
                assert_eq!(got.ino(), UnixMeta::ino(&expected), "{name:?}");
                assert_eq!(got.nlink(), UnixMeta::nlink(&expected), "{name:?}");
                assert_eq!(got.is_dir(), expected.is_dir(), "{name:?}");
                assert_eq!(got.is_file(), expected.is_file(), "{name:?}");
                assert_eq!(
                    got.is_symlink(),
                    expected.file_type().is_symlink(),
                    "{name:?}"
                );
                assert_eq!(got.mtime(), UnixMeta::mtime(&expected), "{name:?}");
                assert_eq!(
                    got.mtime_nsec(),
                    UnixMeta::mtime_nsec(&expected),
                    "{name:?}"
                );
                assert_eq!(
                    got.mtime_secs(),
                    crate::scan::platform::mtime_secs(&expected),
                    "{name:?}"
                );
                seen += 1;
            }
            assert_eq!(seen, 4);
        }

        #[test]
        fn open_rejects_regular_file_and_fifo() {
            use std::ffi::CString;
            use std::fs;
            use std::os::unix::ffi::OsStrExt;

            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("file");
            fs::write(&file, b"x").unwrap();
            let mut buf = Vec::new();
            assert!(LinuxDirReader::open(&file, &mut buf).is_err());

            let fifo = dir.path().join("fifo");
            let fifo_c = CString::new(fifo.as_os_str().as_bytes()).unwrap();
            let rc = unsafe { libc::mkfifo(fifo_c.as_ptr(), 0o600) };
            assert_eq!(rc, 0, "mkfifo failed");
            // O_DIRECTORY が無いと書き手待ちでハングするケース。
            assert!(LinuxDirReader::open(&fifo, &mut buf).is_err());
        }

        #[test]
        fn reads_real_directory_like_std() {
            use std::collections::BTreeSet;
            use std::ffi::OsString;
            use std::fs;
            use std::os::unix::ffi::OsStringExt;
            use std::os::unix::fs::symlink;

            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            fs::write(root.join("plain"), b"x").unwrap();
            fs::write(root.join(".hidden"), b"x").unwrap();
            fs::create_dir(root.join("subdir")).unwrap();
            fs::write(root.join("target"), b"x").unwrap();
            symlink("target", root.join("link")).unwrap();
            fs::write(root.join("x".repeat(255)), b"x").unwrap();
            let non_utf8 = OsString::from_vec(vec![0xff, b'n', b'a', b'm', b'e']);
            fs::write(root.join(&non_utf8), b"x").unwrap();

            let expected: BTreeSet<Vec<u8>> = fs::read_dir(root)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().as_encoded_bytes().to_vec())
                .collect();

            let mut actual = BTreeSet::new();
            let mut buf = Vec::new();
            let mut reader = LinuxDirReader::open(root, &mut buf).unwrap();
            while let Some(entry) = reader.next() {
                let (name, _) = entry.unwrap();
                actual.insert(name.to_bytes().to_vec());
            }
            assert_eq!(actual, expected);
        }
    }
}
