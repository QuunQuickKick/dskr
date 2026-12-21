//! 走査中のメタデータ抽象。
//!
//! Linux では `getdents64` で得たエントリ名をディレクトリ fd 相対の
//! `fstatat` で取得し、子パス解決を避ける。それ以外の OS では
//! `std::fs::Metadata` をそのまま使う。

use std::time::UNIX_EPOCH;

/// 走査ホットパスで必要なファイル種別と更新時刻。
pub trait MetaKind {
    fn is_dir(&self) -> bool;
    fn is_file(&self) -> bool;
    fn is_symlink(&self) -> bool;
    fn mtime_secs(&self) -> i64;
}

impl MetaKind for std::fs::Metadata {
    fn is_dir(&self) -> bool {
        std::fs::Metadata::is_dir(self)
    }

    fn is_file(&self) -> bool {
        std::fs::Metadata::is_file(self)
    }

    fn is_symlink(&self) -> bool {
        std::fs::Metadata::is_symlink(self)
    }

    fn mtime_secs(&self) -> i64 {
        self.modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
}

/// Unix のメタデータから取得する走査用フィールド。
#[cfg(unix)]
pub trait UnixMeta: MetaKind {
    fn len(&self) -> u64;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn blocks(&self) -> u64;
    fn dev(&self) -> u64;
    fn ino(&self) -> u64;
    fn nlink(&self) -> u64;
    fn mtime(&self) -> i64;
    fn mtime_nsec(&self) -> i64;
    fn ctime(&self) -> i64;
    fn ctime_nsec(&self) -> i64;
}

#[cfg(unix)]
impl UnixMeta for std::fs::Metadata {
    fn len(&self) -> u64 {
        std::fs::Metadata::len(self)
    }

    fn blocks(&self) -> u64 {
        std::os::unix::fs::MetadataExt::blocks(self)
    }

    fn dev(&self) -> u64 {
        std::os::unix::fs::MetadataExt::dev(self)
    }

    fn ino(&self) -> u64 {
        std::os::unix::fs::MetadataExt::ino(self)
    }

    fn nlink(&self) -> u64 {
        std::os::unix::fs::MetadataExt::nlink(self)
    }

    fn mtime(&self) -> i64 {
        std::os::unix::fs::MetadataExt::mtime(self)
    }

    fn mtime_nsec(&self) -> i64 {
        std::os::unix::fs::MetadataExt::mtime_nsec(self)
    }

    fn ctime(&self) -> i64 {
        std::os::unix::fs::MetadataExt::ctime(self)
    }

    fn ctime_nsec(&self) -> i64 {
        std::os::unix::fs::MetadataExt::ctime_nsec(self)
    }
}

/// Linux の `fstatat` 結果から取り出した走査用メタデータ。
///
/// `std::fs::Metadata` はプラットフォーム非公開のコンストラクタを持つため、
/// 走査エンジン内だけで使う独立した型として保持する。
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug)]
pub(crate) struct EntryMetadata {
    size: u64,
    blocks: u64,
    dev: u64,
    ino: u64,
    nlink: u64,
    mode: u32,
    mtime: i64,
    mtime_nsec: i64,
    ctime: i64,
    ctime_nsec: i64,
}

#[cfg(target_os = "linux")]
impl EntryMetadata {
    pub(crate) fn from_stat(st: &libc::stat) -> Self {
        let size = if st.st_size > 0 { st.st_size as u64 } else { 0 };
        let blocks = if st.st_blocks > 0 {
            st.st_blocks as u64
        } else {
            0
        };
        EntryMetadata {
            size,
            blocks,
            dev: st.st_dev,
            ino: st.st_ino,
            nlink: st.st_nlink,
            mode: st.st_mode,
            mtime: st.st_mtime,
            mtime_nsec: st.st_mtime_nsec,
            ctime: st.st_ctime,
            ctime_nsec: st.st_ctime_nsec,
        }
    }

    pub(crate) fn from_std(md: &std::fs::Metadata) -> Self {
        let size = md.len();
        EntryMetadata {
            size,
            blocks: std::os::unix::fs::MetadataExt::blocks(md),
            dev: std::os::unix::fs::MetadataExt::dev(md),
            ino: std::os::unix::fs::MetadataExt::ino(md),
            nlink: std::os::unix::fs::MetadataExt::nlink(md),
            mode: std::os::unix::fs::MetadataExt::mode(md),
            mtime: std::os::unix::fs::MetadataExt::mtime(md),
            mtime_nsec: std::os::unix::fs::MetadataExt::mtime_nsec(md),
            ctime: std::os::unix::fs::MetadataExt::ctime(md),
            ctime_nsec: std::os::unix::fs::MetadataExt::ctime_nsec(md),
        }
    }

    pub(crate) fn len(&self) -> u64 {
        self.size
    }

    pub(crate) fn is_dir(&self) -> bool {
        self.mode & libc::S_IFMT == libc::S_IFDIR
    }

    pub(crate) fn is_file(&self) -> bool {
        self.mode & libc::S_IFMT == libc::S_IFREG
    }

    pub(crate) fn is_symlink(&self) -> bool {
        self.mode & libc::S_IFMT == libc::S_IFLNK
    }
}

#[cfg(target_os = "linux")]
impl MetaKind for EntryMetadata {
    fn is_dir(&self) -> bool {
        EntryMetadata::is_dir(self)
    }

    fn is_file(&self) -> bool {
        EntryMetadata::is_file(self)
    }

    fn is_symlink(&self) -> bool {
        EntryMetadata::is_symlink(self)
    }

    fn mtime_secs(&self) -> i64 {
        if self.mtime > 0 {
            self.mtime
        } else {
            0
        }
    }
}

#[cfg(all(target_os = "linux", unix))]
impl UnixMeta for EntryMetadata {
    fn len(&self) -> u64 {
        EntryMetadata::len(self)
    }

    fn blocks(&self) -> u64 {
        self.blocks
    }

    fn dev(&self) -> u64 {
        self.dev
    }

    fn ino(&self) -> u64 {
        self.ino
    }

    fn nlink(&self) -> u64 {
        self.nlink
    }

    fn mtime(&self) -> i64 {
        self.mtime
    }

    fn mtime_nsec(&self) -> i64 {
        self.mtime_nsec
    }

    fn ctime(&self) -> i64 {
        self.ctime
    }

    fn ctime_nsec(&self) -> i64 {
        self.ctime_nsec
    }
}

/// Linux 以外で走査中のエントリに使うメタデータ型。
#[cfg(not(target_os = "linux"))]
pub(crate) type EntryMetadata = std::fs::Metadata;

/// Linux で `fs::metadata` から得た対象メタデータを走査用型へ変換する。
#[cfg(target_os = "linux")]
pub(crate) fn entry_metadata_from_std(md: &std::fs::Metadata) -> EntryMetadata {
    EntryMetadata::from_std(md)
}
