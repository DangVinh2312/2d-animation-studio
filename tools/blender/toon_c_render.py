"""Render vài khung bản C từ các camera của sân khấu (tools/blender/toon_c.sh)."""
import bpy, sys, json, time
argv = sys.argv[sys.argv.index("--") + 1:]
out = argv[0]
sc = bpy.context.scene
res = []
for cam, f in [("s01.camera", 0), ("s01.camera", 36), ("s02.camera", 47), ("q34.camera", 40), ("q34.camera", 47)]:
    sc.camera = bpy.data.objects[cam]
    sc.frame_set(f)
    sc.render.filepath = f"{out}/C-{cam.split('.')[0]}-f{f:02d}.png"
    t = time.time()
    bpy.ops.render.render(write_still=True)
    res.append({"cam": cam, "frame": f, "s": round(time.time() - t, 2), "file": sc.render.filepath})
print("@@JSON@@" + json.dumps(res))
