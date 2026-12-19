"""Read the exported 3.8 atlas and pack referenced pixels in 4.2 syntax."""
from functools import lru_cache
from PIL import Image


def pair(line):
    return tuple(map(int, line.split(':')[1].split(',')))


@lru_cache(maxsize=2)
def page(path):
    return Image.open(path).convert('RGBA')


class Atlas:
    def __init__(self, path):
        self.regions = {}
        lines = path.read_text().splitlines()
        for i, name in enumerate(lines[:-1]):
            if name.endswith('.png'):
                texture = path.parent / name
            elif name and lines[i + 1].strip().startswith('rotate:'):
                rotated = lines[i + 1].split(':')[1].strip() == 'true'
                x, y = pair(lines[i + 2])
                w, h = pair(lines[i + 3])
                original = pair(lines[i + 4])
                left, bottom = pair(lines[i + 5])
                box = (x, y, x + (h if rotated else w), y + (w if rotated else h))
                self.regions[name] = texture, box, rotated, original, (left, original[1] - bottom - h)

    def extract(self, name):
        texture, box, rotated, original, offset = self.regions[name]
        pixels = page(texture).crop(box)
        if rotated:
            pixels = pixels.transpose(Image.Transpose.ROTATE_270)
        result = Image.new('RGBA', original)
        result.paste(pixels, offset)
        if not result.getbbox():
            raise ValueError(f'empty region: {name}')
        return result


def pack(directory, regions):
    # Tallest first, with a transparent gutter for linear sampling.
    width = 4096
    canvas = Image.new('RGBA', (width, width))
    x = y = 2
    bottom = 0
    lines = []
    for name in sorted(regions, key=lambda k: (-regions[k].height, k)):
        image = regions[name]
        w, h = image.size
        if x + w + 2 > width:
            x, y = 2, bottom + 4
        bottom = max(bottom, y + h)
        if bottom + 2 > width or w + 4 > width:
            raise ValueError('Atlas exceeds format 1 limits')
        canvas.paste(image, (x, y))
        lines.extend((name, f'bounds:{x},{y},{w},{h}'))
        x += w + 4
    height = bottom + 2
    canvas.crop((0, 0, width, height)).save(directory / 'dlc.png')
    header = ['dlc.png', f'size:{width},{height}', 'filter:Linear,Linear']
    (directory / 'dlc.atlas').write_text('\n'.join(header + lines) + '\n')
