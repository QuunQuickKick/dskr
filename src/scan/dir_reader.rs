//! ディレクトリ列挙の薄い抽象。
//!
//! Linux では `getdents64` を直接使い、64 KiB のバッファを再利用する。
//! macOS / Windows は従来どおり `std::fs::read_dir` を使う。
//!
//! Linux musl では名前を getdents64 バッファから借用する。呼び出し側は
//! 次のエントリを読む前に、必要な名前を worker-local arena へコピーする。

use std::borrow::Cow;
use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::io;
use std::path::Path;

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
/// Linux musl では getdents64 バッファを借用し、それ以外は std の
/// `DirEntry` が所有する名前を使う。
pub(crate) struct DirEntryItem<'a> {
    name: Cow<'a, OsStr>,
    kind: EntryKind,
    /// std 経路では `DirEntry::metadata()` をそのまま使う。
    /// Linux musl の getdents64 経路では子パスから `symlink_metadata` を呼ぶ。
    #[cfg(not(all(target_os = "linux", target_env = "musl")))]
    std_entry: fs::DirEntry,
}

impl<'a> DirEntryItem<'a> {
    pub(crate) fn name(&self) -> &OsStr {
        self.name.as_ref()
    }

    pub(crate) fn kind(&self) -> EntryKind {
        self.kind
    }

    pub(crate) fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        #[cfg(all(target_os = "linux", target_env = "musl"))]
        {
            fs::symlink_metadata(path)
        }
        #[cfg(not(all(target_os = "linux", target_env = "musl")))]
        {
            let _ = path;
            self.std_entry.metadata()
        }
    }

    #[cfg(all(target_os = "linux", target_env = "musl"))]
    fn from_borrowed(name: &'a OsStr, kind: EntryKind) -> Self {
        Self {
            name: Cow::Borrowed(name),
            kind,
        }
    }
}

/// ディレクトリ列挙のイテレータ。
///
/// Linux musl ではワーカーごとに再利用する `getdents64` バッファを借りる。
/// glibc / macOS / Windows では std の `read_dir` を使う。
pub(crate) struct DirReader<'a> {
    #[cfg(all(target_os = "linux", target_env = "musl"))]
    inner: linux::LinuxDirReader<'a>,
    #[cfg(not(all(target_os = "linux", target_env = "musl")))]
    inner: fs::ReadDir,
    #[cfg(not(all(target_os = "linux", target_env = "musl")))]
    _buf: std::marker::PhantomData<&'a mut Vec<u8>>,
}

impl<'a> DirReader<'a> {
    pub(crate) fn open(path: &Path, buf: &'a mut Vec<u8>) -> io::Result<Self> {
        #[cfg(all(target_os = "linux", target_env = "musl"))]
        {
            Ok(Self {
                inner: linux::LinuxDirReader::open(path, buf)?,
            })
        }
        #[cfg(not(all(target_os = "linux", target_env = "musl")))]
        {
            let _ = buf;
            Ok(Self {
                inner: fs::read_dir(path)?,
                _buf: std::marker::PhantomData,
            })
        }
    }

    pub(crate) fn next(&mut self) -> Option<io::Result<DirEntryItem<'_>>> {
        #[cfg(all(target_os = "linux", target_env = "musl"))]
        {
            self.inner
                .next()
                .map(|result| result.map(|(name, kind)| DirEntryItem::from_borrowed(name, kind)))
        }
        #[cfg(not(all(target_os = "linux", target_env = "musl")))]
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
                std_entry: entry,
            }))
        }
    }
}

#[cfg(not(all(target_os = "linux", target_env = "musl")))]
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
    pub(crate) fn from_metadata(md: &Metadata) -> Self {
        #[cfg(not(all(target_os = "linux", target_env = "musl")))]
        {
            Self::from_file_type(md.file_type())
        }
        #[cfg(all(target_os = "linux", target_env = "musl"))]
        {
            let ft = md.file_type();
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
}

#[cfg(any(
    all(target_os = "linux", target_env = "musl"),
    all(target_os = "linux", test)
))]
mod linux {
    use super::EntryKind;
    use std::ffi::OsStr;
    use std::fs::File;
    use std::io;
    use std::os::fd::AsRawFd;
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
            Ok(Self {
                file: File::open(path)?,
                buf,
                pos: 0,
                len: 0,
                eof: false,
            })
        }

        pub(super) fn next(&mut self) -> Option<io::Result<(&OsStr, EntryKind)>> {
            loop {
                if self.pos < self.len {
                    match parse_next(&self.buf[self.pos..self.len]) {
                        Ok(Parsed::Skip(advance)) => {
                            self.pos += advance;
                        }
                        Ok(Parsed::Entry {
                            advance,
                            name,
                            kind,
                        }) => {
                            self.pos += advance;
                            // SAFETY: バッファは次に `next` を呼ぶまで上書き
                            // されない。返す参照は `&mut self` の借用を保持する
                            // ため、呼び出し側は参照が生きている間に `next` を
                            // 呼べない。
                            let name: &OsStr = unsafe { std::mem::transmute(name) };
                            return Some(Ok((name, kind)));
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

        // SAFETY: `name_bytes` は getdents64 が返した名前のバイト列で、
        // `OsStr::as_encoded_bytes()` と同じ表現として扱える。
        let name = unsafe { OsStr::from_encoded_bytes_unchecked(name_bytes) };
        Ok(Parsed::Entry {
            advance: reclen,
            name,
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
                actual.insert(name.as_encoded_bytes().to_vec());
            }
            assert_eq!(actual, expected);
        }
    }
}
