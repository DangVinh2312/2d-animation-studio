#!/usr/bin/env bash
# Đối chiếu phép chiếu Rust với Blender thật (cổng M1) và kiểm rằng ca cài lỗi bị bắt.
#
# Dùng: tools/blender/check_projection.sh <đường dẫn Blender> [thư mục ra]
# Mã thoát: 0 = T03 tall/chibi khớp trong 1 px VÀ cả 4 ca cài lỗi đều trượt; 1 = sai kỳ vọng.
# Đầu ra mặc định: target/blender/check (ảnh render, blender_landmarks.json, compare.json).
set -u
BLENDER="${1:?cần đường dẫn Blender}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="${2:-$ROOT/target/blender/check}"
PY="${PYTHON:-python3}"
FIX="$ROOT/crates/studio-hybrid/fixtures/projection"
rm -rf "$OUT"
mkdir -p "$OUT"
"$BLENDER" --version | head -n 1
bad=0

run_case() { # run_case <tên> <tệp mốc đưa vào Blender> <tệp mốc Rust gốc> <kỳ vọng: pass|fail>
  local name="$1" input="$2" rust="$3" want="$4" rc
  if ! "$BLENDER" -b --factory-startup --python-exit-code 1 -P "$ROOT/tools/blender/build_stage.py" \
    -- "$input" "$OUT/$name" >"$OUT/$name.log" 2>&1; then
    echo "LỖI $name: Blender thoát khác 0 (xem $OUT/$name.log)"
    bad=1
    return
  fi
  "$PY" -I "$ROOT/tools/blender/compare.py" "$rust" "$OUT/$name/blender_landmarks.json" \
    --report "$OUT/$name/compare.json" | head -n 1
  rc=${PIPESTATUS[0]}
  if { [ "$want" = pass ] && [ "$rc" -eq 0 ]; } || { [ "$want" = fail ] && [ "$rc" -eq 1 ]; }; then
    echo "ĐÚNG KỲ VỌNG $name ($want, compare mã $rc)"
  else
    echo "SAI KỲ VỌNG $name: muốn $want, compare mã $rc"
    bad=1
  fi
}

for c in tall chibi; do
  run_case "t03-$c" "$FIX/t03-$c.landmarks.json" "$FIX/t03-$c.landmarks.json" pass
done
"$PY" -I "$ROOT/tools/blender/make_fault_cases.py" "$FIX/t03-tall.landmarks.json" "$OUT"
for f in swap_yz mirror_x quat_order off_by_one; do
  run_case "fault-$f" "$OUT/$f.json" "$FIX/t03-tall.landmarks.json" fail
done
[ "$bad" -eq 0 ] && echo "test result: ok. đối chiếu Blender đạt, 4/4 ca cài lỗi bị bắt"
exit "$bad"
