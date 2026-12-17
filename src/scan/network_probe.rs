//! Windows のネットワークファイルシステム向け読み取り専用プローブ。
//!
//! 削除能力を有効化するための判定ではなく、`FileIdInfo` /
//! `FileRemoteProtocolInfo` などの取得可否と値を記録するための調査用 API。
//! ファイルの作成・削除・属性変更は行わない。

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FileIdInfo, FileRemoteProtocolInfo, GetFileInformationByHandle,
    GetFileInformationByHandleEx, GetVolumeInformationByHandleW, BY_HANDLE_FILE_INFORMATION,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO, FILE_READ_ATTRIBUTES, FILE_REMOTE_PROTOCOL_INFO,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

use crate::oserror::OsError;
use crate::scan::node::FileId;

/// `FILE_REMOTE_PROTOCOL_INFO.Protocol` の `WNNC_NET_*` 値。
/// SMB は `WNNC_NET_SMB` (0x00020000)。1 ではない。
const REMOTE_PROTOCOL_MSNET: u32 = 0x0001_0000;
const REMOTE_PROTOCOL_SMB: u32 = 0x0002_0000;
const REMOTE_PROTOCOL_DFS: u32 = 0x003B_0000;
const REMOTE_PROTOCOL_MS_NFS: u32 = 0x0042_0000;

/// 128 ビットのファイル識別子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileId128 {
    pub volume: u64,
    pub id: [u8; 16],
}

/// リモートプロトコル情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteProtocol {
    pub protocol: u32,
    pub major: u16,
    pub minor: u16,
    pub revision: u16,
    pub flags: u32,
    pub structure_version: u16,
    pub structure_size: u16,
    pub server_capabilities: Option<u32>,
    pub share_capabilities: Option<u32>,
    pub share_flags: Option<u32>,
}

impl RemoteProtocol {
    /// 既知のプロトコル名。未知の値は `other`。
    pub fn label(self) -> &'static str {
        match self.protocol {
            REMOTE_PROTOCOL_MSNET => "msnet",
            REMOTE_PROTOCOL_SMB => "smb",
            REMOTE_PROTOCOL_DFS => "dfs",
            REMOTE_PROTOCOL_MS_NFS => "nfs",
            _ => "other",
        }
    }
}

/// 1 パスの読み取り専用プローブ結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSystemProbe {
    pub is_directory: bool,
    pub is_reparse_point: bool,
    pub link_count: u32,
    /// `GetFileInformationByHandle` の 64 ビット情報。
    pub file_id_64: Option<FileId>,
    /// `GetFileInformationByHandleEx(FileIdInfo)` の 128 ビット情報。
    pub file_id_128: Option<FileId128>,
    /// `GetVolumeInformationByHandleW` のファイルシステム名。
    pub filesystem_name: Option<String>,
    /// `GetFileInformationByHandleEx(FileRemoteProtocolInfo)` の結果。
    /// ローカルパスでは取得できないことが多い。
    pub remote: Option<RemoteProtocol>,
    /// リモートプロトコル取得に失敗した場合の OS エラーコード。
    pub remote_error: Option<u32>,
}

struct ProbeHandle(HANDLE);

impl ProbeHandle {
    fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for ProbeHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// 指定パスを読み取り専用でプローブする。
///
/// 属性の読み取りだけを行い、削除・作成・書き込み・属性変更はしない。
/// ハンドルを開けない場合は OS エラーを返す。個別の情報取得に失敗した場合は
/// その項目を `None` にして返す。
pub fn probe_path(path: &Path) -> Result<FileSystemProbe, OsError> {
    let wide = to_wide(path);
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE || raw.is_null() {
        return Err(OsError::from_raw(last_error()));
    }
    let handle = ProbeHandle(raw);

    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(handle.raw(), &mut info) } == 0 {
        return Err(OsError::from_raw(last_error()));
    }

    let volume = info.dwVolumeSerialNumber as u64;
    let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
    let file_id_64 = if volume != 0 && index != 0 {
        Some(FileId::windows_index_64(volume, index))
    } else {
        None
    };

    let (remote, remote_error) = query_remote_protocol(handle.raw());
    Ok(FileSystemProbe {
        is_directory: info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
        is_reparse_point: info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0,
        link_count: info.nNumberOfLinks,
        file_id_64,
        file_id_128: query_file_id_128(handle.raw()),
        filesystem_name: query_filesystem_name(handle.raw()),
        remote,
        remote_error,
    })
}

fn query_file_id_128(handle: HANDLE) -> Option<FileId128> {
    let mut info: FILE_ID_INFO = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileIdInfo,
            &mut info as *mut _ as *mut c_void,
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if ok == 0 || info.VolumeSerialNumber == 0 || info.FileId.Identifier.iter().all(|b| *b == 0) {
        return None;
    }
    Some(FileId128 {
        volume: info.VolumeSerialNumber,
        id: info.FileId.Identifier,
    })
}

fn query_filesystem_name(handle: HANDLE) -> Option<String> {
    let mut volume_name = [0u16; 64];
    let mut serial = 0u32;
    let mut max_component = 0u32;
    let mut flags = 0u32;
    let mut fs_name = [0u16; 64];
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            handle,
            volume_name.as_mut_ptr(),
            volume_name.len() as u32,
            &mut serial,
            &mut max_component,
            &mut flags,
            fs_name.as_mut_ptr(),
            fs_name.len() as u32,
        )
    };
    if ok == 0 {
        return None;
    }
    let len = fs_name
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(fs_name.len());
    Some(String::from_utf16_lossy(&fs_name[..len]))
}

fn query_remote_protocol(handle: HANDLE) -> (Option<RemoteProtocol>, Option<u32>) {
    let mut info: FILE_REMOTE_PROTOCOL_INFO = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileRemoteProtocolInfo,
            &mut info as *mut _ as *mut c_void,
            std::mem::size_of::<FILE_REMOTE_PROTOCOL_INFO>() as u32,
        )
    };
    if ok == 0 {
        return (None, Some(last_error()));
    }

    let mut remote = RemoteProtocol {
        protocol: info.Protocol,
        major: info.ProtocolMajorVersion,
        minor: info.ProtocolMinorVersion,
        revision: info.ProtocolRevision,
        flags: info.Flags,
        structure_version: info.StructureVersion,
        structure_size: info.StructureSize,
        server_capabilities: None,
        share_capabilities: None,
        share_flags: None,
    };
    // ProtocolSpecific は Protocol に依存する union。SMB かつ
    // StructureVersion 2 以上で、構造体サイズが一致するときだけ読む。
    let smb2_valid = info.StructureVersion >= 2
        && info.StructureSize as usize >= std::mem::size_of::<FILE_REMOTE_PROTOCOL_INFO>();
    if info.Protocol == REMOTE_PROTOCOL_SMB && smb2_valid {
        let smb2 = unsafe { info.ProtocolSpecific.Smb2 };
        remote.server_capabilities = Some(smb2.Server.Capabilities);
        remote.share_capabilities = Some(smb2.Share.Capabilities);
        remote.share_flags = Some(smb2.Share.ShareFlags);
    }
    (Some(remote), None)
}

fn to_wide(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn last_error() -> u32 {
    unsafe { GetLastError() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_labels_cover_known_and_unknown_values() {
        let mut remote = RemoteProtocol {
            protocol: REMOTE_PROTOCOL_MSNET,
            major: 0,
            minor: 0,
            revision: 0,
            flags: 0,
            structure_version: 2,
            structure_size: std::mem::size_of::<FILE_REMOTE_PROTOCOL_INFO>() as u16,
            server_capabilities: None,
            share_capabilities: None,
            share_flags: None,
        };
        assert_eq!(remote.label(), "msnet");
        remote.protocol = REMOTE_PROTOCOL_SMB;
        assert_eq!(remote.label(), "smb");
        remote.protocol = REMOTE_PROTOCOL_DFS;
        assert_eq!(remote.label(), "dfs");
        remote.protocol = REMOTE_PROTOCOL_MS_NFS;
        assert_eq!(remote.label(), "nfs");
        remote.protocol = 99;
        assert_eq!(remote.label(), "other");
    }
}
