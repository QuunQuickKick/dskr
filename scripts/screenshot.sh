#!/usr/bin/env bash
# TUI のスクリーンショットを再生成する。
#
# ヘッドレス X (Xvfb) + xterm + xdotool + ImageMagick を使い、固定の
# フィクスチャを走査した実際の TUI を docs/ に保存する。個人パスや
# マシン名が写り込まないよう、フィクスチャは汎用名だけで構成する。
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="$ROOT/docs"
BIN="$ROOT/target/release/dskr"
FIXTURE="/tmp/dskr-demo"

SCREEN="1600x900"
GEOMETRY="130x30"
FONT="DejaVu Sans Mono"
FONT_SIZE="14"
THREADS="8"

ALL_SHOTS=(main filter export errors delete)
SELECTED=()

usage() {
  cat <<'EOF'
Usage: scripts/screenshot.sh [--all] [--only NAME]... [OPTIONS]

Regenerate TUI screenshots in docs/. Requires Xvfb, xterm, xdotool, and
ImageMagick (import + convert). Run as a normal user: the errors screenshot
needs a permission-denied directory, which root can still read.

Screenshots:
  main    docs/tui.png          Main view
  filter  docs/tui-filter.png   Name filter applied
  export  docs/tui-export.png   Export settings (`e`)
  errors  docs/tui-errors.png   Error list (`E`)
  delete  docs/tui-delete.png   Delete confirmation (`--allow-delete`)

Options:
  --all              regenerate every screenshot (default)
  --only NAME        regenerate one screenshot; repeatable
  --fixture DIR      fixture directory (default: /tmp/dskr-demo)
  --binary PATH      dskr binary (default: target/release/dskr)
  --out DIR          output directory (default: docs)
  -h, --help         show this help
EOF
}

die() {
  echo "screenshot: $*" >&2
  exit 1
}

need() {
  command -v "$1" >/dev/null 2>&1 || die "required command not found: $1"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --all) SELECTED=("${ALL_SHOTS[@]}"); shift ;;
    --only)
      [[ $# -ge 2 ]] || die "--only needs a name"
      SELECTED+=("$2"); shift 2 ;;
    --fixture) [[ $# -ge 2 ]] || die "--fixture needs a path"; FIXTURE="$2"; shift 2 ;;
    --binary) [[ $# -ge 2 ]] || die "--binary needs a path"; BIN="$2"; shift 2 ;;
    --out) [[ $# -ge 2 ]] || die "--out needs a path"; OUT_DIR="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown option: $1 (try --help)" ;;
  esac
done

if [[ ${#SELECTED[@]} -eq 0 ]]; then
  SELECTED=("${ALL_SHOTS[@]}")
fi
for name in "${SELECTED[@]}"; do
  found=0
  for known in "${ALL_SHOTS[@]}"; do
    [[ "$name" == "$known" ]] && found=1
  done
  [[ $found -eq 1 ]] || die "unknown screenshot: $name"
done

need Xvfb
need xterm
need xdotool
need import
if command -v magick >/dev/null 2>&1; then
  CONVERT=(magick)
elif command -v convert >/dev/null 2>&1; then
  CONVERT=(convert)
else
  die "required command not found: convert (ImageMagick)"
fi

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"
if [[ "$BIN" != /* ]]; then
  BIN="$(cd "$(dirname "$BIN")" 2>/dev/null && pwd)/$(basename "$BIN")"
fi
[[ -x "$BIN" ]] || die "binary not found or not executable: $BIN (run cargo build --release)"

# 固定フィクスチャ。既存ディレクトリはマーカーがある場合だけ作り直す。
make_fixture() {
  local marker="$FIXTURE.screenshot-marker"
  if [[ -e "$FIXTURE" ]]; then
    if [[ -f "$marker" ]] && grep -qx 'dskr screenshot fixture' "$marker"; then
      chmod -R u+rwx "$FIXTURE" 2>/dev/null || true
      rm -rf -- "$FIXTURE"
    else
      die "$FIXTURE exists and is not a screenshot fixture; refusing to replace it"
    fi
  fi
  mkdir -p "$FIXTURE"
  (
    cd "$FIXTURE"
    mkdir -p media backups downloads vendor projects documents node_modules \
      build dist logs tests src tmp .cache .cache-old .config private restricted
    mk() { dd if=/dev/zero of="$1" bs=1024 count="$2" status=none; }
    mk media/movie.mkv 800
    mk backups/backup.tar 500
    mk downloads/archive.zip 400
    mk vendor/lib.a 300
    mk projects/app.bin 200
    mk documents/manual.pdf 180
    mk node_modules/pkg.tgz 120
    mk archive.tar.gz 90
    mk build/out.o 80
    mk dist/app 70
    mk logs/app.log 60
    mk image.png 50
    mk tests/data.bin 40
    mk data.csv 30
    mk src/main.rs 30
    mk tmp/session.dat 20
    mk .cache/index 10
    mk .config/settings 8
    mk LICENSE 4
    mk README.md 3
    mk notes.txt 2
    mk package.json 1
    printf 'x\n' > projects/notes.txt
    printf 'x\n' > media/readme.txt
    printf 'x\n' > private/notes.txt
    printf 'x\n' > restricted/notes.txt
  )
  printf 'dskr screenshot fixture\n' > "$marker"
  # 撮影結果を毎回同じにするため mtime を固定する。
  find "$FIXTURE" -exec touch -h -d '2024-01-01T00:00:00Z' {} +
}

pick_display() {
  local n
  for n in $(seq 90 119); do
    if [[ ! -e "/tmp/.X11-unix/X$n" && ! -e "/tmp/.X$n-lock" ]]; then
      echo "$n"
      return 0
    fi
  done
  return 1
}

CLEANUP_PIDS=()
cleanup() {
  local pid
  for pid in "${CLEANUP_PIDS[@]:-}"; do
    [[ -n "$pid" ]] && kill "$pid" 2>/dev/null || true
  done
}
trap cleanup EXIT

DISPLAY_NUM="$(pick_display)" || die "no free X display in :90-:119"
Xvfb ":$DISPLAY_NUM" -screen 0 "${SCREEN}x24" -dpi 96 -nolisten tcp \
  >/dev/null 2>&1 &
CLEANUP_PIDS+=("$!")
export DISPLAY=":$DISPLAY_NUM"
# Xvfb の起動を待つ。
ready=0
for _ in $(seq 1 40); do
  if xdotool getdisplaygeometry >/dev/null 2>&1; then
    ready=1
    break
  fi
  sleep 0.1
done
[[ $ready -eq 1 ]] || die "Xvfb did not start on $DISPLAY"

WINDOW_ID=""
XTERM_PID=""

# dskr を起動し、走査完了を待つ。
# $1: 対象パス, 残り: dskr へ渡す追加引数
start_app() {
  local target="$1"
  shift
  local title="dskr-shot-$$-$RANDOM"
  local ids
  # カレントディレクトリは保存先の初期値に使われるため、フィクスチャ内で起動する。
  (
    cd "$FIXTURE"
    exec env TERM=xterm-256color LC_ALL=C.UTF-8 TZ=UTC \
      xterm -fa "$FONT" -fs "$FONT_SIZE" -geometry "${GEOMETRY}+0+0" -b 0 \
      -bg '#1e1e2e' -fg '#cdd6f4' -T "$title" \
      -e "$BIN" "$target" --lang en --threads "$THREADS" "$@"
  ) &
  XTERM_PID=$!
  CLEANUP_PIDS+=("$XTERM_PID")
  sleep 0.6
  ids="$(timeout 10 xdotool search --sync --name "^${title}$")" \
    || die "xterm window not found"
  WINDOW_ID="${ids%%$'\n'*}"
  xdotool windowfocus "$WINDOW_ID"
  # フィクスチャは小さいので、これで走査が終わる。
  sleep 1.2
}

stop_app() {
  [[ -n "$XTERM_PID" ]] && kill "$XTERM_PID" 2>/dev/null || true
  wait "$XTERM_PID" 2>/dev/null || true
  XTERM_PID=""
  WINDOW_ID=""
}

send_keys() {
  xdotool key --clearmodifiers "$@"
}

send_text() {
  xdotool type --clearmodifiers --delay 80 "$1"
}

# $1: 出力ファイル名
capture() {
  local file="$1"
  local tmp
  tmp="$(mktemp "${TMPDIR:-/tmp}/dskr-shot-XXXXXX.png")"
  import -window "$WINDOW_ID" "$tmp"
  "${CONVERT[@]}" "$tmp" -strip -colors 256 \
    -define png:compression-level=9 "PNG8:$OUT_DIR/$file"
  rm -f -- "$tmp"
}

shot_main() {
  start_app "$FIXTURE"
  capture "tui.png"
  stop_app
}

shot_filter() {
  start_app "$FIXTURE"
  send_keys slash
  send_text "s"
  send_keys Return
  sleep 0.5
  capture "tui-filter.png"
  stop_app
}

shot_export() {
  start_app "$FIXTURE"
  send_keys e
  sleep 0.6
  capture "tui-export.png"
  stop_app
}

shot_errors() {
  if [[ "$(id -u)" -eq 0 ]]; then
    echo "screenshot: skipping errors (root cannot create a permission error)" >&2
    return 0
  fi
  chmod 000 "$FIXTURE/private" "$FIXTURE/restricted"
  start_app "$FIXTURE"
  send_keys E
  sleep 0.6
  capture "tui-errors.png"
  chmod 755 "$FIXTURE/private" "$FIXTURE/restricted"
  stop_app
}

shot_delete() {
  start_app "$FIXTURE" --allow-delete
  send_keys slash
  send_text ".cache-old"
  send_keys Return
  sleep 0.4
  send_keys d
  sleep 0.6
  capture "tui-delete.png"
  stop_app
}

make_fixture
FIXTURE="$(cd "$FIXTURE" && pwd)"
for name in "${SELECTED[@]}"; do
  case "$name" in
    main) shot_main ;;
    filter) shot_filter ;;
    export) shot_export ;;
    errors) shot_errors ;;
    delete) shot_delete ;;
  esac
  echo "screenshot: wrote $name"
done

echo "screenshot: done ($OUT_DIR)"
