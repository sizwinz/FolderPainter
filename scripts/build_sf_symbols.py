"""Build FolderPainter's local SF Symbols pack from licensed vector exports."""

import argparse
import json
import plistlib
import re
import xml.etree.ElementTree as ET
from pathlib import Path, PurePosixPath
from zipfile import ZipFile

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.svgLib.path import parse_path
from fontTools.ttLib import TTFont


BLOCK_SIZE = 192
SVG = "{http://www.w3.org/2000/svg}"
SYMBOL_NAME = re.compile(r"[a-z0-9.]+")
NON_TOPICAL_CATEGORIES = {"all", "whatsnew", "draw", "variable", "multicolor"}

CHINESE_TERMS = {
    "airplane": "飞机 航班", "alarm": "闹钟", "archive": "归档", "arrow": "箭头",
    "battery": "电池 电量", "bell": "铃铛 通知", "book": "书籍 图书",
    "calendar": "日历 日期", "camera": "相机 照片", "car": "汽车",
    "checkmark": "勾选 对勾 确认", "clock": "时钟 时间", "cloud": "云 云端",
    "computer": "电脑 计算机", "document": "文档 文件", "down": "向下",
    "download": "下载", "ear": "耳朵 听力", "envelope": "信封 邮件", "eye": "眼睛 查看",
    "file": "文件", "folder": "文件夹 目录", "gear": "齿轮 设置", "gearshape": "齿轮 设置",
    "globe": "地球 全球", "headphones": "耳机", "heart": "爱心 心形",
    "house": "房屋 首页", "key": "钥匙", "leaf": "叶子 植物", "left": "向左",
    "link": "链接", "lock": "锁 加密", "magnifyingglass": "搜索 放大镜",
    "map": "地图 导航", "message": "消息 对话", "microphone": "麦克风",
    "moon": "月亮 夜晚", "music": "音乐", "note": "笔记", "paintbrush": "画笔",
    "pencil": "铅笔 编辑", "person": "人物 用户", "phone": "电话 手机",
    "photo": "照片 图片", "play": "播放", "plus": "加号 添加", "printer": "打印机",
    "rain": "雨 下雨", "right": "向右", "search": "搜索",
    "shield": "盾牌 安全", "snow": "雪 下雪", "speaker": "扬声器 音量",
    "star": "星星 收藏", "sun": "太阳 晴天", "trash": "垃圾桶 删除",
    "up": "向上", "upload": "上传", "video": "视频", "wifi": "无线网络",
    "wind": "风", "xmark": "叉号 关闭",
}


def plist(path):
    with path.open("rb") as file:
        return plistlib.load(file)


def titles(contents, locale):
    options = contents.glob(f"Frameworks/**/{locale}.lproj/CategoryTitles.strings")
    path = next(options, None)
    return plist(path) if path else {}


def normalized_outline(svg):
    root = ET.fromstring(svg)
    group = root.find(SVG + "g")
    if group is None or not group.get("transform", "").startswith("scale(1,-1) translate("):
        raise ValueError("Expected the SF Symbols outline export with a vertical flip")
    paths = [item.attrib["d"] for item in group.findall(SVG + "path")]
    bounds = BoundsPen(None)
    for path in paths:
        parse_path(path, bounds)
    if bounds.bounds is None:
        raise ValueError("Symbol has no drawable outline")

    left, bottom, right, top = bounds.bounds
    scale = 20 / max(right - left, top - bottom)
    output = SVGPathPen(None, precision=3)
    transform = (scale, 0, 0, -scale, 12 - (left + right) * scale / 2, 12 + (bottom + top) * scale / 2)
    scaled = TransformPen(output, transform)
    for path in paths:
        parse_path(path, scaled)
    return output.getCommands()


def symbol_glyph_names(metadata, names, characters):
    names = names.read_text(encoding="utf-8-sig").split()
    characters = [char for char in characters.read_text(encoding="utf-8-sig") if not char.isspace()]
    if len(names) != len(characters) or len(set(names)) != len(names):
        raise ValueError("Symbol names and characters must be uniquely paired")
    glyphs = {name: f"uni{ord(char):X}.large" for name, char in zip(names, characters)}
    aliases = {}
    for file in (metadata / "name_aliases.strings", metadata / "legacy_aliases.strings"):
        if file.is_file():
            data = file.read_bytes()
            encoding = "utf-16" if data.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig"
            aliases.update(re.findall(r'"([a-z0-9.]+)"\s*=\s*"([a-z0-9.]+)"', data.decode(encoding)))
    for alias, canonical in aliases.items():
        if alias in glyphs:
            glyphs.setdefault(canonical, glyphs[alias])
    for alias, canonical in aliases.items():
        if canonical in glyphs:
            glyphs.setdefault(alias, glyphs[canonical])
    return glyphs


def weight_glyph_sets(font):
    locations = {font["name"].getDebugName(instance.subfamilyNameID): instance.coordinates
                 for instance in font["fvar"].instances}
    weights = ("Regular", "Thin", "Bold")
    if not all(weight in locations for weight in weights):
        raise ValueError("Expected named Regular, Thin, and Bold instances in the SF Symbols font")
    return [font.getGlyphSet(location=locations[weight]) for weight in weights]


def weighted_outlines(glyph_sets, glyph):
    if not glyph or glyph not in glyph_sets[0]:
        return None
    bounds = []
    for glyph_set in glyph_sets:
        pen = BoundsPen(glyph_set)
        glyph_set[glyph].draw(pen)
        if not pen.bounds:
            return None
        bounds.append(pen.bounds)

    # Share one box so weight changes preserve the font's alignment and relative scale.
    left = min(box[0] for box in bounds)
    bottom = min(box[1] for box in bounds)
    right = max(box[2] for box in bounds)
    top = max(box[3] for box in bounds)
    scale = 20 / max(right - left, top - bottom)
    transform = (scale, 0, 0, -scale, 12 - (left + right) * scale / 2, 12 + (bottom + top) * scale / 2)
    paths = []
    for glyph_set in glyph_sets:
        pen = SVGPathPen(glyph_set, precision=3)
        glyph_set[glyph].draw(TransformPen(pen, transform))
        paths.append(pen.getCommands())
    return paths


def write_json(directory, filename, value):
    (directory / filename).write_text(json.dumps(value, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")


def build(contents, archive, output, version, font=None, names=None, characters=None):
    resources = contents / "Resources"
    metadata = resources / "Metadata"
    definitions = plist(metadata / "categories.plist")
    assignments = plist(metadata / "symbol_categories.plist")
    terms = plist(metadata / "symbol_search.plist")
    enhanced_path = resources / "symbols_with_enhanced_keywords.plist"
    enhanced = plist(enhanced_path) if enhanced_path.is_file() else {}
    en = titles(contents, "en")
    zh = titles(contents, "zh_CN")
    category_rows = {}
    for item in definitions:
        key = item["key"]
        if key in NON_TOPICAL_CATEGORIES:
            continue
        english = en.get("sfsymbols-category-" + key, item["label"])
        chinese = zh.get("sfsymbols-category-" + key, english)
        category_rows[key] = (key, english, chinese)
    category_rows["other"] = ("other", "Other", "其他")

    records = []
    outlines = []
    weights = []
    glyph_names = symbol_glyph_names(metadata, names, characters) if font else {}
    glyph_sets = weight_glyph_sets(font) if font else None
    used_categories = set()
    with ZipFile(archive) as source:
        files = (PurePosixPath(name) for name in source.namelist())
        entries = sorted((file.stem, str(file)) for file in files
                         if file.parent.name == "symbols" and file.suffix == ".svg")
        if not entries:
            raise ValueError("No symbols/*.svg exports found in the source archive")
        for name, filename in entries:
            if not SYMBOL_NAME.fullmatch(name):
                raise ValueError(f"Invalid symbol name: {name}")
            groups = [key for key in assignments.get(name, []) if key in category_rows] or ["other"]
            used_categories.update(groups)
            keywords = [*terms.get(name, []), *enhanced.get(name, [])]
            words = set(re.findall(r"[a-z]+", " ".join([name, *keywords]).lower()))
            keywords.extend(CHINESE_TERMS[word] for word in sorted(words) if word in CHINESE_TERMS)
            keywords.extend(value for key in groups for value in category_rows[key][1:])
            records.append([name, groups, " ".join(dict.fromkeys(value.lower() for value in keywords))])
            try:
                paths = weighted_outlines(glyph_sets, glyph_names.get(name)) if glyph_sets else None
                outlines.append(paths[0] if paths else normalized_outline(source.read(filename)))
                weights.append(paths[1:] if paths else None)
            except (ValueError, KeyError, ET.ParseError) as error:
                raise ValueError(f"Invalid outline for {name}: {error}") from error

    output.mkdir(parents=True, exist_ok=True)
    rows = [row for key, row in category_rows.items() if key in used_categories]
    weighted_count = sum(path is not None for path in weights)
    for start in range(0, len(outlines), BLOCK_SIZE):
        write_json(output, f"paths-{start // BLOCK_SIZE}.json", outlines[start:start + BLOCK_SIZE])
        if weighted_count:
            write_json(output, f"weights-{start // BLOCK_SIZE}.json", weights[start:start + BLOCK_SIZE])
    write_json(output, "index.json", {
        "version": version, "blockSize": BLOCK_SIZE, "categories": rows, "symbols": records,
        **({"hasWeights": True} if weighted_count else {}),
    })
    print(f"{len(records)} SF Symbols in {len(rows)} categories")
    if font:
        print(f"Apple Thin, Regular, and Bold outlines for {weighted_count}/{len(records)} symbols")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--contents", type=Path, required=True, help="Extracted SF Symbols.app Contents")
    parser.add_argument("--svg-archive", type=Path, required=True, help="ZIP of SF Symbols outline exports")
    parser.add_argument("--version", required=True, help="Version of the source vector outlines")
    parser.add_argument("--output", type=Path, default=Path("public/sf-symbols.local"))
    parser.add_argument("--weight-font", type=Path, help="Apple variable SF Symbols font with named weight instances")
    parser.add_argument("--weight-names", type=Path, help="Symbol names copied from SF Symbols")
    parser.add_argument("--weight-characters", type=Path, help="Matching symbol characters copied from SF Symbols")
    options = parser.parse_args()
    if any((options.weight_font, options.weight_names, options.weight_characters)):
        if not all((options.weight_font, options.weight_names, options.weight_characters)):
            parser.error("--weight-font, --weight-names, and --weight-characters must be supplied together")
        with TTFont(options.weight_font) as font:
            build(options.contents, options.svg_archive, options.output, options.version,
                  font, options.weight_names, options.weight_characters)
    else:
        build(options.contents, options.svg_archive, options.output, options.version)
