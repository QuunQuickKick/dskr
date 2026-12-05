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
