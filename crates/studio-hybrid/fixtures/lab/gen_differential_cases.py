"""Sinh `differential_cases.json`: các biến thể của transfer/fix và kết quả của `tools/lab.py` gốc.

Cách chạy (Python 3.10+, chỉ thư viện chuẩn; `lab.py` là tệp của bộ khởi động Studio-2D):

    python3 -I gen_differential_cases.py <đường dẫn tools/lab.py> differential_cases.json

Mỗi ca gồm `c` (transfer), `p` (fix hoặc null) và `out`: thông báo `ValueError` nguyên văn của
`lab.run`/`lab.audit`, hoặc tóm tắt khi chạy được (`grips` theo khung: A, B, X = cả hai; `changed`;
`sums` = tổng có trọng số (t+1) của box.x, box.y rồi e.x, e.y, g.x, g.y, flex cho tay A và tay B).
Hạt giống cố định nên chạy lại cho cùng tệp. Bộ thử `tests/correctness.rs` đọc tệp này.
"""
import copy
import importlib.util
import json
import random
import sys

lab_path, out_path = sys.argv[1], sys.argv[2]
spec = importlib.util.spec_from_file_location('lab', lab_path)
lab = importlib.util.module_from_spec(spec); spec.loader.exec_module(lab)
base_c = lab.load(lab.ROOT / 'examples/transfer.json')
base_p = lab.load(lab.ROOT / 'examples/fix.json')
rng = random.Random(20261208)
cases = []
def mutate_c(c):
    k = rng.randrange(14)
    if k == 0:
        c['frames'] = rng.choice([95, 97, 96, 48, 1, 0, 120])
        if rng.random() < 0.6 and c['frames'] > 1:
            c['box_keys'][-1][0] = c['frames'] - 1
            c['arms']['B']['grip'][1] = c['frames']
    elif k == 1:
        i = rng.randrange(len(c['box_keys']))
        c['box_keys'][i][1] += rng.uniform(-60, 60)
        c['box_keys'][i][2] += rng.uniform(-60, 60)
    elif k == 2:
        i = rng.randrange(1, len(c['box_keys']) - 1)
        c['box_keys'][i][0] += rng.randrange(-14, 15)
    elif k == 3:
        a = rng.choice('AB'); c['arms'][a]['grip'][rng.randrange(2)] += rng.randrange(-13, 14)
    elif k == 4:
        a = rng.choice('AB'); c['arms'][a]['rest'] = [rng.uniform(-200, 200), rng.uniform(-20, 200)]
    elif k == 5:
        a = rng.choice('AB'); c['arms'][a]['transition'] = rng.choice([0, -1, 0.5, 1, 7.5, 30, 100, 3])
    elif k == 6:
        a = rng.choice('AB'); c['arms'][a]['bones'] = [rng.choice([94, 60, 120, 0, -5, 85]), rng.choice([85, 60, 120, 94])]
    elif k == 7:
        a = rng.choice('AB'); c['arms'][a]['bend'] = rng.choice([-1, 1, 0, 2])
    elif k == 8:
        a = rng.choice('AB'); c['arms'][a]['shoulder'] = [c['arms'][a]['shoulder'][0] + rng.uniform(-40, 40), c['arms'][a]['shoulder'][1] + rng.uniform(-40, 40)]
    elif k == 9:
        c['flex_deg'] = rng.choice([[5, 150], [0, 180], [70, 100], [5, 95], [100, 5], [61, 105]])
    elif k == 10:
        c['half_width'] = rng.choice([32, 10, 64, 0, -1, 31.5])
    elif k == 11:
        c['locked'] = rng.choice([[], [[0, 12]], [[20, 30]], [[0, 96]], [[35, 36]], [[12, 13]]])
    elif k == 12:
        c['version'] = rng.choice([1, 2, 0]); c['fps'] = rng.choice([24, 0, -1, 25, 23.976])
    elif k == 13:
        c['unit'] = rng.choice(['diagram_xy_up', 'm'])
def mutate_p(p):
    k = rng.randrange(5)
    if k == 0:
        i = rng.randrange(0, 96); p['scope'] = [i, i + rng.randrange(0, 60)]
    elif k == 1:
        p['delta'] = rng.choice([9, -9, 0, 30, 60, 120, 400, 1.5, -40])
    elif k == 2:
        p['base_revision'] = rng.choice([0, 1, 2])
    elif k == 3:
        p['op'] = rng.choice(['offset_arc_y', 'rotate'])
    elif k == 4:
        p['scope'] = rng.choice([[12, 36], [12, 14], [12, 13], [0, 96], [95, 97], [36, 48], [47, 74], [48, 74], [13, 73], [35, 37]])
for n in range(1500):
    c = copy.deepcopy(base_c)
    for _ in range(rng.choice([0, 1, 1, 2, 3])):
        mutate_c(c)
    p = None
    if rng.random() < 0.6:
        p = copy.deepcopy(base_p)
        for _ in range(rng.choice([0, 1, 1, 2])):
            mutate_p(p)
    try:
        frames = lab.run(c, p)
        rep = lab.audit(c, frames)
        compact = []
        for f in frames:
            row = [f['t'], f['box'][0], f['box'][1], ''.join(f['grips'])]
            for k in 'AB':
                a = f['arms'][k]
                row += [a['e'][0], a['e'][1], a['g'][0], a['g'][1], a['flex']]
            compact.append(row)
        changed = None
        if p is not None:
            changed = [t for t, (x, y) in enumerate(zip(lab.run(c), frames)) if x != y]
        out = {'ok': True, 'frames': compact, 'changed': changed, 'err': rep['max_anchor_error']}
    except ValueError as e:
        out = {'ok': False, 'msg': str(e)}
    except Exception as e:
        out = {'ok': False, 'msg': 'EXC:' + type(e).__name__}
    cases.append({'c': c, 'p': p, 'out': out})

# Rút gọn: giữ vài ca cho mỗi mã lỗi và tóm tắt các ca chạy được.
picked, per = [], {}
for x in cases:
    o = x['out']
    key = 'OK' if o['ok'] else o['msg'].split(' ')[0]
    if key == 'OK':
        key = 'OK+fix' if x['p'] is not None else 'OK'
    lim = {'OK': 16, 'OK+fix': 20, 'DEPENDENCY_OUTSIDE_SCOPE': 14}.get(key, 6)
    if per.get(key, 0) >= lim:
        continue
    per[key] = per.get(key, 0) + 1
    if o['ok']:
        rows = o['frames']
        sums = [0.0] * 12
        for r in rows:
            w = r[0] + 1
            vals = [r[1], r[2]] + r[4:14]
            for i, v in enumerate(vals):
                sums[i] += w * v
        out = {'ok': True, 'grips': ''.join({'A': 'A', 'B': 'B', 'AB': 'X'}[r[3]] for r in rows), 'changed': o['changed'], 'sums': sums}
    else:
        out = {'ok': False, 'msg': o['msg']}
    picked.append({'c': x['c'], 'p': x['p'], 'out': out})
json.dump(picked, open(out_path, 'w'), separators=(',', ':'), allow_nan=False)
print(len(picked), per)
