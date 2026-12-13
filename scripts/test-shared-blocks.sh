#!/usr/bin/env bash
# Btrfs single-device 上で --shared-blocks の実機検証を行う。
#
# 使い方 (リポジトリのルートで):
#   sudo bash scripts/test-shared-blocks.sh
#
# sudo のパスワードを1回入力する必要がある。Btrfs の loop image を作成し、
# 一時マウント上で tests/shared_blocks_btrfs.rs を実行してから後始末する。
# ログや絶対パスはリポジトリに残さない。
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
    exec sudo bash "$0" "$@"
fi

user=${SUDO_USER:-root}
repo=${DSKR_REPO_ROOT:-$PWD}
if [ ! -f "$repo/Cargo.toml" ]; then
    echo "Cargo.toml が見つかりません。リポジトリのルートで実行してください。" >&2
    exit 1
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/dskr-shared-btrfs.XXXXXX")
chmod 755 "$work"
image="$work/fs.img"
mnt="$work/mnt"
mkdir -p "$mnt"
cleanup() {
    umount "$mnt" 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT

truncate -s 1G "$image"
mkfs.btrfs -q -f "$image"
mount -o loop "$image" "$mnt"
chown "$user" "$mnt"
chmod 755 "$mnt"

echo "Btrfs verification root: $mnt"
if [ "$user" = root ]; then
    DSKR_REFLINK_DIR="$mnt" cargo test --test shared_blocks_btrfs -- --ignored --nocapture
else
    sudo -u "$user" env DSKR_REFLINK_DIR="$mnt" \
        bash -lc "cd $(printf '%q' "$repo") && cargo test --test shared_blocks_btrfs -- --ignored --nocapture"
fi
