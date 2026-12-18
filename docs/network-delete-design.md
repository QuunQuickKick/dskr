# ネットワーク削除の脅威モデルと保証条件（Phase 0）

- 文書種別: 設計メモ（Phase 0 成果物）
- 対象: 通常ファイル削除 / 空ディレクトリ削除
- ステータス: Phase 0〜2、G、H、I 完了（ネットワーク削除は明示 opt-in で有効）
- 更新日: 2026-12-14

## 1. 目的と範囲

ネットワークファイルシステム上でも、削除対象の同一性と削除操作の安全性を
確認できる環境に限り、通常ファイルおよび空ディレクトリの削除を可能にする。
本稿は、その判断基準を実装前に固定するための Phase 0 成果物である。

今回の実装サイクル（Phase 0〜2）では、ネットワーク削除を有効化しない。

- 対象: 脅威モデル、能力・信頼モデル、Windows ローカルの空ディレクトリ削除
- 対象外: SMB / NFS / CIFS / NAS 上の削除、ネットワーク削除用 opt-in、
  ネットワーク向け UI の有効化

## 2. 保護する資産と安全目標

保護する資産は、利用者のファイルとディレクトリである。安全目標は次のとおり。

1. スキャン時に意図した対象と異なるオブジェクトを削除しない。
2. 保護パス、マウントポイント、リンク先を意図せず削除しない。
3. 削除要求の受理を削除完了と混同しない。
4. 検証できない場合は削除しない（fail-closed）。
5. 検証失敗時に別の削除方式へフォールバックしない。

## 3. 脅威

| 脅威 | 内容 | 主な対策 |
|---|---|---|
| 対象置換 | スキャン後に同名の別ファイルへ置換される | 削除直前に同一ハンドル / 同一取得源で FileId を再照合 |
| 親ディレクトリ差し替え | 対象の親が別ディレクトリへ置換される | 親の識別情報を照合。完全に防げない場合は残余リスクとして扱う |
| FileId の衝突・再利用 | サーバーが同じ識別情報を別対象に再利用する | 信頼根拠のない環境では削除しない |
| 再接続・接続先変更 | セッション変化で識別情報の意味が変わる | スコープ / セッションを紐づけ、削除時に再確認 |
| リンク / 再解析ポイント | リンク先を誤って削除する | `FILE_FLAG_OPEN_REPARSE_POINT`、種別・属性の再確認 |
| 非空ディレクトリ | 意図せず子要素を削除する | 非再帰 API のみ。非空は OS の拒否を使う |
| 結果不明 | 要求後の切断・応答消失を成功扱いする | `Unknown` として成功にしない |
| フォールバック | 検証失敗後にパスベース削除へ切り替える | フォールバックを実装しない |
| 確認の代替 | 確認ダイアログを安全性の証明にする | 条件を満たさなければ確認後も拒否 |

## 4. 能力・識別方式・信頼

次の 3 つを分離する。

- **利用可能性**: API が識別情報を返すか。
- **識別方式**: 何を同一性の根拠にしたか（dev/inode、64-bit index、128-bit FileId）。
- **信頼根拠**: その識別情報を削除判断に使ってよい根拠があるか。

実行時プローブの成功は「利用可能性」であり、信頼の証明ではない。
`VerifiedProfile` は検証記録に基づく明示的な管理とし、プローブ成功で自動的に
昇格させない。

ローカル削除は既存の検証条件を維持し、ネットワーク用の
`VerifiedProfile` を要求しない。ネットワーク削除だけが追加の信頼条件を要する。

## 5. OS ごとの保証

| 環境 | 削除の結び付き | 保証 |
|---|---|---|
| Windows ローカル NTFS / ReFS / exFAT / FAT32 | 同一ハンドルで検証し disposition | 強い。ローカル ReFS は 128-bit FileId 必須、exFAT / FAT32 は取得源付き 64-bit |
| Windows ローカルその他の FS | 既存の非再帰 rmdir | 既存挙動を維持。ハンドル削除の失敗後に切り替えない |
| Windows SMB | 同一ハンドルで検証し disposition | サーバー能力と検証プロファイルに依存。別レビュー |
| Unix ローカル | パスで再確認して unlink / rmdir | 名前ベースの競合が残る。既存挙動 |
| Unix ネットワーク | 同上 | 初期対象外 |

Windows のハンドルベース削除でも、サーバーが返す FileId の一意性・再利用の
不在や、再接続をまたいだ安定性は自動的に保証されない。

## 6. 削除結果の状態

| 状態 | 意味 |
|---|---|
| `Refused` | 削除要求前の検証で拒否 |
| `RequestRejected` | 削除 API が要求を拒否 |
| `RequestAccepted` | 削除 API が要求を受理 (内部状態) |
| `PendingDelete` | 要求後に同じ FileId が残る / 共有違反等で完了を確認できない |
| `ConfirmedDeleted` | 対象の削除を十分な根拠で確認 |
| `Unknown` | 要求後に結果を確定できない |

現行コードでは `DeleteState` の `Refused` / `Failed` / `PendingDelete` /
`Unknown` に対応させる。`DeleteStatusDetail::SameFileId` と
`DeleteStatusDetail::PendingDelete` は `PendingDelete` に、
`KindChanged` / `ReplacedFileId` / `FileIdUnavailable` は `Unknown` に
マップする。`RequestAccepted` は公開状態には出さず、成功表示は
`ConfirmedDeleted` のときだけ行う。

Windows の状態確認は、`FILE_READ_ATTRIBUTES` を要求する新規ハンドルで行う。
`ERROR_FILE_NOT_FOUND` だけを削除完了とし、`ERROR_PATH_NOT_FOUND` は親の
差し替え・移動を含むため成功としない。アクセス拒否・共有違反・ロック違反は
`PendingDelete` として扱う。

## 7. Phase 0〜2 の実装判断

- Windows の通常ファイル削除は、既存の同一ハンドル検証を維持する。
- Windows のハンドルベース削除と、パスベースのディレクトリ削除は、削除後に
  新規ハンドルで対象の不在を確認する。特殊ファイルのパスベース削除は今回の
  対象外とする。
- Windows の空ディレクトリ削除は、ローカル NTFS / ReFS では同一ハンドルで
  検証して disposition を設定する。
- それ以外のローカル FS は、走査時の FileId とハンドルの対応をまだ
  検証していないため、従来の非再帰 rmdir を能力選択として維持する。
  ハンドル削除の失敗後にこの経路へ切り替えるフォールバックは行わない。
  Windows では非再帰 rmdir の成功後も新規ハンドルで状態を確認する。
  exFAT / FAT32 の VHDX 検証では FileId が取得でき、親 ID 付き空ディレクトリ
  削除は成功し、通常ファイル削除は拒否された。ローカル ReFS は 128-bit
  FileId を必須として通常ファイル・空ディレクトリ・リンク削除に対応した
  (§15)。リモート SMB ReFS 共有では通常ファイル / 空ディレクトリ削除が
  `UnsupportedFs` で拒否され、偽成功はなかった。FS 名を取得できない
  ネットワークパスも `CapabilityUnavailable` で拒否し、path-based 削除へは
  フォールバックしない。
- `check_target` / `remove_target` は `DeleteCapabilities` を参照し、
  ネットワーク / 未知の環境を拒否する。Unix は削除時に `classify_fs` で
  再分類し、リンクは親ディレクトリのファイルシステムで判定する。
- 削除時は、走査時に記録した親ディレクトリの FileId と照合する。Windows は
  親をハンドルで開き、ディレクトリで再解析ポイントでないことを確認する。
  Unix は `symlink_metadata` によるベストエフォート判定とする。
- 親の照合と対象の再オープンの間の置換競合は残る。相対オープンによる束縛は
  別レビューで扱う。
- Windows では、UNC / ネットワークドライブをパス解決前に拒否し、
  ハンドルベース削除の入口でも防御的に拒否する。
- パス文字列とドライブ種別によるネットワーク判定は、フォルダにマウント
  されたネットワークボリュームなどを検出できない可能性がある。Phase 3 で
  `FileRemoteProtocolInfo` などのハンドルベースの判定を検討する。
- ネットワーク削除の有効化は Phase I で `--allow-network-delete` と
  `ServerEnforced` として実装した。`VerifiedProfile` の運用は別レビューで扱う。

## 8. 別レビューに必要な未解決事項

- `VerifiedProfile` の認定・適用・失効の運用主体。
- プロファイルと現在の共有を照合する観測可能なキー。
- 親ディレクトリの相対オープンによる束縛と、親照合後の残余競合の扱い。
- `ConfirmedDeleted` の十分条件と、SMB のキャッシュを避ける確認方法。
- スキャン中の再接続を検出する方法と、検出できない場合の扱い。
- パスベースのネットワーク判定で検出できないマウント形態と、その補完方法。
- Unix ネットワーク削除を許容するか（名前ベース競合の受容判断）。

## 9. 関連コード

- `src/delete.rs`: 削除検証、Windows ハンドル削除、拒否理由。
- `src/delete/capability.rs`: 能力・信頼モデル。
- `src/scan/engine.rs`: ID 収集と能力の適用。
- `src/scan/platform.rs`: ネットワークパス判定、ファイルシステム名取得。
- `src/recursive_delete.rs`: 再帰削除。今回変更しない。

## 10. Phase 0〜2 の完了状態

- 完了: 能力・信頼モデル、削除入口の能力ゲート、`PendingDelete` 状態、
  Windows の新規ハンドルによる削除確認、親ディレクトリ FileId の照合、
  exFAT / FAT32 の VHDX 検証、検証記録。
- 当時ネットワーク削除は無効だった。Phase I で `--allow-network-delete` による
  明示 opt-in を追加した。
- 未完了: exFAT / FAT32 などの TUI 通常削除、SMB / NFS、親ディレクトリの相対
  オープンによる束縛、`VerifiedProfile` の運用。ローカル ReFS は §15 で対応した。
- 次: Phase 3 以降は別レビュー。読み取り専用プローブ、能力スコープ、
  SMB 通常ファイル削除の順で進める。

## 11. Phase 3 読み取り専用プローブ（調査）

- `src/scan/network_probe.rs`（Windows のみ）を追加した。`FILE_READ_ATTRIBUTES`
  と `FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT` で開き、
  以下を読むだけである。
  - `GetFileInformationByHandle` の 64 ビット FileId・属性・リンク数
  - `GetFileInformationByHandleEx(FileIdInfo)` の 128 ビット FileId
  - `GetFileInformationByHandleEx(FileRemoteProtocolInfo)`
  - `GetVolumeInformationByHandleW` のファイルシステム名
- 作成・書き込み・削除・属性変更は行わない。CLI には公開せず、ネットワーク
  削除も有効化しない。環境変数 `DSKR_PROBE_PATH` を設定したときだけ
  `tests/network_probe.rs` が実行される。
- ローカル NTFS:
  - 64 ビット / 128 ビット FileId は取得できた。
  - 128 ビット ID の下位 64 ビットは 64 ビット index と一致した。
  - 64 ビットと 128 ビットの volume serial は一致しなかった。
  - `FileRemoteProtocolInfo` は `ERROR_NOACCESS (998)` で取得できなかった。
- ループバック SMB:
  - 64 ビット / 128 ビット FileId は取得でき、2 回の呼び出しで安定した。
  - `FileRemoteProtocolInfo` は一度だけ SMB 3.1.1
    (`Protocol=0x00020000`, major=3, minor=1, revision=1, flags=0x31,
    structure version=4, size=116, server capabilities=111) を返したが、
    再実行では `ERROR_NOACCESS (998)` となり再現しなかった。
  - ループバック UNC は実 SMB の能力判定に使えない。
- リモート SMB (Windows 11 クライアント、標準ユーザー):
  - ReFS 共有は FS 名 `ReFS`、64-bit / 128-bit FileId 利用可、
    `FileRemoteProtocolInfo` は `ERROR_NOACCESS (998)`。ハンドルベースの
    通常ファイル / 空ディレクトリ削除は `UnsupportedFs` で拒否された。
  - NTFS 共有は FS 名 `NTFS`、128-bit low-64 一致、remote protocol info は
    `998`。削除プローブ 11 件はすべて成功した。
  - 再帰削除 API プローブは両共有で入れ子ディレクトリ削除に成功し、
    読み取り専用ファイルを含むディレクトリはアクセス拒否 (os error 5) で
    失敗して内容が残った。同じプローブを `tests/network_delete_probe.rs` に
    追加し、ReFS では拒否と対象残存を検証するよう更新した。
- 実 SMB（OpenMediaVault / Samba、バックエンド Btrfs RAID1）:
  - 専用テストフォルダの root / 通常ファイル / 空ディレクトリで、
    64 ビット FileId は取得でき、2 回の呼び出しで安定した。
  - 同じ共有の SMB セッションを `net use` で削除し、その共有だけに再アクセス
    して再接続した。64 ビット FileId の派生フィンガープリントは、3 対象とも
    再接続前後で一致した。
  - 128 ビット FileId (`FileIdInfo`) は取得できなかった。
  - `FileRemoteProtocolInfo` は `ERROR_NOACCESS (998)` で取得できなかった。
  - ファイルシステム名は `NTFS` を返したが、バックエンドは Btrfs であり、
    FS 名を能力判定に使えないことを確認した。
- 解釈:
  - この SMB 実装で利用できるのは 64 ビット FileId だけである。
    128 ビット ID と remote protocol info は能力判定に使えない。
  - 64 ビット ID は既存スキャンと一致し、即時 2 回とクライアント側の
    セッション再接続では安定した。
  - これは一意性・再利用の不在・サーバー再起動後の安定性・削除能力を
    証明しない。
  - `Protocol=0x00020000` は `WNNC_NET_SMB` であり、`1` ではない。
- 次: サーバー側の Samba 再起動、フェイルオーバー、共有設定変更を検証し、
  Samba / OpenMediaVault のバージョンを記録する。

## 12. Phase G: 能力スコープと対象単位 UI

- `--profile network` を性能設定として分離した。ローカルルートでは
  `--profile network` を指定しても ID を収集し、削除できる。実際の
  ネットワークルートと Unix のボリューム分類だけが削除能力を下げる。
- アプリは削除確認の前に `DeleteCapabilities::for_target` を評価し、
  対象単位の `DeleteBlockReason` を表示する。
  - 実際のネットワークパス: `NetworkRoot`
  - 未知 / 未検証: `CapabilityUnavailable`
- セッション全体の `delete_blocked_reason` はルートリンクとルートの `..`
  だけに残した。ネットワーク理由は対象単位へ移した。
- Tree にはノード単位の能力キャッシュをまだ保存していない。現状は削除時の
  パスベース判定であり、ネットワークプロファイルを有効化する段階で
  Tree / Outcome にスコープを持たせる。
- ネットワーク削除は既定では無効。確認操作で能力不足を上書きできない。
  Phase I の明示 opt-in でのみ有効になる。

## 13. Phase H: SMB 通常ファイル / 空ディレクトリ削除プローブ

- `probe` feature と debug ビルド限定の `remove_file_for_probe` /
  `remove_empty_dir_for_probe` を追加した。通常ビルドには公開せず、CLI からも
  呼べない。専用テストフォルダ内の一意なファイル / ディレクトリだけを
  `create_new` / `create_dir` で作成し、既存ファイルは上書きしない。
- 3 つの SMB 共有で以下を確認した。
  - OpenMediaVault / Samba / Btrfs RAID1（通常共有）: 64 ビット FileId、
    通常ファイル削除、空ディレクトリ削除が成功。128 ビット FileId は利用不可。
    読み取り専用属性は Windows から設定できず未検証。
  - OpenMediaVault / Samba / Btrfs RAID1（DOS 属性書き込み有効）:
    64 ビット FileId、通常ファイル削除、空ディレクトリ削除が成功。
    読み取り専用ファイルは `ReadOnly` で拒否された。
  - Windows 11 Pro / NTFS: 64 ビット / 128 ビット FileId、通常ファイル削除、
    空ディレクトリ削除が成功。読み取り専用ファイルは `ReadOnly` で拒否。
  - すべての共有で非空ディレクトリは `NotEmpty` で拒否された。
- すべての共有で `FileRemoteProtocolInfo` は `ERROR_NOACCESS` (998) で
  利用できなかった。ファイルシステム名はすべて `NTFS` と報告されるが、
  Samba の実体は Btrfs であり、能力判定に使えない。
- Samba の読み取り専用保証には、共有設定の「DOS 属性を書き込む」が必要である。
  これが無効な共有は `VerifiedProfile` の対象にしない。
- 次: 共有違反 / pending delete、サーバー再起動、フェイルオーバー、共有設定
  変更を検証する。`VerifiedProfile` の照合キー（remote protocol が使えない
  場合の代替）も決める。

## 14. Phase I: ServerEnforced と `--allow-network-delete`

- 読み取り専用ポリシーは `ServerEnforced` を採用した。共有が読み取り専用
  属性を返す場合は拒否し、返さない場合はサーバーの ACL / パーミッションに
  従う。DOS 属性を無効にした Samba 共有も、通常ファイル / 空ディレクトリ
  削除の対象にできる。
- `--allow-network-delete` は `--allow-delete` を要求する TUI 専用の明示
  opt-in。Windows の UNC / ネットワークドライブだけに適用し、Unix の
  ネットワーク FS は引き続き拒否する。opt-in がない場合、ネットワーク
  ルートの ID 収集も行わない。
- 信頼状態は `IdentityTrust::ServerEnforced`。同一ハンドルでの FileId・種別・
  属性・ハードリンク数・ファイルシステム検証、disposition、close 後の不在
  確認は `LocalVerified` と同じく必須。読み取り専用属性が観測できない共有だけ
  サーバー権限に委ねる。
- ネットワークではリンク / reparse point を削除しない
  (`NetworkLinkUnsupported`)。path-based 削除へのフォールバックもしない。
- 確認画面には読み取り専用属性が観測できない場合があることと、サーバー権限に
  従うことを警告として表示する。起動時にも警告を出す。
- 共有単位の `VerifiedProfile` とプロファイル設定ファイルは今回の範囲外。
  `--profile network` は性能設定のままで、削除安全性には使わない。
- 検証: `cargo test`（単体 360 件 + 統合テスト）、fmt、clippy lib/bins。
  SMB の公開削除経路は 3 共有で、走査による FileId / 親 FileId の収集、
  opt-in あり / なし、通常ファイル、空ディレクトリ、非空拒否、読み取り専用を
  確認した (`docs/verification/windows.md`)。
  共有違反は `Refused(handle_unavailable)`、pending delete は
  `PendingDelete(delete_status_unknown)` となり成功扱いしないことを SMB 3 共有で
  確認した。ハンドル解放後に pending delete が完了することも確認した。
  Samba / Btrfs と Windows NTFS の共有で TUI の手動確認（opt-in なし拒否、
  通常ファイル / 空ディレクトリ削除、非空拒否、読み取り専用拒否）と、既定設定
  ファイルの `[path ...]` セクション・CLI 上書き・`--no-config` を確認した。
  Samba / Btrfs 共有で probe 一時停止フックを使い、OMV の SMB 共有無効→有効と
  `smbd.service` 再起動（`before-verify` / `before-disposition` /
  `after-disposition` / `after-close`）を確認し、偽成功はなかった
  (`docs/verification/windows.md`)。さらに同共有の NAS 全体再起動と
  Windows NTFS 共有の SMB 共有無効→再有効を `after-close` で確認し、
  復旧後に `Ok(())` でファイルが消えていることを確認した（偽成功なし）。
  Windows NTFS 共有では 4 段階すべてで共有を無効化して処理を再開し、
  再有効化後に確認した。`before-verify` は `Refused (not_found)`、
  `before-disposition` は `Failed (disposition_failed)` でファイルが残り、
  `after-disposition` と `after-close` は `Unknown (status_check_failed)` で
  成功扱いせず、復旧後にファイルが消えていた。
  Windows 11 ローカル ReFS VHDX とそのループバック SMB 管理共有も確認した。
  ローカル ReFS は 64-bit FileId が利用可能で安定し、親 ID 付き空ディレクトリ
  削除は成功、通常ファイル削除は `unsupported_fs` で拒否、入れ子と
  読み取り専用ファイルを含む再帰削除は成功した。ループバック SMB ReFS 共有は
  FS 名 `ReFS` を返し、通常ファイル / 空ディレクトリ削除を `unsupported_fs` で
  拒否して成功扱いしなかった (`docs/verification/windows.md`)。
  別ホストの SMB 共有でも確認し、ReFS 共有は通常ファイル / 空ディレクトリ削除を
  `unsupported_fs` で拒否、同じホストの NTFS 共有は削除プローブ 11 件すべて
  成功した。両共有で再帰削除 API プローブを行い、入れ子ディレクトリ削除は
  成功、読み取り専用ファイルを含むディレクトリはアクセス拒否 (os error 5) で
  失敗して内容が残った。
- 残課題: フェイルオーバー、NAS 再起動の `after-close` 以外の段階、
  Windows NTFS の SMB サービス再起動 / ホスト再起動、ReFS 以外の非 NTFS の
  SMB 共有（exFAT / FAT32 など）、Unix の SMB マウント、DFS 紹介、Windows の
  その他のネットワークリダイレクタ。
- 次: 設定ファイル（`--config` / `--no-config` と `[path ...]` セクション）は
  別 PR で追加し、走査条件・動作系のキーも拡張した。安全系オプションは
  設定ファイルで指定できない。

## 15. ローカル ReFS 対応

- Windows の FileId 取得を取得源付きにし、128-bit `FILE_ID_INFO`
  (`WindowsFileId128`) を優先する。ローカル NTFS の高速ディレクトリ列挙は
  取得源付き 64-bit (`WindowsFileIndex64`) を維持し、削除時は走査時と同じ
  取得源で同一ハンドルから再取得して照合する。
- ハンドルベース削除の FS 方針をローカル / ネットワークで分離した。FS 名は
  `LocalFsKind` に分類し、割当サイズ取得や削除 / リンク許可と共通モデルを使う。
  - ローカル: 通常ファイル・空ディレクトリは `NTFS` / `ReFS` / `exFAT` /
    `FAT32`、リンクは `NTFS` / `ReFS`
  - ネットワーク: `NTFS` のみ (`--allow-network-delete` 時)
  - ローカル判定は `is_network_path` で行い、`allow_network` は可否ゲートにだけ使う
  - exFAT / FAT32 は取得源付き 64-bit file index (`WindowsFileIndex64`) を
    同一ハンドルで照合し、ローカル ReFS は 128-bit を必須とする
- ローカル ReFS の通常ファイル・空ディレクトリ・リンク削除は 128-bit FileId を
  必須とする。64-bit のみの ID は `file_id_unavailable` で拒否する。
- ローカル ReFS のリンク削除は symlink (ファイル / ディレクトリ / 切れたもの) と
  ジャンクションに対応し、リンク先を開かず保持する。未知の再解析タグ等は従来
  どおり拒否する。
- ローカル exFAT / FAT32 は通常ファイル・空ディレクトリのハンドルベース削除に
  対応し、SMB ReFS / exFAT / FAT32 共有の `unsupported_fs` 拒否を維持する。
- 検証: Windows 11 build 26300 のローカル ReFS ボリュームとローカル NTFS で
  `tests/windows_fs.rs` 22 件が成功 (`docs/verification/windows.md`)。実機の
  ローカル ReFS で 128-bit ID、通常ファイル / 空ディレクトリ削除、親 ID 照合、
  誤 ID / 64-bit ID 拒否、読み取り専用拒否、リンク削除とリンク先保持、
  非空ディレクトリ拒否、走査 ID からの削除、ルート事前検証を確認した。
