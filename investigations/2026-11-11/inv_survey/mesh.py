import struct
STRIDE, FOOTER, MASK = 44, 40, 256.0
RAMP = (16, 2, 64, 8)


def parse(b):
    nv, nt = struct.unpack_from("<II", b, 0)
    ix = 8 + nv * STRIDE
    assert len(b) == ix + nt * 6 + FOOTER, (len(b), nv, nt)
    V = []
    for i in range(nv):
        o = 8 + i * STRIDE
        p = struct.unpack_from("<3f", b, o)
        n = struct.unpack_from("<3f", b, o + 12)
        col = struct.unpack_from("<I", b, o + 24)[0]
        uv0 = struct.unpack_from("<2f", b, o + 28)
        uv1 = struct.unpack_from("<2f", b, o + 36)
        V.append((p, n, col, uv0, uv1))
    T = [struct.unpack_from("<3H", b, ix + i * 6) for i in range(nt)]
    return V, T


def placed_look(uv1):
    x, y = uv1[0] * MASK, uv1[1] * MASK
    rx, ry, rw, rh = RAMP
    return (x < 8 and y >= MASK - 8) or (x >= MASK - 8 and y < 8) or (rx <= x < rx + rw and ry <= y < ry + rh)


def placed_mix(uv1):
    x, y = uv1[0] * MASK, uv1[1] * MASK
    rx, _, rw, _ = RAMP
    if x < 8 and y >= MASK - 8:
        return 0.0
    if x >= MASK - 8 and y < 8:
        return 255.0
    return min(max((x - rx - 0.5) / (rw - 1) * 255, 0), 255)


def raster(tris, step=1.0):
    """yield (gx, gz, y, tri_index) for grid points (multiples of step) inside each triangle (xz)"""
    for ti, (a, b, c) in enumerate(tris):
        x0, x1 = min(a[0], b[0], c[0]), max(a[0], b[0], c[0])
        z0, z1 = min(a[2], b[2], c[2]), max(a[2], b[2], c[2])
        d = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2])
        if abs(d) < 1e-9:
            continue
        gx = int(x0 // step)
        while gx * step <= x1:
            x = gx * step
            gz = int(z0 // step)
            while gz * step <= z1:
                z = gz * step
                l0 = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / d
                l1 = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / d
                l2 = 1 - l0 - l1
                if l0 >= -1e-6 and l1 >= -1e-6 and l2 >= -1e-6:
                    yield gx, gz, l0 * a[1] + l1 * b[1] + l2 * c[1], ti
                gz += 1
            gx += 1
