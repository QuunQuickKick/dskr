#!/usr/bin/env bash
# Btrfs shared-block benchmark.
#
# Btrfs single-device 上で --shared-blocks のテストと性能計測をまとめて実行する。
# 通常は sudo で loop image を mount し、テストと計測は SUDO_USER で行う。
# 既存の Btrfs マウントがある場合は DSKR_BENCH_DIR / --existing-mount を使う。
#
# 使い方 (リポジトリのルートで):
#   sudo bash scripts/bench-shared-blocks.sh
#   DSKR_BENCH_DIR=/mnt/btrfs bash scripts/bench-shared-blocks.sh
#   bash scripts/bench-shared-blocks.sh --ext4-only --smoke
#
# ログ・TSV・フィクスチャはリポジトリにコミットしない。参照計測は 0.7.6
# リリースバイナリなど、対象バージョンを固定したバイナリで行う。
set -euo pipefail

ROOT_DIR=$(cd "$(dirname "$0")/.." && pwd)
USER_NAME=${SUDO_USER:-${USER:-root}}
SMOKE=0
SKIP_TESTS=0
KEEP=0
NO_EXT4=0
EXT4_ONLY=0
EXISTING_MOUNT=${DSKR_BENCH_DIR:-}
BIN=${DSKR_BIN:-}
REPEATS=${BENCH_REPEATS:-5}
WARMUP=${BENCH_WARMUP:-1}
IMAGE_SIZE=${DSKR_BENCH_IMAGE:-2G}
COMMIT_OVERRIDE=${BENCH_COMMIT:-}
MOUNTED=0
WORK=""
BASE=""
EXT4_BASE=""
SOURCE_LABEL=loop-image
IMAGE_BYTES_LABEL=$IMAGE_SIZE

usage() {
    cat <<'EOF'
Usage: scripts/bench-shared-blocks.sh [OPTIONS]

Btrfs の --shared-blocks をテストし、plain / shared / shared-once を
同一 fixture 上で交互に計測する。通常は sudo で loop image を mount する。

Options:
  --smoke                 CI / 動作確認用の小さい fixture (1 repeat)
  --skip-tests            Btrfs の ignored テストを再実行しない
  --no-ext4               ext4 参考計測を行わない
  --ext4-only             Btrfs を使わず ext4 参考計測だけ行う
  --existing-mount DIR    既存の Btrfs マウントを使う (sudo 不要)
  --binary PATH           dskr バイナリ (既定: release、--smoke では debug)
  --repeats N             計測回数 (既定: 5)
  --warmup N              warmup 回数 (既定: 1)
  --image-size SIZE       Btrfs loop image のサイズ (既定: 2G)
  --commit VALUE          benchmark の commit / tag (既定: git describe)
  --keep                  既存マウント / ext4 fixture を残す
  -h, --help              このヘルプ

Environment:
  DSKR_BENCH_DIR          --existing-mount と同じ
  DSKR_BIN                --binary と同じ
  BENCH_REPEATS / BENCH_WARMUP
  DSKR_BENCH_IMAGE
  BENCH_COMMIT            benchmark の commit / tag (未指定なら git describe)
EOF
}

die() {
    echo "bench-shared-blocks: $*" >&2
    exit 1
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --smoke) SMOKE=1; shift ;;
        --skip-tests) SKIP_TESTS=1; shift ;;
        --no-ext4) NO_EXT4=1; shift ;;
        --ext4-only) EXT4_ONLY=1; shift ;;
        --keep) KEEP=1; shift ;;
        --existing-mount)
            [[ $# -ge 2 ]] || die "--existing-mount needs a directory"
            EXISTING_MOUNT=$2
            shift 2
            ;;
        --binary)
            [[ $# -ge 2 ]] || die "--binary needs a path"
            BIN=$2
            shift 2
            ;;
        --repeats)
            [[ $# -ge 2 ]] || die "--repeats needs a number"
            REPEATS=$2
            shift 2
            ;;
        --warmup)
            [[ $# -ge 2 ]] || die "--warmup needs a number"
            WARMUP=$2
            shift 2
            ;;
        --image-size)
            [[ $# -ge 2 ]] || die "--image-size needs a value"
            IMAGE_SIZE=$2
            shift 2
            ;;
        --commit)
            [[ $# -ge 2 ]] || die "--commit needs a value"
            COMMIT_OVERRIDE=$2
            shift 2
            ;;
        -h | --help) usage; exit 0 ;;
        *) die "unknown option: $1 (try --help)" ;;
    esac
done

[[ "$REPEATS" =~ ^[0-9]+$ ]] && [ "$REPEATS" -gt 0 ] || die "invalid --repeats: $REPEATS"
[[ "$WARMUP" =~ ^[0-9]+$ ]] || die "invalid --warmup: $WARMUP"
if [ "$NO_EXT4" = "1" ] && [ "$EXT4_ONLY" = "1" ]; then
    die "--no-ext4 and --ext4-only cannot be used together"
fi
if [ -n "$EXISTING_MOUNT" ] && [ ! -d "$EXISTING_MOUNT" ]; then
    die "existing mount is not a directory: $EXISTING_MOUNT"
fi

if [ "$SMOKE" = "1" ]; then
    REPEATS=1
    WARMUP=0
fi

# 新規 loop mount は root で行う。ext4-only / 既存マウントは root 不要。
if [ -z "$EXISTING_MOUNT" ] && [ "$EXT4_ONLY" = "0" ] && [ "$(id -u)" -ne 0 ]; then
    exec sudo bash "$0" "$@"
fi

cleanup() {
    if [ -n "$BASE" ] && [ "$KEEP" = "0" ]; then
        rm -rf "$BASE"
    fi
    if [ -n "$EXT4_BASE" ] && [ "$KEEP" = "0" ]; then
        rm -rf "$EXT4_BASE"
    fi
    if [ "$MOUNTED" = "1" ]; then
        if [ "$KEEP" = "1" ]; then
            echo "警告: 新規 loop mount では --keep を無視します" >&2
        fi
        if umount "$MNT" 2>/dev/null; then
            if [ -n "$WORK" ]; then
                rm -rf "$WORK"
            fi
        else
            echo "警告: unmount に失敗しました。$WORK を残します" >&2
        fi
    elif [ -n "$WORK" ]; then
        rm -rf "$WORK"
    fi
}
trap cleanup EXIT

json_u64() {
    local json=$1
    local key=$2
    printf '%s\n' "$json" | awk -v key="\"$key\":" '
        {
            pos = index($0, key)
            if (pos) {
                rest = substr($0, pos + length(key))
                if (match(rest, /^[0-9]+/)) {
                    print substr(rest, 1, RLENGTH)
                    exit
                }
            }
        }
    '
}

require_tool() {
    command -v "$1" >/dev/null 2>&1 || die "required command not found: $1"
}

check_btrfs_mount() {
    local dir=$1
    [ -d "$dir" ] || die "mount is not a directory: $dir"
    [ -w "$dir" ] || die "mount is not writable: $dir"
    if command -v findmnt >/dev/null 2>&1; then
        local fstype
        fstype=$(findmnt -no FSTYPE --target "$dir" 2>/dev/null | head -1 || true)
        [ "$fstype" = "btrfs" ] || die "not a Btrfs mount: $dir (fstype=${fstype:-unknown})"
    fi
}

preflight() {
    local root=$1
    local expect_clone=$2
    local report json plain_json metric_json
    local once allocated logical root_once
    local plain_allocated plain_logical

    report=$("$BIN" "$root" --no-tui --shared-blocks --format report \
        --lang en --color never)
    printf '%s\n' "$report" | grep -Fq 'counted once in the scan, exact' ||
        die "preflight: shared-block value is not exact: $root"

    json=$("$BIN" "$root" --no-tui --shared-blocks --format json)
    printf '%s\n' "$json" | grep -Fq '"shared_blocks_exact":true' ||
        die "preflight: shared_blocks_exact is not true: $root"
    printf '%s\n' "$json" | grep -Fq '"shared_blocks_baseline":false' ||
        die "preflight: shared_blocks_baseline is not false: $root"

    once=$(json_u64 "$json" shared_blocks_once)
    allocated=$(json_u64 "$json" allocated)
    logical=$(json_u64 "$json" logical)
    root_once=$(json_u64 "$json" shared_once)
    [ -n "$once" ] && [ -n "$allocated" ] && [ -n "$logical" ] && [ -n "$root_once" ] ||
        die "preflight: could not read shared/allocated values: $root"

    plain_json=$("$BIN" "$root" --no-tui --format json)
    plain_allocated=$(json_u64 "$plain_json" allocated)
    plain_logical=$(json_u64 "$plain_json" logical)
    [ "$plain_allocated" = "$allocated" ] && [ "$plain_logical" = "$logical" ] ||
        die "preflight: --shared-blocks changed allocated/logical: $root"

    [ "$root_once" = "$once" ] ||
        die "preflight: root shared_once != shared_blocks_once: $root"

    if [ "$expect_clone" = "1" ]; then
        [ "$once" -lt "$allocated" ] ||
            die "preflight: clone was not deduplicated: shared_once=$once allocated=$allocated"
    else
        [ "$once" = "$allocated" ] ||
            die "preflight: non-sharing value differs from allocated: shared_once=$once allocated=$allocated"
    fi

    metric_json=$("$BIN" "$root" --no-tui --shared-blocks \
        --metric shared-once --format json)
    printf '%s\n' "$metric_json" | grep -Fq '"metric":"shared-once"' ||
        die "preflight: metric is not shared-once: $root"
    printf '%s\n' "$metric_json" | grep -Fq '"shared_blocks_exact":true' ||
        die "preflight: shared-once metric is not exact: $root"
    [ "$(json_u64 "$metric_json" shared_blocks_once)" = "$once" ] ||
        die "preflight: shared-once metric changed the total: $root"
}

bench_common_env() {
    local base=$1
    local count=$2
    local files_per_dir=$3
    local file_size=$4
    local reflink=$5
    local rewrite=$6
    local fstype=$7
    local source=$8
    local image_bytes=$9
    local label=${10}
    local display=${11}
    local redact=${12}
    printf '%s\0' \
        "BENCH_BASE=$base" \
        "BENCH_SIZES=$count" \
        "BENCH_FILES_PER_DIR=$files_per_dir" \
        "BENCH_FILE_SIZE=$file_size" \
        "BENCH_REFLINK_RATIO=$reflink" \
        "BENCH_REFLINK_REWRITE_RATIO=$rewrite" \
        "BENCH_REPEATS=$REPEATS" \
        "BENCH_WARMUP=$WARMUP" \
        "BENCH_KEEP=1" \
        "BENCH_SYNC=1" \
        "BENCH_DU=0" \
        "BENCH_TOOLS=" \
        "BENCH_STRICT=1" \
        "BENCH_SUMMARY=1" \
        "BENCH_LABEL=$label" \
        "BENCH_FSTYPE=$fstype" \
        "BENCH_SOURCE=$source" \
        "BENCH_IMAGE_BYTES=$image_bytes" \
        "BENCH_DISPLAY_BASE=$display" \
        "BENCH_REDACT_ROOT=$redact" \
        "BENCH_COMMIT=$COMMIT" \
        "DSKR_BIN=$BIN"
}

run_bench_sh() {
    local base=$1
    local count=$2
    local files_per_dir=$3
    local file_size=$4
    local reflink=$5
    local rewrite=$6
    local fstype=$7
    local source=$8
    local image_bytes=$9
    local label=${10}
    local display=${11}
    local redact=${12}
    local format=${13}
    local prefix=${14}
    local variants=${15}
    local create_only=${16}

    local -a envs=()
    while IFS= read -r -d '' entry; do
        envs+=("$entry")
    done < <(bench_common_env "$base" "$count" "$files_per_dir" "$file_size" \
        "$reflink" "$rewrite" "$fstype" "$source" "$image_bytes" \
        "$label" "$display" "$redact")
    envs+=(
        "BENCH_DSKR_FORMAT=$format"
        "BENCH_CASE_PREFIX=$prefix"
        "BENCH_DSKR_VARIANTS=$variants"
    )
    if [ "$create_only" = "1" ]; then
        envs+=("BENCH_CREATE_ONLY=1")
        env "${envs[@]}" bash "$ROOT_DIR/scripts/bench.sh" >/dev/null
    else
        env "${envs[@]}" bash "$ROOT_DIR/scripts/bench.sh"
    fi
}

run_scenario() {
    local name=$1
    local count=$2
    local files_per_dir=$3
    local file_size=$4
    local reflink=$5
    local rewrite=$6
    local base="$BASE/$name"
    local expect_clone=0
    [ "$reflink" -gt 0 ] && expect_clone=1

    mkdir -p "$base"
    echo "# scenario: $name (files=$count size=$file_size reflink=${reflink}% rewrite=${rewrite}%)" >&2
    run_bench_sh "$base" "$count" "$files_per_dir" "$file_size" \
        "$reflink" "$rewrite" btrfs "$SOURCE_LABEL" "$IMAGE_BYTES_LABEL" \
        "$name btrfs" "<btrfs-loop>/$name" "$MNT" json "" "" 1
    local root="$base/files-$count"
    [ -d "$root" ] || die "fixture root not found: $root"
    preflight "$root" "$expect_clone"

    run_bench_sh "$base" "$count" "$files_per_dir" "$file_size" \
        "$reflink" "$rewrite" btrfs "$SOURCE_LABEL" "$IMAGE_BYTES_LABEL" \
        "$name btrfs report" "<btrfs-loop>/$name" "$MNT" \
        report "$name/report/" "plain=;shared=--shared-blocks" 0
    run_bench_sh "$base" "$count" "$files_per_dir" "$file_size" \
        "$reflink" "$rewrite" btrfs "$SOURCE_LABEL" "$IMAGE_BYTES_LABEL" \
        "$name btrfs json" "<btrfs-loop>/$name" "$MNT" \
        json "$name/json/" \
        "plain=;shared=--shared-blocks;shared-once=--shared-blocks --metric shared-once" 0
}

run_ext4() {
    local fstype
    fstype=$(findmnt -no FSTYPE --target "$ROOT_DIR" 2>/dev/null | head -1 || true)
    if [ "$fstype" != "ext4" ]; then
        echo "警告: ext4 参考計測をスキップします (repository filesystem=${fstype:-unknown})" >&2
        return 0
    fi
    mkdir -p "$ROOT_DIR/target"
    EXT4_BASE=$(mktemp -d "$ROOT_DIR/target/dskr-bench-ext4.XXXXXX")
    local count=10000
    local files_per_dir=100
    local file_size=16384
    if [ "$SMOKE" = "1" ]; then
        count=200
        files_per_dir=50
    fi
    local base="$EXT4_BASE"
    echo "# scenario: ext4 reference (files=$count size=$file_size)" >&2
    run_bench_sh "$base" "$count" "$files_per_dir" "$file_size" \
        0 0 ext4 block-device unknown "ext4 reference" \
        "<repo>/target/dskr-bench-ext4" "$ROOT_DIR" json "" "" 1
    local root="$base/files-$count"
    [ -d "$root" ] || die "ext4 fixture root not found: $root"
    preflight "$root" 0

    run_bench_sh "$base" "$count" "$files_per_dir" "$file_size" \
        0 0 ext4 block-device unknown "ext4 reference report" \
        "<repo>/target/dskr-bench-ext4" "$ROOT_DIR" \
        report "ext4/report/" "plain=;shared=--shared-blocks" 0
    run_bench_sh "$base" "$count" "$files_per_dir" "$file_size" \
        0 0 ext4 block-device unknown "ext4 reference json" \
        "<repo>/target/dskr-bench-ext4" "$ROOT_DIR" \
        json "ext4/json/" \
        "plain=;shared=--shared-blocks;shared-once=--shared-blocks --metric shared-once" 0
}

run_benchmarks() {
    if [ -z "$BIN" ]; then
        if [ "$SMOKE" = "1" ]; then
            BIN="$ROOT_DIR/target/debug/dskr"
        else
            BIN="$ROOT_DIR/target/release/dskr"
        fi
    fi
    case "$BIN" in
        /*) ;;
        *) BIN="$ROOT_DIR/$BIN" ;;
    esac
    if [ -n "$COMMIT_OVERRIDE" ]; then
        COMMIT=$COMMIT_OVERRIDE
    else
        case "$BIN" in
            "$ROOT_DIR"/target/*)
                COMMIT=$(git -C "$ROOT_DIR" describe --tags --always --dirty 2>/dev/null || echo unknown)
                ;;
            *) COMMIT="unknown (set BENCH_COMMIT or --commit)" ;;
        esac
    fi
    if [ ! -x "$BIN" ]; then
        echo "# build dskr: $BIN" >&2
        if [ "$SMOKE" = "1" ]; then
            (cd "$ROOT_DIR" && cargo build --locked)
        else
            (cd "$ROOT_DIR" && cargo build --release --locked)
        fi
    fi
    [ -x "$BIN" ] || die "dskr binary is not executable: $BIN"

    if [ "$EXT4_ONLY" = "0" ] && [ "$SKIP_TESTS" = "0" ]; then
        echo "# run Btrfs shared-block tests" >&2
        (cd "$ROOT_DIR" && DSKR_REFLINK_DIR="$MNT" \
            cargo test --test shared_blocks_btrfs -- --ignored --nocapture)
    fi

    if [ "$EXT4_ONLY" = "0" ]; then
        BASE=$(mktemp -d "$MNT/dskr-bench.XXXXXX")
        if [ "$SMOKE" = "1" ]; then
            run_scenario small 200 50 16384 50 0
            run_scenario partial 8 4 65536 50 50
        else
            run_scenario small 10000 100 16384 50 0
            run_scenario large 8 8 67108864 50 0
            run_scenario partial 4 4 67108864 50 50
        fi
    fi

    if [ "$NO_EXT4" = "0" ]; then
        run_ext4
    fi
}

if [ "$EXT4_ONLY" = "0" ]; then
    if [ -n "$EXISTING_MOUNT" ]; then
        MNT=$EXISTING_MOUNT
        check_btrfs_mount "$MNT"
        SOURCE_LABEL=${DSKR_BENCH_SOURCE:-filesystem}
        IMAGE_BYTES_LABEL=${DSKR_BENCH_IMAGE_BYTES:-unknown}
        if [ "$(id -u)" -eq 0 ] && [ "$USER_NAME" != "root" ]; then
            args=()
            for arg in "$@"; do
                printf -v q '%q' "$arg"
                args+=("$q")
            done
            child_opts="--existing-mount $(printf %q "$MNT") --repeats $(printf %q "$REPEATS") --warmup $(printf %q "$WARMUP")"
            if [ -n "$BIN" ]; then
                child_opts="$child_opts --binary $(printf %q "$BIN")"
            fi
            if [ -n "$COMMIT_OVERRIDE" ]; then
                child_opts="$child_opts --commit $(printf %q "$COMMIT_OVERRIDE")"
            fi
            cmd="cd $(printf %q "$ROOT_DIR") && DSKR_BENCH_DIR=$(printf %q "$MNT") bash $(printf %q "$0") $child_opts ${args[*]}"
            set +e
            sudo -u "$USER_NAME" bash -lc "$cmd"
            status=$?
            set -e
            exit "$status"
        fi
        run_benchmarks
    else
        require_tool truncate
        require_tool mkfs.btrfs
        require_tool mount
        require_tool umount
        WORK=$(mktemp -d "${TMPDIR:-/tmp}/dskr-bench-btrfs.XXXXXX")
        # SUDO_USER でも mount point まで辿れるようにする (mktemp は 0700)。
        chmod 755 "$WORK"
        MNT="$WORK/mnt"
        mkdir -p "$MNT"
        truncate -s "$IMAGE_SIZE" "$WORK/fs.img"
        mkfs.btrfs -q -f "$WORK/fs.img"
        mount -o loop "$WORK/fs.img" "$MNT"
        MOUNTED=1
        chown "$USER_NAME" "$MNT"
        chmod 755 "$MNT"

        if [ "$(id -u)" -eq 0 ] && [ "$USER_NAME" != "root" ]; then
            args=()
            for arg in "$@"; do
                printf -v q '%q' "$arg"
                args+=("$q")
            done
            child_opts="--existing-mount $(printf %q "$MNT") --repeats $(printf %q "$REPEATS") --warmup $(printf %q "$WARMUP")"
            if [ -n "$BIN" ]; then
                child_opts="$child_opts --binary $(printf %q "$BIN")"
            fi
            if [ -n "$COMMIT_OVERRIDE" ]; then
                child_opts="$child_opts --commit $(printf %q "$COMMIT_OVERRIDE")"
            fi
            cmd="cd $(printf %q "$ROOT_DIR") && DSKR_BENCH_DIR=$(printf %q "$MNT") DSKR_BENCH_SOURCE=loop-image DSKR_BENCH_IMAGE_BYTES=$(printf %q "$IMAGE_SIZE") bash $(printf %q "$0") $child_opts ${args[*]}"
            set +e
            sudo -u "$USER_NAME" bash -lc "$cmd"
            status=$?
            set -e
            exit "$status"
        fi
        run_benchmarks
    fi
else
    run_benchmarks
fi
