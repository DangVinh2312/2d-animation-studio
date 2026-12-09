# Fixture đối chiếu phép chiếu (M0-C)

| Tệp | Nguồn |
|---|---|
| `t03-tall.landmarks.json`, `t03-chibi.landmarks.json` | Rust, lược đồ `studio-hybrid/landmarks@1`: fixture T03 sạch, 1920×1080, khung 0/36/47/48/74/95, camera `s01.camera` và `s02.camera` (trực giao, của cảnh) cộng `q34.camera` (phối cảnh ba phần tư, hơi từ trên, chỉ có trong test). |
| `t03-tall.reference.json`, `t03-chibi.reference.json` | `tools/blender/reference_projection.py` (Python thuần, mô hình camera Blender), lược đồ `studio-hybrid/camera-landmarks@1`. |

Test dùng các tệp này: `crates/studio-mcp/tests/blender_reference.rs`.

Sinh lại (khi lời giải T03 hoặc camera đổi):

```sh
STUDIO_REGEN_PROJECTION_FIXTURES=1 cargo test -p studio-mcp --test blender_reference
for c in t03-tall t03-chibi; do
  python3 -I tools/blender/reference_projection.py \
    crates/studio-hybrid/fixtures/projection/$c.landmarks.json \
    crates/studio-hybrid/fixtures/projection/$c.reference.json
done
```

Cách chạy với Blender thật và kết quả: `docs/nghiem-thu/M1-blender.md`.
