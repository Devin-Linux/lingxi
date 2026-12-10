#!/usr/bin/env python3
"""搜狗细胞词库 .scel → 灵犀三列 Rime 格式(词\t拼音\t权重)。

二进制格式(2026-11-19 实测 + lewangdev/scel2txt 交叉验证):
  - 全局拼音表 @0x1540+4: 循环 [py_idx(2B)][py_len(2B)][py UTF16LE],以 "zuo" 收尾;
  - 词组表 @0x2628(header 第 5 字节 0x44)或 0x26c4(0x45):
      组 = [同音词数(2B)][索引字节数(2B)][索引×2B][词: word_len(2B)+word UTF16LE+ext(2B+10B)]
    ext 前 2 字节是词频(后 8 字节恒 0)。

多库合并去重: 同 (词,拼音) 保留词频更高的那条;同词不同拼音都保留(多音词)。

用法:
  python3 scripts/dict_tools/scel_to_rime.py --src /tmp/sogou-scel --out sogou_extra.dict.yaml
"""

import argparse
import re
import struct
import sys
from pathlib import Path

META = [
    "# 来源: 搜狗细胞词库(领域词库合集),本地 scel 文件解析转换。",
    "#       scripts/dict_tools/scel_to_rime.py 解析转换。勿手改,重跑脚本再生。",
    "# 词库协议限个人使用,不进分享包。",
    "---",
    'name: sogou_extra',
    'version: "2026-11-19"',
    "sort: by_weight",
    "...",
]


def read_records(path: Path):
    """解析一个 .scel → [(word, py_str, freq)]。"""
    data = path.read_bytes()
    if len(data) < 0x2628 or data[4:5] not in (b"\x44", b"\x45"):
        raise ValueError("不是标准 scel 格式")
    hz_off = 0x2628 if data[4] == 0x44 else 0x26C4

    # 拼音表
    pos = 0x1544
    py_map: dict[int, str] = {}
    while pos + 4 <= len(data):
        py_idx, py_len = struct.unpack_from("<HH", data, pos)
        pos += 4
        py = data[pos:pos + py_len].decode("utf-16-le", "replace")
        pos += py_len
        if py_idx not in py_map:
            py_map[py_idx] = py
        if py == "zuo":
            break

    records = []
    pos = hz_off
    size = len(data)
    while pos + 4 <= size:
        word_count, idx_bytes = struct.unpack_from("<HH", data, pos)
        pos += 4
        idxs = struct.unpack_from(f"<{idx_bytes // 2}H", data, pos) \
            if idx_bytes else ()
        pos += idx_bytes
        pys = [py_map.get(i) for i in idxs]
        py_str = " ".join(pys) if all(pys) else ""
        for _ in range(word_count):
            if pos + 2 > size:
                return records
            (word_len,) = struct.unpack_from("<H", data, pos)
            pos += 2
            word = data[pos:pos + word_len].decode("utf-16-le", "replace")
            pos += word_len
            (ext_len,) = struct.unpack_from("<H", data, pos)
            pos += 2
            ext = data[pos:pos + ext_len]
            pos += ext_len
            freq = struct.unpack_from("<H", ext[:2])[0] if len(ext) >= 2 else 0
            if word and py_str:
                records.append((word, py_str, freq))
    return records


def sanitize_word(w: str) -> bool:
    """只留包含汉字的词;引擎词形任意但纯符号/空白没意义。"""
    return bool(re.search(r"[\u4e00-\u9fff]", w)) and w == w.strip()


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--src", required=True, type=Path,
                    help=".scel 文件目录(含 manifest.json 可加分库统计)")
    ap.add_argument("--out", required=True, type=Path)
    args = ap.parse_args()

    merged: dict[tuple[str, str], int] = {}
    files = sorted(args.src.glob("*.scel"))
    if not files:
        raise SystemExit(f"{args.src} 下没有 .scel 文件")
    total_rows = 0
    for f in files:
        recs = read_records(f)
        kept = 0
        for word, py, freq in recs:
            if not sanitize_word(word):
                continue
            total_rows += 1
            key = (word, py)
            if key not in merged or merged[key] < freq:
                merged[key] = freq
            kept += 1
        print(f"{f.stem}: {len(recs)} 条, 留 {kept}")

    lines = list(META)
    for (word, py), freq in sorted(merged.items(),
                                   key=lambda kv: (-kv[1], kv[0])):
        lines.append(f"{word}\t{py}\t{max(freq, 1)}")
    args.out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    dup = total_rows - len(merged)
    print(f"合计原始 {total_rows} 条, 去重后 {len(merged)} 条(合并重复 {dup}),"
          f" → {args.out}")


if __name__ == "__main__":
    main()
