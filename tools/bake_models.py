"""Запекает модели KayKit (glTF .glb) в простой двоичный формат для игры: assets/models/<имя>.hmdl.

Игре тогда не нужен разбор glTF и JSON (зависимостей в vendor/ не прибавляется): в файле уже лежат
вершины в позе привязки, веса костей и готовые матрицы костей по кадрам нужных анимаций.

Источник: KayKit Character Pack: Adventurers 1.0 (Kay Lousberg, CC0),
https://github.com/KayKit-Game-Assets/KayKit-Character-Pack-Adventures-1.0
Запуск: python tools/bake_models.py <папка Characters/gltf из этого набора>

Оси на выходе — оси фигуры игры: x вперёд (куда смотрит), y вверх, z вправо; рост фигуры 1.
Формат (little-endian):
  b"HMDL", u32 версия
  u32 длина PNG, байты PNG (текстура)
  u32 число костей
  u32 число частей; часть: u8 тинт (1 — красить в цвет стороны), u32 вершин,
      вершина: pos f32x3, normal f32x3, uv f32x2, кости u8x4, веса f32x4; u32 индексов, u16 индексы
  u32 число клипов; клип: u8 длина имени, имя, f32 кадров в секунду, u32 кадров,
      кадр: на каждую кость матрица 3x4 f32 по строкам (поза привязки -> поза кадра)
"""

import functools
import json
import math
import os
import struct
import sys

FPS = 30.0

# Существо: файл, узлы-меши (тело и снаряжение), части, которые красятся в цвет стороны, клипы игры -> клипы набора.
CREATURES = {
    "spearman": ("Barbarian.glb",
                 ["Barbarian_ArmLeft", "Barbarian_ArmRight", "Barbarian_Body", "Barbarian_Head", "Barbarian_LegLeft",
                  "Barbarian_LegRight", "Barbarian_Hat", "Barbarian_Cape", "Barbarian_Round_Shield", "1H_Axe"],
                 ["Barbarian_Cape"],
                 {"idle": "Idle", "walk": "Walking_A", "attack": "1H_Melee_Attack_Chop", "hit": "Hit_A", "death": "Death_A"}),
    "archer": ("Rogue.glb",
               ["Rogue_ArmLeft", "Rogue_ArmRight", "Rogue_Body", "Rogue_Head", "Rogue_LegLeft", "Rogue_LegRight",
                "Rogue_Cape", "1H_Crossbow"],
               ["Rogue_Cape"],
               {"idle": "1H_Ranged_Aiming", "walk": "Walking_A", "attack": "1H_Ranged_Shoot", "hit": "Hit_A", "death": "Death_A"}),
    "knight": ("Knight.glb",
               ["Knight_ArmLeft", "Knight_ArmRight", "Knight_Body", "Knight_Head", "Knight_LegLeft", "Knight_LegRight",
                "Knight_Helmet", "Knight_Cape", "1H_Sword", "Badge_Shield"],
               ["Knight_Cape"],
               {"idle": "Idle", "walk": "Walking_A", "attack": "1H_Melee_Attack_Slice_Diagonal", "hit": "Hit_A", "death": "Death_A"}),
    "zealot": ("Mage.glb",
               ["Mage_ArmLeft", "Mage_ArmRight", "Mage_Body", "Mage_Head", "Mage_LegLeft", "Mage_LegRight",
                "Mage_Hat", "Mage_Cape", "2H_Staff"],
               ["Mage_Cape"],
               {"idle": "Idle", "walk": "Walking_A", "attack": "Spellcast_Shoot", "hit": "Hit_A", "death": "Death_A"}),
    "champion": ("Knight.glb",
                 ["Knight_ArmLeft", "Knight_ArmRight", "Knight_Body", "Knight_Head", "Knight_LegLeft", "Knight_LegRight",
                  "Knight_Helmet", "Knight_Cape", "2H_Sword"],
                 ["Knight_Cape"],
                 {"idle": "2H_Melee_Idle", "walk": "Walking_A", "attack": "2H_Melee_Attack_Chop", "hit": "Hit_A", "death": "Death_A"}),
    "seraph": ("Mage.glb",
               ["Mage_ArmLeft", "Mage_ArmRight", "Mage_Body", "Mage_Head", "Mage_LegLeft", "Mage_LegRight", "2H_Staff"],
               ["Mage_Body"],
               {"idle": "Idle", "walk": "Walking_A", "attack": "2H_Melee_Attack_Stab", "hit": "Hit_A", "death": "Death_A"}),
    "scout": ("Rogue_Hooded.glb",
              ["Rogue_ArmLeft", "Rogue_ArmRight", "Rogue_Body", "Rogue_Head_Hooded", "Rogue_LegLeft", "Rogue_LegRight",
               "Rogue_Cape", "Knife"],
              ["Rogue_Cape"],
              {"idle": "Idle", "walk": "Walking_A", "attack": "1H_Melee_Attack_Stab", "hit": "Hit_A", "death": "Death_A"}),
}

COMPONENTS = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


# --- матрицы 4x4 списком из 16 чисел по строкам ---

def mul(a, b):
    return [sum(a[r * 4 + k] * b[k * 4 + c] for k in range(4)) for r in range(4) for c in range(4)]


def from_column_major(m):
    return [m[c * 4 + r] for r in range(4) for c in range(4)]


def trs(t, q, s):
    x, y, z, w = q
    r = [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w),
         2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w),
         2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]
    return [r[0] * s[0], r[1] * s[1], r[2] * s[2], t[0],
            r[3] * s[0], r[4] * s[1], r[5] * s[2], t[1],
            r[6] * s[0], r[7] * s[1], r[8] * s[2], t[2],
            0, 0, 0, 1]


def inverse(m):
    """Обратная к аффинной матрице (3x3 общего вида плюс перенос)."""
    a, b, c, d, e, f, g, h, i = m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10]
    det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
    r = [(e * i - f * h) / det, (c * h - b * i) / det, (b * f - c * e) / det,
         (f * g - d * i) / det, (a * i - c * g) / det, (c * d - a * f) / det,
         (d * h - e * g) / det, (b * g - a * h) / det, (a * e - b * d) / det]
    t = [m[3], m[7], m[11]]
    tr = [-(r[0] * t[0] + r[1] * t[1] + r[2] * t[2]), -(r[3] * t[0] + r[4] * t[1] + r[5] * t[2]),
          -(r[6] * t[0] + r[7] * t[1] + r[8] * t[2])]
    return [r[0], r[1], r[2], tr[0], r[3], r[4], r[5], tr[1], r[6], r[7], r[8], tr[2], 0, 0, 0, 1]


def apply(m, v, w=1.0):
    return [m[r * 4] * v[0] + m[r * 4 + 1] * v[1] + m[r * 4 + 2] * v[2] + m[r * 4 + 3] * w for r in range(3)]


def slerp(a, b, t):
    dot = sum(x * y for x, y in zip(a, b))
    if dot < 0:
        b, dot = [-x for x in b], -dot
    if dot > 0.9995:
        q = [x + (y - x) * t for x, y in zip(a, b)]
    else:
        th = math.acos(dot)
        sa, sb = math.sin((1 - t) * th) / math.sin(th), math.sin(t * th) / math.sin(th)
        q = [x * sa + y * sb for x, y in zip(a, b)]
    n = math.sqrt(sum(x * x for x in q))
    return [x / n for x in q]


class Gltf:
    def __init__(self, path):
        data = open(path, "rb").read()
        n = struct.unpack_from("<I", data, 12)[0]
        self.j = json.loads(data[20:20 + n])
        self.bin = data[20 + n + 8:]
        self.nodes = self.j["nodes"]
        self.parent = {}
        for i, node in enumerate(self.nodes):
            for c in node.get("children", []):
                self.parent[c] = i

    @functools.lru_cache(maxsize=None)
    def accessor(self, index):
        a = self.j["accessors"][index]
        view = self.j["bufferViews"][a["bufferView"]]
        fmt = COMPONENTS[a["componentType"]]
        width = WIDTH[a["type"]]
        size = struct.calcsize(fmt)
        stride = view.get("byteStride", size * width)
        start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
        out = []
        for k in range(a["count"]):
            vals = struct.unpack_from("<" + fmt * width, self.bin, start + k * stride)
            out.append(list(vals) if width > 1 else vals[0])
        return out

    def image(self):
        view = self.j["bufferViews"][self.j["images"][0]["bufferView"]]
        start = view.get("byteOffset", 0)
        return self.bin[start:start + view["byteLength"]]

    def rest_trs(self, i):
        node = self.nodes[i]
        if "matrix" in node:
            raise ValueError("узел с matrix не поддержан: " + node.get("name", str(i)))
        return [node.get("translation", [0, 0, 0]), node.get("rotation", [0, 0, 0, 1]), node.get("scale", [1, 1, 1])]

    def globals(self, local):
        """Мировые матрицы всех узлов по их локальным TRS."""
        out = {}

        def g(i):
            if i not in out:
                m = trs(*local[i])
                out[i] = mul(g(self.parent[i]), m) if i in self.parent else m
            return out[i]

        for i in range(len(self.nodes)):
            g(i)
        return out

    def find(self, name):
        for i, node in enumerate(self.nodes):
            if node.get("name") == name:
                return i
        raise KeyError(name)

    def animation(self, name):
        for a in self.j["animations"]:
            if a["name"] == name:
                return a
        raise KeyError(name)

    def pose_at(self, anim, t):
        local = [self.rest_trs(i) for i in range(len(self.nodes))]
        slot = {"translation": 0, "rotation": 1, "scale": 2}
        for ch in anim["channels"]:
            s = anim["samplers"][ch["sampler"]]
            times, values = self.accessor(s["input"]), self.accessor(s["output"])
            k = 0
            while k + 1 < len(times) and times[k + 1] <= t:
                k += 1
            if k + 1 < len(times) and t > times[k]:
                f = (t - times[k]) / (times[k + 1] - times[k])
                a, b = values[k], values[k + 1]
                v = slerp(a, b, f) if ch["target"]["path"] == "rotation" else [x + (y - x) * f for x, y in zip(a, b)]
            else:
                v = values[k]
            local[ch["target"]["node"]][slot[ch["target"]["path"]]] = v
        return local

    def duration(self, anim):
        return max(self.j["accessors"][anim["samplers"][c["sampler"]]["input"]]["max"][0] for c in anim["channels"])


# glTF смотрит в +z, y вверх; фигура игры смотрит в +x, z вправо: x' = z, z' = -x.
AXES = [0, 0, 1, 0,
        0, 1, 0, 0,
        -1, 0, 0, 0,
        0, 0, 0, 1]


def bake(src_dir, name, spec, out_dir):
    file, meshes, tinted, clips = spec
    g = Gltf(os.path.join(src_dir, file))
    skin = g.j["skins"][0]
    joints = skin["joints"]
    ibm = [from_column_major(m) for m in g.accessor(skin["inverseBindMatrices"])]
    rest = g.globals([g.rest_trs(i) for i in range(len(g.nodes))])

    parts = []  # (tint, vertices [(pos, normal, uv, joints, weights)], indices)
    used = set()
    body_y = []  # рост считается по телу, без оружия и шляп
    for mesh_name in meshes:
        ni = g.find(mesh_name)
        node = g.nodes[ni]
        rigid = None
        if "skin" not in node:
            # жёсткая часть (оружие, шлем): висит на ближайшей кости-предке
            j = g.parent[ni]
            while j not in joints:
                j = g.parent[j]
            joint = joints.index(j)
            # вершина в позе привязки: G_j(t) * IBM_j * v_b = G_узла(t) * v
            rigid = (joint, mul(inverse(ibm[joint]), mul(inverse(rest[j]), rest[ni])))
        for prim in g.j["meshes"][node["mesh"]]["primitives"]:
            at = prim["attributes"]
            pos, nor, uv = g.accessor(at["POSITION"]), g.accessor(at["NORMAL"]), g.accessor(at["TEXCOORD_0"])
            if rigid:
                joint, m = rigid
                pos = [apply(m, p) for p in pos]
                nor = [apply(m, n, 0.0) for n in nor]
                jw = [([joint, 0, 0, 0], [1.0, 0, 0, 0])] * len(pos)
            else:
                jw = list(zip(g.accessor(at["JOINTS_0"]), g.accessor(at["WEIGHTS_0"])))
            for js, ws in jw:
                used.update(jj for jj, ww in zip(js, ws) if ww > 0)
            parts.append((mesh_name in tinted, list(zip(pos, nor, uv, *zip(*jw))), g.accessor(prim["indices"])))
            if not rigid:
                body_y += [p[1] for p in pos]

    # только кости, на которых что-то висит
    keep = sorted(used)
    remap = {j: k for k, j in enumerate(keep)}
    unit = 1.0 / (max(body_y) - min(body_y))
    norm = mul([unit, 0, 0, 0, 0, unit, 0, 0, 0, 0, unit, 0, 0, 0, 0, 1], AXES)
    norm_inv = inverse(norm)

    out = bytearray(b"HMDL")
    out += struct.pack("<I", 1)
    png = g.image()
    out += struct.pack("<I", len(png)) + png
    out += struct.pack("<I", len(keep))
    out += struct.pack("<I", len(parts))
    for tint, verts, indices in parts:
        out += struct.pack("<BI", 1 if tint else 0, len(verts))
        for p, n, uv, js, ws in verts:
            p = apply(norm, p)
            n = apply(norm, n, 0.0)
            ln = math.sqrt(sum(x * x for x in n)) or 1.0
            js = [remap.get(jj, 0) if ww > 0 else 0 for jj, ww in zip(js, ws)]
            out += struct.pack("<3f3f2f4B4f", *p, *(x / ln for x in n), *uv, *js, *ws)
        out += struct.pack("<I", len(indices)) + struct.pack("<%dH" % len(indices), *indices)
    out += struct.pack("<I", len(clips))
    for game_name, clip in clips.items():
        anim = g.animation(clip)
        frames = int(round(g.duration(anim) * FPS)) + 1
        out += struct.pack("<B", len(game_name)) + game_name.encode() + struct.pack("<fI", FPS, frames)
        for f in range(frames):
            gl = g.globals(g.pose_at(anim, f / FPS))
            for j in keep:
                m = mul(norm, mul(gl[joints[j]], mul(ibm[j], norm_inv)))
                out += struct.pack("<12f", *m[:12])
    path = os.path.join(out_dir, name + ".hmdl")
    open(path, "wb").write(out)
    print(f"{path}: {sum(len(v) for _, v, _ in parts)} вершин, {len(keep)} костей, {len(out) // 1024} КБ")


def main():
    src = sys.argv[1]
    out_dir = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "models")
    os.makedirs(out_dir, exist_ok=True)
    for name, spec in CREATURES.items():
        bake(src, name, spec, out_dir)


if __name__ == "__main__":
    main()
