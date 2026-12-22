#!/usr/bin/env python3
"""将上游 rime-ice cn_dicts 转换为灵犀引擎可加载的三列格式(词\t拼音\t权重)。

背景(2026-11-19 词库升级轮):上游新版出现两种我们不兼容的格式——
  - 41448/others: 两列(词+拼音,无权重),Rime 缺权重的词按缺省处理;
  - tencent:     两列(词+权重,无拼音列),Rime 按方案字表自动注音。
我们引擎的解析器(core/src/dict.rs parse)只认三列,两列行全部静默跳过,
因此这两个文件必须转换:
  - 41448: 新版 (词,拼音) 行 → 权重查旧版同名同音行;旧版没有的(新字/新音)给 0。
  - others: 两列(词,拼音) → 补权重 0(与旧版"容错词垫底"语义一致);
            一列(纯词无拼音,叠字描述词)无法注音,丢弃。
  - tencent: 自动注音——字读音取旧版 8105+41448 单字表(带字频),
            多音字按"权重占比>5% 入选"(沿用上游 Rime 的注音规则);
            字总权重为 0(生僻字)时全部读音入选;
            组合上限 4,超出按字频乘积取前 4;
            每个生成的音节必须在 core/src/syllables.rs 白名单内。

8105/base/ext 上游仍是三列,原样复制。

用法:
  python3 scripts/dict_tools/upgrade_from_rime_ice.py \
      --upstream /tmp/rime-ice-latest/cn_dicts \
      --current ~/.local/share/lingxi/cn_dicts \
      --syllables core/src/syllables.rs \
      --out /tmp/cn_dicts_new
"""

import argparse
import itertools
import math
import re
from pathlib import Path

TOP_LIMIT = 4      # 每词最多展开的读音组合数
POLYPHONE_MIN_RATIO = 0.05  # 多音字读音入选阈值(沿用上游 5% 规则)

COPY_AS_IS = ("8105.dict.yaml", "base.dict.yaml", "ext.dict.yaml")


def iter_data_lines(path: Path):
    """跳过 YAML 头(--- 到 ...),产出数据行(含注释行,由调用方过滤)。"""
    in_data = False
    with open(path, encoding="utf-8") as f:
        for line in f:
            if not in_data:
                if line.rstrip("\n") == "...":
                    in_data = True
                continue
            yield line.rstrip("\n")


def load_syllables(path: Path) -> frozenset:
    """从 core/src/syllables.rs 提取 SYLLABLES 白名单,保证与引擎一致。"""
    src = path.read_text(encoding="utf-8")
    m = re.search(r'pub const SYLLABLES: &\[&str\] = &\[(.*?)\];', src, re.S)
    if not m:
        raise SystemExit(f"syllables.rs 中找不到 SYLLABLES 常量: {path}")
    return frozenset(re.findall(r'"([a-z]+)"', m.group(1)))


def load_single_char_pys(paths) -> dict:
    """旧版字表的单字读音聚合: 字 → {读音: 字频}。"""
    chars: dict[str, dict[str, float]] = {}
    for path in paths:
        for line in iter_data_lines(path):
            if not line or line.startswith("#"):
                continue
            parts = line.split("\t")
            if len(parts) < 3:
                continue
            word, py, weight = parts[0], parts[1].strip().lower(), parts[2]
            if len(word) != 1:
                continue
            try:
                w = float(weight)
            except ValueError:
                continue
            slot = chars.setdefault(word, {})
            slot[py] = slot.get(py, 0.0) + w
    return chars


def selected_readings(entry: dict[str, float]) -> list[tuple[str, float]]:
    """按上游 5% 规则选读音;总权重为 0(生僻字)时全部入选。"""
    total = sum(entry.values())
    if total <= 0:
        return sorted(entry.items(), key=lambda kv: -kv[1])
    kept = [(py, w) for py, w in entry.items() if w / total > POLYPHONE_MIN_RATIO]
    if not kept:  # 全部读音都低于阈值时保底取最高
        kept = [max(entry.items(), key=lambda kv: kv[1])]
    return sorted(kept, key=lambda kv: -kv[1])


def annotate_tencent(upstream: Path, current: Path, syllables: frozenset,
                     char_pys: dict) -> tuple[str, dict]:
    """tencent 两列(词+权重) → 三列。返回 (产出文本, 统计)。"""
    stats = {"total": 0, "ok": 0, "drop_non_hanzi": 0, "drop_no_pinyin": 0,
             "multireading": 0}
    out = [
        "# 由 scripts/dict_tools/upgrade_from_rime_ice.py 自动注音生成,勿手改。",
        "# 源: 上游 rime-ice cn_dicts/tencent.dict.yaml(词+权重两列,无拼音列)。",
        "# 注音: 旧版 8105+41448 字表读音,多音字按权重占比>5% 入选,组合上限 4。",
        "---",
        'name: tencent',
        'version: "2026-11-19"',
        "sort: by_weight",
        "...",
    ]
    for line in iter_data_lines(upstream / "tencent.dict.yaml"):
        if not line or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) < 2:
            continue
        word, weight = parts[0], parts[1]
        stats["total"] += 1
        if not re.fullmatch(r"[\u4e00-\u9fff]+", word):
            stats["drop_non_hanzi"] += 1
            continue
        readings = [selected_readings(char_pys[c]) if c in char_pys else []
                    for c in word]
        if any(not r for r in readings):
            stats["drop_no_pinyin"] += 1
            continue
        if any(len(r) > 1 for r in readings):
            stats["multireading"] += 1
        # 每个组合附带字频乘积(乘积大 = 各字都走常见读音),用于截断排序
        combos = [(math.prod(ws), c) for ws, c in zip(
            itertools.product(*[[w for _, w in r] for r in readings]),
            itertools.product(*[[py for py, _ in r] for r in readings]))]
        if len(combos) > TOP_LIMIT:
            combos.sort(key=lambda p: -p[0])
            combos = combos[:TOP_LIMIT]
        emitted = 0
        for _, combo in combos:
            py = " ".join(combo)
            if all(s in syllables for s in py.split(" ")):
                out.append(f"{word}\t{py}\t{weight}")
                emitted += 1
        if emitted:
            stats["ok"] += 1
        else:
            stats["drop_no_pinyin"] += 1
    return "\n".join(out) + "\n", stats


def convert_two_col_py(upstream_file: Path, out_lines: list[str],
                       old_weight: dict | None = None, default_weight: int = 0):
    """两列(词+拼音) → 三列。old_weight 提供 (词,拼音)→权重 查表。"""
    stats = {"kept": 0, "no_py": 0}
    for line in iter_data_lines(upstream_file):
        if not line or line.startswith("#"):
            continue
        parts = line.split("\t")
        word = parts[0]
        if len(parts) >= 3:
            py, weight = parts[1].strip(), parts[2]
        elif len(parts) == 2 and re.fullmatch(r"[a-zü ]+", parts[1]):
            py, weight = parts[1].strip(), str(default_weight)
        else:  # 一列(纯词无拼音)或第二列不是拼音,丢弃
            stats["no_py"] += 1
            continue
        if old_weight is not None:
            weight = str(old_weight.get((word, py), default_weight))
        out_lines.append(f"{word}\t{py}\t{weight}")
        stats["kept"] += 1
    return stats


def load_old_41448_weights(current: Path) -> dict:
    old: dict[tuple[str, str], str] = {}
    for line in iter_data_lines(current / "41448.dict.yaml"):
        if not line or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) >= 3:
            old[(parts[0], parts[1].strip())] = parts[2]
    return old


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--upstream", required=True, type=Path)
    ap.add_argument("--current", required=True, type=Path)
    ap.add_argument("--syllables", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    args = ap.parse_args()

    syllables = load_syllables(args.syllables)
    args.out.mkdir(parents=True, exist_ok=True)

    for fname in COPY_AS_IS:
        (args.out / fname).write_bytes((args.upstream / fname).read_bytes())
        print(f"复制原样: {fname}")

    # 41448: 新版两列(词+拼音),权重查旧版 (词,拼音)
    old_w = load_old_41448_weights(args.current)
    out_lines = [
        "# 由 scripts/dict_tools/upgrade_from_rime_ice.py 生成,勿手改。",
        "# 源: 上游新版(词+拼音两列);权重沿用旧版同词同音行,新增行给 0。",
        "---",
        'name: 41448',
        'version: "2026-11-19"',
        "sort: by_weight",
        "...",
    ]
    s = convert_two_col_py(args.upstream / "41448.dict.yaml", out_lines, old_w)
    (args.out / "41448.dict.yaml").write_text("\n".join(out_lines) + "\n",
                                              encoding="utf-8")
    print(f"41448: 保留 {s['kept']}, 丢弃无拼音 {s['no_py']}")

    # others: 两列(词+拼音)→补 0;一列丢弃
    out_lines = [
        "# 由 scripts/dict_tools/upgrade_from_rime_ice.py 生成,勿手改。",
        "# 源: 上游新版两列(词+拼音,无权重);补权重 0 与旧版容错词垫底语义一致。",
        "---",
        'name: others',
        'version: "2026-11-19"',
        "sort: by_weight",
        "...",
    ]
    s = convert_two_col_py(args.upstream / "others.dict.yaml", out_lines)
    (args.out / "others.dict.yaml").write_text("\n".join(out_lines) + "\n",
                                               encoding="utf-8")
    print(f"others: 保留 {s['kept']}, 丢弃无拼音 {s['no_py']}")

    # tencent: 自动注音
    char_pys = load_single_char_pys([args.upstream / "8105.dict.yaml",
                                     args.current / "41448.dict.yaml"])
    text, stats = annotate_tencent(args.upstream, args.current, syllables,
                                   char_pys)
    (args.out / "tencent.dict.yaml").write_text(text, encoding="utf-8")
    print(f"tencent: 总 {stats['total']}, 可注音 {stats['ok']}, "
          f"含多音字词 {stats['multireading']}, "
          f"丢非纯汉字 {stats['drop_non_hanzi']}, 丢注音失败 {stats['drop_no_pinyin']}")


if __name__ == "__main__":
    main()
