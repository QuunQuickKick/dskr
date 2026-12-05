//! 再帰削除の事前判定。
//!
//! 実際の削除は Phase 2 で `std::fs::remove_dir_all` に委ねる。ここでは
//! ハード拒否する条件と、確認画面に表示するリスクを決める。FileId の
//! 照合は行わない。OS の権限と再帰削除の挙動をそのまま使う。

use std::fs;
use std::path::{Path, PathBuf};

use crate::delete::DeleteReason;
use crate::scan::node::NodeKind;
use crate::scan::{ScanOutcome, Tree};

/// root / 管理者権限で実行しているか。判定できない場合を区別する。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ElevationStatus {
    /// root / 管理者権限ではない。
    #[default]
    NotElevated,
    /// root / 管理者権限。
    Elevated,
    /// 権限を判定できない。
    Unknown,
}

/// 再帰削除を開始してよいか、警告付きで許可するかを決めるための入力。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecursiveDeleteOptions {
    /// フィルタ付きの走査か。表示件数と実際の削除対象がずれる。
    pub filtered_scan: bool,
    /// root / 管理者権限の判定結果。
    pub elevation: ElevationStatus,
}

/// ハード拒否の理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecursiveDeleteBlock {
    /// root / 管理者権限。
    ElevatedUser,
    /// 既存の保護パス。
    ProtectedPath { path: PathBuf },
    /// ホームディレクトリ本体。
    ProtectedHomeRoot { path: PathBuf },
    /// 保護パスか確認できない。
    ProtectionUnavailable,
    /// 削除ルート自身が symlink。
    SymlinkTarget,
    /// 削除ルート自身が reparse point。
    ReparseTarget,
    /// 削除ルート自身がマウントポイント。
    MountPointTarget,
    /// 走査ルート自身。
    ScanRoot,
    /// リンク経由で到達した。
    ThroughLink,
    /// ディレクトリではない。
    NotDirectory,
    /// 対象が存在しない。
    NotFound,
    /// 対象の状態を確認できない。
    MetadataUnavailable,
}

/// 確認画面に表示するリスク。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecursiveDeleteRisk {
    /// ネットワーク / Unknown、または識別情報を取得できない。
    NetworkOrUnknown,
    /// フィルタ付きの走査。
    FilteredScan,
    /// 不完全な走査。
    IncompleteScan,
    /// Unix のマウント越境（C）。
    UnixMountCross,
    /// Windows の reparse point（B）。
    WindowsReparse,
    /// 部分削除の可能性。
    PartialDeletion,
    /// 確認から実行までの置換競合。
    TargetReplacement,
    /// 中止できない。
    NoCancel,
    /// 管理者権限かを判定できない。
    ElevationUnknown,
}

/// 確認画面に渡す再帰削除の情報。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecursiveDeleteInfo {
    pub risks: Vec<RecursiveDeleteRisk>,
}

/// 事前判定の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecursiveDeleteAssessment {
    pub block: Option<RecursiveDeleteBlock>,
    pub risks: Vec<RecursiveDeleteRisk>,
}

impl RecursiveDeleteAssessment {
    fn blocked(block: RecursiveDeleteBlock) -> Self {
        Self {
            block: Some(block),
            risks: Vec::new(),
        }
    }
}

/// 再帰削除の対象を判定する。
#[allow(clippy::too_many_arguments)]
pub fn assess(
    path: &Path,
    node: u32,
    tree: &Tree,
    outcome: &ScanOutcome,
    options: RecursiveDeleteOptions,
    network_profile: bool,
    through_link: bool,
) -> RecursiveDeleteAssessment {
    if through_link {
        return RecursiveDeleteAssessment::blocked(RecursiveDeleteBlock::ThroughLink);
    }
    if node == tree.root {
        return RecursiveDeleteAssessment::blocked(RecursiveDeleteBlock::ScanRoot);
    }

    let md = match fs::symlink_metadata(path) {
        Ok(md) => md,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return RecursiveDeleteAssessment::blocked(RecursiveDeleteBlock::NotFound);
        }
        Err(_) => {
            return RecursiveDeleteAssessment::blocked(RecursiveDeleteBlock::MetadataUnavailable);
        }
    };

    if md.file_type().is_symlink() {
        return RecursiveDeleteAssessment::blocked(RecursiveDeleteBlock::SymlinkTarget);
    }
    if crate::scan::platform::is_reparse_point(&md) {
        return RecursiveDeleteAssessment::blocked(RecursiveDeleteBlock::ReparseTarget);
    }
    if !md.is_dir() {
        return RecursiveDeleteAssessment::blocked(RecursiveDeleteBlock::NotDirectory);
    }
    if options.elevation == ElevationStatus::Elevated {
        return RecursiveDeleteAssessment::blocked(RecursiveDeleteBlock::ElevatedUser);
    }

    if let Err(reason) = crate::protected::check_protected_path(path, false) {
        let block = match reason {
            DeleteReason::ProtectedPath { path, .. } => {
                RecursiveDeleteBlock::ProtectedPath { path }
            }
            DeleteReason::ProtectedHomeRoot { path } => {
                RecursiveDeleteBlock::ProtectedHomeRoot { path }
            }
            _ => RecursiveDeleteBlock::ProtectionUnavailable,
        };
        return RecursiveDeleteAssessment::blocked(block);
    }

    if is_mount_point(path) {
        return RecursiveDeleteAssessment::blocked(RecursiveDeleteBlock::MountPointTarget);
    }

    let mut risks = Vec::new();
    if options.elevation == ElevationStatus::Unknown {
        risks.push(RecursiveDeleteRisk::ElevationUnknown);
    }
    if network_profile || subtree_has_unknown_id(tree, node) {
        risks.push(RecursiveDeleteRisk::NetworkOrUnknown);
    }
    if options.filtered_scan {
        risks.push(RecursiveDeleteRisk::FilteredScan);
    }
    if outcome.error_count > 0
        || outcome.truncated
        || outcome.cancelled
        || subtree_is_incomplete(tree, node)
    {
        risks.push(RecursiveDeleteRisk::IncompleteScan);
    }
    #[cfg(unix)]
    risks.push(RecursiveDeleteRisk::UnixMountCross);
    #[cfg(windows)]
    risks.push(RecursiveDeleteRisk::WindowsReparse);
    risks.push(RecursiveDeleteRisk::PartialDeletion);
    risks.push(RecursiveDeleteRisk::TargetReplacement);
    risks.push(RecursiveDeleteRisk::NoCancel);

    RecursiveDeleteAssessment { block: None, risks }
}

fn subtree_indices(tree: &Tree, root: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(i) = stack.pop() {
        out.push(i);
        for &child in &tree.node(i).children {
            stack.push(child);
        }
    }
    out
}

fn subtree_has_unknown_id(tree: &Tree, root: u32) -> bool {
    subtree_indices(tree, root)
        .into_iter()
        .any(|i| !tree.id(i).is_known())
}

fn subtree_is_incomplete(tree: &Tree, root: u32) -> bool {
    subtree_indices(tree, root).into_iter().any(|i| {
        let node = tree.node(i);
        node.truncated || node.err_count > 0 || node.kind == NodeKind::Blocked
    })
}

/// OS 標準 API でディレクトリを再帰削除する。
///
/// 事前判定は [`assess`] が行う。ここでは部分削除の件数や状態を判定せず、
/// OS の戻り値をそのまま返す。成功・失敗のどちらでも呼び出し側が再スキャンする。
pub fn remove_tree(path: &Path) -> std::io::Result<()> {
    fs::remove_dir_all(path)
}

/// 実効 UID / 管理者権限を判定する。
#[cfg(unix)]
pub fn elevation_status() -> ElevationStatus {
    // SAFETY: geteuid は引数を持たず、失敗しない。
    if unsafe { libc::geteuid() == 0 } {
        ElevationStatus::Elevated
    } else {
        ElevationStatus::NotElevated
    }
}

#[cfg(windows)]
pub fn elevation_status() -> ElevationStatus {
    use std::ptr;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: handles returned by OpenProcessToken are closed below. The
    // information buffer is sized for TOKEN_ELEVATION.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return ElevationStatus::Unknown;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut returned = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );
        let _ = CloseHandle(token);
        if ok == 0 {
            return ElevationStatus::Unknown;
        }
        if elevation.TokenIsElevated != 0 {
            ElevationStatus::Elevated
        } else {
            ElevationStatus::NotElevated
        }
    }
}

#[cfg(not(any(unix, windows)))]
pub fn elevation_status() -> ElevationStatus {
    ElevationStatus::Unknown
}

/// root / 管理者権限で実行しているか。
pub fn is_elevated() -> bool {
    elevation_status() == ElevationStatus::Elevated
}

/// Linux の mount ID。取得できない場合は `None`。
#[cfg(target_os = "linux")]
fn mount_id(path: &Path) -> Option<u64> {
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

/// 削除ルート自身がマウントポイントか。Unix のベストエフォート判定。
///
/// Linux では `statx` の mount ID を優先する。bind mount も検出できるが、
/// カーネルやファイルシステムが mount ID を返さない場合は `st_dev` に
/// フォールバックし、検出できない場合がある。
#[cfg(unix)]
fn is_mount_point(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    #[cfg(target_os = "linux")]
    if let (Some(id), Some(parent_id)) = (mount_id(path), mount_id(parent)) {
        return id != parent_id;
    }
    use std::os::unix::fs::MetadataExt;
    let Ok(md) = fs::metadata(path) else {
        return false;
    };
    let Ok(parent_md) = fs::metadata(parent) else {
        return false;
    };
    md.dev() != parent_md.dev()
}

#[cfg(not(unix))]
fn is_mount_point(_path: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::node::Node;
    use std::time::Duration;

    fn outcome_with_dir(path: &Path) -> ScanOutcome {
        let mut tree = Tree::with_root(path.as_os_str().to_owned(), 0);
        tree.push_child_capped(0, Node::dir("victim".into(), 0, 1, 0), 100)
            .unwrap();
        let md = fs::symlink_metadata(path).unwrap();
        tree.set_id(
            0,
            crate::scan::platform::file_id(&md, path, false).unwrap(),
            false,
        );
        tree.aggregate();
        ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 1,
            dirs: 1,
            error_count: 0,
            bytes_alloc: 0,
            bytes_logical: 0,
            elapsed: Duration::from_millis(1),
            root: path.to_path_buf(),
        }
    }

    #[test]
    fn remove_tree_deletes_nested_contents() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        let nested = victim.join("nested");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("file.txt"), b"x").unwrap();

        remove_tree(&victim).unwrap();

        assert!(!victim.exists());
        assert!(dir.path().exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn normal_directory_is_not_a_mount_point() {
        let dir = tempfile::tempdir().unwrap();
        let child = dir.path().join("child");
        fs::create_dir(&child).unwrap();
        if let (Some(root_id), Some(child_id)) = (mount_id(dir.path()), mount_id(&child)) {
            assert_eq!(root_id, child_id);
        }
        assert!(!is_mount_point(&child));
    }

    #[cfg(unix)]
    #[test]
    fn protected_path_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = outcome_with_dir(dir.path());
        let tree = &outcome.tree;
        let victim = tree.node(tree.root).children[0];
        let assessment = assess(
            std::path::Path::new("/usr"),
            victim,
            tree,
            &outcome,
            RecursiveDeleteOptions::default(),
            false,
            false,
        );
        assert!(matches!(
            assessment.block,
            Some(RecursiveDeleteBlock::ProtectedPath { .. })
        ));
    }

    #[test]
    fn elevated_user_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("victim")).unwrap();
        let outcome = outcome_with_dir(dir.path());
        let tree = &outcome.tree;
        let victim = tree.node(tree.root).children[0];
        let options = RecursiveDeleteOptions {
            elevation: ElevationStatus::Elevated,
            ..RecursiveDeleteOptions::default()
        };
        let assessment = assess(
            &dir.path().join("victim"),
            victim,
            tree,
            &outcome,
            options,
            false,
            false,
        );
        assert_eq!(assessment.block, Some(RecursiveDeleteBlock::ElevatedUser));
    }

    #[test]
    fn unknown_elevation_adds_risk() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("victim")).unwrap();
        let outcome = outcome_with_dir(dir.path());
        let tree = &outcome.tree;
        let victim = tree.node(tree.root).children[0];
        let options = RecursiveDeleteOptions {
            elevation: ElevationStatus::Unknown,
            ..RecursiveDeleteOptions::default()
        };
        let assessment = assess(
            &dir.path().join("victim"),
            victim,
            tree,
            &outcome,
            options,
            false,
            false,
        );
        assert_eq!(assessment.block, None);
        assert!(assessment
            .risks
            .contains(&RecursiveDeleteRisk::ElevationUnknown));
    }

    #[test]
    fn scan_root_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = outcome_with_dir(dir.path());
        let tree = &outcome.tree;
        let assessment = assess(
            dir.path(),
            tree.root,
            tree,
            &outcome,
            RecursiveDeleteOptions::default(),
            false,
            false,
        );
        assert_eq!(assessment.block, Some(RecursiveDeleteBlock::ScanRoot));
    }

    #[test]
    fn symlink_target_is_refused() {
        #[cfg(unix)]
        {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target");
            fs::create_dir(&target).unwrap();
            let link = dir.path().join("link");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            let outcome = outcome_with_dir(dir.path());
            let tree = &outcome.tree;
            let victim = tree.node(tree.root).children[0];
            let assessment = assess(
                &link,
                victim,
                tree,
                &outcome,
                RecursiveDeleteOptions::default(),
                false,
                false,
            );
            assert_eq!(assessment.block, Some(RecursiveDeleteBlock::SymlinkTarget));
        }
    }

    #[test]
    fn unknown_id_adds_network_risk() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("victim")).unwrap();
        let outcome = outcome_with_dir(dir.path());
        let tree = &outcome.tree;
        let victim = tree.node(tree.root).children[0];
        let assessment = assess(
            &dir.path().join("victim"),
            victim,
            tree,
            &outcome,
            RecursiveDeleteOptions::default(),
            false,
            false,
        );
        assert_eq!(assessment.block, None);
        assert!(assessment
            .risks
            .contains(&RecursiveDeleteRisk::NetworkOrUnknown));
    }

    #[test]
    fn file_id_is_not_required_for_recursive_delete() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("victim")).unwrap();
        let outcome = outcome_with_dir(dir.path());
        let tree = &outcome.tree;
        let victim = tree.node(tree.root).children[0];
        let assessment = assess(
            &dir.path().join("victim"),
            victim,
            tree,
            &outcome,
            RecursiveDeleteOptions::default(),
            false,
            false,
        );
        assert_eq!(assessment.block, None);
    }
}
