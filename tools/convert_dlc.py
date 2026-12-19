"""Offline release builder. Run from the project root with Python 3 + Pillow."""
import argparse
import csv
import json
import math
import re
import tempfile
import zipfile
from collections import defaultdict
from pathlib import Path

from PIL import Image, ImageOps

from dlc_atlas import Atlas, pack
from dlc_skeleton import Skeleton38

RAW = Path('rawmv-unity-project')
SOURCE = RAW / 'DLCAssets/ExportedProject/Assets/abres'
legacy = Skeleton38(SOURCE / 'spine/characters/player/common/Character.skel.bytes')
PACKAGE = 'mobile-legacy'
NAMES = {
    'schinese': '小动物之星', 'tchinese': '小動物之星',
    'english': 'Xiao Dong Wu Zhi Xing', 'japanese': '初代モバイル版・限定衣装集',
    'koreana': '샤오둥우즈싱', 'russian': 'Сяо Дун У Чжи Син',
    'german': 'Xiao Dong Wu Zhi Xing', 'italian': 'Xiao Dong Wu Zhi Xing',
    'french': 'Xiao Dong Wu Zhi Xing',
    'spanish': 'Xiao Dong Wu Zhi Xing', 'brazilian': 'Xiao Dong Wu Zhi Xing',
    'latam': 'Xiao Dong Wu Zhi Xing',
}
CATEGORIES = ['clothes', 'hats', 'beards', 'glasses', 'umbrellas']
# 普通 / 优秀 / 精良 / 珍稀 / 史诗 / 传说. The main catalog ends in Mythic.
TIERS = [0, 1, 1, 2, 3, 4]
SLOTS = {'costumes_coat': 'costumes_dress', 'costumes_hat_back': 'neck_attachments',
         'costumes_L_hand': 'hand_extra2', 'costumes_R_sleeve_shoulder': 'bodyarmor3_R_arm',
         'umbrella_animation': 'umbrella_top', 'costumes_glasses3': 'costumes_glasses2'}


def table(name):
    lines = (SOURCE / f'config/{name}.bytes').read_text().splitlines()
    return csv.DictReader(lines[3:], fieldnames=lines[1].split('\t'), delimiter='\t')


def parts(row):
    for n in range(1, 16):
        if row.get(f'slot{n}'):
            yield {k: row[k + str(n)].strip() for k in ('skin', 'slot', 'template', 'region', 'regionCut')
                   if row.get(k + str(n), '').strip()}


def weight(index, x, y, w):
    # Collapse obsolete auxiliary controls onto their parent in setup pose.
    name, parent, (angle, dx, dy, *_) = legacy.bones[index]
    if name in ('costumes_tie_CTRL', 'costumes_tie', 'hat_rotate', 'hat_rotate2',
                'hat_rotate3', 'hat_visor_fan', 'hair3', 'umbrella_animation', 'umbrella_animation_CTRL'):
        c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
        return weight(parent, dx + c*x - s*y, dy + s*x + c*y, w)
    if name == 'arm1_R':
        name = 'arm1_R[#FF1414]'
    # hand_L is a weapon target in 4.2. The claw socket follows the animated
    # end of arm2_L even when the weapon target stays in the idle pose.
    if name == 'hand_L':
        name = 'claws_hand_L'
    return name, round(x, 4), round(y, 4), round(w, 6)


def geometry(skin, slot, template):
    a = legacy.data[skin, slot, template]
    if a[0] == 'link':
        return geometry(a[1] or 'default', slot, a[2])
    # These are edits of the same vertex layout. Export only the tailoring
    # delta. The 4.2 slot owns the triangles, weights and deformation timeline.
    base = {'sleeve_long_template_wide': 'sleeve_long_template',
            'sleeve_long_puppet': 'sleeve_long_template', 'oneyear': 'body_template',
            'body_template_width': 'body_template', 'body_template_width_width': 'body_template',
            'dress_template_width': 'dress_template'}.get(template)
    if base:
        original = legacy.data['default' if 'sleeve' in slot else '_clothes', slot, base]
        assert len(a[1]) == len(original[1])
        # Left front lost two contour vertices between 3.8 and 4.2.
        indices = [i for i in range(len(a[1])) if slot != 'costumes_L_sleeve_front' or i not in (4, 9)]
        offsets, uv = [], []
        for i in indices:
            v, old = a[1][i], original[1][i]
            assert [w[0] for w in v] == [w[0] for w in old]
            offsets.append([weight(w[0], w[1]-o[1], w[2]-o[2], 1)[:3] for w, o in zip(v, old)])
            uv.extend(round(a[2][j]-original[2][j], 6) for j in (2*i, 2*i+1))
        return {'fit': dict(base=base, offsets=offsets, uv=uv)}
    bone = dict(legacy.slots)[slot]
    if a[0] == 'region':
        angle, x, y, sx, sy, width, height = a[1]
        if slot not in ('costumes_hat_back', 'costumes_L_hand', 'umbrella_animation'):
            return {'region': [round(n, 5) for n in a[1]]}
        # The draw-order substitute has a different bone. Use a weighted quad.
        c, s = math.cos(math.radians(angle)), math.sin(math.radians(angle))
        uv, tri = [0, 0, 0, 1, 1, 1, 1, 0], [0, 1, 2, 2, 3, 0]
        vertices = []
        for u, v in zip(uv[::2], uv[1::2]):
            dx, dy = (u-.5)*width*sx, (.5-v)*height*sy
            vertices.append([(bone, x + c*dx - s*dy, y + s*dx + c*dy, 1)])
    else:
        assert a[0] == 'mesh', (slot, template, a[0])
        vertices, uv, tri = a[1:]
        if isinstance(vertices, tuple):
            vertices = [[(bone, x, y, 1)] for x, y in zip(vertices[::2], vertices[1::2])]
    return {'mesh': dict(vertices=[[weight(*w) for w in v] for v in vertices],
                         uv=[round(n, 6) for n in uv], triangles=tri)}


class Converter:
    def __init__(self):
        self.atlas = Atlas(SOURCE / 'spine/characters/player/ui/Character_full.atlas.txt')
        self.shapes, self.images, self.templates = {}, {}, {}
        self.ids, self.bases = set(), set()
        for path in sorted(Path('assets/configs').glob('*.json')):
            rows = json.loads(path.read_text())
            if not isinstance(rows, list):
                continue
            for row in rows:
                if 'inventoryID' in row:
                    self.ids.add(row['inventoryID'])
                if 'spineBaseSkin' in row:
                    self.bases.add(row['spineBaseSkin'])
                for p in row.get('spineParts', []):
                    self.templates[p['slot'], p['template']] = p['skin']

    def binding(self, part):
        old, template, skin = (part[k] for k in ('slot', 'template', 'skin'))
        # The legacy mobile outfit stores its tail in the old pants slot. In
        # the 4.2 rig that slot is a lower-body layer, while the native tail
        # slot already has the correct draw order and animation. Reuse its
        # attachment and replace only its region.
        if old == 'costumes_pants' and template == 'tiger_player_tail':
            old, template = 'costumes_tail', 'tail_chicken'
        slot = SLOTS.get(old, old)
        if template == 'umbrella_handle_template':
            template = 'umbrella_handle_full_template'
        if old.endswith('_leg') and legacy.data[skin, old, template][0] == 'link':
            template = 'leg_template'
        if template in ('sleeve_tshirt_kindergarten', 'sleeve_elf_template'):
            template = 'sleeve_shirt_template'
        native = self.templates.get((slot, template))
        # The 4.2 Caw Caw dress has a shorter, differently weighted hem.
        # Keep the padded coat's 3.8 cut to cover the waistband instead of
        # treating the same template name as interchangeable across rigs.
        legacy_coat = (slot, template, part['region']) == (
            'costumes_body', 'dress_CawCaw', 'costumes/dress/cotton_panda')
        if native and not legacy_coat:
            return dict(slot=slot, template=template, skin=native)
        key = f'dlc/{PACKAGE}/{old}/{template}'
        if key not in self.shapes:
            default = 'Fox/Fox' if skin == '#BASE_ANIMAL' else skin
            variants = {'default': geometry(default, old, template)}
            if skin == '#BASE_ANIMAL':
                for base in sorted(self.bases):
                    source = base.replace('/-', '/')
                    if (source, old, template) in legacy.data:
                        shape = geometry(source, old, template)
                        if shape != variants['default']:
                            variants[base] = shape
            self.shapes[key] = variants
        return dict(slot=slot, template=key, skin='default')

    def convert(self, pieces):
        slots = {p['slot']: p for p in pieces}
        result = []
        for part in pieces:
            slot = part['slot']
            if slot.endswith('_sleeve_front') and part['template'] == 'sleeve_long_template':
                assert slots[slot[:-6]]['region'] == part['region']
                continue
            binding = self.binding(part)
            if slot.endswith('_sleeve') and not binding['template'].startswith('dlc/'):
                binding['includeFront'] = slot + '_front' in slots
            for k in ('region', 'regionCut'):
                if k in part:
                    name = f'dlc/{PACKAGE}/{part[k]}'
                    if name not in self.images:
                        self.images[name] = self.atlas.extract(part[k])
                    binding[k] = name
            result.append(binding)
        return result


def write_json(path, value, compact=False):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=None if compact else 2) + '\n')


def translate(texts):
    rows = Path(__file__).with_name('mobile_names.txt').read_text().splitlines()
    rows += Path(__file__).with_name('mobile_descriptions.txt').read_text().splitlines()
    header = rows.pop(0).split('|')
    translations = {}
    for row in rows:
        values = dict(zip(header, row.split('|'), strict=True))
        values['latam'] = values['spanish'].replace('Gafas', 'Lentes').replace('Pegatina', 'Calcomanía')
        translations[values['schinese']] = values
    for text in texts.values():
        source = text['schinese']
        key, _, author = source.partition('（设计师：')
        season = re.search(r'S(\d+)', key)
        for lang, value in translations[re.sub(r'S\d+', 'S#', key)].items():
            if lang == 'schinese':
                continue
            if season:
                value = value.replace('S#', season.group())
            if author:
                value += ' | ' + author.removesuffix('）')
            text[lang] = value
        assert text.keys() == NAMES.keys() and all(text.values())


def build(dest):
    for subdir in ('configs', 'icons', 'spine'):
        (dest / subdir).mkdir(parents=True)
    c = Converter()
    items = {r['ItemId']: r for r in table('Items')}
    icons = {p.stem.lower(): p for p in (SOURCE / 'ui/inventoryicons').glob('*.png')}
    configs, catalog, texts = defaultdict(list), {}, {}

    def add(key, category, parts38, icon, source, name):
        assert key not in catalog and key not in c.ids and parts38
        row = dict(inventoryID=key, icon=key, spineParts=c.convert(parts38))
        for flag in ('hideHair1', 'hideHair2'):
            if source.get(flag) == '1':
                row[flag] = True
        configs[category].append(row)
        icon.save(dest / f'icons/{key}.png')
        record = items[source['inventoryID']]
        desc, tier = record['ItemDesc'], int(record['Rarity'])
        catalog[key] = dict(rarity=TIERS[tier], description=desc, sourceId=int(record['Id']), sourceRarity=tier)
        texts['Item.' + key] = {'schinese': name}
        texts['ItemDescrip.' + desc] = {'schinese': desc}

    for category in CATEGORIES:
        for row in table(category.title()):
            key = row['inventoryID']
            if key in c.ids:
                continue
            icon = Image.open(icons[Path(row['icon']).name.lower()]).convert('RGBA')
            pieces = list(parts(row))
            neck = [p for p in pieces if p['slot'] == 'costumes_tie']
            body = [p for p in pieces if p not in neck]
            add(key, category if body else 'neck', body or neck, icon, row, items[key]['ItemName'])
            if neck and body:
                image = c.atlas.extract(neck[0]['region'])
                name = {'ClothesTycoon': '大金链', 'ClothesRabbitaSmith': '温柔秋意围巾'}[key]
                add(key + 'Neck', 'neck', neck, ImageOps.pad(image, (256, 256)), row, name)
    for category, rows in configs.items():
        write_json(dest / f'configs/{category}.json', rows)
    pack(dest / 'spine', c.images)
    write_json(dest / 'spine/shapes.json', c.shapes, compact=True)
    write_json(dest / 'catalog.json', catalog)
    translate(texts)
    write_json(dest / 'languages.json', texts)
    write_json(dest / 'manifest.json', dict(format=1, id=PACKAGE, name=NAMES['schinese'], names=NAMES,
               version='1.0', spine='4.2', categories=sorted(configs)))
    print({k: len(v) for k, v in configs.items()}, len(c.images), 'regions', len(c.shapes), 'shapes')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=Path('DLC'))
    root = parser.parse_args().output
    root.mkdir(parents=True, exist_ok=True)
    filename = NAMES['schinese'] + '.zip'
    if (root / PACKAGE).exists() or (root / filename).exists():
        parser.error('Output already exists; choose a fresh --output directory')
    with tempfile.TemporaryDirectory(dir=root, prefix='.convert-') as tmp:
        dest = Path(tmp) / PACKAGE
        build(dest)
        archive = Path(tmp) / filename
        with zipfile.ZipFile(archive, 'x') as out:
            for path in sorted(dest.rglob('*')):
                if path.is_file():
                    out.writestr(zipfile.ZipInfo(path.relative_to(dest).as_posix()),
                                 path.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
        dest.rename(root / PACKAGE)
        archive.rename(root / archive.name)


if __name__ == '__main__':
    main()
