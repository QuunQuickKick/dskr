//! 削除能力のモデル。
//!
//! 「API から識別情報を取得できるか」と「その識別情報を同一性の根拠として
//! 信頼できるか」を分離する。ネットワーク上の削除は検証済みプロファイルが
//! ない限り許可しない。このモジュールは判定の材料だけを持ち、実際の
//! プラットフォーム別削除は `crate::delete` 側で行う。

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
    /// 同一セッション内で同じ値が返っただけ。削除には使わない。
    SessionConsistentOnly,
    /// 信頼の根拠がない。
    Unverified,
}

impl IdentityTrust {
    /// この信頼状態で削除を許可してよいか。
    pub const fn allows_delete(self) -> bool {
        matches!(self, Self::LocalVerified | Self::VerifiedProfile)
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
        assert!(!IdentityTrust::SessionConsistentOnly.allows_delete());
        assert!(!IdentityTrust::Unverified.allows_delete());
    }
}
