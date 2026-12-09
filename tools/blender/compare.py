#!/usr/bin/env python3
"""So pixel mốc của Blender (hoặc tham chiếu Python) với mốc của Rust (Python thuần).

Chạy:
  python3 -I tools/blender/compare.py <rust landmarks.json> <blender_landmarks.json> \
      [--threshold 1.0] [--report report.json]

- <rust landmarks.json>: lược đồ `studio-hybrid/landmarks@1` (đầu ra export-landmarks của CLI).
- <blender_landmarks.json>: lược đồ `studio-hybrid/camera-landmarks@1`, do build_stage.py (nguồn
  "blender") hoặc reference_projection.py (nguồn "python-reference") ghi.

Ghép theo (khung, camera, phiên bản) và tên mốc. Sai lệch là khoảng cách Euclid theo pixel.
- Rust có pixel nhưng bên kia thiếu hoặc null: TRƯỢT (thiếu mốc).
- Rust null (ngoài near/far của Rust) nhưng bên kia có pixel: không so được, chỉ đếm `rustNull`.
- Kích thước ảnh của camera hai bên phải trùng.
Trượt nếu sai lệch tối đa > ngưỡng (mặc định 1 px, cổng M1 ở 1080p) hoặc có mốc thiếu.

Mã thoát: 0 đạt, 1 trượt, 2 lỗi đầu vào/cách dùng. Báo cáo một dòng JSON ra stdout (tất định).
"""

import json
import math
import sys

RUST_SCHEMA = "studio-hybrid/landmarks@1"
CAMERA_SCHEMA = "studio-hybrid/camera-landmarks@1"
DEFAULT_THRESHOLD_PX = 1.0


class CompareError(Exception):
    """Lỗi đầu vào của phép so."""


def load(path, schema):
    with open(path, "r", encoding="utf-8") as handle:
        doc = json.load(handle)
    if doc.get("schema") != schema:
        raise CompareError("%s: lược đồ phải là %s, gặp %r" % (path, schema, doc.get("schema")))
    return doc


def pixel(value):
    if value is None:
        return None
    if not isinstance(value, list) or len(value) != 2:
        raise CompareError("pixel không hợp lệ: %r" % (value,))
    return float(value[0]), float(value[1])


def percentile95(values):
    """Phân vị 95 theo thứ hạng gần nhất ceil(0,95·n) (cùng quy ước với Rust)."""
    if not values:
        return 0.0
    ordered = sorted(values)
    rank = max(int(math.ceil(0.95 * len(ordered))), 1)
    return ordered[rank - 1]


def compare(rust, other, threshold=DEFAULT_THRESHOLD_PX):
    sizes = {}
    for c in rust["cameras"]:
        sizes[(c["id"], c["version"])] = (c["image"]["width"], c["image"]["height"])
    for c in other["cameras"]:
        key = (c["id"], c["version"])
        mine = (c["image"]["width"], c["image"]["height"])
        if key in sizes and sizes[key] != mine:
            raise CompareError("camera %s@%s: kích thước ảnh khác nhau %r ≠ %r" % (key + (sizes[key], mine)))
    index = {}
    for f in other["frames"]:
        for v in f["views"]:
            index[(f["frame"], v["camera"], v["version"])] = v["pixels"]
    errors = []
    per_view = []
    worst = None
    missing = rust_null = failures = 0
    missing_views = []
    for f in rust["frames"]:
        for v in f["views"]:
            key = (f["frame"], v["camera"], v["version"])
            theirs = index.get(key)
            if theirs is None:
                missing_views.append("%s@%s khung %s" % (key[1], key[2], key[0]))
            view_max = 0.0
            view_missing = 0
            for name in sorted(v["pixels"]):
                p = pixel(v["pixels"][name])
                q = pixel(theirs.get(name)) if theirs is not None else None
                if p is None:
                    if q is not None:
                        rust_null += 1
                    continue
                if q is None:
                    missing += 1
                    failures += 1
                    view_missing += 1
                    continue
                err = math.hypot(p[0] - q[0], p[1] - q[1])
                if not err <= threshold:
                    failures += 1
                if worst is None or err > worst["px"]:
                    worst = {"px": err, "frame": f["frame"], "camera": v["camera"], "landmark": name}
                view_max = max(view_max, err)
                errors.append(err)
            per_view.append({"frame": f["frame"], "camera": v["camera"], "version": v["version"],
                             "maxPx": view_max, "missing": view_missing})
    passed = failures == 0 and len(errors) > 0 and not missing_views
    return {
        "source": other.get("source"),
        "take": rust.get("take"),
        "thresholdPx": threshold,
        "compared": len(errors),
        "missing": missing,
        "missingViews": missing_views,
        "rustNull": rust_null,
        "failures": failures,
        "maxPx": max(errors) if errors else 0.0,
        "p95Px": percentile95(errors),
        "worst": worst,
        "perView": per_view,
        "passed": passed,
    }


def main(argv):
    args = list(argv[1:])
    threshold = DEFAULT_THRESHOLD_PX
    report_path = None
    try:
        if "--threshold" in args:
            i = args.index("--threshold")
            threshold = float(args[i + 1])
            del args[i:i + 2]
        if "--report" in args:
            i = args.index("--report")
            report_path = args[i + 1]
            del args[i:i + 2]
        if len(args) != 2 or not threshold > 0.0:
            raise CompareError("cách dùng: compare.py <rust landmarks.json> <blender_landmarks.json> "
                               "[--threshold PX] [--report FILE]")
        rust = load(args[0], RUST_SCHEMA)
        other = load(args[1], CAMERA_SCHEMA)
        result = compare(rust, other, threshold)
    except (OSError, ValueError, KeyError, TypeError, IndexError, CompareError) as err:
        sys.stderr.write("compare: lỗi: %s\n" % (err,))
        return 2
    if report_path:
        with open(report_path, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(json.dumps(result, ensure_ascii=False, sort_keys=True, indent=1) + "\n")
    summary = {k: result[k] for k in ("source", "take", "compared", "missing", "rustNull",
                                      "failures", "maxPx", "p95Px", "worst", "passed")}
    sys.stdout.write(json.dumps(summary, ensure_ascii=False, sort_keys=True) + "\n")
    sys.stderr.write("compare: %s — tối đa %.3e px, p95 %.3e px (ngưỡng %g px)\n"
                     % ("ĐẠT" if result["passed"] else "TRƯỢT", result["maxPx"], result["p95Px"], threshold))
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
