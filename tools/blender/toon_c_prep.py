"""Chuẩn bị bản C (toon 3D) từ sân khấu `build_stage.py`: làm dày hình que thành hình nộm, gán vật
liệu Principled theo vai, đặt Cycles để áp `toon_setup.py` (skill blender-stylized-npr).

Đích: Blender 5.2+ (API 5.x: vật liệu mới có sẵn node, viền bằng Line Art Grease Pencil qua
`toon_setup.py --line-art`). Blender 4.2 LTS chỉ là giới hạn của máy phát triển hiện tại: nhánh
tương thích bật `use_nodes` và dùng Freestyle thay Line Art.

Dùng (headless):
  blender -b <stage.blend> --factory-startup --python-exit-code 1 -P tools/blender/toon_c_prep.py -- <ra.blend>

Không đổi vị trí/hướng của bất kỳ khớp nào: chỉ nhân trục X/Y (bán kính) của các keyframe scale,
nên mốc hình học giữ nguyên như dữ liệu giải của Rust. Đây là đối chứng chi phí (lộ trình M3.4),
không phải đường sản xuất.
"""
import sys

import bpy

# Hệ số bán kính theo loại đoạn (trụ đơn vị bán kính r ≈ 0,014·đơn vị đầu).
SEGMENT_GAIN = {
    "hips-chest": 11.0, "chest-head": 3.5, "chest-shoulder": 4.5, "hips-hip": 6.0,
    "shoulder-elbow": 4.2, "elbow-wrist": 3.6, "wrist-grip": 3.0,
    "hip-knee": 5.5, "knee-ankle": 4.6, "ankle-heel": 3.0, "ankle-toe": 3.0,
}
JOINT_GAIN = {"head": 1.25, "chest": 2.8, "hips": 3.5}
DEFAULT_JOINT_GAIN = 2.6

PALETTE = {  # sRGB
    "lan.shirt": (0.24, 0.43, 0.72), "minh.shirt": (0.70, 0.32, 0.25),
    "lan.pants": (0.22, 0.22, 0.28), "minh.pants": (0.23, 0.30, 0.24),
    "skin.lan": (0.95, 0.78, 0.63), "skin.minh": (0.90, 0.72, 0.56),
    "box": (0.78, 0.62, 0.38), "floor": (0.86, 0.86, 0.84),
}


def srgb_to_linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def material(name):
    mat = bpy.data.materials.get("C_" + name)
    if mat is None:
        mat = bpy.data.materials.new("C_" + name)
        if bpy.app.version < (5, 0, 0):
            mat.use_nodes = True  # 5.0+: vật liệu mới đã có Principled + Output
        bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
        r, g, b = (srgb_to_linear(v) for v in PALETTE[name])
        bsdf.inputs["Base Color"].default_value = (r, g, b, 1.0)
        bsdf.inputs["Roughness"].default_value = 0.8
    return mat


def kind_of(name):
    """'lan.elbow.R-wrist.R' → ('lan', 'elbow-wrist'); 'lan.head' → ('lan', 'head')."""
    actor, rest = name.split(".", 1)
    if "-" in rest:
        a, b = rest.split("-", 1)
        return actor, a.split(".")[0] + "-" + b.split(".")[0]
    return actor, rest.split(".")[0]


def palette_of(actor, kind):
    if kind in ("head", "chest-head", "wrist-grip", "wrist", "grip", "socket"):
        return "skin." + actor
    if kind in ("hip-knee", "knee-ankle", "knee", "ankle", "hip", "ankle-heel", "ankle-toe", "hips-hip"):
        return actor + ".pants"
    return actor + ".shirt"


def scale_radius(ob, gain):
    ad = ob.animation_data
    if ad and ad.action:
        for fc in ad.action.fcurves:
            if fc.data_path == "scale" and fc.array_index in (0, 1):
                for kp in fc.keyframe_points:
                    kp.co[1] *= gain
                    kp.handle_left[1] *= gain
                    kp.handle_right[1] *= gain
    else:
        ob.scale[0] *= gain
        ob.scale[1] *= gain


def run(out_path):
    scene = bpy.context.scene
    hidden, edited = [], []
    for ob in list(bpy.data.objects):
        if ob.type != "MESH":
            continue
        if ob.name in ("box", "floor"):
            ob.data.materials.clear()
            ob.data.materials.append(material(ob.name))
            continue
        actor, kind = kind_of(ob.name)
        if kind in ("socket", "root", "root-hips") or ".socket." in ob.name:
            ob.hide_render = True  # mốc socket và đoạn root→hông không phải thân thể
            hidden.append(ob.name)
            continue
        gain = SEGMENT_GAIN.get(kind) if "-" in kind else JOINT_GAIN.get(kind, DEFAULT_JOINT_GAIN)
        if gain is None:
            gain = 3.0
        scale_radius(ob, gain)
        ob.data.materials.clear()
        ob.data.materials.append(material(palette_of(actor, kind)))
        for poly in ob.data.polygons:
            poly.use_smooth = True
        edited.append(ob.name)
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 16
    scene.cycles.use_denoising = False
    scene.render.resolution_x, scene.render.resolution_y = 960, 540
    if bpy.app.version < (5, 0, 0):
        # Tương thích 4.x: Line Art của toon_setup dùng Grease Pencil 5.x, nên viền bằng Freestyle.
        scene.render.use_freestyle = True
        scene.render.line_thickness_mode = "ABSOLUTE"
        scene.render.line_thickness = 2.0
        fs = bpy.context.view_layer.freestyle_settings
        if not fs.linesets:  # sân khấu dựng với --factory-startup không có line set mặc định
            ls = fs.linesets.new("C_Outline")
            ls.select_by_visibility = True
            ls.select_silhouette = ls.select_border = ls.select_crease = True
        for ls in fs.linesets:
            if ls.linestyle is None:
                ls.linestyle = bpy.data.linestyles.new("C_Ink")
            ls.linestyle.color = (0.05, 0.04, 0.06)
    world = scene.world or bpy.data.worlds.new("World")
    scene.world = world
    world.color = (1.0, 1.0, 1.0)
    bpy.ops.wm.save_as_mainfile(filepath=out_path)
    print("@@JSON@@" + __import__("json").dumps({"ok": True, "edited": len(edited), "hidden": len(hidden),
                                                  "materials": len(bpy.data.materials), "out": out_path}))


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    run(argv[0])
