//! 再帰削除の OS 標準 API 挙動を確認する。
//!
//! Unix はシンボリックリンクを辿らないこと、Windows は reparse point の
//! リンクだけを削除してターゲットを残すことを確認する。

use dskr::recursive_delete::remove_tree;

#[cfg(unix)]
#[test]
fn keeps_symlink_target() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let victim = dir.path().join("victim");
    std::fs::create_dir(&victim).unwrap();
    let target = dir.path().join("target");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("keep.txt"), b"keep").unwrap();
    symlink(&target, victim.join("link")).unwrap();

    remove_tree(&victim).unwrap();

    assert!(!victim.exists());
    assert_eq!(std::fs::read(target.join("keep.txt")).unwrap(), b"keep");
}

#[cfg(unix)]
#[test]
fn reports_permission_failure_and_keeps_remaining_contents() {
    use std::os::unix::fs::PermissionsExt;

    // root はパーミッションを無視して削除できるため対象外。
    if unsafe { libc::geteuid() } == 0 {
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let victim = dir.path().join("victim");
    let blocked = victim.join("blocked");
    std::fs::create_dir_all(&blocked).unwrap();
    let keep = blocked.join("keep.txt");
    std::fs::write(&keep, b"keep").unwrap();
    std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o500)).unwrap();

    let result = remove_tree(&victim);

    // 後片付けのために権限を戻す。
    let _ = std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o700));
    assert!(
        result.is_err(),
        "書き込み不可のディレクトリを削除できてしまった"
    );
    assert!(keep.exists(), "削除に失敗したファイルが消えている");
}

#[cfg(windows)]
fn create_junction(target: &std::path::Path, link: &std::path::Path) {
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .status()
        .expect("mklink /J を起動できる");
    assert!(status.success(), "ジャンクションを作成できません");
}

#[cfg(windows)]
#[test]
fn keeps_junction_target() {
    let dir = tempfile::tempdir().unwrap();
    let victim = dir.path().join("victim");
    std::fs::create_dir(&victim).unwrap();
    let target = dir.path().join("target");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("keep.txt"), b"keep").unwrap();
    create_junction(&target, &victim.join("link"));

    remove_tree(&victim).unwrap();

    assert!(!victim.exists());
    assert_eq!(std::fs::read(target.join("keep.txt")).unwrap(), b"keep");
}

#[cfg(windows)]
#[test]
fn removes_read_only_file() {
    let dir = tempfile::tempdir().unwrap();
    let victim = dir.path().join("victim");
    std::fs::create_dir(&victim).unwrap();
    let file = victim.join("readonly.txt");
    std::fs::write(&file, b"x").unwrap();
    let mut permissions = std::fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&file, permissions).unwrap();

    remove_tree(&victim).unwrap();

    assert!(!victim.exists());
}

#[cfg(windows)]
#[test]
fn keeps_directory_symlink_target() {
    let dir = tempfile::tempdir().unwrap();
    let victim = dir.path().join("victim");
    std::fs::create_dir(&victim).unwrap();
    let target = dir.path().join("target");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("keep.txt"), b"keep").unwrap();
    if std::os::windows::fs::symlink_dir(&target, victim.join("link")).is_err() {
        // 開発者モード / 管理者権限がない環境では作成できないためスキップする。
        return;
    }

    remove_tree(&victim).unwrap();

    assert!(!victim.exists());
    assert_eq!(std::fs::read(target.join("keep.txt")).unwrap(), b"keep");
}
