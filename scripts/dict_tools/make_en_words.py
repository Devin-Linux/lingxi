#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""生成英文词频表 en_words.tsv（A20 中英混输，2026-12-06）。

数据源=系统词典（Debian dictionaries-common，本机现成）：
  /usr/share/dict/cracklib-small   常用词子集（rank 靠前——cracklib 是
                                   密码强度常用词表，覆盖日常高频词）
  /usr/share/dict/american-english 全量美式英语（rank 靠后补全）

输出格式（词库目录 en_words.tsv，server en_dict.rs 加载；缺失=静默禁用）：
  word<TAB>rank   （rank 从 1 递增，越小越常用；前缀补全按 rank 排序）

用法：python3 make_en_words.py [--out PATH]
不传 --out 落到缺省词库目录（LINGXI_DICT_DIR / ~/.local/share/lingxi/cn_dicts）。
确定性：同系统词典两次运行输出一字不差。
"""

import argparse
import os
from pathlib import Path

SOURCES = [
    "/usr/share/dict/cracklib-small",
    "/usr/share/dict/american-english",
]

def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=None, help="输出路径（缺省词库目录 en_words.tsv）")
    args = ap.parse_args()

    out = Path(args.out) if args.out else Path(
        os.environ.get("LINGXI_DICT_DIR",
                       str(Path.home() / ".local/share/lingxi/cn_dicts"))
    ) / "en_words.tsv"

    seen: dict[str, int] = {}
    rank = 0
    used = []
    for src in SOURCES:
        p = Path(src)
        if not p.exists():
            print(f"跳过（不存在）: {p}")
            continue
        for line in p.read_text(encoding="utf-8", errors="replace").splitlines():
            w = line.strip().lower()
            # 纯小写字母、合理长度；带撇号/大写/短词（1 字母）一律不要
            if not (w.isascii() and w.isalpha() and 2 <= len(w) <= 24):
                continue
            if w in seen:
                continue
            rank += 1
            seen[w] = rank
            used.append(w)

    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("w", encoding="utf-8") as f:
        for w in used:
            f.write(f"{w}\t{seen[w]}\n")
    print(f"en_words.tsv: {len(used)} 词 → {out}")

if __name__ == "__main__":
    main()
