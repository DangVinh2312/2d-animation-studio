"""Sân khấu Blender tối giản cho đối chiếu phép chiếu M0/M1 (Blender 4.2 LTS).

Chạy:
  blender -b --factory-startup --python-exit-code 1 -P tools/blender/build_stage.py -- \
      <landmarks.json> <out_dir>

`--python-exit-code 1` là BẮT BUỘC: không có cờ này Blender trả mã thoát 0 cả khi script ném lỗi.
Script xóa `blender_landmarks.json` cũ trước khi dựng, nên một lần chạy hỏng không để lại kết quả
cũ trông như đạt.

Đầu vào: tệp `studio-hybrid/landmarks@1` do `studio-mcp --project <dir> hybrid export-landmarks`
ghi (hoặc tệp trong `crates/studio-hybrid/fixtures/projection/`).

Đầu ra trong <out_dir>:
  stage.blend                           cảnh đã dựng (khóa hình ở các khung của tệp mốc)
  render/<camera>/frame-NNNN.png        ảnh màu phẳng (Workbench, Flat, không khử răng cưa)
  blender_landmarks.json                pixel của mọi mốc theo world_to_camera_view

Quy đổi hệ trục (TƯỜNG MINH, không có phép xoay ẩn):
  - Thế giới của studio: tay phải, mét, Z lên, nhân vật nghỉ nhìn +Y, +X là bên phải cơ thể.
    Blender cũng tay phải, Z lên, đơn vị mét → tọa độ (x, y, z) dùng NGUYÊN, không đổi trục.
  - Camera của studio nhìn −Z cục bộ, +Y cục bộ là phía trên ảnh, +X cục bộ bên phải ảnh — trùng
    quy ước đối tượng camera của Blender → quaternion dùng nguyên, KHÔNG nhân thêm phép xoay.
  - Quaternion của studio là [x, y, z, w]; `rotation_quaternion` của Blender là (w, x, y, z).
  - Pixel: world_to_camera_view trả (x, y) chuẩn hóa gốc DƯỚI-trái và z = độ sâu (−z camera);
    pixel gốc trên-trái, Y xuống: u = x·W, v = (1 − y)·H.

Tham số camera (pixel vuông, pixel_aspect 1, resolution_percentage 100):
  - Trực giao: type 'ORTHO', sensor_fit 'AUTO', ortho_scale = orthoScale (chiều DÀI hơn của ảnh
    phủ ortho_scale mét), clip_start = near, clip_end = far.
  - Phối cảnh: type 'PERSP', lens_unit 'MILLIMETERS', sensor_fit 'HORIZONTAL', sensor_width 36,
    lens = fx·36/W, shift_x = (W/2 − cx)/W, shift_y = (cy − H/2)/W (với fit HORIZONTAL, shift
    tính theo bề NGANG W). Giá trị suy từ fx/cx/cy là nguồn; lensMm/shiftX/shiftY của tệp mốc
    chỉ được đối chiếu và ghi cảnh báo nếu lệch. Cần fx = fy (pixel vuông).

Chỉ dùng bpy, mathutils, bpy_extras của Blender 4.2 và thư viện chuẩn của Python. Lưới hình
được tạo bằng `Mesh.from_pydata` (không dùng bpy.ops để tạo hình), nên chạy được ở chế độ nền.
"""

import json
import math
import os
import sys

import bpy
from bpy_extras.object_utils import world_to_camera_view
from mathutils import Matrix, Quaternion, Vector

SCHEMA_IN = "studio-hybrid/landmarks@1"
SCHEMA_OUT = "studio-hybrid/camera-landmarks@1"
SENSOR_WIDTH_MM = 36.0
PARAM_EPS = 1e-9

# Màu sRGB (giống sơ đồ của renderer Rust khi có).
COLORS = {
    "floor": "#e6e6e6",
    "box": "#ffe1ac",
    "prop": "#c8a27a",
    "socket": "#3a3a3a",
    "actors": ["#89d1bc", "#a2c3eb", "#e3a6c8", "#c9c27a"],
    "background": "#ffffff",
}

# Khung xương tối giản của biped (chỉ nối khi cả hai đầu có trong tệp mốc).
BONE_LINKS = [
    ("root", "hips"),
    ("hips", "chest"),
    ("chest", "head"),
    ("chest", "shoulder.L"),
    ("shoulder.L", "elbow.L"),
    ("elbow.L", "wrist.L"),
    ("chest", "shoulder.R"),
    ("shoulder.R", "elbow.R"),
    ("elbow.R", "wrist.R"),
    ("hips", "hip.L"),
    ("hip.L", "knee.L"),
    ("knee.L", "ankle.L"),
    ("hips", "hip.R"),
    ("hip.R", "knee.R"),
    ("knee.R", "ankle.R"),
]
# Socket nối vào khớp (đầu bàn tay, gót, mũi chân).
SOCKET_LINKS = [
    ("wrist.L", "grip.L"),
    ("wrist.R", "grip.R"),
    ("ankle.L", "heel.L"),
    ("ankle.L", "toe.L"),
    ("ankle.R", "heel.R"),
    ("ankle.R", "toe.R"),
]


class StageError(Exception):
    """Lỗi dữ liệu đầu vào của sân khấu."""


def log(msg):
    sys.stderr.write("build_stage: %s\n" % msg)


def parse_args(argv):
    if "--" not in argv:
        raise StageError("thiếu '--': blender -b -P build_stage.py -- <landmarks.json> <out_dir>")
    rest = argv[argv.index("--") + 1:]
    if len(rest) != 2:
        raise StageError("cần đúng hai tham số: <landmarks.json> <out_dir>")
    return rest[0], rest[1]


def srgb_to_linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def color(hex_rgb, linear=False):
    h = hex_rgb.lstrip("#")
    rgb = [int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4)]
    if linear:
        rgb = [srgb_to_linear(c) for c in rgb]
    return (rgb[0], rgb[1], rgb[2], 1.0)


def quat_wxyz(q_xyzw):
    """Đổi [x, y, z, w] của studio sang Quaternion((w, x, y, z)) của Blender."""
    x, y, z, w = (float(c) for c in q_xyzw)
    q = Quaternion((w, x, y, z))
    q.normalize()
    return q


# ---------------------------------------------------------------------------------------------
# Lưới hình đơn vị (không dùng bpy.ops)


def mesh_box(name):
    """Hộp đơn vị [-0.5, 0.5]^3."""
    verts = [((i & 1) - 0.5, ((i >> 1) & 1) - 0.5, ((i >> 2) & 1) - 0.5) for i in range(8)]
    faces = [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)]
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(verts, [], faces)
    mesh.update()
    return mesh


def mesh_cylinder(name, segments=12):
    """Trụ bán kính 1 dọc +Z từ z = 0 tới z = 1."""
    verts = []
    for z in (0.0, 1.0):
        for i in range(segments):
            a = 2.0 * math.pi * i / segments
            verts.append((math.cos(a), math.sin(a), z))
    faces = [(i, (i + 1) % segments, segments + (i + 1) % segments, segments + i)
             for i in range(segments)]
    faces.append(tuple(reversed(range(segments))))
    faces.append(tuple(range(segments, 2 * segments)))
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(verts, [], faces)
    mesh.update()
    return mesh


def mesh_sphere(name, rings=8, segments=12):
    """Cầu bán kính 1 tâm gốc."""
    verts = [(0.0, 0.0, -1.0)]
    for r in range(1, rings):
        phi = math.pi * r / rings - math.pi / 2.0
        for s in range(segments):
            th = 2.0 * math.pi * s / segments
            verts.append((math.cos(phi) * math.cos(th), math.cos(phi) * math.sin(th), math.sin(phi)))
    verts.append((0.0, 0.0, 1.0))
    top = len(verts) - 1
    faces = []
    for s in range(segments):
        faces.append((0, 1 + (s + 1) % segments, 1 + s))
    for r in range(rings - 2):
        a, b = 1 + r * segments, 1 + (r + 1) * segments
        for s in range(segments):
            t = (s + 1) % segments
            faces.append((a + s, a + t, b + t, b + s))
    last = 1 + (rings - 2) * segments
    for s in range(segments):
        faces.append((last + s, last + (s + 1) % segments, top))
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(verts, [], faces)
    mesh.update()
    return mesh


def new_object(name, data, collection, rgba=None):
    obj = bpy.data.objects.new(name, data)
    collection.objects.link(obj)
    obj.rotation_mode = "QUATERNION"
    if rgba is not None:
        obj.color = rgba
    return obj


def key_transform(obj, frame):
    for path in ("location", "rotation_quaternion", "scale"):
        obj.keyframe_insert(data_path=path, frame=frame)


def place_segment(obj, a, b, radius):
    """Đặt trụ đơn vị nối a → b."""
    d = b - a
    length = d.length
    obj.location = a
    if length > 1e-9:
        obj.rotation_quaternion = Vector((0.0, 0.0, 1.0)).rotation_difference(d)
    else:
        obj.rotation_quaternion = Quaternion((1.0, 0.0, 0.0, 0.0))
    obj.scale = (radius, radius, max(length, 1e-6))


# ---------------------------------------------------------------------------------------------
# Đọc tệp mốc


def load_landmarks(path):
    with open(path, "r", encoding="utf-8") as handle:
        doc = json.load(handle)
    if doc.get("schema") != SCHEMA_IN:
        raise StageError("lược đồ phải là %s, gặp %r" % (SCHEMA_IN, doc.get("schema")))
    if not doc.get("frames"):
        raise StageError("tệp mốc không có khung nào")
    cams = {}
    for c in doc["cameras"]:
        key = (c["id"], c["version"])
        if key in cams:
            raise StageError("camera %s@%s xuất hiện với nhiều kích thước ảnh" % key)
        cams[key] = c
    return doc, cams


def owners(doc):
    """Diễn viên (chủ của mốc `/bone/`) và đạo cụ (các chủ mốc còn lại) theo khung đầu."""
    names = sorted(doc["frames"][0]["world"])
    actors = sorted({n.split("/")[0] for n in names if n.split("/")[1:2] == ["bone"]})
    props = sorted({n.split("/")[0] for n in names} - set(actors))
    return actors, props


# ---------------------------------------------------------------------------------------------
# Camera


def camera_settings(entry):
    """Tham số Blender suy từ nội tham; trả (dict tham số, danh sách cảnh báo)."""
    w, h = int(entry["image"]["width"]), int(entry["image"]["height"])
    warnings = []
    if entry["kind"] == "orthographic":
        ortho = entry["orthographic"]
        scale = float(ortho["height"]) * max(w, h) / h
        if abs(scale - float(ortho["orthoScale"])) > PARAM_EPS * max(1.0, scale):
            warnings.append("orthoScale %r khác giá trị suy từ height %r" % (ortho["orthoScale"], scale))
        params = {"type": "ORTHO", "sensor_fit": "AUTO", "ortho_scale": scale,
                  "shift_x": 0.0, "shift_y": 0.0}
    elif entry["kind"] == "perspective":
        p = entry["perspective"]
        fx, fy, cx, cy = float(p["fx"]), float(p["fy"]), float(p["cx"]), float(p["cy"])
        if abs(fx - fy) > PARAM_EPS * max(1.0, fx):
            raise StageError("camera %s: fx ≠ fy, Blender cần pixel vuông" % entry["id"])
        lens = fx * SENSOR_WIDTH_MM / w
        shift_x = (0.5 * w - cx) / w
        shift_y = (cy - 0.5 * h) / w
        for key, mine in (("lensMm", lens), ("shiftX", shift_x), ("shiftY", shift_y)):
            if key in p and abs(float(p[key]) - mine) > PARAM_EPS * max(1.0, abs(mine)):
                warnings.append("%s của tệp mốc %r khác giá trị suy từ nội tham %r" % (key, p[key], mine))
        params = {"type": "PERSP", "sensor_fit": "HORIZONTAL", "sensor_width": SENSOR_WIDTH_MM,
                  "lens": lens, "shift_x": shift_x, "shift_y": shift_y}
    else:
        raise StageError("camera %s: loại không hỗ trợ %r" % (entry["id"], entry["kind"]))
    params["clip_start"] = float(entry["near"])
    params["clip_end"] = float(entry["far"])
    return params, warnings


def build_camera(entry, collection):
    params, warnings = camera_settings(entry)
    data = bpy.data.cameras.new(entry["id"])
    data.type = params["type"]
    data.sensor_fit = params["sensor_fit"]
    if params["type"] == "ORTHO":
        data.ortho_scale = params["ortho_scale"]
    else:
        data.lens_unit = "MILLIMETERS"
        data.sensor_width = params["sensor_width"]
        data.lens = params["lens"]
    data.shift_x = params["shift_x"]
    data.shift_y = params["shift_y"]
    data.clip_start = params["clip_start"]
    data.clip_end = params["clip_end"]
    obj = new_object(entry["id"], data, collection)
    for w in warnings:
        log("cảnh báo camera %s: %s" % (entry["id"], w))
    return obj, params, warnings


def describe_camera(entry, obj, warnings):
    """Tham số ĐỌC LẠI từ dữ liệu camera Blender (không phải giá trị dự định)."""
    data = obj.data
    out = {
        "id": entry["id"],
        "version": entry["version"],
        "shot": entry.get("shot"),
        "kind": entry["kind"],
        "image": {"width": int(entry["image"]["width"]), "height": int(entry["image"]["height"])},
        "sensorFit": data.sensor_fit,
        "shiftX": data.shift_x,
        "shiftY": data.shift_y,
        "warnings": warnings,
    }
    if data.type == "ORTHO":
        out["orthoScale"] = data.ortho_scale
    else:
        out["lensMm"] = data.lens
        out["sensorWidthMm"] = data.sensor_width
    return out


# ---------------------------------------------------------------------------------------------
# Cảnh


def setup_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "FLAT"
    scene.display.shading.color_type = "OBJECT"
    scene.display.shading.show_shadows = False
    scene.display.shading.show_cavity = False
    scene.display.shading.show_object_outline = False
    scene.display.render_aa = "OFF"
    scene.view_settings.view_transform = "Standard"
    scene.view_settings.look = "None"
    scene.render.resolution_percentage = 100
    scene.render.pixel_aspect_x = 1.0
    scene.render.pixel_aspect_y = 1.0
    scene.render.use_border = False
    scene.render.film_transparent = False
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGB"
    scene.render.image_settings.color_depth = "8"
    world = bpy.data.worlds.new("World")
    world.color = color(COLORS["background"], linear=True)[:3]
    scene.world = world
    scene.unit_settings.system = "METRIC"
    scene.unit_settings.scale_length = 1.0
    return scene


def build_stage(doc, cams, out_dir):
    scene = setup_scene()
    root = scene.collection
    frames = doc["frames"]
    world0 = frames[0]["world"]
    actors, props = owners(doc)
    log("diễn viên %s, đạo cụ %s, %d khung" % (actors, props, len(frames)))

    # Mốc: một Empty cho mỗi tên mốc; pixel đọc từ matrix_world của Empty.
    marks = bpy.data.collections.new("landmarks")
    root.children.link(marks)
    empties = {}
    for name in sorted(world0):
        e = new_object("LM:" + name, None, marks)
        e.empty_display_type = "PLAIN_AXES"
        e.empty_display_size = 0.02
        empties[name] = e

    # Sàn: mặt z = 0 (quy ước sàn XY của studio), đủ rộng quanh mọi mốc.
    xs = [p[0] for f in frames for p in f["world"].values()]
    ys = [p[1] for f in frames for p in f["world"].values()]
    span = max(max(xs) - min(xs), max(ys) - min(ys), 1.0) + 4.0
    floor = new_object("floor", mesh_box("floor"), root, color(COLORS["floor"], linear=True))
    floor.location = (0.5 * (max(xs) + min(xs)), 0.5 * (max(ys) + min(ys)), -0.005)
    floor.scale = (span, span, 0.01)

    # Diễn viên: cầu ở khớp, trụ nối khớp, cầu đầu, khối nhỏ ở socket.
    figures = []
    for i, actor in enumerate(actors):
        rgba = color(COLORS["actors"][i % len(COLORS["actors"])], linear=True)
        coll = bpy.data.collections.new(actor)
        root.children.link(coll)
        bones = sorted(k.split("/", 2)[2] for k in world0 if k.startswith(actor + "/bone/"))
        sockets = sorted(k.split("/", 2)[2] for k in world0 if k.startswith(actor + "/socket/"))
        joints = {b: new_object("%s.%s" % (actor, b), mesh_sphere(actor + "." + b), coll, rgba)
                  for b in bones}
        nubs = {s: new_object("%s.socket.%s" % (actor, s), mesh_box(actor + ".s." + s), coll,
                              color(COLORS["socket"], linear=True)) for s in sockets}
        links = []
        for a, b in BONE_LINKS:
            if a in joints and b in joints:
                links.append(("bone", a, "bone", b))
        for a, s in SOCKET_LINKS:
            if a in joints and s in nubs:
                links.append(("bone", a, "socket", s))
        segs = []
        for lk in links:
            label = "%s.%s-%s" % (actor, lk[1], lk[3])
            segs.append((lk, new_object(label, mesh_cylinder(label), coll, rgba)))
        figures.append((actor, joints, nubs, segs))

    # Đạo cụ: hộp dựng từ 8 góc (bit 0/1/2 → +x/+y/+z của hộp va chạm). Bàn xuất hiện ở đây khi take
    # có đạo cụ bàn; tệp mốc chỉ mang đạo cụ của take.
    boxes = []
    for p in props:
        if all(("%s/corner/%d" % (p, i)) in world0 for i in range(8)):
            hexc = COLORS["box"] if p == "box" else COLORS["prop"]
            boxes.append((p, new_object(p, mesh_box(p), root, color(hexc, linear=True))))

    # Camera.
    cam_coll = bpy.data.collections.new("cameras")
    root.children.link(cam_coll)
    cam_objs = {}
    described = []
    for key in sorted(cams):
        obj, params, warnings = build_camera(cams[key], cam_coll)
        cam_objs[key] = obj
        described.append(describe_camera(cams[key], obj, warnings))

    frame_numbers = [int(f["frame"]) for f in frames]
    scene.frame_start = min(frame_numbers)
    scene.frame_end = max(frame_numbers)
    render_dir = os.path.join(out_dir, "render")
    out_frames = []
    renders = []
    for f in frames:
        fn = int(f["frame"])
        scene.frame_set(fn)
        world = f["world"]
        for name, e in empties.items():
            if name not in world:
                raise StageError("khung %d thiếu mốc %s" % (fn, name))
            e.location = Vector(world[name])
            e.keyframe_insert(data_path="location", frame=fn)
        for actor, joints, nubs, segs in figures:
            def wp(kind, n, actor=actor):
                return Vector(world["%s/%s/%s" % (actor, kind, n)])

            head_h = 0.0
            if "head" in joints:
                head_h = world["%s/bone/head" % actor][2]
            unit = max(head_h, 0.5)
            for b, obj in joints.items():
                obj.location = wp("bone", b)
                r = 0.075 * unit if b == "head" else 0.022 * unit
                obj.scale = (r, r, r)
                key_transform(obj, fn)
            for s, obj in nubs.items():
                obj.location = wp("socket", s)
                obj.scale = (0.025 * unit,) * 3
                key_transform(obj, fn)
            for (ka, a, kb, b), obj in segs:
                place_segment(obj, wp(ka, a), wp(kb, b), 0.014 * unit)
                key_transform(obj, fn)
        for p, obj in boxes:
            c = [Vector(world["%s/corner/%d" % (p, i)]) for i in range(8)]
            ex, ey, ez = c[1] - c[0], c[2] - c[0], c[4] - c[0]
            m = Matrix((ex.normalized(), ey.normalized(), ez.normalized())).transposed()
            obj.location = sum(c, Vector((0.0, 0.0, 0.0))) / 8.0
            obj.rotation_quaternion = m.to_quaternion()
            obj.scale = (ex.length, ey.length, ez.length)
            key_transform(obj, fn)

        views_out = []
        for view in f["views"]:
            key = (view["camera"], view["version"])
            if key not in cam_objs:
                raise StageError("khung %d: camera %s@%s không khai báo" % ((fn,) + key))
            cam = cam_objs[key]
            entry = cams[key]
            cam.location = Vector(view["position"])
            cam.rotation_quaternion = quat_wxyz(view["quaternionXyzw"])
            key_transform(cam, fn)
            w, h = int(entry["image"]["width"]), int(entry["image"]["height"])
            scene.render.resolution_x = w
            scene.render.resolution_y = h
            scene.camera = cam
            bpy.context.view_layer.update()
            pixels, depth = {}, {}
            for name in sorted(empties):
                co = empties[name].matrix_world.translation
                ndc = world_to_camera_view(scene, cam, co)
                d = float(ndc.z)
                if cam.data.type == "PERSP" and not d > 0.0:
                    pixels[name] = None
                else:
                    pixels[name] = [float(ndc.x) * w, (1.0 - float(ndc.y)) * h]
                depth[name] = d
            views_out.append({
                "camera": view["camera"],
                "version": view["version"],
                "shot": view.get("shot"),
                "pixels": pixels,
                "depth": depth,
            })
            path = os.path.join(render_dir, view["camera"], "frame-%04d.png" % fn)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            scene.render.filepath = path
            bpy.ops.render.render(write_still=True)
            renders.append(os.path.relpath(path, out_dir).replace(os.sep, "/"))
            log("khung %d camera %s → %s" % (fn, view["camera"], path))
        out_frames.append({"frame": fn, "views": views_out})

    blend = os.path.join(out_dir, "stage.blend")
    bpy.ops.wm.save_as_mainfile(filepath=blend)
    return {
        "schema": SCHEMA_OUT,
        "source": "blender",
        "blenderVersion": bpy.app.version_string,
        "take": doc.get("take"),
        "scene": doc.get("scene"),
        "pixelConvention": "gốc trên-trái, Y xuống, tọa độ liên tục; u = x·W, v = (1 − y)·H "
                           "từ world_to_camera_view",
        "cameras": described,
        "frames": out_frames,
        "renders": renders,
        "blend": "stage.blend",
    }


def main():
    path = None
    try:
        landmarks_path, out_dir = parse_args(sys.argv)
        path = os.path.join(out_dir, "blender_landmarks.json")
        # Kết quả cũ không được sống sót qua một lần chạy hỏng.
        if os.path.exists(path):
            os.remove(path)
        doc, cams = load_landmarks(landmarks_path)
        os.makedirs(out_dir, exist_ok=True)
        out = build_stage(doc, cams, os.path.abspath(out_dir))
    except (OSError, ValueError, KeyError, StageError) as err:
        log("lỗi: %s" % err)
        sys.exit(1)
    except Exception as err:  # noqa: BLE001 — mọi lỗi khác của bpy cũng phải ra mã thoát 1.
        log("lỗi không lường trước (%s): %s" % (type(err).__name__, err))
        sys.exit(1)
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(json.dumps(out, ensure_ascii=False, sort_keys=True, indent=1) + "\n")
    log("đã ghi %s" % path)


if __name__ == "__main__":
    main()
