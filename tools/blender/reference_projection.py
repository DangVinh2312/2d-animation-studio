#!/usr/bin/env python3
"""Tham chiếu phép chiếu ĐỘC LẬP theo mô hình camera của Blender (Python thuần).

Mục đích: kiểm chéo phép chiếu của Rust (`studio_hybrid::projection`) mà không cần
Blender. Công thức được viết lại từ tài liệu Blender về camera (Camera Properties:
Lens, Sensor Fit, Shift, Orthographic Scale) và từ hành vi của
`bpy_extras.object_utils.world_to_camera_view`, KHÔNG dựa vào mã Rust.

Chỉ đọc từ landmarks.json (lược đồ `studio-hybrid/landmarks@1`):
  - `cameras[]`: kind, image{width,height}, orthographic.orthoScale,
    perspective.{lensMm, sensorWidthMm, shiftX, shiftY};
  - `frames[].world`: tọa độ thế giới của mốc;
  - `frames[].views[]`: camera, version, shot, position, quaternionXyzw.
Các trường `pixels`, `depth`, `heightPx`, `tolerancePx` của Rust bị BỎ QUA.

Chạy (không cần thư viện ngoài):
  python3 -I tools/blender/reference_projection.py <landmarks.json> <reference_landmarks.json>

Mô hình camera Blender (pixel aspect 1, resolution_percentage 100):
  - Camera nhìn −Z cục bộ, +Y cục bộ là phía trên ảnh, +X cục bộ là bên phải ảnh.
    Điểm trong hệ camera: p = Rᵀ (X − C), với R là ma trận quay của quaternion camera.
    Độ sâu d = −p.z.
  - Sensor fit: AUTO chọn chiều NGANG khi W ≥ H, ngược lại chiều DỌC; HORIZONTAL và
    VERTICAL cố định. Gọi `viewfac` là số pixel của chiều được chọn (W hoặc H).
  - Kích thước cảm biến dùng cho phối cảnh: `sensor_height` khi fit là VERTICAL (tường
    minh), còn lại (HORIZONTAL hoặc AUTO) là `sensor_width`. Với AUTO, độ rộng cảm biến
    áp vào chiều DÀI hơn của ảnh.
  - Phối cảnh: chiều được chọn bao trọn cảm biến ở tiêu cự `lens`, nên số pixel trên một
    đơn vị ở độ sâu 1 là k = viewfac · lens / sensor.
      u = W/2 − shift_x · viewfac + k · p.x / d
      v = H/2 + shift_y · viewfac − k · p.y / d          (v tính từ mép TRÊN, Y xuống)
  - Trực giao: chiều được chọn bao trọn `ortho_scale` mét, k = viewfac / ortho_scale.
      u = W/2 − shift_x · viewfac + k · p.x
      v = H/2 + shift_y · viewfac − k · p.y
  - `world_to_camera_view` trả (x, y, z) với x, y ∈ [0, 1] từ góc DƯỚI-trái khung, z = d.
    Đổi sang pixel gốc trên-trái: u = x · W, v = (1 − y) · H.
  - Phối cảnh với d ≤ 0 (điểm sau hoặc trên mặt phẳng camera): không chiếu được → null.

Đầu ra là JSON tất định (khóa sắp xếp, số in dạng repr ngắn nhất của Python), cùng
hình dạng với `blender_landmarks.json` do build_stage.py ghi, để compare.py dùng chung.
"""

import json
import math
import sys

SCHEMA_IN = "studio-hybrid/landmarks@1"
SCHEMA_OUT = "studio-hybrid/camera-landmarks@1"
SOURCE = "python-reference"

FIT_AUTO = "AUTO"
FIT_HORIZONTAL = "HORIZONTAL"
FIT_VERTICAL = "VERTICAL"

# Sensor fit mà build_stage.py đặt cho từng loại camera. Phối cảnh dùng HORIZONTAL như
# lược đồ landmarks@1 khai báo; trực giao dùng AUTO để `orthoScale` phủ chiều dài hơn.
DEFAULT_FIT = {"orthographic": FIT_AUTO, "perspective": FIT_HORIZONTAL}
SENSOR_HEIGHT_DEFAULT_MM = 24.0


class ReferenceError(Exception):
    """Lỗi dữ liệu đầu vào của tham chiếu."""


def quat_xyzw_to_matrix(q):
    """Ma trận quay 3×3 (hàng) từ quaternion [x, y, z, w]; chuẩn hóa trước."""
    if len(q) != 4:
        raise ReferenceError("quaternion phải có 4 thành phần [x, y, z, w]")
    x, y, z, w = (float(c) for c in q)
    n = math.sqrt(x * x + y * y + z * z + w * w)
    if not n > 0.0 or not math.isfinite(n):
        raise ReferenceError("quaternion có độ dài 0 hoặc không hữu hạn")
    x, y, z, w = x / n, y / n, z / n, w / n
    return (
        (1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)),
        (2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)),
        (2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)),
    )


def world_to_camera(rot, position, point):
    """p = Rᵀ (X − C): tọa độ của điểm trong hệ camera."""
    dx = float(point[0]) - float(position[0])
    dy = float(point[1]) - float(position[1])
    dz = float(point[2]) - float(position[2])
    return (
        rot[0][0] * dx + rot[1][0] * dy + rot[2][0] * dz,
        rot[0][1] * dx + rot[1][1] * dy + rot[2][1] * dz,
        rot[0][2] * dx + rot[1][2] * dy + rot[2][2] * dz,
    )


def resolve_fit(fit, width, height):
    """Chiều được chọn của sensor fit: 'H' (ngang) hoặc 'V' (dọc)."""
    if fit == FIT_HORIZONTAL:
        return "H"
    if fit == FIT_VERTICAL:
        return "V"
    if fit == FIT_AUTO:
        return "H" if width >= height else "V"
    raise ReferenceError("sensor fit không hợp lệ: %r" % (fit,))


class BlenderCamera:
    """Tham số camera theo đúng các thuộc tính `bpy.types.Camera` sẽ được đặt."""

    def __init__(self, entry, fit=None):
        self.id = entry["id"]
        self.version = entry["version"]
        self.shot = entry.get("shot")
        self.kind = entry["kind"]
        image = entry["image"]
        self.width = int(image["width"])
        self.height = int(image["height"])
        if self.width <= 0 or self.height <= 0:
            raise ReferenceError("camera %s: kích thước ảnh phải dương" % self.id)
        if self.kind not in DEFAULT_FIT:
            raise ReferenceError("camera %s: loại không hỗ trợ %r" % (self.id, self.kind))
        self.fit = fit or DEFAULT_FIT[self.kind]
        axis = resolve_fit(self.fit, self.width, self.height)
        self.viewfac = float(self.width if axis == "H" else self.height)
        if self.kind == "orthographic":
            ortho = entry.get("orthographic") or {}
            self.ortho_scale = float(ortho["orthoScale"])
            if not self.ortho_scale > 0.0:
                raise ReferenceError("camera %s: orthoScale phải dương" % self.id)
            self.shift_x = float(ortho.get("shiftX", 0.0))
            self.shift_y = float(ortho.get("shiftY", 0.0))
            self.scale = self.viewfac / self.ortho_scale
        else:
            persp = entry.get("perspective") or {}
            self.lens = float(persp["lensMm"])
            self.sensor_width = float(persp["sensorWidthMm"])
            self.sensor_height = float(persp.get("sensorHeightMm", SENSOR_HEIGHT_DEFAULT_MM))
            self.shift_x = float(persp.get("shiftX", 0.0))
            self.shift_y = float(persp.get("shiftY", 0.0))
            if not (self.lens > 0.0 and self.sensor_width > 0.0):
                raise ReferenceError("camera %s: lensMm và sensorWidthMm phải dương" % self.id)
            if persp.get("squarePixels") is False:
                raise ReferenceError("camera %s: chỉ hỗ trợ pixel vuông" % self.id)
            sensor = self.sensor_height if self.fit == FIT_VERTICAL else self.sensor_width
            self.scale = self.viewfac * self.lens / sensor
        self.center_u = self.width / 2.0 - self.shift_x * self.viewfac
        self.center_v = self.height / 2.0 + self.shift_y * self.viewfac

    def project(self, rot, position, point):
        """(pixel [u, v] hoặc None, độ sâu d)."""
        p = world_to_camera(rot, position, point)
        depth = -p[2]
        if self.kind == "perspective":
            if not depth > 0.0:
                return None, depth
            x, y = p[0] / depth, p[1] / depth
        else:
            x, y = p[0], p[1]
        return [self.center_u + self.scale * x, self.center_v - self.scale * y], depth

    def describe(self):
        out = {
            "id": self.id,
            "version": self.version,
            "shot": self.shot,
            "kind": self.kind,
            "image": {"width": self.width, "height": self.height},
            "sensorFit": self.fit,
            "shiftX": self.shift_x,
            "shiftY": self.shift_y,
        }
        if self.kind == "orthographic":
            out["orthoScale"] = self.ortho_scale
        else:
            out["lensMm"] = self.lens
            out["sensorWidthMm"] = self.sensor_width
        return out


def reference(doc):
    """Tính pixel tham chiếu cho mọi mốc, mọi khung, mọi góc nhìn."""
    if doc.get("schema") != SCHEMA_IN:
        raise ReferenceError("lược đồ đầu vào phải là %s, gặp %r" % (SCHEMA_IN, doc.get("schema")))
    cameras = {}
    for entry in doc["cameras"]:
        key = (entry["id"], entry["version"])
        if key in cameras:
            raise ReferenceError("camera trùng: %s@%s" % key)
        cameras[key] = BlenderCamera(entry)
    frames = []
    for frame in doc["frames"]:
        world = frame["world"]
        views = []
        for view in frame["views"]:
            key = (view["camera"], view["version"])
            if key not in cameras:
                raise ReferenceError("khung %s: camera %s@%s không khai báo" % ((frame["frame"],) + key))
            cam = cameras[key]
            rot = quat_xyzw_to_matrix(view["quaternionXyzw"])
            pixels = {}
            depth = {}
            for name in sorted(world):
                px, d = cam.project(rot, view["position"], world[name])
                pixels[name] = px
                depth[name] = d
            views.append({
                "camera": view["camera"],
                "version": view["version"],
                "shot": view.get("shot"),
                "pixels": pixels,
                "depth": depth,
            })
        frames.append({"frame": frame["frame"], "views": views})
    return {
        "schema": SCHEMA_OUT,
        "source": SOURCE,
        "take": doc.get("take"),
        "scene": doc.get("scene"),
        "pixelConvention": "gốc trên-trái, Y xuống, tọa độ liên tục; u = x·W, v = (1 − y)·H "
                           "từ world_to_camera_view",
        "cameras": [cameras[k].describe() for k in sorted(cameras)],
        "frames": frames,
    }


def dumps(value):
    return json.dumps(value, ensure_ascii=False, sort_keys=True, indent=1) + "\n"


def main(argv):
    if len(argv) != 3:
        sys.stderr.write("cách dùng: reference_projection.py <landmarks.json> <reference_landmarks.json>\n")
        return 1
    try:
        with open(argv[1], "r", encoding="utf-8") as handle:
            doc = json.load(handle)
        out = reference(doc)
    except (OSError, ValueError, KeyError, TypeError, ReferenceError) as err:
        sys.stderr.write("reference_projection: lỗi: %s\n" % (err,))
        return 1
    with open(argv[2], "w", encoding="utf-8", newline="\n") as handle:
        handle.write(dumps(out))
    count = sum(len(v["pixels"]) for f in out["frames"] for v in f["views"])
    sys.stderr.write("reference_projection: %d mốc × góc nhìn → %s\n" % (count, argv[2]))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
