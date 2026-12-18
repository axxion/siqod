"""Writes `tasks.json`: the 12 object tasks of the first-try measurement of `std.sdf` (docs/art-design.md section 5, A3).

    python -I make_tasks.py            (rewrites tasks.json; a test of the repository checks it is current)

Each task is a short text (at most 64 words) a model reads next to the topic sheet (`siq topic sdf`) and answers with a
Siqod file defining `pub fn object() -> sdf.Sdf`. The reference object of each task is built here from the Python mirror
of the library (`compiler/tests/art/tools/proto_sdf.py`), independently of the Siqod library; `refs/NN_name.sq` are the
same objects written in Siqod (the answer key, and what `check.py --self-test` grades). Per task the file holds
`probes` (200 points of the domain with the reference distance: 70 inside, 70 near the surface, 60 anywhere), `size` (the longest side of the object's box) and the
reference `silhouettes` of the three directions (grids of GRID x GRID cells, a cell is 1 when any of DEPTH samples
along its ray is inside). Nothing in it is typed by hand but the texts.
"""
import json, math, os, sys

HERE = os.path.dirname(os.path.abspath(__file__))
TOOLS = os.path.join(HERE, "..", "..", "..", "compiler", "tests", "art", "tools")
sys.path.insert(0, TOOLS)
import proto_sdf as S
import golden_sdf as G
from golden import Split

GRID = 24
DEPTH = 48
PROBES = 200
HALF_PI = 1.5707963267948966


def pos(u, lo, hi):
    return lo + (hi - lo) * (float(u >> 11) * 1.1102230246251565e-16)


def cyl_z(r, hh):
    """A cylinder along the z axis."""
    return G.rotate_x(G.cylinder(r, hh), HALF_PI)


def tasks():
    t = []

    def add(slug, text, obj):
        t.append((slug, text, obj))

    top = G.at(G.cylinder(0.9, 0.05), 0.0, 0.8, 0.0)
    legs = G.union(G.union(G.at(G.cube(0.05, 0.375, 0.05), 0.55, 0.375, 0.55), G.at(G.cube(0.05, 0.375, 0.05), -0.55, 0.375, 0.55)),
                   G.union(G.at(G.cube(0.05, 0.375, 0.05), 0.55, 0.375, -0.55), G.at(G.cube(0.05, 0.375, 0.05), -0.55, 0.375, -0.55)))
    add("table", "A four-legged table on the floor y = 0: a round top of radius 0.9 and thickness 0.1 (y from 0.75 to 0.85), on four "
        "square legs 0.1 wide and 0.75 tall, centred at x = +-0.55 and z = +-0.55.", G.union(top, legs))

    base = G.at(G.cube(0.4, 0.15, 0.25), 0.0, 0.15, 0.0)
    waist = G.at(G.cube(0.2, 0.2, 0.15), 0.0, 0.5, 0.0)
    block = G.at(G.cube(0.5, 0.125, 0.25), 0.0, 0.825, 0.0)
    horn = G.at(G.rotate_z(G.cone(0.25, 0.3), -HALF_PI), 0.8, 0.825, 0.0)
    add("anvil", "An anvil on y = 0, from the bottom: a base box 0.8 wide (x), 0.3 tall, 0.5 deep (z); a waist box 0.4 wide, 0.4 tall, "
        "0.3 deep; a top box 1.0 wide, 0.25 tall, 0.5 deep. A cone horn of base radius 0.25 and length 0.6 starts at x = 0.5 and "
        "points along +x at the top box's mid height.", G.union(G.union(G.union(base, waist), block), horn))

    cup = G.subtract(G.at(G.cylinder(0.4, 0.4), 0.0, 0.4, 0.0), G.at(G.cylinder(0.35, 0.4), 0.0, 0.45, 0.0))
    handle = G.at(G.rotate_x(G.torus(0.2, 0.05), HALF_PI), 0.5, 0.4, 0.0)
    add("mug", "A mug standing on y = 0: a cup of outer radius 0.4, wall 0.05 and height 0.8, open at the top, with a floor 0.05 thick. "
        "A handle: a torus of ring radius 0.2 and tube radius 0.05 in the xy plane, centred at x = 0.5, y = 0.4.", G.union(cup, handle))

    hut = G.union(G.at(G.cylinder(1.0, 0.5), 0.0, 0.5, 0.0), G.at(G.cone(1.3, 0.35), 0.0, 1.35, 0.0))
    add("hut", "A hut on y = 0: a solid round wall of radius 1.0 and height 1.0, a conical roof of base radius 1.3 and height 0.7 "
        "on top of it, and a door notch cut into the +z side: 0.4 wide (x), 0.7 tall from the floor, reaching 0.5 into the wall.",
        G.subtract(hut, G.at(G.cube(0.2, 0.35, 0.25), 0.0, 0.35, 1.0)))

    add("tower", "A tower: a cylinder of radius 0.4 and height 2.0 standing on y = 0, with a sphere of radius 0.55 whose centre "
        "is at y = 2.2, on its axis.", G.union(G.at(G.cylinder(0.4, 1.0), 0.0, 1.0, 0.0), G.at(G.sphere(0.55), 0.0, 2.2, 0.0)))

    pillars = G.union(G.union(G.at(G.cylinder(0.2, 0.75), -1.0, 0.75, 0.0), G.at(G.cylinder(0.2, 0.75), 0.0, 0.75, 0.0)),
                      G.at(G.cylinder(0.2, 0.75), 1.0, 0.75, 0.0))
    add("colonnade", "Three round pillars of radius 0.2 and height 1.5 standing on y = 0 at x = -1, 0 and 1 (z = 0), carrying a "
        "beam: a box 2.8 long (x), 0.2 tall and 0.4 deep (z) resting on their tops.", G.union(pillars, G.at(G.cube(1.4, 0.1, 0.2), 0.0, 1.6, 0.0)))

    add("dumbbell", "A dumbbell along the x axis, centred at the origin: two spheres of radius 0.4 centred at x = -0.8 and x = 0.8, "
        "joined by a capsule of radius 0.12 from one centre to the other.",
        G.union(G.union(G.at(G.sphere(0.4), -0.8, 0.0, 0.0), G.at(G.sphere(0.4), 0.8, 0.0, 0.0)),
                G.capsule2((-0.8, 0.0, 0.0), (0.8, 0.0, 0.0), 0.12, 0.12)))

    add("bowl", "A bowl: the shell between radius 0.95 and radius 1.05 around the origin, with everything above y = 0.3 removed, "
        "so it opens upward.", G.subtract(G.onion(G.sphere(1.0), 0.05), G.at(G.cube(2.0, 1.0, 2.0), 0.0, 1.3, 0.0)))

    wall = G.at(G.cube(1.2, 1.0, 0.15), 0.0, 1.0, 0.0)
    opening = G.union(G.at(G.cube(0.4, 0.4, 0.5), 0.0, 0.4, 0.0), G.at(cyl_z(0.4, 0.5), 0.0, 0.8, 0.0))
    add("archway", "A wall slab 2.4 wide (x), 2.0 tall (y from 0 to 2) and 0.3 thick (z), centred on x = 0 and z = 0, with an arched "
        "opening cut straight through: 0.8 wide, 0.8 tall from the floor, topped by a half circle of radius 0.4.", G.subtract(wall, opening))

    add("ring", "A ring lying flat: a torus of ring radius 0.8 and tube radius 0.15, axis along y, centred at the origin, with a "
        "gem: a sphere of radius 0.2 centred at (0.8, 0.2, 0).", G.union(G.torus(0.8, 0.15), G.at(G.sphere(0.2), 0.8, 0.2, 0.0)))

    stem = G.capsule2((0.0, 0.0, 0.0), (0.0, 0.6, 0.0), 0.15, 0.1)
    cap = G.at(G.ellipsoid(0.6, 0.3, 0.6), 0.0, 0.7, 0.0)
    add("mushroom", "A mushroom: a stem, the capsule from (0, 0, 0) to (0, 0.6, 0) with radius 0.15 at the bottom end tapering to "
        "0.1 at the top end, and a cap, an ellipsoid with semi-axes 0.6, 0.3, 0.6 centred at (0, 0.7, 0), joined to the stem "
        "by a smooth union of width 0.1.", G.smooth_union(stem, cap, 0.1))

    leg = lambda x, z: G.at(G.cube(0.03, 0.225, 0.03), x, 0.225, z)
    legs = G.union(G.union(leg(0.22, 0.22), leg(-0.22, 0.22)), G.union(leg(0.22, -0.22), leg(-0.22, -0.22)))
    seat = G.at(G.cube(0.28, 0.03, 0.28), 0.0, 0.48, 0.0)
    back = G.at(G.cube(0.28, 0.25, 0.025), 0.0, 0.76, -0.255)
    add("chair", "A chair on y = 0: four square legs 0.06 wide and 0.45 tall at x = +-0.22, z = +-0.22; a seat 0.56 by 0.06 by "
        "0.56 (x, y, z) on top of them; a backrest 0.56 wide, 0.5 tall and 0.05 thick standing on the seat's back edge "
        "(z from -0.28 to -0.23).", G.union(G.union(legs, seat), back))
    return t


def build():
    out = []
    for i, (slug, text, obj) in enumerate(tasks(), 1):
        assert len(text.split()) <= 64, (slug, len(text.split()))
        b = S.bounds(obj)
        size = max(b[1][k] - b[0][k] for k in range(3))
        lo = tuple(b[0][k] - 0.25 * size for k in range(3))
        hi = tuple(b[1][k] + 0.25 * size for k in range(3))
        rng = Split(1000 + i)
        # 70 points inside, 70 near the surface (within a tenth of the size), 60 anywhere in the domain
        probes = []
        want = [("in", 70), ("near", 70), ("any", PROBES - 140)]
        for kind, n in want:
            got = 0
            while got < n:
                p = (pos(rng.next(), lo[0], hi[0]), pos(rng.next(), lo[1], hi[1]), pos(rng.next(), lo[2], hi[2]))
                d = S.dist(obj, p)
                if kind == "in" and not d < 0.0:
                    continue
                if kind == "near" and not abs(d) < 0.1 * size:
                    continue
                probes.append([p[0], p[1], p[2], d])
                got += 1
        sil = []
        for axis in range(3):
            rows = []
            for v in range(GRID):
                row = ""
                for u in range(GRID):
                    on = 0
                    for w in range(DEPTH):
                        c = [0.0, 0.0, 0.0]
                        idx = [(1, 2), (0, 2), (0, 1)][axis]
                        c[idx[0]] = lo[idx[0]] + (hi[idx[0]] - lo[idx[0]]) * ((u + 0.5) / GRID)
                        c[idx[1]] = lo[idx[1]] + (hi[idx[1]] - lo[idx[1]]) * ((v + 0.5) / GRID)
                        c[axis] = lo[axis] + (hi[axis] - lo[axis]) * ((w + 0.5) / DEPTH)
                        if S.dist(obj, tuple(c)) < 0.0:
                            on = 1
                            break
                    row += str(on)
                rows.append(row)
            sil.append("".join(rows))
        out.append({"id": f"{i:02d}", "slug": slug, "text": text, "words": len(text.split()), "size": size,
                    "lo": list(lo), "hi": list(hi), "grid": GRID, "depth": DEPTH, "probes": probes, "silhouettes": sil})
    return out


if __name__ == "__main__":
    data = build()
    if "--print" in sys.argv:
        sys.stdout.reconfigure(newline="\n")
        print(json.dumps(data, separators=(",", ":")))
        sys.exit(0)
    with open(os.path.join(HERE, "tasks.json"), "w", newline="\n") as f:
        json.dump(data, f, separators=(",", ":"))
        f.write("\n")
    for t in data:
        inside = sum(1 for p in t["probes"] if p[3] < 0.0)
        print(t["id"], t["slug"], t["words"], "words", "size %.2f" % t["size"], inside, "of", PROBES, "probes inside")
