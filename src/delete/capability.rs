//! 削除能力のモデル。
//!
//! 「API から識別情報を取得できるか」と「その識別情報を同一性の根拠として
//! 信頼できるか」を分離する。ネットワーク上の削除は、明示 opt-in 時の
//! `ServerEnforced` か、検証済みプロファイルに一致する場合だけ許可する。
//! 製品名やファイルシステム名ではなく、その共有で実際に使える検証条件で
//! 判定する。このモジュールは判定の材料だけを持ち、実際のプラットフォーム別
//! 削除は `crate::delete` 側で行う。

use std::path::Path;

use crate::scan::platform;

/// スキャン時と削除時で共有する FileId の取得源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentitySource {
    /// Unix の `(device, inode)`。
    UnixDevIno,
    /// Windows の `BY_HANDLE_FILE_INFORMATION` の 64 ビット file index。
    WindowsFileIndex64,
    /// Windows の `FILE_ID_INFO` の 128 ビット FileId。未使用。
    WindowsFileId128,
    /// 取得源を特定できない。
    Unknown,
}

impl IdentitySource {
    /// 現在のプラットフォームで既定の取得源。
    pub const fn current() -> Self {
        #[cfg(unix)]
        let source = Self::UnixDevIno;
        #[cfg(windows)]
        let source = Self::WindowsFileIndex64;
        #[cfg(not(any(unix, windows)))]
        let source = Self::Unknown;
        source
    }
}

/// 識別情報を同一性の根拠として信頼できるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityTrust {
    /// ローカルファイルシステムの既存の検証条件を満たす。
    LocalVerified,
    /// ネットワーク用の検証済みプロファイルに一致する。
    VerifiedProfile,
    /// ネットワーク上で、削除時の同一ハンドル検証とサーバー権限に委ねる。
    /// 読み取り専用属性が観測できない共有では、サーバーの ACL が強制する。
    ServerEnforced,
    /// 同一セッション内で同じ値が返っただけ。削除には使わない。
    SessionConsistentOnly,
    /// 信頼の根拠がない。
    Unverified,
}

impl IdentityTrust {
    /// この信頼状態で削除を許可してよいか。
    pub const fn allows_delete(self) -> bool {
        matches!(
            self,
            Self::LocalVerified | Self::VerifiedProfile | Self::ServerEnforced
        )
    }
}

/// 操作ごとの許可状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationPolicy {
    /// 許可しない。
    Denied,
    /// 読み取り専用の調査だけを許可する。
    ProbeOnly,
    /// 削除を許可する。
    Approved,
}

/// 能力を紐づける範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapabilityScope {
    /// ローカルのボリューム。
    LocalVolume,
    /// ネットワークの共有 / マウント。
    NetworkShare,
    /// 実体を特定できない。
    Unknown,
}

/// 削除能力の判定対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteOperation {
    /// 通常ファイルの削除。
    File,
    /// 空ディレクトリの削除。
    EmptyDir,
}

/// 対象環境の削除能力。
///
/// `identity_trust` が削除を許可しない場合、`file_delete` や
/// `empty_dir_delete` が `Approved` でも削除してはならない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeleteCapabilities {
    pub identity_source: IdentitySource,
    pub identity_trust: IdentityTrust,
    pub file_delete: OperationPolicy,
    pub empty_dir_delete: OperationPolicy,
    pub scope: CapabilityScope,
}

impl DeleteCapabilities {
    /// 既存のローカル削除。ローカル FS の検証条件を維持する。
    pub const fn local() -> Self {
        Self {
            identity_source: IdentitySource::current(),
            identity_trust: IdentityTrust::LocalVerified,
            file_delete: OperationPolicy::Approved,
            empty_dir_delete: OperationPolicy::Approved,
            scope: CapabilityScope::LocalVolume,
        }
    }

    /// 未検証のネットワーク共有。削除は拒否する。
    pub const fn network_unverified() -> Self {
        Self {
            identity_source: IdentitySource::Unknown,
            identity_trust: IdentityTrust::Unverified,
            file_delete: OperationPolicy::Denied,
            empty_dir_delete: OperationPolicy::Denied,
            scope: CapabilityScope::NetworkShare,
        }
    }

    /// サーバー権限に委ねるネットワーク共有。明示 opt-in 時だけ使う。
    ///
    /// 同一ハンドルでの FileId 検証と disposition は必須だが、読み取り専用
    /// 属性が観測できない場合はサーバーの ACL / パーミッションに従う。
    pub const fn network_server_enforced() -> Self {
        Self {
            identity_source: IdentitySource::WindowsFileIndex64,
            identity_trust: IdentityTrust::ServerEnforced,
            file_delete: OperationPolicy::Approved,
            empty_dir_delete: OperationPolicy::Approved,
            scope: CapabilityScope::NetworkShare,
        }
    }

    /// 識別方式も信頼根拠も特定できない環境。削除は拒否する。
    pub const fn unknown_unverified() -> Self {
        Self {
            identity_source: IdentitySource::Unknown,
            identity_trust: IdentityTrust::Unverified,
            file_delete: OperationPolicy::Denied,
            empty_dir_delete: OperationPolicy::Denied,
            scope: CapabilityScope::Unknown,
        }
    }

    /// 対象パスの現在の能力。ネットワーク削除は拒否する。
    ///
    /// Windows は UNC / ネットワークドライブを拒否する。Unix は削除時に
    /// ファイルシステムを再分類し、ローカルと確認できた場合だけ許可する。
    /// リンクはリンク自身が属する親ディレクトリのファイルシステムで判定する。
    #[cfg(windows)]
    pub fn for_target(path: &Path, link_like: bool) -> Self {
        Self::for_target_with_policy(path, link_like, false)
    }

    /// 対象パスの現在の能力。`allow_network` は Windows のネットワークパスに
    /// 対する明示 opt-in (`--allow-network-delete`)。
    ///
    /// Unix のネットワーク FS は `allow_network` に関係なく拒否する。
    #[cfg(windows)]
    pub fn for_target_with_policy(path: &Path, _link_like: bool, allow_network: bool) -> Self {
        if platform::is_network_path(path) {
            if allow_network {
                Self::network_server_enforced()
            } else {
                Self::network_unverified()
            }
        } else {
            Self::local()
        }
    }

    #[cfg(unix)]
    pub fn for_target(path: &Path, link_like: bool) -> Self {
        Self::for_target_with_policy(path, link_like, false)
    }

    #[cfg(unix)]
    pub fn for_target_with_policy(path: &Path, link_like: bool, _allow_network: bool) -> Self {
        let check = if link_like {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        match platform::classify_fs(check).class {
            platform::FsClass::Local => Self::local(),
            platform::FsClass::Network => Self::network_unverified(),
            platform::FsClass::Unknown => Self::unknown_unverified(),
        }
    }

    #[cfg(not(any(unix, windows)))]
    pub fn for_target(_path: &Path, _link_like: bool) -> Self {
        Self::unknown_unverified()
    }

    #[cfg(not(any(unix, windows)))]
    pub fn for_target_with_policy(_path: &Path, _link_like: bool, _allow_network: bool) -> Self {
        Self::unknown_unverified()
    }

    /// 指定した操作の許可状態。
    pub const fn policy(&self, operation: DeleteOperation) -> OperationPolicy {
        match operation {
            DeleteOperation::File => self.file_delete,
            DeleteOperation::EmptyDir => self.empty_dir_delete,
        }
    }

    /// 指定した操作を実行してよいか。
    ///
    /// 信頼根拠と操作ポリシーの両方を要求する。片方だけでは許可しない。
    pub const fn allows(&self, operation: DeleteOperation) -> bool {
        self.identity_trust.allows_delete()
            && matches!(self.policy(operation), OperationPolicy::Approved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_capabilities_allow_file_and_empty_dir() {
        let caps = DeleteCapabilities::local();
        assert_eq!(caps.scope, CapabilityScope::LocalVolume);
        assert_eq!(caps.identity_trust, IdentityTrust::LocalVerified);
        assert!(caps.allows(DeleteOperation::File));
        assert!(caps.allows(DeleteOperation::EmptyDir));
    }

    #[test]
    fn network_capabilities_have_no_trusted_identity_source() {
        let caps = DeleteCapabilities::network_unverified();
        assert_eq!(caps.identity_source, IdentitySource::Unknown);
        assert_eq!(caps.scope, CapabilityScope::NetworkShare);
        assert_eq!(caps.identity_trust, IdentityTrust::Unverified);
        assert!(!caps.allows(DeleteOperation::File));
        assert!(!caps.allows(DeleteOperation::EmptyDir));
    }

    #[test]
    fn network_capabilities_deny_even_if_operation_is_approved() {
        let caps = DeleteCapabilities {
            identity_source: IdentitySource::WindowsFileIndex64,
            identity_trust: IdentityTrust::Unverified,
            file_delete: OperationPolicy::Approved,
            empty_dir_delete: OperationPolicy::Approved,
            scope: CapabilityScope::NetworkShare,
        };
        assert!(!caps.allows(DeleteOperation::File));
        assert!(!caps.allows(DeleteOperation::EmptyDir));
    }

    #[test]
    fn operation_policies_are_independent() {
        let caps = DeleteCapabilities {
            identity_source: IdentitySource::WindowsFileIndex64,
            identity_trust: IdentityTrust::VerifiedProfile,
            file_delete: OperationPolicy::Approved,
            empty_dir_delete: OperationPolicy::Denied,
            scope: CapabilityScope::NetworkShare,
        };
        assert!(caps.allows(DeleteOperation::File));
        assert!(!caps.allows(DeleteOperation::EmptyDir));
        assert_eq!(
            caps.policy(DeleteOperation::EmptyDir),
            OperationPolicy::Denied
        );
    }

    #[test]
    fn only_verified_trust_allows_delete() {
        assert!(IdentityTrust::LocalVerified.allows_delete());
        assert!(IdentityTrust::VerifiedProfile.allows_delete());
        assert!(IdentityTrust::ServerEnforced.allows_delete());
        assert!(!IdentityTrust::SessionConsistentOnly.allows_delete());
        assert!(!IdentityTrust::Unverified.allows_delete());
    }

    #[test]
    fn server_enforced_network_capability_allows_delete() {
        let caps = DeleteCapabilities::network_server_enforced();
        assert_eq!(caps.scope, CapabilityScope::NetworkShare);
        assert_eq!(caps.identity_trust, IdentityTrust::ServerEnforced);
        assert_eq!(caps.identity_source, IdentitySource::WindowsFileIndex64);
        assert!(caps.allows(DeleteOperation::File));
        assert!(caps.allows(DeleteOperation::EmptyDir));
    }

    #[test]
    fn unknown_capabilities_deny_delete() {
        let caps = DeleteCapabilities::unknown_unverified();
        assert_eq!(caps.scope, CapabilityScope::Unknown);
        assert_eq!(caps.identity_source, IdentitySource::Unknown);
        assert!(!caps.allows(DeleteOperation::File));
        assert!(!caps.allows(DeleteOperation::EmptyDir));
    }

    #[cfg(windows)]
    #[test]
    fn local_target_capability_is_approved() {
        let dir = tempfile::tempdir().unwrap();
        let caps = DeleteCapabilities::for_target(dir.path(), false);
        assert!(caps.allows(DeleteOperation::File));
        assert!(caps.allows(DeleteOperation::EmptyDir));
    }

    #[cfg(windows)]
    #[test]
    fn network_target_capability_is_unverified() {
        let caps = DeleteCapabilities::for_target(Path::new(r"\\server\share"), false);
        assert_eq!(caps.scope, CapabilityScope::NetworkShare);
        assert!(!caps.allows(DeleteOperation::File));
        assert!(!caps.allows(DeleteOperation::EmptyDir));
    }

    #[cfg(windows)]
    #[test]
    fn network_opt_in_uses_server_enforced_capability() {
        let caps =
            DeleteCapabilities::for_target_with_policy(Path::new(r"\\server\share"), false, true);
        assert_eq!(caps.scope, CapabilityScope::NetworkShare);
        assert_eq!(caps.identity_trust, IdentityTrust::ServerEnforced);
        assert!(caps.allows(DeleteOperation::File));
        assert!(caps.allows(DeleteOperation::EmptyDir));
    }

    #[cfg(unix)]
    #[test]
    fn local_target_capability_matches_platform_classification() {
        let dir = tempfile::tempdir().unwrap();
        let caps = DeleteCapabilities::for_target(dir.path(), false);
        let local = platform::classify_fs(dir.path()).class == platform::FsClass::Local;
        assert_eq!(caps.allows(DeleteOperation::File), local);
    }
}
