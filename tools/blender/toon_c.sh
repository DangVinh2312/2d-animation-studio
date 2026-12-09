#!/usr/bin/env bash
# Bản C (toon 3D, đối chứng chi phí — lộ trình M3.4) từ sân khấu Blender của build_stage.py.
# Dùng: tools/blender/toon_c.sh <blender> <stage.blend> <thư mục ra>
# Cần plugin "blender-agent-skills" (skill blender-stylized-npr: toon_setup.py); đặt
# BLENDER_SKILLS=<thư mục skills> nếu không ở vị trí mặc định của plugin cache.
# Đích: Blender 5.2+ (viền bằng Line Art qua toon_setup --line-art). Trên 4.x tự dùng Freestyle.
set -eu
BLENDER="${1:?blender}"; STAGE="${2:?stage.blend}"; OUT="${3:?thư mục ra}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SKILLS="${BLENDER_SKILLS:-$(ls -d "$HOME"/.claude*/plugins/cache/blender-agent-skills/blender-agent-skills/*/skills 2>/dev/null | sort | tail -n 1)}"
[ -f "$SKILLS/blender-stylized-npr/scripts/toon_setup.py" ] || { echo "không thấy toon_setup.py (đặt BLENDER_SKILLS)"; exit 2; }
mkdir -p "$OUT"
"$BLENDER" -b "$STAGE" --factory-startup --python-exit-code 1 -P "$ROOT/tools/blender/toon_c_prep.py" -- "$OUT/prep.blend"
MAJOR="$("$BLENDER" --version | head -n 1 | sed -E 's/^Blender ([0-9]+).*/\1/')"
LINE=(--outline 0)
[ "$MAJOR" -ge 5 ] && LINE=(--outline 0 --line-art --line-radius 0.004)
BLENDER_EXE="$BLENDER" python3 "$SKILLS/blender-core/scripts/run_in_blender.py" --blend "$OUT/prep.blend" \
  "$SKILLS/blender-stylized-npr/scripts/toon_setup.py" -- --bands 2 --rim 0.3 "${LINE[@]}" --save "$OUT/toon.blend"
"$BLENDER" -b "$OUT/toon.blend" --python-exit-code 1 -P "$ROOT/tools/blender/toon_c_render.py" -- "$OUT"
