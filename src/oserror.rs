//! OS エラー情報の保持と dskr 独自の分類。
//!
//! - OS 固有の数値コードと分類、人間向け表示のための生メッセージを分けて保持する。
//! - 生メッセージは OS の言語に依存するため、翻訳単位として扱わず、JSON にも
//!   出力しない (人間向け表示でのみ補足として使う)。
//! - `OsErrorKind` は dskr 内部の分類であり、`std::io::ErrorKind` をそのまま
//!   外部契約にしない。OS や Rust のバージョン差で `std::io::ErrorKind` の値が
//!   増減しても、dskr の分類と値域は安定させる。
//! - 未分類・未知の OS エラーは、数値コードや生文字列を分類の代用にせず、
//!   明示的な `unknown` として扱う。

/// OS エラーの dskr 独自分類。
///
/// 値域は安定させる。追加は行っても既存の意味を変えない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsErrorKind {
    /// 対象が存在しない。
    NotFound,
    /// 権限がない。
    PermissionDenied,
    /// ディレクトリが空ではない。
    DirectoryNotEmpty,
    /// 既に存在する。
    AlreadyExists,
    /// ディレクトリではない。
    NotADirectory,
    /// 使用中 (他のプロセスがロックしている等を含む)。
    Busy,
    /// リンクのループ。
    LinkLoop,
    /// 不正な入力。
    InvalidInput,
}

impl OsErrorKind {
    /// 安定した分類コード (英語のスネークケース)。
    ///
    /// JSON の `os_kind` として出力するかどうかは B-06 で決定する。
    /// 出力する場合も、この値域と未知値の扱いを文書化する。
    pub fn code(self) -> &'static str {
        match self {
            OsErrorKind::NotFound => "not_found",
            OsErrorKind::PermissionDenied => "permission_denied",
            OsErrorKind::DirectoryNotEmpty => "directory_not_empty",
            OsErrorKind::AlreadyExists => "already_exists",
            OsErrorKind::NotADirectory => "not_a_directory",
            OsErrorKind::Busy => "busy",
            OsErrorKind::LinkLoop => "link_loop",
            OsErrorKind::InvalidInput => "invalid_input",
        }
    }
}

/// OS のエラー情報。
///
/// OS 固有の数値コード、dskr 独自の分類、人間向け表示のための生メッセージを
/// 保持する。生メッセージは OS の言語に依存するため、JSON には出力しない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsError {
    code: Option<i64>,
    kind: Option<OsErrorKind>,
    message: String,
}

/// Unix の errno。libc への追加依存を避けるため必要なものだけを定義する。
#[cfg(unix)]
mod code {
    pub const ENOENT: i64 = 2;
    pub const EACCES: i64 = 13;
    pub const EEXIST: i64 = 17;
    pub const EBUSY: i64 = 16;
    pub const ENOTDIR: i64 = 20;
    pub const EISDIR: i64 = 21;
    pub const EINVAL: i64 = 22;
    pub const ELOOP: i64 = 40;
    pub const ENOTEMPTY: i64 = 39;
}

/// Windows のエラーコード。windows-sys の追加 feature を要求しないよう定義する。
#[cfg(windows)]
mod code {
    pub const ERROR_FILE_NOT_FOUND: i64 = 2;
    pub const ERROR_PATH_NOT_FOUND: i64 = 3;
    pub const ERROR_ACCESS_DENIED: i64 = 5;
    pub const ERROR_NOT_READY: i64 = 21;
    pub const ERROR_SHARING_VIOLATION: i64 = 32;
    pub const ERROR_LOCK_VIOLATION: i64 = 33;
    pub const ERROR_DIR_NOT_EMPTY: i64 = 145;
    pub const ERROR_BUSY: i64 = 170;
}

impl OsError {
    /// エラー情報を構築する (crate 内)。
    ///
    /// 分類は `code` から推定する。推定できない場合は `None` (未分類) とし、
    /// 表示や将来の JSON では明示的な `unknown` として扱う。
    pub(crate) fn new(code: Option<i64>, message: impl Into<String>) -> Self {
        Self {
            kind: code.and_then(classify_code),
            code,
            message: message.into(),
        }
    }

    /// `std::io::Error` から構築する。
    pub(crate) fn from_io(source: &std::io::Error) -> Self {
        match source.raw_os_error() {
            Some(code) => Self::new(Some(i64::from(code)), source.to_string()),
            None => Self {
                code: None,
                kind: classify_io_kind(source.kind()),
                message: source.to_string(),
            },
        }
    }

    /// Windows のエラーコードから構築する。
    #[cfg(windows)]
    pub(crate) fn from_raw(code: u32) -> Self {
        Self::new(
            Some(i64::from(code)),
            std::io::Error::from_raw_os_error(code as i32).to_string(),
        )
    }

    /// OS 固有の数値エラーコード。取得できない場合は `None`。
    pub fn code(&self) -> Option<i64> {
        self.code
    }

    /// dskr 独自の分類。未分類の場合は `None`。
    pub fn kind(&self) -> Option<OsErrorKind> {
        self.kind
    }

    /// 分類コード。未分類は明示的な `unknown` に落とす。
    ///
    /// 数値コードや生文字列を分類の代用にしないためのアクセサ。
    pub fn kind_code(&self) -> &'static str {
        self.kind.map(OsErrorKind::code).unwrap_or("unknown")
    }

    /// OS の生メッセージ。OS の言語に依存するため、翻訳単位として扱わない。
    pub fn message(&self) -> &str {
        &self.message
    }
}

#[cfg(unix)]
fn classify_code(code: i64) -> Option<OsErrorKind> {
    match code {
        code::ENOENT => Some(OsErrorKind::NotFound),
        code::EACCES => Some(OsErrorKind::PermissionDenied),
        code::EEXIST => Some(OsErrorKind::AlreadyExists),
        code::ENOTEMPTY => Some(OsErrorKind::DirectoryNotEmpty),
        code::EBUSY => Some(OsErrorKind::Busy),
        code::ENOTDIR | code::EISDIR => Some(OsErrorKind::NotADirectory),
        code::EINVAL => Some(OsErrorKind::InvalidInput),
        code::ELOOP => Some(OsErrorKind::LinkLoop),
        _ => None,
    }
}

#[cfg(windows)]
fn classify_code(code: i64) -> Option<OsErrorKind> {
    match code {
        code::ERROR_FILE_NOT_FOUND | code::ERROR_PATH_NOT_FOUND => Some(OsErrorKind::NotFound),
        code::ERROR_ACCESS_DENIED => Some(OsErrorKind::PermissionDenied),
        code::ERROR_DIR_NOT_EMPTY => Some(OsErrorKind::DirectoryNotEmpty),
        code::ERROR_BUSY
        | code::ERROR_NOT_READY
        | code::ERROR_SHARING_VIOLATION
        | code::ERROR_LOCK_VIOLATION => Some(OsErrorKind::Busy),
        _ => None,
    }
}

/// 上記以外の環境向けのフォールバック (分類しない)。
#[cfg(not(any(unix, windows)))]
fn classify_code(_code: i64) -> Option<OsErrorKind> {
    None
}

/// `raw_os_error()` を持たないエラーの分類。
///
/// `std::io::ErrorKind` の値をそのまま外部契約にせず、dskr 独自の分類へ写像する。
/// 対応しない種別は未分類 (`None`) とし、表示では `unknown` として扱う。
fn classify_io_kind(kind: std::io::ErrorKind) -> Option<OsErrorKind> {
    match kind {
        std::io::ErrorKind::NotFound => Some(OsErrorKind::NotFound),
        std::io::ErrorKind::PermissionDenied => Some(OsErrorKind::PermissionDenied),
        std::io::ErrorKind::DirectoryNotEmpty => Some(OsErrorKind::DirectoryNotEmpty),
        std::io::ErrorKind::AlreadyExists => Some(OsErrorKind::AlreadyExists),
        std::io::ErrorKind::NotADirectory => Some(OsErrorKind::NotADirectory),
        std::io::ErrorKind::InvalidInput => Some(OsErrorKind::InvalidInput),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn classifies_unix_error_codes() {
        assert_eq!(classify_code(code::ENOENT), Some(OsErrorKind::NotFound));
        assert_eq!(
            classify_code(code::EACCES),
            Some(OsErrorKind::PermissionDenied)
        );
        assert_eq!(
            classify_code(code::ENOTEMPTY),
            Some(OsErrorKind::DirectoryNotEmpty)
        );
        // 未対応の errno は未分類 (unknown)。
        assert_eq!(classify_code(999_999), None);
    }

    #[test]
    fn classifies_io_error_kinds_to_stable_values() {
        let e = std::io::Error::from(std::io::ErrorKind::NotFound);
        let os = OsError::from_io(&e);
        assert_eq!(os.kind_code(), "not_found");

        // raw_os_error を持たない分類不能なエラーは unknown に落ちる。
        let injected = std::io::Error::other("injected");
        let os = OsError::from_io(&injected);
        assert_eq!(os.code(), None);
        assert_eq!(os.kind_code(), "unknown");
        assert!(!os.message().is_empty());
    }

    #[test]
    fn kind_codes_are_stable_snake_case() {
        let expected = [
            (OsErrorKind::NotFound, "not_found"),
            (OsErrorKind::PermissionDenied, "permission_denied"),
            (OsErrorKind::DirectoryNotEmpty, "directory_not_empty"),
            (OsErrorKind::AlreadyExists, "already_exists"),
            (OsErrorKind::NotADirectory, "not_a_directory"),
            (OsErrorKind::Busy, "busy"),
            (OsErrorKind::LinkLoop, "link_loop"),
            (OsErrorKind::InvalidInput, "invalid_input"),
        ];
        for (kind, code) in expected {
            assert_eq!(kind.code(), code);
        }
    }

    #[test]
    fn unclassified_code_is_reported_as_unknown() {
        let os = OsError::new(None, "not an os error");
        assert_eq!(os.code(), None);
        assert_eq!(os.kind(), None);
        assert_eq!(os.kind_code(), "unknown");
        assert_eq!(os.message(), "not an os error");
    }

    #[cfg(unix)]
    #[test]
    fn constructor_classifies_from_code() {
        let os = OsError::new(Some(code::EACCES), "permission denied");
        assert_eq!(os.kind(), Some(OsErrorKind::PermissionDenied));
        assert_eq!(os.kind_code(), "permission_denied");
    }
}
