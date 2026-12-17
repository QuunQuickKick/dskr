#!/usr/bin/env bash
# dskr の macOS 実機テストハーネス。
#
# 次の順で検証し、PASS / FAIL / SKIP を集計します。
#   1. 環境情報 (macOS / arch / rustc / cargo)
#   2. cargo test --release --locked (--skip-tests で省略)
#   3. scripts/build-macos.sh --universal によるパッケージ作成
#      (--skip-build 指定時は dist の既存 tar.gz を使う)
#   4. tar.gz の同梱物・SHA-256・universal2・署名・--version
#   5. ロケール (--lang / DSKR_LANG / LC_ALL=C)
#   6. JSON / CSV、UF_HIDDEN の既定包含と --exclude-hidden、シンボリックリンク
#   7. --manual 指定時のみ、TUI 削除の手動確認
#
# ログは既定で $TMPDIR/dskr-harness に書き、リポジトリ外に置きます。
set -euo pipefail

ROOT_DIR=$(cd "$(dirname "$0")/.." && pwd)
OUT_DIR="$ROOT_DIR/dist"
SKIP_BUILD=0
SKIP_TESTS=0
MANUAL=0
KEEP_TEMP=0
LOG_PATH=""

usage() {
    cat <<'EOF'
使い方: scripts/test-macos.sh [オプション]

オプション:
  --skip-build       dist の既存 tar.gz を使って検証する
  --skip-tests       cargo test --release --locked を省略する
  --manual           TUI 削除の手動確認を行う
  --keep-temp        一時ディレクトリを残す
  --out-dir DIR      パッケージの出力先 (既定: dist)
  --log PATH         ログの出力先 (既定: $TMPDIR/dskr-harness)
  -h, --help         このヘルプ

必要なもの:
  macOS + Xcode Command Line Tools
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
EOF
}

fail_fatal() {
    local message=$*
    message=$(protect "$message")
    echo "エラー: $message" >&2
    if [ -n "$LOG_PATH" ]; then
        mkdir -p "$(dirname "$LOG_PATH")" 2>/dev/null || true
        printf 'ERROR %s\n' "$message" >>"$LOG_PATH" 2>/dev/null || true
    fi
    exit 1
}

need_cmd() {
    command -v "$1" >/dev/null 2>&1 || fail_fatal "$1 が見つかりません。$2"
}

protect() {
    local value=$1
    local home_dir=${HOME:-}
    local temp_dir=${TMPDIR:-/tmp}
    local host_name=${HOST_NAME:-}
    local user_name=${USER_NAME:-}
    # bash 3.2 (macOS /bin/bash) はパターン内のネストした展開を扱えないため、
    # 置換対象を先に変数へ入れる。空文字は全置換になるので除外する。
    if [ -n "$ROOT_DIR" ]; then value=${value//"$ROOT_DIR"/<repo>}; fi
    if [ -n "$home_dir" ]; then value=${value//"$home_dir"/<home>}; fi
    if [ -n "$temp_dir" ]; then value=${value//"$temp_dir"/<temp>}; fi
    if [ -n "$host_name" ]; then value=${value//"$host_name"/<host>}; fi
    if [ -n "$user_name" ]; then value=${value//"$user_name"/<user>}; fi
    printf '%s' "$value"
}

log_line() {
    [ -n "$LOG_PATH" ] || return 0
    printf '%s\n' "$(protect "$1")" >>"$LOG_PATH"
}

step() {
    local safe
    safe=$(protect "$1")
    echo
    echo "==> $safe"
    log_line "==> $safe"
}

info() {
    local safe
    safe=$(protect "$1")
    echo "    $safe"
    log_line "    $safe"
}

pass() {
    PASS_COUNT=$((PASS_COUNT + 1))
    local safe
    safe=$(protect "$1")
    echo "PASS $safe"
    log_line "PASS $safe"
}

fail() {
    FAIL_COUNT=$((FAIL_COUNT + 1))
    local safe
    safe=$(protect "$1")
    echo "FAIL $safe" >&2
    log_line "FAIL $safe"
}

skip() {
    SKIP_COUNT=$((SKIP_COUNT + 1))
    local safe
    safe=$(protect "$1")
    echo "SKIP $safe"
    log_line "SKIP $safe"
}

check_contains() {
    local file=$1
    local needle=$2
    local message=$3
    if [ -f "$file" ] && grep -F -q -- "$needle" "$file"; then
        pass "$message"
    else
        fail "$message"
    fi
}

check_not_contains() {
    local file=$1
    local needle=$2
    local message=$3
    if [ -f "$file" ] && grep -F -q -- "$needle" "$file"; then
        fail "$message"
    elif [ -f "$file" ]; then
        pass "$message"
    else
        fail "$message"
    fi
}

HOST_NAME=$(hostname 2>/dev/null || echo host)
USER_NAME=$(whoami 2>/dev/null || echo user)

while [ $# -gt 0 ]; do
    case "$1" in
        --skip-build)
            SKIP_BUILD=1
            ;;
        --skip-tests)
            SKIP_TESTS=1
            ;;
        --manual)
            MANUAL=1
            ;;
        --keep-temp)
            KEEP_TEMP=1
            ;;
        --out-dir)
            shift
            [ $# -gt 0 ] || fail_fatal "--out-dir に値を指定してください"
            OUT_DIR=$1
            ;;
        --log)
            shift
            [ $# -gt 0 ] || fail_fatal "--log に値を指定してください"
            LOG_PATH=$1
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            fail_fatal "不明なオプションです: $1 (--help を参照)"
            ;;
    esac
    shift
done

[ -n "$LOG_PATH" ] || LOG_PATH="${TMPDIR:-/tmp}/dskr-harness/macos-harness-$(date +%Y%m%d-%H%M%S).log"
mkdir -p "$(dirname "$LOG_PATH")"

PASS_COUNT=0
FAIL_COUNT=0
SKIP_COUNT=0
TMP_DIR=""

cleanup() {
    if [ -n "$TMP_DIR" ] && [ "$KEEP_TEMP" -eq 0 ]; then
        rm -rf "$TMP_DIR"
    fi
}
trap cleanup EXIT

[ "$(uname -s)" = "Darwin" ] || fail_fatal "macOS で実行してください（現在: $(uname -s)）"

need_cmd cargo "Rust を導入してください"
need_cmd rustc "Rust を導入してください"
need_cmd tar "tar が見つかりません"
need_cmd awk "awk が見つかりません"
need_cmd grep "grep が見つかりません"
need_cmd lipo "Xcode Command Line Tools を導入してください"
if ! command -v sha256sum >/dev/null 2>&1 && ! command -v shasum >/dev/null 2>&1; then
    fail_fatal "sha256sum または shasum が必要です"
fi

step "環境情報"
info "macOS: $(sw_vers -productVersion 2>/dev/null || echo unknown) ($(uname -m))"
info "rustc: $(rustc --version 2>/dev/null || echo unknown)"
info "cargo: $(cargo --version 2>/dev/null || echo unknown)"
info "repo: <repo>"

if [ "$SKIP_TESTS" -eq 0 ]; then
    step "cargo test --release --locked"
    if cargo test --release --locked --quiet; then
        pass "cargo test --release --locked"
    else
        fail "cargo test --release --locked"
    fi
else
    skip "cargo test (--skip-tests)"
fi

if [ "$SKIP_BUILD" -eq 0 ]; then
    step "macOS パッケージを作成"
    if bash "$ROOT_DIR/scripts/build-macos.sh" --universal --out-dir "$OUT_DIR"; then
        pass "build-macos.sh --universal"
    else
        fail_fatal "build-macos.sh --universal が失敗しました"
    fi
else
    skip "パッケージ作成 (--skip-build)"
fi

shopt -s nullglob
TARBALLS=("$OUT_DIR"/dskr-*-macos-*.tar.gz)
shopt -u nullglob
if [ "${#TARBALLS[@]}" -ne 1 ]; then
    fail_fatal "tar.gz は 1 個である必要があります: ${#TARBALLS[@]} 個"
fi
TARBALL=${TARBALLS[0]}
[ -f "$TARBALL.sha256" ] || fail_fatal "sha256 ファイルがありません: $TARBALL.sha256"

step "パッケージ検証"
if bash "$ROOT_DIR/scripts/verify-macos-packages.sh" "$OUT_DIR"; then
    pass "verify-macos-packages.sh"
else
    fail_fatal "verify-macos-packages.sh が失敗しました"
fi

TMP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/dskr-macos-test.XXXXXX")
tar -xzf "$TARBALL" -C "$TMP_DIR"
TOP_NAME=$(tar -tzf "$TARBALL" | awk -F/ 'NR == 1 { print $1; exit }')
[ -n "$TOP_NAME" ] || fail_fatal "tar.gz の先頭ディレクトリを取得できません"
TOP="$TMP_DIR/$TOP_NAME"
BIN="$TOP/dskr"
[ -x "$BIN" ] || fail_fatal "dskr に実行権限がありません"

VERSION=$(awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' "$ROOT_DIR/Cargo.toml")
[ -n "$VERSION" ] || fail_fatal "Cargo.toml からバージョンを取得できません"

step "パッケージ内容"
if "$BIN" --version >"$TMP_DIR/version" 2>&1; then
    check_contains "$TMP_DIR/version" "dskr $VERSION" "--version が $VERSION"
else
    fail "--version が失敗しました"
fi
ARCHS=$(lipo -archs "$BIN" 2>/dev/null || true)
case "$ARCHS" in
    *arm64*) pass "universal2 に arm64 を含む" ;;
    *) fail "universal2 に arm64 がありません: $ARCHS" ;;
esac
case "$ARCHS" in
    *x86_64*) pass "universal2 に x86_64 を含む" ;;
    *) fail "universal2 に x86_64 がありません: $ARCHS" ;;
esac
if command -v codesign >/dev/null 2>&1; then
    if codesign --verify "$BIN" >/dev/null 2>&1; then
        pass "codesign --verify"
    else
        fail "codesign --verify"
    fi
fi

step "ロケール"
"$BIN" --help --lang ja >"$TMP_DIR/help-ja" 2>&1 || true
"$BIN" --help --lang en >"$TMP_DIR/help-en" 2>&1 || true
check_contains "$TMP_DIR/help-ja" "隠しファイル" "--lang ja"
check_contains "$TMP_DIR/help-en" "Exclude hidden" "--lang en"
DSKR_LANG=ja "$BIN" --help >"$TMP_DIR/help-env-ja" 2>&1 || true
check_contains "$TMP_DIR/help-env-ja" "隠しファイル" "DSKR_LANG=ja"
DSKR_LANG=en "$BIN" --help >"$TMP_DIR/help-env-en" 2>&1 || true
check_contains "$TMP_DIR/help-env-en" "Exclude hidden" "DSKR_LANG=en"
if env -u DSKR_LANG LC_ALL=C "$BIN" --help >"$TMP_DIR/help-c" 2>&1; then
    check_contains "$TMP_DIR/help-c" "Exclude hidden" "LC_ALL=C -> English"
else
    fail "LC_ALL=C の --help が失敗しました"
fi

step "JSON / CSV と隠しファイル"
FIX="$TMP_DIR/fixture"
mkdir -p "$FIX/sub"
printf 'visible' >"$FIX/visible.txt"
printf 'hidden-hidden-hidden' >"$FIX/.hidden.txt"
printf 'u-hidden-u-hidden' >"$FIX/flagged.txt"
printf 'nested' >"$FIX/sub/nested.txt"
UF_HIDDEN_SET=0
if chflags hidden "$FIX/flagged.txt" 2>/dev/null; then
    UF_HIDDEN_SET=1
    pass "UF_HIDDEN を設定"
else
    skip "UF_HIDDEN を設定できないため属性隠しの確認を省略"
fi

"$BIN" "$FIX" --json "$TMP_DIR/default.json" --threads 1 >/dev/null 2>&1 || fail "既定の JSON 出力が失敗しました"
check_contains "$TMP_DIR/default.json" '"schema_version":5' "JSON schema_version=5"
check_contains "$TMP_DIR/default.json" '".hidden.txt"' "既定で dotfile を含む"
if [ "$UF_HIDDEN_SET" -eq 1 ]; then
    check_contains "$TMP_DIR/default.json" '"flagged.txt"' "既定で UF_HIDDEN を含む"
fi
check_contains "$TMP_DIR/default.json" '"exclude_hidden":false' "options.exclude_hidden=false"

"$BIN" "$FIX" --json "$TMP_DIR/excluded.json" --exclude-hidden --threads 1 >/dev/null 2>&1 || fail "--exclude-hidden の JSON 出力が失敗しました"
check_not_contains "$TMP_DIR/excluded.json" '".hidden.txt"' "--exclude-hidden で dotfile を除外"
if [ "$UF_HIDDEN_SET" -eq 1 ]; then
    check_not_contains "$TMP_DIR/excluded.json" '"flagged.txt"' "--exclude-hidden で UF_HIDDEN を除外"
fi
check_contains "$TMP_DIR/excluded.json" '"visible.txt"' "--exclude-hidden でも通常ファイルを含む"
check_contains "$TMP_DIR/excluded.json" '"exclude_hidden":true' "options.exclude_hidden=true"

"$BIN" "$FIX" --format csv --output "$TMP_DIR/out.csv" --threads 1 >/dev/null 2>&1 || fail "CSV 出力が失敗しました"
EXPECTED_HEADER='path,is_dir,allocated,logical,file_count,dir_count,error_count,truncated,cancelled,scan_truncated,scan_errors,allocated_collected,scan_blocked,schema_version,shared_once,shared_blocks_exact,shared_blocks_baseline'
ACTUAL_HEADER=""
if [ -f "$TMP_DIR/out.csv" ]; then
    ACTUAL_HEADER=$(head -n 1 "$TMP_DIR/out.csv" | tr -d '\r')
fi
if [ "$ACTUAL_HEADER" = "$EXPECTED_HEADER" ]; then
    pass "CSV ヘッダ"
else
    fail "CSV ヘッダが想定と違います"
fi

step "シンボリックリンク"
OUTSIDE="$TMP_DIR/outside"
mkdir -p "$OUTSIDE"
printf 'outside-data' >"$OUTSIDE/data.txt"
ln -s "$OUTSIDE" "$FIX/outside-link"
"$BIN" "$FIX" --format flat --color never --threads 1 >"$TMP_DIR/flat.txt" 2>&1 || fail "flat 出力が失敗しました"
check_not_contains "$TMP_DIR/flat.txt" 'data.txt' "既定でリンク先を辿らない"
check_contains "$TMP_DIR/flat.txt" 'outside-link' "リンク自体は表示する"

test_manual_deletion() {
    [ "$MANUAL" -eq 1 ] || return 0
    step "手動 TUI 削除テスト"
    if [ ! -t 0 ]; then
        skip "手動テストは対話端末でのみ実行できます"
        return 0
    fi
    local manual="$TMP_DIR/manual"
    local empty_dir="$manual/empty-dir"
    local non_empty="$manual/nonempty-dir"
    local file="$manual/file.txt"
    local hidden_file="$manual/.hidden-file.txt"
    local hidden_dir="$manual/.hidden-dir"
    local target="$manual/target"
    local link="$manual/link"
    local hidden_ok=0
    mkdir -p "$manual" "$empty_dir" "$non_empty" "$hidden_dir" "$target"
    printf 'x' >"$file"
    printf 'x' >"$non_empty/child.txt"
    printf 'x' >"$hidden_file"
    printf 'x' >"$target/data.txt"
    ln -s "$target" "$link"
    if chflags hidden "$hidden_file" 2>/dev/null; then
        hidden_ok=1
    fi

    echo
    echo "次の手順で TUI の削除を確認します。"
    echo "  1. file.txt を選び、d -> y"
    echo "  2. empty-dir を選び、d -> yes と入力 -> Enter"
    echo "  3. nonempty-dir を選び、d -> 削除されないことを確認 -> Esc"
    if [ "$hidden_ok" -eq 1 ]; then
        echo "  4. .hidden-file.txt を選び、d -> 「隠しファイル、隠しフォルダ、またはシステムファイルです」を確認 -> y"
    else
        echo "  4. .hidden-file.txt を選び、d -> y"
    fi
    echo "  5. .hidden-dir を選び、d -> yes と入力 -> Enter"
    echo "  6. link を選び、d -> y"
    echo "  7. q で終了"
    echo
    printf '準備ができたら Enter を押すと dskr の TUI を起動します'
    read -r _
    "$BIN" "$manual" --allow-delete --lang ja || fail "TUI が正常終了しませんでした"

    if [ ! -e "$file" ]; then pass "TUI: ファイルを削除"; else fail "TUI: file.txt が残っています"; fi
    if [ ! -e "$empty_dir" ]; then pass "TUI: 空フォルダを削除"; else fail "TUI: empty-dir が残っています"; fi
    if [ -e "$non_empty/child.txt" ]; then pass "TUI: 非空フォルダを拒否"; else fail "TUI: 非空フォルダが削除されました"; fi
    if [ ! -e "$hidden_file" ]; then pass "TUI: 隠しファイルを削除"; else fail "TUI: .hidden-file.txt が残っています"; fi
    if [ ! -e "$hidden_dir" ]; then pass "TUI: 隠しフォルダを削除"; else fail "TUI: .hidden-dir が残っています"; fi
    if [ ! -e "$link" ] && [ -e "$target/data.txt" ]; then
        pass "TUI: リンクを削除し、リンク先を保持"
    else
        fail "TUI: リンク削除またはリンク先の保持に失敗"
    fi
}

test_manual_deletion

echo
info "ログ: $(protect "$LOG_PATH")"
echo "PASS $PASS_COUNT / FAIL $FAIL_COUNT / SKIP $SKIP_COUNT"
if [ "$FAIL_COUNT" -ne 0 ]; then
    exit 1
fi
