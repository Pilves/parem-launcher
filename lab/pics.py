"""Draws the test wallpapers as 1080x2400 PNG files. Standard library only."""
import math, pathlib, random, struct, sys, zlib

W, H = 1080, 2400


def save(path, rows):
    chunk = lambda t, d: struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d))
    raw = b''.join(b'\0' + r for r in rows)
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', W, H, 8, 2, 0, 0, 0))
                     + chunk(b'IDAT', zlib.compress(raw, 6)) + chunk(b'IEND', b''))


def flat(hexcolor):
    return [bytes.fromhex(hexcolor) * W] * H


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def ramp(stops):
    rows = []
    for y in range(H):
        p = y / (H - 1)
        for (p0, c0), (p1, c1) in zip(stops, stops[1:]):
            if p <= p1: break
        rows.append(bytes(int(v + .5) for v in mix(c0, c1, (p - p0) / (p1 - p0))) * W)
    return rows


def noise(cell, seed):
    """Smooth value noise on a half size grid, 0 to 1."""
    r = random.Random(seed); w, h = W // 2, H // 2
    gw, gh = w // cell + 2, h // cell + 2
    g = [[r.random() for _ in range(gw)] for _ in range(gh)]
    s = [(i / cell) ** 2 * (3 - 2 * i / cell) for i in range(cell)]
    out = []
    for y in range(h):
        a, b, t = g[y // cell], g[y // cell + 1], s[y % cell]
        line = [p + (q - p) * t for p, q in zip(a, b)]
        out.append([line[x // cell] + (line[x // cell + 1] - line[x // cell]) * s[x % cell] for x in range(w)])
    return out


def doubled(pixel):
    rows = []
    for y in range(H // 2):
        row = bytearray()
        for x in range(W // 2):
            c = bytes(max(0, min(255, int(v))) for v in pixel(x, y)); row += c + c
        rows += [bytes(row)] * 2
    return rows


def sky():
    """Bright day: blue sky with white clouds, sea and pale sand."""
    n1, n2, n3 = noise(150, 1), noise(50, 2), noise(9, 3)

    def pixel(x, y):
        p = y / (H / 2)
        if p < .62:
            base = mix((104, 164, 226), (206, 228, 244), p / .62)
            cloud = max(0, min(1, (n1[y][x] * .65 + n2[y][x] * .35 - .42) * 4))
            return mix(base, (250, 251, 253), cloud)
        if p < .74:
            return mix((70, 140, 170), (140, 200, 205), (p - .62) / .12 + (n3[y][x] - .5) * .5)
        return tuple(v + (n3[y][x] - .5) * 26 for v in (226, 206, 172))
    return doubled(pixel)


def busy():
    """Leaves, light and shade: strong detail at the size of the letters."""
    n1, n2, n3 = noise(24, 4), noise(8, 5), noise(90, 6)

    def pixel(x, y):
        v = n1[y][x] * .5 + n2[y][x] * .5
        if v > .62: return 245, 240, 205
        if v > .5: return mix((90, 150, 50), (225, 120, 60), n3[y][x])
        return mix((18, 40, 22), (60, 30, 70), n3[y][x])
    return doubled(pixel)


PICS = dict(
    white=lambda: flat('ffffff'), black=lambda: flat('000000'), grey=lambda: flat('808080'),
    palegrey=lambda: flat('c0c0c0'), pink=lambda: flat('ff4fa0'), yellow=lambda: flat('ffd600'),
    blue=lambda: flat('1040ff'), sky=sky, busy=busy,
    paletop=lambda: ramp([(0, (244, 242, 236)), (.35, (214, 216, 222)), (.6, (90, 98, 112)), (1, (14, 18, 24))]),
    darktop=lambda: ramp([(0, (14, 18, 24)), (.35, (60, 68, 84)), (.6, (196, 190, 184)), (1, (248, 240, 228))]))

if __name__ == '__main__':
    out = pathlib.Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
    for name, draw in PICS.items():
        save(out / (name + '.png'), draw())
