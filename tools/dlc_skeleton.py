"""Offline reader for the cosmetic attachments of the mobile 3.8 export."""
import io
import struct


class Skeleton38:
    def __init__(self, path):
        self.stream = io.BytesIO(path.read_bytes())
        self.string()  # skeleton hash
        version = self.string()
        self.floats(4)  # bounds
        if version != '3.8.84' or self.byte():
            raise ValueError('Expected the stripped Spine 3.8.84 export')
        self.strings = [''] + [self.string() for _ in range(self.varint())]
        self.bones, self.slots, self.data = [], [], {}
        for i in range(self.varint()):
            name = self.string()
            parent = self.varint() if i else 0
            self.bones.append((name, parent, self.floats(8)))
            self.varint()  # transform mode
            self.byte()  # skin required
        for _ in range(self.varint()):
            self.slots.append((self.string(), self.varint()))
            self.stream.read(8)  # light and dark colors
            self.ref()
            self.varint()  # blend mode
        # Skip IK, transform, then path constraints. Each skin also has four
        # index lists (required bones and these three constraint types).
        for modes, flags, floats, tail in [(0, 0, 2, 4), (0, 2, 10, 0), (3, 0, 5, 0)]:
            for _ in range(self.varint()):
                self.string()
                self.varint()
                self.byte()
                self.indices()
                for _ in range(1 + modes):
                    self.varint()
                self.stream.read(flags + 4 * floats + tail)
        self.skin('default')
        for _ in range(self.varint()):
            self.skin(self.ref())
        self.stream.close()

    def byte(self):
        return self.stream.read(1)[0]

    def varint(self):
        value = 0
        for shift in range(0, 35, 7):
            b = self.byte()
            value |= (b & 127) << shift
            if b < 128:
                return value
        raise ValueError('Invalid Spine varint')

    def string(self):
        return self.stream.read(max(0, self.varint() - 1)).decode()

    def ref(self):
        return self.strings[self.varint()]

    def floats(self, count):
        return struct.unpack(f'>{count}f', self.stream.read(count * 4))

    def indices(self):
        for _ in range(self.varint()):
            self.varint()

    def vertices(self, count):
        if not self.byte():
            return self.floats(count * 2)
        return [[(self.varint(), *self.floats(3)) for _ in range(self.varint())]
                for _ in range(count)]

    def attachment(self):
        self.ref()  # attachment name
        kind = self.byte()
        if kind in (0, 2, 3):
            self.ref()  # atlas path
            if kind == 0:
                region = self.floats(7)
                self.stream.read(4)
                return 'region', region
            self.stream.read(4)  # tint
            if kind == 3:
                skin, parent = self.ref(), self.ref()
                self.byte()
                return 'link', skin, parent
            count = self.varint()
            uv = self.floats(count * 2)
            size = self.varint()
            triangles = struct.unpack(f'>{size}H', self.stream.read(2 * size))
            vertices = self.vertices(count)
            self.varint()  # hull length
            return 'mesh', vertices, uv, triangles
        if kind == 1:
            return 'box', self.vertices(self.varint())
        if kind == 4:
            self.stream.read(2)
            count = self.varint()
            self.vertices(count)
            self.floats(count // 3)
            return 'path',
        if kind == 5:
            return 'point', self.floats(3)
        if kind == 6:
            self.varint()
            return 'clip', self.vertices(self.varint())
        raise ValueError(f'Unsupported attachment type {kind}')

    def skin(self, name):
        if name != 'default':
            for _ in range(4):
                self.indices()
        for _ in range(self.varint()):
            slot = self.slots[self.varint()][0]
            for _ in range(self.varint()):
                key = self.ref()
                attachment = self.attachment()
                if slot.startswith(('costumes_', 'umbrella')):
                    self.data[name, slot, key] = attachment
