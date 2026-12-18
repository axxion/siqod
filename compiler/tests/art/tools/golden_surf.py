"""The lines `src/surf_lines.sq` must print for `std.surf` (5.11d), from the Python mirror `proto_surf.py`:

    python -I golden_surf.py > ../expected_surf.txt

The scenes are built here with the names of the library's builder methods (`golden_sdf.py`), each a tuple tree of the
mirror: a ball, a slab with a ball over it (the ambient occlusion with a closed form) and the forge-like scene at a coarse cell.
The same objects, in the same order, are `src/forge.sq`."""
import os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proto_sdf as S
import proto_surf as U
from golden import mix, H0, b64, canon
from golden_sdf import (sphere, ellipsoid, cube, round_box, capsule2, cylinder, cone, at, scale, material, union, subtract,
                        smooth_union, smooth_subtract, inflate, displace, mirror, repeat_n, rotate_y, rotate_z)


def mixf(h, r): return mix(h, b64(canon(r)))


def hash_records(recs):
    h = H0
    for r in recs:
        for v in r:
            h = mixf(h, v)
    return h


def hash_tris(tris):
    h = H0
    for i in tris:
        h = mix(h, i)
    return h


def capsule(a, b, r): return capsule2(a, b, r, r)


# ---- the forge-like scene (`src/forge.sq`)
def ground(): return material(at(cube(8.0, 0.15, 6.0), 0.0, -0.15, 0.0), 9)


def yurt():
    wall = material(subtract(cylinder(3.0, 1.2), cylinder(2.8, 1.3)), 1)
    roof = material(subtract(at(cone(3.6, 0.9), 0.0, 2.1, 0.0), at(cone(3.4, 0.85), 0.0, 2.05, 0.0)), 2)
    door = at(cube(0.6, 0.95, 0.8), 0.0, -0.25, 3.0)
    return at(smooth_subtract(union(wall, roof), door, 0.05), -3.2, 1.2, -1.2)


def anvil():
    base = material(at(round_box(1.0, 0.35, 0.6, 0.08), 0.0, -1.0, 0.0), 3)
    waist = material(at(round_box(0.55, 0.5, 0.4, 0.05), 0.0, -0.2, 0.0), 3)
    top = material(at(round_box(1.3, 0.25, 0.65, 0.05), 0.0, 0.55, 0.0), 3)
    horn = material(at(rotate_z(cone(0.6, 0.9), -1.5707963267948966), 2.0, 0.55, 0.0), 4)
    t = smooth_union(smooth_union(smooth_union(base, waist, 0.15), top, 0.12), horn, 0.1)
    return at(scale(t, 0.5), 2.0, 0.675, 1.0)


def hearth():
    body = material(at(round_box(0.9, 0.5, 0.7, 0.06), 0.0, 0.5, 0.0), 5)
    pit = at(cube(0.55, 0.3, 0.45), 0.0, 0.85, 0.1)
    chimney = material(at(cylinder(0.3, 1.1), 0.0, 1.9, -0.35), 5)
    embers = material(at(sphere(0.22), 0.0, 0.66, 0.1), 6)
    return at(union(union(subtract(body, pit), chimney), embers), 3.4, 0.0, -2.2)


def bellows():
    board_t = material(at(round_box(0.8, 0.06, 0.5, 0.03), 0.0, 0.9, 0.0), 1)
    board_b = material(at(round_box(0.8, 0.06, 0.5, 0.03), 0.0, -0.9, 0.0), 1)
    folds = material(repeat_n(ellipsoid(0.7, 0.14, 0.45), (0.0, 0.3, 0.0), (0.0, 2.0, 0.0)), 7)
    nozzle = material(capsule2((0.6, 0.0, 0.0), (1.7, 0.0, 0.0), 0.2, 0.07), 3)
    t = smooth_union(smooth_union(union(board_t, board_b), folds, 0.08), nozzle, 0.1)
    return at(scale(t, 0.5), 1.5, 0.48, -2.3)


def statue():
    skull = material(ellipsoid(0.9, 1.1, 0.95), 8)
    jaw = material(at(ellipsoid(0.6, 0.5, 0.7), 0.0, -0.7, 0.25), 8)
    nose = material(at(ellipsoid(0.15, 0.3, 0.2), 0.0, -0.1, 0.95), 8)
    ears = material(mirror(at(ellipsoid(0.12, 0.3, 0.2), 0.95, 0.0, 0.0), 0), 8)
    sockets = mirror(at(sphere(0.2), 0.38, 0.2, 0.85), 0)
    head = displace(smooth_subtract(smooth_union(smooth_union(smooth_union(skull, jaw, 0.3), nose, 0.15), ears, 0.1), sockets, 0.08), 0.03, 3.0, 7)
    plinth = material(at(round_box(0.4, 0.45, 0.4, 0.04), 0.0, 0.45, 0.0), 5)
    return at(union(plinth, at(scale(head, 0.4), 0.0, 1.34, 0.0)), -0.4, 0.0, 2.6)


def barrels():
    one = material(inflate(cylinder(0.38, 0.5), 0.04), 7)
    return union(at(one, -1.6, 0.54, 3.4), at(one, -2.4, 0.54, 3.9))


def crate(): return material(at(rotate_y(round_box(0.4, 0.4, 0.4, 0.05), 0.4), 3.5, 0.4, 1.4), 1)


def stool():
    seat = material(at(cylinder(0.3, 0.05), 0.0, 0.55, 0.0), 1)
    l0 = material(capsule((0.2, 0.0, 0.0), (0.0, 0.55, 0.0), 0.04), 1)
    l1 = material(capsule((-0.1, 0.0, 0.18), (0.0, 0.55, 0.0), 0.04), 1)
    l2 = material(capsule((-0.1, 0.0, -0.18), (0.0, 0.55, 0.0), 0.04), 1)
    return at(union(union(union(seat, l0), l1), l2), 0.9, 0.0, 0.2)


def hammer():
    handle = material(capsule2((-0.4, 0.0, 0.0), (0.4, 0.0, 0.0), 0.04, 0.03), 1)
    head = material(at(round_box(0.12, 0.08, 0.08, 0.02), 0.4, 0.0, 0.0), 3)
    return at(rotate_y(union(handle, head), 0.6), 2.9, 0.08, 0.1)


def trough():
    return at(material(subtract(round_box(0.9, 0.3, 0.4, 0.05), at(cube(0.8, 0.3, 0.32), 0.0, 0.12, 0.0)), 2), -4.6, 0.3, 1.8)


def lamp():
    post = material(at(cylinder(0.05, 1.5), 0.0, 1.5, 0.0), 3)
    globe = material(at(sphere(0.18), 0.0, 3.1, 0.0), 6)
    return at(union(post, globe), 5.2, 0.0, 2.6)


def forge_objects():
    return [ground(), yurt(), anvil(), hearth(), bellows(), statue(), barrels(), crate(), stool(), hammer(), trough(), lamp()]


def forge_scene():
    s = U.Scene()
    for o in forge_objects():
        s.add(o)
    return s.light(3.4, 1.5, -2.1, 6.0).light(5.2, 3.6, 2.6, 8.0).sky_dir(0.3, 1.0, 0.2).with_range(0.6, 12.0)


# ---- the lines
def lines():
    out = []
    ball = sphere(1.0)
    recs = U.surfels(ball, 0.2, 3)
    out.append(f"surf ball surfels {len(recs)} {hash_records(recs):016x}")
    vr, tr = U.mesh(ball, 0.25)
    out.append(f"surf ball mesh {len(vr)} {len(tr) // 3} {hash_records(vr):016x} {hash_tris(tr):016x}")
    # a slab with a ball over it: the closed form of the ambient occlusion is in `src/surf_props.sq`
    plate = U.Scene().add(material(at(cube(3.0, 0.5, 3.0), 0.0, -0.5, 0.0), 1)).add(at(sphere(0.5), 0.0, 1.5, 0.0))
    plate.light(0.0, 4.0, 0.0, 8.0).light(3.0, 1.0, 0.0, 4.0)
    probes = []
    for x in (0.0, 0.4, 0.8, 2.0):
        probes.append([x, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.05, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0])
    baked = U.bake(plate, probes)
    out.append(f"surf plate bake {hash_records(baked):016x}")
    for r in baked:
        out.append("surf plate probe " + " ".join(f"{b64(canon(v)):016x}" for v in r[12:17]))
    sc = forge_scene()
    cell = 0.4
    recs = U.scene_surfels(sc, cell, 5)
    per = [0] * len(sc.objects)
    for r in recs:
        per[int(r[11])] += 1
    out.append(f"surf forge surfels {len(recs)} {' '.join(str(c) for c in per)}")
    out.append(f"surf forge surfels hash {hash_records(recs):016x}")
    baked = U.bake(sc, recs)
    out.append(f"surf forge baked hash {hash_records(baked):016x}")
    total_v = total_t = 0
    hv = ht = H0
    allv = []
    allt = []
    for i, o in enumerate(sc.objects):
        vr, tr = U.mesh(o, cell, i)
        allt.extend(t + len(allv) for t in tr)
        allv.extend(vr)
    out.append(f"surf forge mesh {len(allv)} {len(allt) // 3} {hash_records(allv):016x} {hash_tris(allt):016x}")
    out.append(f"surf forge mesh baked {hash_records(U.bake(sc, allv)):016x}")
    return out


if __name__ == '__main__':
    sys.stdout.reconfigure(newline="\n")
    print("\n".join(lines()))
