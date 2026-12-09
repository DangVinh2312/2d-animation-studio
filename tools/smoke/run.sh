#!/usr/bin/env bash
# Smoke test M0 (lộ trình, M0 mục 3) cho macOS/Linux — chạy lặp lại được trên máy phát triển.
#
#   tools/smoke/run.sh            chạy đủ các bước, in bảng tóm tắt
#   tools/smoke/run.sh --strict   coi bước NOT_RUN là chưa đạt (mã thoát 2)
#   tools/smoke/run.sh --full     xuất MP4 cả phim thay vì chỉ cảnh đầu (lâu hơn nhiều)
#
# Các bước:
#   frontend_typecheck, frontend_build  tsc --noEmit và vite build (chạy trước vì crate Tauri cần
#                                       apps/desktop/dist lúc biên dịch)
#   cargo_build                         cargo build --workspace
#   cargo_test_workspace                test cả workspace, trừ các test smoke_ (chạy riêng bên dưới)
#   ffmpeg                              tìm FFmpeg: STUDIO_FFMPEG → PATH → target/ffmpeg/ffmpeg
#   exporter_mp4                        test bị ignore mặc định của studio-exporter (xuất MP4 có âm)
#   smoke_mcp                           crates/studio-mcp/tests/smoke.rs: bốn phim mẫu v5 qua MCP stdio
#
# Biến môi trường:
#   STUDIO_FFMPEG=<đường dẫn>     dùng đúng bản FFmpeg này
#   SMOKE_DOWNLOAD_FFMPEG=1       máy chưa có FFmpeg thì cho phép tải về target/ffmpeg (cần mạng)
#
# Log đầy đủ: target/smoke/<ngày giờ>.log. Mã thoát: 0 = không bước nào trượt, 1 = có bước trượt,
# 2 = --strict và còn bước NOT_RUN.
set -u

STRICT=0
FULL=0
for arg in "$@"; do
  case "$arg" in
    --strict) STRICT=1 ;;
    --full) FULL=1 ;;
    -h | --help)
      sed -n '2,22p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Tham số không hiểu: $arg (xem --help)" >&2
      exit 64
      ;;
  esac
done

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT" || exit 70
# cargo cài bằng rustup thường không nằm trong PATH của shell không tương tác
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
  PATH="$HOME/.cargo/bin:$PATH"
fi
export PATH

STAMP="$(date +%Y%m%d-%H%M%S)"
LOG_DIR="$ROOT/target/smoke"
LOG="$LOG_DIR/$STAMP.log"
WORK="$LOG_DIR/.work-$STAMP"
mkdir -p "$WORK" || exit 70
: >"$LOG"
START=$(date +%s)

# In ra màn hình và ghi vào log
say() {
  printf '%s\n' "$*" | tee -a "$LOG"
}

STEP_NAMES=()
STEP_STATUS=()
STEP_SECS=()
STEP_NOTES=()
record() {
  STEP_NAMES+=("$1")
  STEP_STATUS+=("$2")
  STEP_SECS+=("$3")
  STEP_NOTES+=("$4")
  say "  → $1: $2 (${3}s) $4"
}

# Cộng các dòng "test result:" của cargo thành một ghi chú ngắn
test_note() {
  awk '
    /^test result:/ {
      n++
      for (i = 2; i <= NF; i++) {
        if ($i ~ /^passed/) p += $(i - 1)
        if ($i ~ /^failed/) f += $(i - 1)
        if ($i ~ /^ignored/) g += $(i - 1)
      }
    }
    END { if (n) printf "%d đạt, %d trượt, %d bỏ qua (%d dòng test result)", p, f, g, n }
  ' "$1"
}

# run_step <tên> <lệnh…>: chạy, chép toàn bộ đầu ra vào log, ghi PASS/FAIL và thời gian
run_step() {
  local name="$1"
  shift
  local out="$WORK/$name.out" t0 rc secs note
  say ""
  say "▶ $name: $*"
  t0=$(date +%s)
  "$@" >"$out" 2>&1
  rc=$?
  secs=$(($(date +%s) - t0))
  {
    echo "----- đầu ra [$name] (mã thoát $rc) -----"
    cat "$out"
    echo "----- hết [$name] -----"
  } >>"$LOG"
  note="$(test_note "$out")"
  if [ "$rc" -eq 0 ]; then
    record "$name" PASS "$secs" "$note"
  else
    record "$name" FAIL "$secs" "mã thoát $rc. $note"
    echo "  (30 dòng cuối, xem đủ trong log)"
    tail -n 30 "$out"
  fi
  return "$rc"
}

# ---------------- Thông tin máy ----------------
say "Smoke test M0 — $(date '+%Y-%m-%d %H:%M:%S %z')"
say "Repo: $ROOT"
if command -v git >/dev/null 2>&1; then
  say "Git: $(git rev-parse --short HEAD 2>/dev/null || echo '?'), $(git status --porcelain 2>/dev/null | wc -l | tr -d ' ') mục chưa commit"
fi
say "Hệ điều hành: $(uname -srm)"
case "$(uname -s)" in
  Darwin)
    say "macOS $(sw_vers -productVersion) ($(sw_vers -buildVersion))"
    say "CPU: $(sysctl -n machdep.cpu.brand_string), $(sysctl -n hw.ncpu) luồng, RAM $(($(sysctl -n hw.memsize) / 1073741824)) GB"
    ;;
  Linux)
    say "CPU: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | sed 's/^ //'), $(nproc) luồng"
    say "RAM: $(awk '/MemTotal/ { printf "%.0f GB", $2 / 1048576 }' /proc/meminfo)"
    ;;
esac
say "rustc: $(rustc --version 2>&1)"
say "cargo: $(cargo --version 2>&1)"
say "node: $(node --version 2>&1), pnpm: $(pnpm --version 2>&1)"

# ---------------- Frontend ----------------
if command -v pnpm >/dev/null 2>&1; then
  if [ ! -d "$ROOT/node_modules" ]; then
    run_step frontend_install pnpm install --frozen-lockfile
  fi
  run_step frontend_typecheck pnpm --filter desktop typecheck
  run_step frontend_build pnpm --filter desktop build
else
  say ""
  record frontend_typecheck NOT_RUN 0 "không có pnpm trong PATH"
  record frontend_build NOT_RUN 0 "không có pnpm trong PATH"
fi

# ---------------- Rust ----------------
run_step cargo_build cargo build --workspace
run_step cargo_test_workspace cargo test --workspace --features studio-core/schema -- --skip smoke_

# ---------------- FFmpeg ----------------
FFMPEG=""
FFMPEG_SRC=""
find_ffmpeg() {
  FFMPEG=""
  FFMPEG_SRC=""
  if [ -n "${STUDIO_FFMPEG:-}" ]; then
    FFMPEG="$STUDIO_FFMPEG"
    FFMPEG_SRC="STUDIO_FFMPEG"
  elif command -v ffmpeg >/dev/null 2>&1; then
    FFMPEG="$(command -v ffmpeg)"
    FFMPEG_SRC="PATH"
  elif [ -x "$ROOT/target/ffmpeg/ffmpeg" ]; then
    FFMPEG="$ROOT/target/ffmpeg/ffmpeg"
    FFMPEG_SRC="target/ffmpeg"
  fi
}

say ""
say "▶ ffmpeg: tìm FFmpeg"
find_ffmpeg
if [ -z "$FFMPEG" ] && [ "${SMOKE_DOWNLOAD_FFMPEG:-0}" = "1" ]; then
  # Test của exporter gọi ensure_ffmpeg(target/ffmpeg): tải bản dựng sẵn nếu chưa có
  run_step exporter_mp4 cargo test -p studio-exporter -- --ignored --nocapture exports_mp4_with_audio
  EXPORTER_DONE=1
  find_ffmpeg
else
  EXPORTER_DONE=0
fi
if [ -n "$FFMPEG" ] && "$FFMPEG" -version >/dev/null 2>&1; then
  record ffmpeg PASS 0 "$FFMPEG_SRC: $FFMPEG — $("$FFMPEG" -version 2>/dev/null | head -n 1 | sed 's/ Copyright.*//')"
elif [ -n "$FFMPEG" ]; then
  record ffmpeg FAIL 0 "$FFMPEG_SRC: '$FFMPEG' không chạy được -version"
  FFMPEG=""
else
  record ffmpeg NOT_RUN 0 "không có FFmpeg (đặt STUDIO_FFMPEG, cài vào PATH, hoặc SMOKE_DOWNLOAD_FFMPEG=1)"
fi

if [ "$EXPORTER_DONE" = "0" ]; then
  if [ "$FFMPEG_SRC" = "PATH" ] || [ "$FFMPEG_SRC" = "target/ffmpeg" ]; then
    run_step exporter_mp4 cargo test -p studio-exporter -- --ignored --nocapture exports_mp4_with_audio
  else
    # Test này tự tìm ở PATH/target/ffmpeg và sẽ tải mạng nếu không thấy → không chạy ngầm
    say ""
    record exporter_mp4 NOT_RUN 0 "FFmpeg không nằm ở PATH hay target/ffmpeg (test sẽ phải tải mạng)"
  fi
fi

# ---------------- Smoke MCP ----------------
SMOKE_ENV=()
if [ -n "$FFMPEG" ]; then
  SMOKE_ENV+=("STUDIO_FFMPEG=$FFMPEG" "STUDIO_SMOKE_REQUIRE_FFMPEG=1")
fi
if [ "$FULL" = "1" ]; then
  SMOKE_ENV+=("STUDIO_SMOKE_FULL=1")
fi
run_step smoke_mcp env ${SMOKE_ENV[@]+"${SMOKE_ENV[@]}"} cargo test -p studio-mcp --test smoke -- --nocapture

# Gom các dòng SMOKE|<phim>|<bước>|<trạng thái>|<ms>|<chi tiết> do test in ra
SMOKE_LINES="$WORK/smoke-lines.txt"
sed -n 's/^.*\(SMOKE|.*\)$/\1/p' "$WORK/smoke_mcp.out" 2>/dev/null | sort >"$SMOKE_LINES"
FILMS=4
for step in mcp_stdio mo_luu png wav mp4; do
  pass=$(grep -c "^SMOKE|[^|]*|$step|PASS|" "$SMOKE_LINES")
  skip=$(grep -c "^SMOKE|[^|]*|$step|NOT_RUN|" "$SMOKE_LINES")
  fail=$(grep -c "^SMOKE|[^|]*|$step|FAIL|" "$SMOKE_LINES")
  note="$pass/$FILMS phim đạt, $skip chưa chạy, $fail trượt"
  if [ "$fail" -gt 0 ] || [ $((pass + skip)) -lt "$FILMS" ]; then
    record "smoke_$step" FAIL 0 "$note"
  elif [ "$skip" -gt 0 ]; then
    record "smoke_$step" NOT_RUN 0 "$note"
  else
    record "smoke_$step" PASS 0 "$note"
  fi
done
GV="$(grep '^SMOKE|generate_voiceover|' "$SMOKE_LINES" | head -n 1 | cut -d'|' -f4)"
if [ -n "$GV" ]; then
  record smoke_generate_voiceover_loi "$GV" 0 "generate_voiceover phải báo lỗi ngoài macOS"
else
  record smoke_generate_voiceover_loi N/A 0 "chỉ áp dụng trên Windows/Linux (test bị ignore trên macOS)"
fi

# ---------------- Đối chiếu phép chiếu với Blender thật (cổng M1) ----------------
BLENDER_BIN="${STUDIO_BLENDER:-}"
if [ -z "$BLENDER_BIN" ] && command -v blender >/dev/null 2>&1; then BLENDER_BIN="$(command -v blender)"; fi
if [ -z "$BLENDER_BIN" ] && [ -x /Applications/Blender.app/Contents/MacOS/Blender ]; then
  BLENDER_BIN=/Applications/Blender.app/Contents/MacOS/Blender
fi
if [ -n "$BLENDER_BIN" ] && command -v python3 >/dev/null 2>&1; then
  run_step blender_projection bash "$ROOT/tools/blender/check_projection.sh" "$BLENDER_BIN"
else
  record blender_projection NOT_RUN 0 "không thấy Blender (đặt STUDIO_BLENDER) hoặc python3"
fi

# ---------------- Tóm tắt ----------------
TOTAL=$(($(date +%s) - START))
FAILS=0
SKIPS=0
say ""
say "================ TÓM TẮT SMOKE M0 ($STAMP) ================"
# printf của bash đếm byte, không đếm ký tự có dấu → tiêu đề căn cột bằng khoảng trắng viết sẵn
say "Bước                           Kết quả    Giây  Ghi chú"
i=0
while [ "$i" -lt "${#STEP_NAMES[@]}" ]; do
  say "$(printf '%-30s %-8s %6s  %s' "${STEP_NAMES[$i]}" "${STEP_STATUS[$i]}" "${STEP_SECS[$i]}" "${STEP_NOTES[$i]}")"
  case "${STEP_STATUS[$i]}" in
    FAIL) FAILS=$((FAILS + 1)) ;;
    NOT_RUN) SKIPS=$((SKIPS + 1)) ;;
  esac
  i=$((i + 1))
done

say ""
say "Từng phim (từ tests/smoke.rs):"
if [ -s "$SMOKE_LINES" ]; then
  awk -F'|' '{ printf "  %-20s %-10s %-8s %9s  %s\n", $2, $3, $4, $5, $6 }' "$SMOKE_LINES" | tee -a "$LOG"
else
  say "  (không có dòng SMOKE nào — test smoke không chạy tới bước đầu)"
fi

say ""
say "Các dòng test result:"
for f in "$WORK"/*.out; do
  name="$(basename "$f" .out)"
  grep '^test result:' "$f" | sed "s/^/  [$name] /" | tee -a "$LOG"
done

say ""
if [ "$FAILS" -gt 0 ]; then
  say "KẾT QUẢ: TRƯỢT — $FAILS bước trượt, $SKIPS bước NOT_RUN, tổng ${TOTAL}s"
  CODE=1
elif [ "$SKIPS" -gt 0 ]; then
  say "KẾT QUẢ: ĐẠT CÁC BƯỚC ĐÃ CHẠY — còn $SKIPS bước NOT_RUN (chưa được kiểm), tổng ${TOTAL}s"
  if [ "$STRICT" = "1" ]; then CODE=2; else CODE=0; fi
else
  say "KẾT QUẢ: ĐẠT — mọi bước đã chạy và đạt, tổng ${TOTAL}s"
  CODE=0
fi
say "Log: $LOG"
rm -rf "$WORK"
exit "$CODE"
