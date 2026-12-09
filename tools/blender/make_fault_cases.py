"""Sinh 4 ca cài lỗi từ tệp mốc Rust để kiểm rằng phép so với Blender thật bắt được lỗi.

Dùng: python3 -I tools/blender/make_fault_cases.py <landmarks.json> <thư mục ra>
Ra: swap_yz.json (đổi Y/Z mốc thế giới), mirror_x.json (lật trái/phải), quat_order.json
(quaternion camera đọc nhầm wxyz), off_by_one.json (khung 47 mang thế giới khung 48).
Mỗi tệp chạy qua build_stage.py rồi compare.py với tệp mốc GỐC phải TRƯỢT (mã thoát 1).
"""
import json, sys, copy
src, outdir = sys.argv[1], sys.argv[2]
d = json.load(open(src))
def save(name, doc):
    json.dump(doc, open(f"{outdir}/{name}.json", "w"))
# F1: đổi Y<->Z mốc thế giới
a = copy.deepcopy(d)
for f in a["frames"]:
    f["world"] = {k: [v[0], v[2], v[1]] for k, v in f["world"].items()}
save("swap_yz", a)
# F2: lật trái/phải (X -> -X)
a = copy.deepcopy(d)
for f in a["frames"]:
    f["world"] = {k: [-v[0], v[1], v[2]] for k, v in f["world"].items()}
save("mirror_x", a)
# F3: thứ tự quaternion camera sai (wxyz đọc như xyzw)
a = copy.deepcopy(d)
for f in a["frames"]:
    for v in f["views"]:
        x, y, z, w = v["quaternionXyzw"]
        v["quaternionXyzw"] = [w, x, y, z]
save("quat_order", a)
# F4: lệch một khung: khung 47 mang thế giới của khung 48
a = copy.deepcopy(d)
by = {f["frame"]: f for f in d["frames"]}
for f in a["frames"]:
    if f["frame"] == 47:
        f["world"] = copy.deepcopy(by[48]["world"])
save("off_by_one", a)
