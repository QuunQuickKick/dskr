//! Windows ネットワークプローブの手動 / CI 補助テスト。
//!
//! `DSKR_PROBE_PATH` が設定されたときだけ実行する。パスや FileId の実値は
//! 出力せず、取得可否とプロトコル情報だけを表示する。削除は行わない。

#![cfg(windows)]

use std::path::{Path, PathBuf};

use dskr::scan::network_probe::probe_path;
use dskr::scan::platform;

fn probe_target() -> Option<PathBuf> {
    std::env::var_os("DSKR_PROBE_PATH").map(PathBuf::from)
}

fn is_unc(path: &Path) -> bool {
    path.as_os_str().to_string_lossy().starts_with(r"\\")
}

fn is_loopback_unc(path: &Path) -> bool {
    let text = path.as_os_str().to_string_lossy().to_ascii_lowercase();
    text.starts_with(r"\\localhost\")
        || text.starts_with(r"\\127.0.0.1\")
        || text.starts_with(r"\\[::1]\")
}

#[test]
fn probe_path_is_read_only_and_stable() {
    let Some(path) = probe_target() else {
        return;
    };
    let first = probe_path(&path).expect("probe first");
    let second = probe_path(&path).expect("probe second");

    assert_eq!(
        first.file_id_64, second.file_id_64,
        "64-bit FileId is unstable"
    );
    assert_eq!(
        first.file_id_128, second.file_id_128,
        "128-bit FileId is unstable"
    );

    let md = std::fs::symlink_metadata(&path).expect("metadata");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let scan_id = platform::file_id(&md, &path, link_like);
    assert_eq!(first.file_id_64, scan_id, "probe and scan FileId differ");

    let id128_low_le_matches = match (first.file_id_64, first.file_id_128) {
        (Some(id64), Some(id128)) => {
            let mut low = [0u8; 8];
            low.copy_from_slice(&id128.id[..8]);
            u64::from_le_bytes(low) == id64.index
        }
        _ => false,
    };
    let id128_volume_matches = match (first.file_id_64, first.file_id_128) {
        (Some(id64), Some(id128)) => id64.volume == id128.volume,
        _ => false,
    };
    let remote = first.remote;
    println!(
        "probe: dir={} link={} links={} id64={} id128={} id128_low_le_matches_64={} id128_volume_matches={} fs={:?} remote={:?} server_caps={:?} share_caps={:?} share_flags={:?} remote_error={:?}",
        first.is_directory,
        first.is_reparse_point,
        first.link_count,
        first.file_id_64.is_some(),
        first.file_id_128.is_some(),
        id128_low_le_matches,
        id128_volume_matches,
        first.filesystem_name.as_deref(),
        remote.map(|r| {
            (
                r.label(),
                r.protocol,
                r.major,
                r.minor,
                r.revision,
                r.flags,
                r.structure_version,
                r.structure_size,
            )
        }),
        remote.and_then(|r| r.server_capabilities),
        remote.and_then(|r| r.share_capabilities),
        remote.and_then(|r| r.share_flags),
        first.remote_error,
    );
}

#[test]
fn unc_probe_reports_remote_protocol() {
    let Some(path) = probe_target() else {
        return;
    };
    if !is_unc(&path) {
        return;
    }
    if is_loopback_unc(&path) {
        println!("remote probe skipped: loopback UNC is not reliable for FileRemoteProtocolInfo");
        return;
    }
    // リモート SMB では最初の FileRemoteProtocolInfo が一時的に失敗する
    // ことがあるため、短い間隔で数回試す。
    let mut last_remote = None;
    for attempt in 0..3 {
        let probe = probe_path(&path).expect("probe UNC path");
        if probe.remote.is_some() {
            return;
        }
        last_remote = Some(probe.remote);
        if attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    panic!("FileRemoteProtocolInfo is unavailable after retries: {last_remote:?}");
}
