# dskr ベンチマーク

性能の参考値と、再現方法をまとめます。利用者向けの使い方は
[README.ja.md](README.ja.md) と [USAGE.ja.md](USAGE.ja.md)、サイズの数え方は
[ACCURACY.ja.md](ACCURACY.ja.md) を参照してください。

> English: [BENCHMARKS.md](BENCHMARKS.md)

各測定は日付・環境・ツールのバージョンを記録します。値は環境依存です。

## 概要

| 日付 | データ | 結果 |
|---|---|---|
| 2026-12-21 | 1,000,000 ファイル、0 B と 1 KiB (warm cache、Linux ext4、static musl) | dskr 0.7.10: 271〜341 ms / 63.5 MiB / キャンセル 4 ms、gdu 395〜401 ms / 622〜628 MiB、du 1.03〜1.12 秒、ncdu 1.12〜1.16 秒、dua 4.10〜4.16 秒 |
| 2026-12-21 | 100,000 隠しファイル (warm cache、Linux ext4、static musl) | dskr 0.7.10: 46 ms / 8.4 MiB、`--exclude-hidden`: 19 ms / 2.8 MiB |
| 2026-12-21 | 100,000 と 1,000,000 ファイル、0 B と 1 KiB (warm cache、Windows 11 NTFS) | dskr 0.7.10: 45〜141 ms / 4.5〜92.2 MiB、gdu 6.0.0: 91〜261 ms / 29.2〜34.3 MiB、dua 3.1.1: 46〜139 ms / 16.0〜70.6 MiB |
| 2026-12-21 | 7 ファイルシステム × 6 フィクスチャパターン (1,000〜10,000 ファイル) | dskr 0.7.10: 10k で vfat/exFAT/XFS/Btrfs は 22〜43 ms (1 KiB)、ntfs-3g は 347 ms、ntfs-3g の dua は 597 ms、gdu は 898 ms、du は 1,255 ms |
| 2026-12-21 | 10,000 × 16 KiB、50% reflink (warm cache、Linux Btrfs loop) | dskr 0.7.10: report plain 21 ms / `--shared-blocks` 42 ms (RSS 2.9 → 5.7 MiB)、JSON 23 → 45〜46 ms |
| 2026-12-21 | 10,000 × 16 KiB (warm cache、Linux ext4、static musl) | dskr 0.7.10: report plain 20 ms / `--shared-blocks` 24 ms、JSON 22〜23 ms、RSS 2.8〜2.9 MiB |
| 2026-12-12 | 1,000,000 ファイル (0 B と 1 KiB、warm cache, Linux ext4, static musl) | dskr 0.7.4: 763〜795 ms / 最大 RSS 85 MiB / キャンセル 6 ms、gdu 0.39〜0.40 秒 / 623〜629 MiB、du 1.04〜1.15 秒、ncdu 1.09〜1.23 秒、dua 4.06〜4.36 秒、ローカル glibc ビルド: 316 ms |
| 2026-12-12 | 100,000 隠しファイル (warm cache, Linux ext4, static musl) | dskr 0.7.4: 86 ms / 10.3 MiB、`--exclude-hidden`: 19 ms / 2.6 MiB |
| 2026-12-13 | loop イメージ上の 7 ファイルシステム × 6 パターン (1,000〜10,000 ファイル) | dskr 0.7.4: 10k で vfat/exFAT/XFS/Btrfs は 23〜47 ms (1 KiB)、ntfs-3g は 752 ms、ntfs-3g の dua は 577 ms、gdu は 921 ms、du は 1,266 ms |
| 2026-12-13 | 1,000,000 ファイル、0 B (warm cache、Windows 11 NTFS) | dskr 0.7.4: 14.3 秒 / 96 MiB、gdu 6.0.0: 249 ms / 35 MiB、dua 3.1.1: 126 ms / 69 MiB |
| 2026-12-13 | 1,000,000 ファイル、0 B と 1 KiB (Windows 11 NTFS、dskr 0.7.5 のネイティブ列挙) | dskr 0.7.5: 0 B は 409 ms / 99 MiB、1 KiB は 442 ms / 122 MiB、gdu 6.0.0: 248〜250 ms / 34〜35 MiB、dua 3.1.1: 125 ms / 70 MiB |
| 2026-12-13 | 10,000 × 16 KiB (warm cache、Linux ext4) | dskr 0.7.6: plain 23 ms / 1.9 MiB、`--shared-blocks` 23 ms / 1.9 MiB、`--metric shared-once` 23 ms / 1.9 MiB |

## 2026-12-21 の比較測定 (v0.7.10)

条件: Linux WSL2 / カーネル `6.18.58.1-microsoft-standard-WSL2` /
Intel Core i5-11400H / 12 スレッド / 15.5 GiB / ext4 (`/dev/sdd`、4096 バイト
ブロック) / warm cache / 5 回の中央値 / 1 ディレクトリあたり 1,000 ファイル /
深さ 2 / ハードリンクなし。配布成果物は静的 musl の
`dskr-0.7.10-linux-x86_64.tar.gz` (アーカイブの SHA-256
`743ecd898f80231282805cc3b6ca13dc95df0de701b66a5f10f9b1165bdd1649`、
バイナリの SHA-256
`284c207b52c54b20c58be48722e2d2a9541b7ef1e6367685b69d16f0bafbe60f`)。
添付の `.sha256` を確認してください。既定の JSON 出力を gdu `5.25.0`、
dua `3.0.3`、ncdu `1.22`、du (GNU coreutils) `9.7` と比較しています。

| データ | ツール | wall (ms) | 最大 RSS (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| 10,000 × 1 KiB | dskr | 22 | 2.7 | 0.02 |
| | du | 21 | 2.3 | 0.00 |
| | gdu | 42 | 8.6 | 0.02 |
| | dua | 42 | 3.5 | 0.07 |
| | ncdu | 21 | 2.5 | 0.00 |
| 100,000 × 1 KiB | dskr | 49 | 8.3 | 0.17 |
| | du | 116 | 2.4 | 0.07 |
| | gdu | 74 | 56.4 | 0.35 |
| | dua | 344 | 3.7 | 0.94 |
| | ncdu | 118 | 2.5 | 0.09 |
| 1,000,000 × 0 B | dskr | 271 | 63.5 | 1.80 |
| | du | 1,118 | 2.6 | 1.08 |
| | gdu | 395 | 627.6 | 3.49 |
| | dua | 4,157 | 4.2 | 10.61 |
| | ncdu | 1,157 | 2.6 | 1.11 |
| 1,000,000 × 1 KiB | dskr | 341 | 63.5 | 1.74 |
| | du | 1,032 | 2.6 | 1.01 |
| | gdu | 401 | 622.3 | 3.66 |
| | dua | 4,100 | 4.2 | 10.45 |
| | ncdu | 1,116 | 2.5 | 1.07 |

1,000,000 ファイルでは、この実行で dskr の wall time が最小 (271〜341 ms) で、
gdu (622〜628 MiB) よりはるかに少ないメモリ (63.5 MiB) です。下の v0.7.4 の表と
比べると、dskr は 100,000 × 1 KiB で 105 ms から 49 ms、1,000,000 ファイルで
763〜795 ms / 約 85 MiB から 271〜341 ms / 63.5 MiB に短縮しました。
gdu、du、dua、ncdu は同じ範囲に収まっています。

dskr の中止応答 (1,000,000 × 0 B、開始 100 ms 後の SIGINT 送信から終了まで、
1 回): 4 ms。

隠しファイル: 100,000 × 0 B、1 ディレクトリあたり 1,000 ファイル、すべて
ドット始まり、既定の JSON 出力、5 回の中央値。

| ケース | wall (ms) | 最大 RSS (MiB) | CPU (s) |
|---|---:|---:|---:|
| 既定 (隠しファイルを含む) | 46 | 8.4 | 0.07 |
| `--exclude-hidden` | 19 | 2.8 | 0.00 |

## 2026-12-12 の比較測定 (v0.7.4)

条件: Linux WSL2 / カーネル `6.18.58.1-microsoft-standard-WSL2` /
Intel Core i5-11400H / 12 スレッド / 15.5 GiB / ext4 (`/dev/sdd`) /
warm cache / 5 回の中央値 / 1 ディレクトリあたり 100 または 1,000 ファイル /
深さ 2 / ハードリンクなし。配布する Linux 成果物は静的 musl
(`dskr-0.7.4-linux-x86_64.tar.gz`)。添付の `.sha256` を確認してください。
同じコミットのローカル glibc ビルドは 100,000 ファイルで 47 ms、
1,000,000 ファイルで 316 ms。ツール: gdu `5.25.0`、dua `3.0.3`、
ncdu `1.22`、du (GNU coreutils) `9.7`。

| データ | ツール | wall (ms) | 最大 RSS (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| 10,000 × 1 KiB | dskr | 23 | 2.0 | 0.02 |
| | du | 22 | 2.1 | 0.00 |
| | gdu | 43 | 8.7 | 0.02 |
| | dua | 43 | 3.7 | 0.08 |
| | ncdu | 21 | 2.4 | 0.00 |
| 100,000 × 1 KiB | dskr | 105 | 9.5 | 0.27 |
| | du | 102 | 2.3 | 0.07 |
| | gdu | 75 | 59.1 | 0.34 |
| | dua | 389 | 4.3 | 1.02 |
| | ncdu | 120 | 2.6 | 0.09 |
| 1,000,000 × 0 B | dskr | 763 | 85.4 | 2.67 |
| | du | 1,043 | 2.6 | 1.00 |
| | gdu | 392 | 622.7 | 3.58 |
| | dua | 4,061 | 4.2 | 10.69 |
| | ncdu | 1,093 | 2.6 | 1.06 |
| 1,000,000 × 1 KiB | dskr | 795 | 85.1 | 2.85 |
| | du | 1,154 | 2.6 | 1.11 |
| | gdu | 404 | 628.5 | 3.50 |
| | dua | 4,359 | 4.2 | 10.75 |
| | ncdu | 1,227 | 2.6 | 1.18 |

1,000,000 ファイルでは gdu の wall time が最小ですが、ツリー全体をメモリに
保持するため最大 RSS は約 623〜629 MiB になります。dua は dskr の約 5 倍遅く、
CPU 時間が最も大きくなります (wall 4.1〜4.4 秒に対して CPU 約 10.7 秒)。
ncdu と du は近い値です。dskr は 100 MiB 未満に収まり、du より約 1.4 倍速く、
gdu より約 2 倍遅い結果です。

0 B のフィクスチャはメタデータ処理のオーバーヘッドを分離し、1 KiB の
フィクスチャはデータブロックを追加します。0 B から 1 KiB にすると各ツールは
およそ 3〜12 % 遅くなりますが、順位は変わりません。
[ベンチマークの実行](#ベンチマークの実行) に両方のコマンドを示します。

dskr の中止応答 (SIGINT 送信から終了まで): 10k 1 ms / 100k 1 ms /
1M 6 ms (SIGINT は 20 ms / 30 ms / 100 ms 後に送信)。

隠しファイル: 100,000 × 0 B、1 ディレクトリあたり 1,000 ファイル、
すべてドット始まり。

| ケース | wall (ms) | 最大 RSS (MiB) | CPU (s) |
|---|---:|---:|---:|
| 既定 (隠しファイルを含む) | 86 | 10.3 | 0.25 |
| `--exclude-hidden` | 19 | 2.6 | 0.00 |

## 2026-12-21 のファイルシステム比較 (v0.7.10、WSL2 loop)

条件: v0.7.10 の比較と同じホスト、配布する
`dskr-0.7.10-linux-x86_64.tar.gz` (アーカイブの SHA-256
`743ecd898f80231282805cc3b6ca13dc95df0de701b66a5f10f9b1165bdd1649`、
静的 musl バイナリの SHA-256
`284c207b52c54b20c58be48722e2d2a9541b7ef1e6367685b69d16f0bafbe60f`) /
loop イメージは ext4 上 / warm cache / 各パターン前に sync / 3 回の中央値 /
1,000・5,000・10,000 ファイル / 深さ 2。ツール: dskr、du、gdu `5.25.0`、
dua `3.0.3`、ncdu `1.22`。マウントオプションは `uid=` と `gid=` を省略。
マトリクスは 5 ツール × 6 パターン × 3 サイズです。ツール比較表と
パターン比較表は 10,000 ファイルの結果を使い、基準表は
1,000 / 5,000 / 10,000 を示します。

| パターン | ファイルサイズ | 構成 |
|---|---:|---|
| `empty` | 0 B | 1 ディレクトリあたり 100 ファイル |
| `small` | 1 KiB | 1 ディレクトリあたり 100 ファイル |
| `cluster` | 4 KiB | 1 ディレクトリあたり 100 ファイル |
| `hidden` | 1 KiB | 1 ディレクトリあたり 100 ファイル、すべてドット始まり |
| `wide` | 1 KiB | 1 ディレクトリあたり 1,000 ファイル |
| `hardlink` | 1 KiB | 1 ディレクトリあたり 100 ファイル、50 % をハードリンク |

`hardlink` は XFS・Btrfs・ntfs-3g のみです。vfat と exFAT は
ハードリンクに対応していません。

| マウント | fstype | クラスタ | イメージ | 主なマウントオプション |
|---|---|---:|---:|---|
| `fat32-4k` | vfat | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `fat32-32k` | vfat | 32 KiB | 3 GiB | 上と同じ |
| `exfat-4k` | exFAT | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `exfat-64k` | exFAT | 64 KiB | 2 GiB | 上と同じ |
| `xfs` | XFS | 4 KiB | 1 GiB | `inode64,logbufs=8,logbsize=32k,noquota` |
| `btrfs` | Btrfs | 4 KiB | 2 GiB | `discard=async,space_cache=v2` |
| `ntfs-fuse` | ntfs-3g (FUSE) | 4 KiB | 1 GiB | `default_permissions,allow_other,blksize=4096` |

基準 (`small`、1 KiB):

| マウント | dskr 1k | dskr 5k | dskr 10k | du 1k | du 5k | du 10k | 10k RSS (MiB) | 10k CPU (s) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `fat32-4k` | 22 | 29 | 26 | 21 | 22 | 22 | 2.8 | 0.07 |
| `fat32-32k` | 23 | 29 | 27 | 21 | 22 | 21 | 2.7 | 0.07 |
| `exfat-4k` | 25 | 47 | 42 | 21 | 41 | 39 | 2.4 | 0.08 |
| `exfat-64k` | 25 | 50 | 43 | 21 | 57 | 41 | 2.8 | 0.03 |
| `xfs` | 18 | 20 | 22 | 17 | 17 | 21 | 2.9 | 0.02 |
| `btrfs` | 18 | 19 | 23 | 17 | 18 | 21 | 2.7 | 0.02 |
| `ntfs-fuse` | 40 | 175 | 347 | 98 | 457 | 1,255 | 3.6 | 0.09 |

### パターン別のツール比較 (10,000 ファイル、wall ms)

`empty` (0 B):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 26 | 22 | 43 | 45 | 23 |
| `fat32-32k` | 26 | 22 | 50 | 45 | 22 |
| `exfat-4k` | 33 | 40 | 66 | 66 | 42 |
| `exfat-64k` | 40 | 41 | 59 | 62 | 41 |
| `xfs` | 20 | 24 | 46 | 65 | 22 |
| `btrfs` | 20 | 21 | 42 | 43 | 21 |
| `ntfs-fuse` | 349 | 1,253 | 915 | 582 | 1,271 |

`small` (1 KiB):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 26 | 22 | 48 | 45 | 21 |
| `fat32-32k` | 27 | 21 | 42 | 44 | 21 |
| `exfat-4k` | 42 | 39 | 58 | 62 | 41 |
| `exfat-64k` | 43 | 41 | 63 | 65 | 41 |
| `xfs` | 22 | 21 | 42 | 42 | 21 |
| `btrfs` | 23 | 21 | 43 | 42 | 21 |
| `ntfs-fuse` | 347 | 1,255 | 898 | 597 | 1,268 |

`cluster` (4 KiB):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 26 | 21 | 43 | 47 | 21 |
| `fat32-32k` | 27 | 22 | 46 | 45 | 21 |
| `exfat-4k` | 35 | 39 | 62 | 63 | 40 |
| `exfat-64k` | 41 | 41 | 66 | 64 | 41 |
| `xfs` | 23 | 21 | 42 | 42 | 21 |
| `btrfs` | 23 | 21 | 43 | 42 | 21 |
| `ntfs-fuse` | 348 | 1,257 | 920 | 582 | 1,277 |

`hidden` (1 KiB、すべてドット始まり):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 26 | 22 | 42 | 45 | 21 |
| `fat32-32k` | 27 | 21 | 42 | 43 | 22 |
| `exfat-4k` | 33 | 39 | 64 | 63 | 41 |
| `exfat-64k` | 43 | 42 | 64 | 65 | 42 |
| `xfs` | 22 | 21 | 43 | 44 | 21 |
| `btrfs` | 23 | 21 | 43 | 43 | 21 |
| `ntfs-fuse` | 349 | 1,256 | 916 | 598 | 1,275 |

`wide` (1 KiB、1,000 files/dir):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 25 | 22 | 42 | 47 | 21 |
| `fat32-32k` | 27 | 22 | 42 | 46 | 21 |
| `exfat-4k` | 27 | 38 | 60 | 49 | 37 |
| `exfat-64k` | 27 | 22 | 46 | 45 | 37 |
| `xfs` | 23 | 21 | 42 | 43 | 21 |
| `btrfs` | 23 | 21 | 43 | 42 | 21 |
| `ntfs-fuse` | 346 | 1,236 | 836 | 559 | 1,238 |

`hardlink` (1 KiB、50 % ハードリンク。XFS / Btrfs / ntfs-3g のみ):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | — | — | — | — | — |
| `fat32-32k` | — | — | — | — | — |
| `exfat-4k` | — | — | — | — | — |
| `exfat-64k` | — | — | — | — | — |
| `xfs` | 22 | 21 | 42 | 44 | 21 |
| `btrfs` | 23 | 21 | 43 | 43 | 21 |
| `ntfs-fuse` | 353 | 1,261 | 917 | 583 | 1,283 |

1 KiB の `small` 基準では、10,000 ファイルで vfat/exFAT/XFS/Btrfs が
22〜43 ms、ntfs-3g が 347 ms です。v0.7.4 では 23〜47 ms / 752 ms だったため、
ntfs-3g では dskr が約 2.2 倍速くなり、カーネル側のファイルシステムは
同程度かやや速くなっています。

すべてのパターンで、vfat/exFAT/XFS/Btrfs のツール順位は安定しています。
dskr・du・ncdu が近く (20〜42 ms)、gdu と dua は遅い (42〜66 ms) 結果です。
ntfs-3g では dskr が最も速く (346〜353 ms)、dua (559〜598 ms)、
gdu (836〜920 ms)、du / ncdu (約 1.24〜1.28 秒) の順です。v0.7.4 では dua が
最速 (553〜599 ms) で dskr は 752〜792 ms でした。dskr は約 2.2 倍速くなり、
外部ツールは同じ範囲に収まっています。ntfs-3g 以外ではパターン差が小さく、
ntfs-3g でも hidden (349 ms) や hardlink (353 ms) は `small` (347 ms) と
同程度です。vfat/exFAT はハードリンク非対応のため、該当セルを省略しています。
割当サイズは vfat/exFAT のクラスタ丸めで異なるため、この表は時間の比較であり
サイズの比較ではありません。

## 2026-12-13 のファイルシステム比較 (v0.7.4、WSL2 loop)

条件: v0.7.4 の比較と同じホスト、配布する
`dskr-0.7.4-linux-x86_64.tar.gz` / loop イメージは ext4 上 /
warm cache / 3 回の中央値 / 1,000・5,000・10,000 ファイル / 深さ 2。
ツール: dskr、du、gdu、dua、ncdu。マウントオプションは `uid=` と `gid=` を
省略。マトリクスは 5 ツール × 6 パターン × 3 サイズです。ツール比較表と
パターン比較表は 10,000 ファイルの結果を使い、基準表は
1,000 / 5,000 / 10,000 を示します。

| パターン | ファイルサイズ | 構成 |
|---|---:|---|
| `empty` | 0 B | 1 ディレクトリあたり 100 ファイル |
| `small` | 1 KiB | 1 ディレクトリあたり 100 ファイル |
| `cluster` | 4 KiB | 1 ディレクトリあたり 100 ファイル |
| `hidden` | 1 KiB | 1 ディレクトリあたり 100 ファイル、すべてドット始まり |
| `wide` | 1 KiB | 1 ディレクトリあたり 1,000 ファイル |
| `hardlink` | 1 KiB | 1 ディレクトリあたり 100 ファイル、50 % をハードリンク |

`hardlink` は XFS・Btrfs・ntfs-3g のみです。vfat と exFAT は
ハードリンクに対応していません。

| マウント | fstype | クラスタ | イメージ | 主なマウントオプション |
|---|---|---:|---:|---|
| `fat32-4k` | vfat | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `fat32-32k` | vfat | 32 KiB | 3 GiB | 上と同じ |
| `exfat-4k` | exFAT | 4 KiB | 1 GiB | `fmask=0022,dmask=0022,iocharset=utf8` |
| `exfat-64k` | exFAT | 64 KiB | 2 GiB | 上と同じ |
| `xfs` | XFS | 4 KiB | 1 GiB | `inode64,logbufs=8,logbsize=32k,noquota` |
| `btrfs` | Btrfs | 4 KiB | 2 GiB | `discard=async,space_cache=v2` |
| `ntfs-fuse` | ntfs-3g (FUSE) | 4 KiB | 1 GiB | `default_permissions,allow_other,blksize=4096` |

基準 (`small`、1 KiB):

| マウント | dskr 1k | dskr 5k | dskr 10k | du 1k | du 5k | du 10k | 10k RSS (MiB) | 10k CPU (s) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `fat32-4k` | 23 | 32 | 27 | 22 | 22 | 22 | 1.8 | 0.08 |
| `fat32-32k` | 23 | 29 | 29 | 22 | 22 | 22 | 1.8 | 0.10 |
| `exfat-4k` | 24 | 51 | 47 | 22 | 42 | 39 | 1.4 | 0.08 |
| `exfat-64k` | 25 | 55 | 47 | 22 | 42 | 41 | 1.9 | 0.04 |
| `xfs` | 18 | 23 | 23 | 17 | 18 | 22 | 1.9 | 0.02 |
| `btrfs` | 18 | 23 | 24 | 17 | 18 | 22 | 2.0 | 0.03 |
| `ntfs-fuse` | 80 | 391 | 752 | 100 | 436 | 1,266 | 2.9 | 0.22 |

### パターン別のツール比較 (10,000 ファイル、wall ms)

`empty` (0 B):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 26 | 22 | 43 | 45 | 22 |
| `fat32-32k` | 26 | 22 | 44 | 47 | 22 |
| `exfat-4k` | 43 | 39 | 64 | 63 | 39 |
| `exfat-64k` | 50 | 45 | 70 | 68 | 44 |
| `xfs` | 23 | 22 | 42 | 46 | 23 |
| `btrfs` | 23 | 21 | 43 | 43 | 21 |
| `ntfs-fuse` | 754 | 1,269 | 883 | 599 | 1,267 |

`small` (1 KiB):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 27 | 22 | 44 | 46 | 22 |
| `fat32-32k` | 29 | 22 | 43 | 46 | 22 |
| `exfat-4k` | 47 | 39 | 64 | 66 | 40 |
| `exfat-64k` | 47 | 41 | 66 | 69 | 42 |
| `xfs` | 23 | 22 | 43 | 43 | 22 |
| `btrfs` | 24 | 22 | 44 | 44 | 21 |
| `ntfs-fuse` | 752 | 1,266 | 921 | 577 | 1,271 |

`cluster` (4 KiB):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 27 | 23 | 44 | 48 | 22 |
| `fat32-32k` | 25 | 22 | 44 | 44 | 22 |
| `exfat-4k` | 45 | 40 | 64 | 63 | 40 |
| `exfat-64k` | 45 | 40 | 66 | 65 | 41 |
| `xfs` | 23 | 21 | 43 | 44 | 22 |
| `btrfs` | 23 | 21 | 43 | 44 | 22 |
| `ntfs-fuse` | 766 | 1,264 | 914 | 595 | 1,281 |

`hidden` (1 KiB、すべてドット始まり):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 30 | 22 | 43 | 45 | 22 |
| `fat32-32k` | 28 | 22 | 49 | 46 | 22 |
| `exfat-4k` | 45 | 39 | 65 | 67 | 40 |
| `exfat-64k` | 46 | 43 | 66 | 67 | 42 |
| `xfs` | 23 | 22 | 43 | 43 | 21 |
| `btrfs` | 23 | 21 | 43 | 44 | 22 |
| `ntfs-fuse` | 792 | 1,276 | 919 | 579 | 1,281 |

`wide` (1 KiB、1,000 files/dir):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | 28 | 22 | 43 | 45 | 22 |
| `fat32-32k` | 28 | 22 | 44 | 45 | 22 |
| `exfat-4k` | 49 | 39 | 70 | 47 | 39 |
| `exfat-64k` | 40 | 23 | 60 | 46 | 22 |
| `xfs` | 25 | 23 | 43 | 45 | 21 |
| `btrfs` | 23 | 21 | 43 | 43 | 22 |
| `ntfs-fuse` | 752 | 1,231 | 850 | 553 | 1,242 |

`hardlink` (1 KiB、50 % ハードリンク。XFS / Btrfs / ntfs-3g のみ):

| マウント | dskr | du | gdu | dua | ncdu |
|---|---:|---:|---:|---:|---:|
| `fat32-4k` | — | — | — | — | — |
| `fat32-32k` | — | — | — | — | — |
| `exfat-4k` | — | — | — | — | — |
| `exfat-64k` | — | — | — | — | — |
| `xfs` | 24 | 22 | 43 | 44 | 21 |
| `btrfs` | 24 | 22 | 44 | 60 | 21 |
| `ntfs-fuse` | 761 | 1,249 | 922 | 591 | 1,264 |

1 KiB の `small` 基準では、10,000 ファイルで vfat/exFAT/XFS/Btrfs が
23〜47 ms、ntfs-3g が 752 ms です。0.7.1 はカーネル側のファイルシステムで
63〜75 ms だったため、0.7.4 は約 1.6〜3 倍速くなっています。

すべてのパターンで、vfat/exFAT/XFS/Btrfs のツール順位は安定しています。
dskr・du・ncdu が近く (21〜50 ms)、gdu と dua は遅い (42〜70 ms) 結果です。
ntfs-3g では dua が一貫して最も速く (553〜599 ms)、dskr (752〜792 ms)、
gdu (850〜922 ms)、du / ncdu (約 1.23〜1.28 秒) の順です。
ntfs-3g 以外ではパターン差は小さく、ntfs-3g では hidden が最も遅く
(792 ms)、hardlink は `small` に近い値 (761 ms) です。vfat/exFAT は
ハードリンク非対応のため、該当セルを省略しています。割当サイズは
vfat/exFAT のクラスタ丸めで異なるため、この表は時間の比較であり
サイズの比較ではありません。

## ベンチマークの実行

再現可能なフィクスチャで wall time / 最大 RSS / CPU / I/O を測るスクリプトを同梱しています。

```sh
cargo build --release
scripts/bench.sh
```

既定では 10,000 / 100,000 ファイルを生成し、各ケースを3回測ります。`du -s` も実行し、導入済みの gdu / dua / ncdu があれば比較対象に加えます。TSV 行の後に、ケースごとの中央値サマリを stderr へ出力します。

```sh
# 大規模データをツール比較付きで測る (ディスク容量に注意)
BENCH_SIZES="1000000" BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=0 \
    BENCH_TOOLS="gdu dua ncdu" scripts/bench.sh

# 空ファイルではなくデータを持つ 1M の木 (約 1 GiB)
BENCH_SIZES="1000000" BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=1024 \
    BENCH_TOOLS="gdu dua ncdu" scripts/bench.sh

# 100ms 後に SIGINT を送り、中止までの応答時間も測る
BENCH_SIZES="1000000" BENCH_FILES_PER_DIR=1000 BENCH_FILE_SIZE=0 \
    BENCH_CANCEL_AFTER_MS=100 scripts/bench.sh

# dskr と du だけを比較する (既定では導入済みの gdu / dua / ncdu も比較)
BENCH_TOOLS="" scripts/bench.sh

# ツール欠落や測定失敗をスキップせずエラーにする
BENCH_STRICT=1 BENCH_TOOLS="gdu dua ncdu" scripts/bench.sh

# 別の dskr 出力形式を測る
BENCH_DSKR_FORMAT=csv scripts/bench.sh

# 隠しファイルが多い木 (既定と --exclude-hidden を比較)
BENCH_SIZES="100000" BENCH_FILE_SIZE=0 BENCH_HIDDEN_RATIO=100 scripts/bench.sh
BENCH_SIZES="100000" BENCH_FILE_SIZE=0 BENCH_HIDDEN_RATIO=100 \
    BENCH_DSKR_ARGS="--exclude-hidden" scripts/bench.sh

# ハードリンクが多い木 (XFS、Btrfs、ntfs-3g)
BENCH_SIZES="10000" BENCH_HARDLINK_RATIO=50 scripts/bench.sh

# フィクスチャを消す / コールドキャッシュで測る
BENCH_KEEP=0 scripts/bench.sh
sudo env BENCH_DROP_CACHES=1 scripts/bench.sh
```

主な環境変数:

| 変数 | 既定値 | 意味 |
|---|---|---|
| `BENCH_SIZES` | `10000 100000` | ファイル数の一覧 |
| `BENCH_FILES_PER_DIR` | `100` | 1フォルダあたりのファイル数 |
| `BENCH_FILE_SIZE` | `1024` | 各ファイルのサイズ (バイト) |
| `BENCH_REPEATS` | `3` | 計測回数 |
| `BENCH_WARMUP` | `1` | ウォームアップ回数 |
| `BENCH_BASE` | `$TMPDIR/dskr-bench` | フィクスチャ置き場 |
| `BENCH_DISPLAY_BASE` | `BENCH_BASE` から導出 | メタデータに出すパス (マウントでは `<mount>/dskr-bench`) |
| `BENCH_KEEP` | `1` | フィクスチャを残す |
| `BENCH_DROP_CACHES` | `0` | Linux でページキャッシュを落とす (root) |
| `BENCH_DU` | `1` | `du -s` も計測する |
| `BENCH_CANCEL_AFTER_MS` | `0` | 指定ミリ秒後に SIGINT を送り、中止応答を測る |
| `BENCH_HIDDEN_RATIO` | `0` | 1 ディレクトリあたりドット始まりにするファイルの割合 (0〜100) |
| `BENCH_HARDLINK_RATIO` | `0` | 1 ディレクトリあたり、先頭ファイルへのハードリンクにするファイルの割合 (0〜100。ハードリンク対応 FS が必要) |
| `BENCH_REFLINK_RATIO` | `0` | 1 ディレクトリあたり、先頭ファイルの reflink にするファイルの割合 (0〜100。Btrfs/XFS の reflink と `cp --reflink=always` が必要。`BENCH_HARDLINK_RATIO` とは併用不可) |
| `BENCH_REFLINK_REWRITE_RATIO` | `0` | clone のうち 4 KiB (offset 4096) を部分書き換えする割合 (reflink と 8192 バイト以上のファイルが必要) |
| `BENCH_DSKR_VARIANTS` | 空 | `label=args` を `;` で並べ、繰り返し内で交互に実行する A/B 用指定 |
| `BENCH_CASE_PREFIX` | 空 | TSV のケース名に付ける接頭辞 |
| `BENCH_SYNC` | `0` | 計測前に `sync` する (`1`。loop image では推奨) |
| `BENCH_CREATE_ONLY` | `0` | フィクスチャ生成と検証だけ行って終了する (`1`) |
| `BENCH_DSKR_ARGS` | 空 | dskr に渡す追加引数 (例: `--exclude-hidden`) |
| `BENCH_DSKR_FORMAT` | `json` | dskr の出力形式 (`report`、`tree`、`flat`、`markdown`、`html`、`json`、`csv`) |
| `BENCH_TOOLS` | `gdu dua ncdu` | 比較する外部ツール。未導入のものはスキップ。空にすると dskr / du だけを比較 |
| `BENCH_GDU_CMD` | `gdu -n` | gdu のコマンド |
| `BENCH_DUA_CMD` | `dua aggregate` | dua のコマンド |
| `BENCH_NCDU_CMD` | `ncdu -o` | ncdu の非対話コマンド |
| `BENCH_COMMIT` | `target/` のビルドは自動、それ以外は unknown | メタデータに記録するコミットまたはタグ。Release 成果物や別ディレクトリのバイナリを測るときに指定する |
| `BENCH_BIN_SHA256` | 自動計算 | バイナリの SHA-256 の上書き (`sha256sum` または `shasum` で計算) |
| `BENCH_STRICT` | `0` | 要求したツールの欠落や status != 0 の測定をエラーにする |
| `BENCH_SUMMARY` | `1` | 計測後に中央値サマリを stderr へ出す |

出力は TSV です。先頭に `#` コメントで OS・CPU・スレッド数・メモリ・ストレージ・ファイルシステム・キャッシュ状態・フィクスチャの形 (深さ、空ファイル比率、隠しファイル比率、ハードリンク有無)・dskr のバージョン、出力形式、引数、コミット、SHA-256 を記録します。Linux では `/proc` から RSS と I/O を取得し、macOS では `ps` から RSS/CPU を取得します (I/O は未対応)。Windows は WSL など bash が動く環境で実行できます。Windows ネイティブの計測は
`scripts\bench-windows.ps1` を使います。`-cancel` 行の `wall_ms` は、SIGINT を送ってから終了するまでの時間です。

サマリにはケースごとの wall time・最大 RSS・CPU 時間の中央値を出します。ウォームアップ行は除外し、status != 0 のケースには失敗件数を付けます。生の TSV だけが必要なときは `BENCH_SUMMARY=0` にします。`BENCH_STRICT=1` にすると、ツールの欠落や測定失敗をエラーにできます。結果を記録する前の確認に向いています。Release 成果物を測るときは `BENCH_COMMIT` を指定し、現在のチェックアウトのコミットとして記録されないようにしてください。

特定のマウントで測る場合は、`BENCH_LABEL`、`BENCH_FSTYPE`、`BENCH_CLUSTER_BYTES`、`BENCH_IMAGE_BYTES`、`BENCH_MOUNT_OPTIONS`、`BENCH_SOURCE`、`BENCH_REDACT_ROOT` でメタデータを補足できます。`BENCH_BIN_SHA256` は自動計算した SHA-256 を上書きします。出力では `uid=` / `gid=` の値と loop デバイス名をプレースホルダに置き換えます。ローカルの loop ファイルシステム用ハーネスはこれらのフィールドを使えますが、パッケージには含まれません。

gdu / dua / ncdu は同梱せず、自動インストールもしません。既定では利用者が導入した実行ファイルを呼び出し、未導入ならスキップします (`BENCH_STRICT=1` ではエラー)。比較を無効にする場合は `BENCH_TOOLS=` を指定します。1,000,000 以上のサイズを `BENCH_TOOLS` 空で測る場合はヒントを表示し、大規模データの結果だけ他ツール比較が欠けるのを防ぎます。

## 共有ブロックの集計 (Btrfs / ext4、2026-12-21)

`--shared-blocks` のテストと計測は `scripts/bench-shared-blocks.sh` で行います。
Btrfs single-device の loop image を mount (または `DSKR_BENCH_DIR` /
`--existing-mount` を使用) し、`tests/shared_blocks_btrfs`、exact と
`allocated` 不変の preflight の後、同じ fixture 上で plain / `--shared-blocks` /
`--metric shared-once` を交互に計測します。Btrfs のフル計測は loop mount の
ため sudo が必要です。`--ext4-only` は root なしで非 Btrfs 参考計測だけ行います。

### ext4 参考計測

条件: Linux WSL2 / ext4 `/dev/sdd` / 4096 バイトブロック / warm cache /
10,000 × 16 KiB / 1 ディレクトリあたり 100 ファイル / clone なし /
5回中央値 / warmup 1回 / dskr 0.7.10 static musl release
(`dskr-0.7.10-linux-x86_64`、バイナリの SHA-256
`284c207b52c54b20c58be48722e2d2a9541b7ef1e6367685b69d16f0bafbe60f`)。
`report` と `json` は別々に計測しています。

| 形式 | variant | wall (ms) | 最大 RSS (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| report | plain | 20 | 2.9 | 0.00 |
| report | `--shared-blocks` | 24 | 2.8 | 0.02 |
| json | plain | 22 | 2.9 | 0.02 |
| json | `--shared-blocks` | 23 | 2.8 | 0.02 |
| json | `--metric shared-once` | 23 | 2.9 | 0.02 |

非共有の ext4 では FIEMAP を呼びません。0.7.10 の実行では wall time の差は
最大 4 ms (report 20 → 24 ms、JSON 22 → 23 ms) で、中央値 RSS は全 variant で
2.8〜2.9 MiB でした。`allocated` / `logical` が変わらないこと、このサイズでは
レコード / JSON フィールドの追加コストが小さいことを確認しています。
RSS は 10 ms 間隔のサンプリングです。

### Btrfs 参考計測

参照環境は WSL2 / Btrfs single-device loop image (2 GiB、data profile single、
mixed なし、sectorsize 4096、圧縮なし)、warm cache、5回中央値です。フル計測には
sudo が必要です:

```sh
sudo bash scripts/bench-shared-blocks.sh \
  --binary /path/to/dskr-0.7.10-linux-x86_64/dskr \
  --commit v0.7.10
```

スクリプトは `shared_blocks_exact=true`、`baseline=false`、
`shared_once < allocated`、root/per-node 一致、`allocated` / `logical` 不変を
確認できない場合は計測を中止します。CI の `shared-blocks-btrfs` ジョブは同じ
smoke variant を実行しますが、CI の数値は参照値に使いません。

フィクスチャ:

| シナリオ | ファイル数 | サイズ | clone 比率 | partial rewrite |
|---|---:|---:|---:|---:|
| small-clones | 10,000 | 16 KiB | 50% | — |
| large-clones | 8 | 64 MiB | 50% | — |
| partial-rewrite | 4 | 64 MiB | 50% | 4 KiB |

`report` でスキャン本体の overhead (plain vs shared)、`json` で schema / 出力を
含めた経路 (plain / shared / shared-once) を測ります。variant は繰り返しごとに
順序を回して、先頭だけが有利にならないようにします。

2026-12-21 の参照計測: WSL2 / カーネル `6.18.58.1-microsoft-standard-WSL2` /
12 threads / 15.5 GiB / Btrfs 2 GiB loop image (`fs=/dev/loop0`、single
device、data profile single、mixed なし、sectorsize 4096、圧縮なし) /
warm cache / 5回中央値 / warmup 1回 / dskr 0.7.10 static musl release
(`dskr-0.7.10-linux-x86_64`、バイナリの SHA-256
`284c207b52c54b20c58be48722e2d2a9541b7ef1e6367685b69d16f0bafbe60f`)。

| シナリオ | 形式 | variant | wall (ms) | 最大 RSS (MiB) | CPU (s) |
|---|---|---|---:|---:|---:|
| small-clones | report | plain | 21 | 2.9 | 0.00 |
| small-clones | report | `--shared-blocks` | 42 | 5.7 | 0.05 |
| small-clones | json | plain | 23 | 2.8 | 0.02 |
| small-clones | json | `--shared-blocks` | 45 | 5.4 | 0.16 |
| small-clones | json | `--metric shared-once` | 46 | 5.4 | 0.16 |
| large-clones | report/json | plain / shared / shared-once | 17〜18 | 0.0* | 0.00 |
| partial-rewrite | report/json | plain / shared / shared-once | 17〜18 | 0.0* | 0.00 |

\* RSS は 10 ms 間隔のサンプリングです。8ファイル / 4ファイルのスキャンは
サンプリング間隔より短いため、`0.0` は「分解能以下」であり、メモリが 0 という
意味ではありません。これらのシナリオは性能比較ではなく、大きな extent と
partial rewrite の正しさを確認するためのものです。

意味のある overhead は many-file ケースです。`--shared-blocks` は wall time を
2 倍にし (report 21 → 42 ms、JSON 23 → 45〜46 ms)、ファイルごとの FIEMAP と
extent 範囲の保持により CPU (report 0.00 → 0.05 s、JSON 0.02 → 0.16 s) と
RSS (2.8〜2.9 → 5.4〜5.7 MiB) が増えます。JSON は `shared_once` フィールドの
ため report より少し高くなります。

> CI の smoke 数値は参照値にしません。上の WSL2 実行を参照とし、CI は
> ハーネスと exact の確認だけに使います。

制限: ext4 上の loop image、WSL2 kernel、warm cache、走査中の Btrfs balance /
dedupe なし、XFS 比較なし、実機 Linux / macOS / Windows の共有ブロックなし。
`--metric shared-once` は `--shared-blocks` と同じスキャンコストで、出力経路の
差だけを測ります。

## Windows (PowerShell)

Windows ネイティブでは `scripts\bench-windows.ps1` を使います。空ファイルの
フィクスチャを作り、dskr と、見つかれば gdu / dua の wall time /
最大ワーキングセット / CPU 時間を測ります。

```powershell
cargo build --release --locked
scripts\bench-windows.ps1 -CreateOnly -Sizes 100000,1000000
scripts\bench-windows.ps1 -Bin <baseline>.exe,<improved>.exe `
    -Label baseline,improved -Sizes 100000,1000000
scripts\bench-windows.ps1 -Sizes 1000000 -Tools gdu,dua -Strict
```

`-Bin` を複数指定すると、同じ回の中で順番に実行します (A/B を交互に測る)。
gdu / dua は各回の末尾で測ります。既定では `PATH` 上の gdu / dua を
(`gdu -n`、`dua aggregate` で) 呼び出し、見つからない場合はスキップします。
`-Tools @()` で dskr のみ、`-GduCmd` / `-DuaCmd` でコマンド変更、
`-Strict` でツール欠落や 0 以外の終了をエラーにできます。Windows ネイティブには
標準の du / ncdu がないため、このハーネスの比較対象には含めません。

出力は TSV で、OS・CPU・スレッド数・メモリ・ファイルシステム・Defender の
状態・フィクスチャの形・伏せ字にした base パス・dskr の出力形式と追加引数・
コミット・各バイナリのバージョンと SHA-256・各ツールのバージョンを `#`
コメントに記録します。絶対パスは出力しません。ウォームアップの後に指定回数
(既定 5) 測り、中央値を表示します。TSV だけが必要なときは `-NoSummary` を
使います。`-DskrFormat`、`-DskrArgs` (例 `--exclude-hidden`)、
`-HiddenRatio`、`-HardlinkRatio` は POSIX 版と同様に使えます。フィクスチャの
マーカーは走査対象の外に置き、パラメータが変わったら作り直します。
cold cache と Defender の除外は自動化しません。

### 2026-12-21 の Windows 比較 (v0.7.10)

条件: Windows 11 build 26300 / Intel Core i5-11400H / 12 スレッド /
31.7 GiB / ローカル NTFS / warm cache / Defender リアルタイム保護有効 /
5 回の中央値 / 1 ディレクトリ 1,000 ファイル / 深さ 2 / ハードリンクなし。
配布成果物は `dskr-0.7.10-windows-x86_64.zip` (アーカイブの SHA-256
`8f842ce2d6115cade78a74338d4f7f9c3dcae6ec817bc814f14966a14739febe`、
バイナリの SHA-256
`11c07d1bb297d95e7887b9c6f6852941dbd95f7e0db9bb7f631701705d4730b7`)。
添付の `.sha256` を確認してください。ツール: gdu `6.0.0`、dua `3.1.1`。

| データ | ツール | wall (ms) | 最大ワーキングセット (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| 100,000 × 0 B | dskr | 46 | 4.5 | 0.03 |
| | gdu | 91 | 29.6 | 0.20 |
| | dua | 46 | 16.3 | 0.11 |
| 100,000 × 1 KiB | dskr | 45 | 20.3 | 0.02 |
| | gdu | 92 | 29.2 | 0.20 |
| | dua | 46 | 16.0 | 0.16 |
| 1,000,000 × 0 B | dskr | 93 | 80.7 | 0.53 |
| | gdu | 261 | 34.3 | 1.45 |
| | dua | 139 | 70.5 | 0.94 |
| 1,000,000 × 1 KiB | dskr | 141 | 92.2 | 0.47 |
| | gdu | 261 | 34.2 | 1.50 |
| | dua | 125 | 70.6 | 1.05 |

下の v0.7.5 の表と比べると、dskr は 1,000,000 × 0 B で
409 ms / 99.1 MiB から 93 ms / 80.7 MiB、1,000,000 × 1 KiB で
442 ms / 122.2 MiB から 141 ms / 92.2 MiB に短縮しました。100,000 × 0 B でも
77 ms から 46 ms になりました。この実行の 1,000,000 ファイルでは dskr の wall と
CPU が最小で、gdu の最大ワーキングセットが最小です。値は環境依存であり、
Linux の表と直接比較しないでください。

### 2026-12-13 の Windows 比較 (v0.7.4)

条件: Windows 11 Home build 26300 / Intel Core i5-11400H / 12 スレッド /
31.7 GiB / ローカル NTFS / warm cache / Defender リアルタイム保護有効 /
5 回の中央値 / 1 ディレクトリ 1,000 ファイル / 空ファイル / リリース成果物
`dskr-0.7.4-windows-x86_64.zip` (SHA-256 検証済み)。ツール: gdu `6.0.0`、
dua `3.1.1` (利用者が導入したもので同梱しない)。

| データ | ツール | wall (ms) | 最大ワーキングセット (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| 100,000 × 0 B | dskr | 1,492 | 20.5 | 8.83 |
| | gdu | 93 | 28.8 | 0.22 |
| | dua | 47 | 16.3 | 0.09 |
| 1,000,000 × 0 B | dskr | 14,269 | 96.4 | 90.64 |
| | gdu | 249 | 35.2 | 1.45 |
| | dua | 126 | 69.3 | 1.00 |

Windows では外部ツールの方が大幅に速い結果でした。dskr は NTFS の割当サイズ・
ボリュームシリアル・FileId を取るためファイルごとにハンドルを開き、
1,000,000 ファイルではそのコストが支配的になります。dskr の 1,000,000
ファイルの結果は 0.7.1 の記録 (14,351 ms / 96.4 MiB / 89.11 s) と同程度で、
回帰はありません。gdu の最大ワーキングセット (35 MiB) は Linux の gdu 5.25 の
記録 (約 623 MiB) より大幅に小さいですが、この実行は gdu 6.0.0 の非対話
モードであり、バージョン間の直接比較はできません。値は環境依存であり、
Linux の表と直接比較しないでください。

### 2026-12-13 の Windows ネイティブ列挙 (v0.7.5)

上の比較と同じ環境です。Windows 11 build 26300 / Intel Core i5-11400H /
12 スレッド / 31.7 GiB / ローカル NTFS / warm cache / Defender
リアルタイム保護有効 / 5 回の中央値。1 KiB の dskr 0.7.4 ベースラインだけは
3 回の再測定です。dskr 0.7.5 は、ローカル NTFS のディレクトリを
`GetFileInformationByHandleEx(FileIdBothDirectoryInfo)` で一括列挙し、
通常ファイルごとのハンドルオープンをなくします。圧縮 / スパース、
FAT/exFAT、ReFS、SMB は従来経路のままです。

| データ | ツール | wall (ms) | 最大ワーキングセット (MiB) | CPU (s) |
|---|---|---:|---:|---:|
| 100,000 × 0 B | dskr 0.7.4 | 1,492 | 20.5 | 8.83 |
| | dskr 0.7.5 | 77 | 22.3 | 0.11 |
| | gdu 6.0.0 | 92 | 29.1 | 0.22 |
| | dua 3.1.1 | 48 | 16.3 | 0.16 |
| 1,000,000 × 0 B | dskr 0.7.4 | 14,269 | 96.4 | 90.64 |
| | dskr 0.7.5 | 409 | 99.1 | 1.02 |
| | gdu 6.0.0 | 248 | 34.1 | 1.59 |
| | dua 3.1.1 | 125 | 70.4 | 1.03 |
| 1,000,000 × 1 KiB | dskr 0.7.4 | 12,529 | 96.4 | 54.86 |
| | dskr 0.7.5 | 442 | 122.2 | 1.05 |
| | gdu 6.0.0 | 250 | 35.1 | 1.41 |
| | dua 3.1.1 | 125 | 70.0 | 0.88 |

1,000,000 ファイルで、空ファイルは wall で約 35 倍、1 KiB ファイルは
約 28 倍高速になりました。ピーク RSS は空ファイルで約 3 MiB 増、
1 KiB ファイルで約 26 MiB 増です。後者はハードリンク候補の FileId を
走査後にまとめるために保持する分です。外部ツールは引き続き高速ですが、
dskr はフルツリーに加えて割当サイズ・ハードリンク状態・削除用 ID を
保持します。

## 注意

- cold cache は root 権限が必要なため未実施です。`sudo env BENCH_DROP_CACHES=1 scripts/bench.sh` で実行できます
- ツールごとに既定のサイズ計測方式が異なります。dskr は allocated と logical の両方を持ち、du / gdu / dua / ncdu の既定は割当サイズです。dua は `-A`、ncdu は `--apparent-size` で見かけのサイズになります
- ncdu はスキャンと export 生成、gdu / dua は一覧出力を含む時間です。dskr は JSON / CSV の出力を含みます
- `BENCH_TOOLS` の既定は `gdu dua ncdu` で、導入済みのツールを比較し、未導入のものはスキップします。報告する各サイズで明示し、dskr / du だけを意図する場合以外は空にしないでください
- `BENCH_FILE_SIZE=0` は空ファイルでメタデータ処理のオーバーヘッドを測ります。データを持つ木を測る場合は既定の `1024` など 0 以外のサイズを使い、比較時はファイルサイズと構成を揃えてください
- 1,000,000 ファイルでは外部ツールのリソース特性が異なります。gdu はツリー全体をメモリに保持し (0 B の測定で最大 RSS 約 623 MiB)、ncdu は一時ディレクトリへ export ファイルを書き、dua は複数スレッドで多くの CPU を使います (wall 4.06 秒に対して CPU 約 10.7 秒)。wall time だけでなく最大 RSS と CPU も並べて記録してください
- dskr は隠しファイルを既定で含みます。`BENCH_HIDDEN_RATIO=100` で
  隠しファイルが多い木を作り、`BENCH_DSKR_ARGS="--exclude-hidden"` で
  隠しファイルを除外できます
- `BENCH_HARDLINK_RATIO` は各ディレクトリの一部を先頭ファイルへの
  ハードリンクに置き換えます。ハードリンク対応 FS でのみ使い、vfat / exFAT
  では使えません。dskr は共有 inode を1回だけ計上しますが、外部ツールの
  合計は異なる場合があります
- 比較するときは、同じハードウェア・同じファイル構成・同じキャッシュ状態で測ってください

## 関連ドキュメント

- [README.ja.md](README.ja.md): 概要とクイックスタート
- [USAGE.ja.md](USAGE.ja.md): 詳細な使い方とオプション
- [ACCURACY.ja.md](ACCURACY.ja.md): 集計仕様
- [DEVELOPMENT.ja.md](DEVELOPMENT.ja.md): ビルド・テスト・リリース
- [CHANGELOG.md](CHANGELOG.md): 変更履歴
