"""Counts the classes of objects held by JNI global references in a heap dump."""
import collections, struct, sys


def globals_by_class(path):
    d = open(path, 'rb').read(); p = d.index(b'\0') + 1; n = struct.unpack_from('>I', d, p)[0]; p += 12
    ident = lambda q: int.from_bytes(d[q:q + n], 'big')
    names, classes, held, kind = {}, {}, collections.Counter(), {}
    size = {2: n, 4: 1, 5: 2, 6: 4, 7: 8, 8: 1, 9: 2, 10: 4, 11: 8}
    roots = {0xff: n, 0x01: 2 * n, 0x02: n + 8, 0x03: n + 8, 0x04: n + 4, 0x05: n, 0x06: n + 4, 0x07: n, 0x08: n + 8,
             0x89: n, 0x8a: n, 0x8b: n, 0x8c: n, 0x8d: n, 0x8e: n + 8, 0x90: n, 0xfe: 4 + n, 0xc3: n + 4 + 4 + 1}
    refs = []
    while p < len(d):
        tag, _, length = struct.unpack_from('>BII', d, p); p += 9; end = p + length
        if tag == 1: names[ident(p)] = d[p + n:end].decode(errors='replace')
        elif tag == 2: classes[ident(p + 4)] = ident(p + 8 + n)
        elif tag in (0x0c, 0x1c):
            q = p
            while q < end:
                t = d[q]; q += 1
                if t == 0x01: refs.append(ident(q))
                if t in roots: q += roots[t]
                elif t == 0x20:
                    q += 7 * n + 8
                    c = struct.unpack_from('>H', d, q)[0]; q += 2; assert not c, 'constant pool'
                    c = struct.unpack_from('>H', d, q)[0]; q += 2
                    for _ in range(c): q += 3 + size[d[q + 2]]
                    c = struct.unpack_from('>H', d, q)[0]; q += 2
                    for _ in range(c): q += n + 1 + size[d[q + n]]
                    c = struct.unpack_from('>H', d, q)[0]; q += 2 + c * (n + 1)
                elif t == 0x21: kind[ident(q)] = ident(q + n + 4); q += 2 * n + 4; q += 4 + struct.unpack_from('>I', d, q)[0]
                elif t == 0x22: q += n + 4; c = struct.unpack_from('>I', d, q)[0]; q += 4 + n + c * n
                elif t == 0x23: q += n + 4; c, k = struct.unpack_from('>IB', d, q); q += 5 + c * size[k]
                else: raise ValueError(f'tag {t:#x} at {q}')
        p = end
    for r in refs: held[names.get(classes.get(kind.get(r)), 'class or array')] += 1
    return held


if __name__ == '__main__':
    for k, v in globals_by_class(sys.argv[1]).most_common(40): print(v, k)
