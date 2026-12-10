#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""词库清洗 v3（2026-12-04 定案）：以在役 core/community 为基准过滤不正常条目。

体检结论（2026-12-04，详见提交信息）：
- community 搜狗层（34.9 万独有词）= 小说标题/机构全称/店名/4 字截断碎片/人名，
  其权重是 1-65535 伪频率（生成器索引值），是候选池排序错乱根因；
  术语/地名/菜名经抽样验证 base/ext 已全覆盖 → 整层撤除（community 只留单字层）。
- core 混有随机人名、歌词句、破句、书影名、机构全称、网页/公文长句。

规则（宁缺毋滥；weight>=100000 的学习词恒保留——含误拼音键的个人学习记忆）：
  community: 只留单字条目
  core:
    R1 人名    3-4 字「姓+名字字」模式 / 音译全名（含 ·）/ 连字符人名
    R2 破句    助词「了」x3+；功能字三连（过过过）
    R3 书影名  len>=6 词典/手册/指南/大全/试题 等后缀
    R4 标题    len>=6 关于/浅谈/初探 等前缀
    R6 机构    len>=8 委员会/管理局/公司/学院 等后缀
    R5/R7 叙事/长句（仅权重=100 的抓取语料层）：
             len>=7 含代词/疑问词或句式词（根据/通过/已经…）；len>=5 语气词结尾
             ——精选层古诗/俗语（不及汪伦送我情/百尺竿头更进一步）不算破句，保留
复核方式：规则边界经 2026-12-04 分层抽样人工复核（人名规则准确率≈93-97%，误伤
如「黄梅天/安全日志」约 5%；3-4 字网络短语/片段不在规则内，属保留范围）。

用法（双机重放，确定性：同输入两次结果一致）：
  python3 clean_dicts.py [--dict-dir DIR] [--apply]
默认 dry-run 只出报告；--apply 重写词库并把删除清单写到词库目录 clean_removed_v3.tsv。
"""

import argparse
import os
import sys
from pathlib import Path

# ---------------------------------------------------------------- 规则表

SUR = set(
    "王李张刘陈杨黄赵吴周徐孙马朱胡郭何高林罗郑梁谢宋唐许韩冯邓曹彭曾肖田董袁潘于蒋蔡余杜叶程苏魏吕丁任沈姚卢姜崔钟谭陆汪范金石廖贾夏韦付方白邹孟熊秦邱江尹薛闫段雷侯龙史陶黎贺顾毛郝龚邵万钱严覃武戴莫孔向汤毕管祁鲁倪庄聂章阮翟安常乐时傅皮卞齐康伍余元卜孟平和穆萧尹"
)

# 复合姓：剔除 东方/东门/西门/南门（与普通词碰撞，误伤 东方明珠/东方奇幻 类）
COMPOUND = [
    "欧阳", "司马", "上官", "诸葛", "独孤", "慕容", "皇甫", "尉迟", "公孙", "长孙",
    "宇文", "司徒", "司空", "令狐", "申屠", "宗政", "澹台", "濮阳", "淳于", "单于",
    "太叔", "鲜于", "钟离", "颛孙", "端木", "巫马", "公西", "漆雕", "乐正", "公良",
    "拓跋", "夹谷", "宰父", "谷梁", "段干", "百里", "东郭", "呼延", "羊舌", "微生",
    "梁丘", "左丘", "南宫", "第五",
]

# 名字常用字：偏人名专用字优先（误伤低），常见字兜底
GIVEN = set(
    "伟芳娜敏静秀丽强磊洋艳勇军杰娟涛明超霞平刚桂英华慧巧美建文辉力成广志义兴良海山仁波宁贵福生龙元全国家玉春新佳思怡欣然雅嘉诗书天宇轩皓睿泽博宸鑫瑞霖熙彤悦琪萱梦瑶倩茹雪梅兰竹菊松柏杨柳风云雨雷电光日月星坤鸿雁鹏凤麒鹤莲芝蕙芷若薇菁菲莎莉婷媛琳珠璧琼瑶瑛琪琦璋剑锋威猛虎豹彪斌德礼义信忠孝廉勤俭智仁圣贤淑慧颖聪敏达哲彦俊豪雄群凡渊宏峻崇岳峰岭川河海洋波澜清澄澈亮皓晨曦旭辉耀烨煜炫灿煌锦绮罗幻妙特新奇颖佩珊珍小大子尔世二三四五六七八九中上下好真善美"
    "韵姿婉娅妤妮姗姝娥姣婵嫣婧娴嫣蕊荷蓉芸苑莹蕾薇萱妃妍璇璐玥琬琛珺玮珏琰瑜瑗瑾玲"
)

HYPHEN_NAMES = {"阿卜杜勒-阿齐兹", "阿卜杜勒-贾巴尔", "伯纳斯-李"}

TITLE_END = [
    "词典", "字典", "辞典", "辞海", "手册", "指南", "大全", "宝典", "秘籍", "秘笈",
    "教材", "课本", "读本", "试题", "真题", "讲义", "讲稿", "论文集", "作品集",
    "小说选", "故事集", "歌曲集", "曲谱", "歌谱", "剧本", "脚本", "论文选",
    "文集", "选集", "汇编", "合订本", "修订版", "珍藏版", "纪念版",
]
TITLE_START = [
    "关于", "浅谈", "初探", "浅析", "试论", "话说", "细说", "漫谈", "浅说",
    "略谈", "小议", "刍议", "也谈", "再谈", "新编", "重编",
]
PRONOUN = ["什么", "怎么", "为什么", "我", "你", "您", "谁", "俺", "咱"]
ORG_END = [
    "委员会", "管理局", "办公厅", "办公室", "研究院", "研究所", "设计院", "医院",
    "卫生院", "保健院", "防疫站", "大学", "学院", "中学", "小学", "银行", "法院",
    "检察院", "公安局", "派出所", "政府", "公司", "电视台", "广播台", "日报社",
    "杂志社", "出版社", "基金会", "协会", "学会", "联合会", "促进会", "理事会",
    "监事会", "工会", "商会",
]
# 句式词（len>=7 且权重=100 语料层才启用；剔除 重要/主要/特别/非常 等术语高频词防误伤）
SENT_CUE = [
    "根据", "通过", "进行", "关于", "由于", "为了", "因为", "所以", "但是", "然而",
    "并且", "或者", "从而", "如果", "虽然", "近日", "日前", "记者", "网友", "本报",
    "据悉", "表示", "指出", "显示", "报道", "进一步", "已经", "正在", "开始", "能够",
    "需要", "应该", "可以", "没有", "不是", "就是", "还是", "以及", "而且", "因此",
    "于是", "然后", "其实", "对于", "今天", "昨天", "目前", "当前", "不知", "大家",
    "自己", "我们", "你们", "他们", "她们", "它们",
]
PARTICLE_END = set("吗呢啊呀嘛啦")
TRIPLE_FUNC = set("过的着是了在把给跟和与或")


def name_flag(w: str):
    """人名模式：3-4 字「姓+名字字」。"""
    if len(w) == 3:
        for cp in COMPOUND:
            if w.startswith(cp) and w[-1] in GIVEN:
                return True
        return w[0] in SUR and w[1] in GIVEN and w[2] in GIVEN
    if len(w) == 4:
        for cp in COMPOUND:
            if w.startswith(cp) and w[2] in GIVEN and w[3] in GIVEN:
                return True
        return w[0] in SUR and all(c in GIVEN for c in w[1:])
    return False


def classify(w: str, wt: int):
    """返回删除类目名，None=保留。按优先级短路。

    叙事/长句类（R5/R7）只作用于权重恰为 100 的语料层（tencent 抓取语料签名）：
    精选层（base/ext）里的古诗名句/俗语（「不及汪伦送我情」「百尺竿头更进一步」）
    是正常词条，不在「破句/歌词句」口径内，2026-12-04 抽样复核定界。
    """
    if "·" in w or w in HYPHEN_NAMES:
        return "R1 人名·音译全名"
    if name_flag(w):
        return "R1 人名·姓+名"
    if w.count("了") >= 3:
        return "R2 破句·助词堆叠"
    if len(w) >= 3 and len(set(w)) == 1 and w[0] in TRIPLE_FUNC:
        return "R2 破句·功能字三连"
    if len(w) >= 6 and any(w.endswith(e) for e in TITLE_END):
        return "R3 书影名·后缀"
    if len(w) >= 6 and any(w.startswith(s) for s in TITLE_START):
        return "R4 标题·前缀"
    if len(w) >= 8 and any(w.endswith(e) for e in ORG_END):
        return "R6 机构全称·后缀"
    if wt != 100:
        return None
    if len(w) >= 7 and any(p in w for p in PRONOUN):
        return "R5 叙事/歌词·代词"
    if len(w) >= 7 and any(c in w for c in SENT_CUE):
        return "R7 长句·句式词"
    if len(w) >= 5 and w[-1] in PARTICLE_END:
        return "R7 长句·句末语气词"
    return None


# ---------------------------------------------------------------- 文件处理

def read_table(path: Path):
    """读 Rime dict：返回 (头部行列表, 条目行列表[(原行号, 原始行)])。"""
    header, entries = [], []
    in_table = False
    with open(path, encoding="utf-8", errors="strict") as f:
        for ln, line in enumerate(f, 1):
            line = line.rstrip("\n")
            if not in_table:
                header.append(line)
                if line.strip() == "...":
                    in_table = True
                continue
            if line.strip():
                entries.append((ln, line))
    return header, entries


def entry_fields(line: str):
    parts = line.split("\t")
    if len(parts) < 3:
        raise ValueError("条目字段数不足 3: %r" % line)
    return parts[0], parts[1], int(parts[2])


def clean_community(entries):
    """community 只留单字（搜狗层整层撤除）。学习词保护线同样生效。"""
    kept, removed = [], []
    for ln, line in entries:
        w, py, wt = entry_fields(line)
        (kept if (len(w) == 1 or wt >= 100000) else removed).append((ln, line))
    return kept, removed


def clean_core(entries):
    """core 按规则删；weight>=100000 学习词恒保留。
    返回 (kept, removed, protected)；removed=[(ln, line, 类目)]。"""
    kept, removed, protected = [], [], []
    for ln, line in entries:
        w, py, wt = entry_fields(line)
        if wt >= 100000:
            kept.append((ln, line))
            protected.append(line)
            continue
        cat = classify(w, wt)
        if cat:
            removed.append((ln, line, cat))
        else:
            kept.append((ln, line))
    return kept, removed, protected


CORE_HEADER = """# 灵犀拼音 v3 词库（2026-12-04 清洗：人名/破句/书影名/标题/歌词/机构/长句 规则过滤）
# 清洗规则与重放方法：scripts/dict_tools/clean_dicts.py（确定性，双机各跑一次即一致）。
# 学习词（weight>=100000）恒保留。v2 合并来源见 git 历史。
---
name: core
version: "2026-12-04-v3"
sort: by_weight
..."""

COMMUNITY_HEADER = """# 灵犀拼音 v3 词库（2026-12-04 清洗：搜狗层整层撤除，只留 41448 单字层）
# 撤除理由：34.9 万独有词为小说标题/机构全称/店名/截断碎片/人名，权重是伪频率；
# 术语/地名/菜名 base/ext 已覆盖。重放：scripts/dict_tools/clean_dicts.py。
---
name: community
version: "2026-12-04-v3"
sort: by_weight
..."""


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--dict-dir", type=Path, default=None,
                    help="词库目录（默认 LINGXI_DICT_DIR / 平台数据目录 lingxi/cn_dicts）")
    ap.add_argument("--apply", action="store_true", help="重写词库（默认只出报告）")
    args = ap.parse_args()

    d = args.dict_dir
    if d is None:
        env = os.environ.get("LINGXI_DICT_DIR")
        if env:
            d = Path(env)
        elif sys.platform == "win32":
            d = Path(os.environ["LOCALAPPDATA"]) / "lingxi" / "cn_dicts"
        else:
            xdg = os.environ.get("XDG_DATA_HOME") or str(Path.home() / ".local/share")
            d = Path(xdg) / "lingxi" / "cn_dicts"
    core_p, com_p = d / "core.dict.yaml", d / "community.dict.yaml"
    for p in (core_p, com_p):
        if not p.exists():
            sys.exit("缺词库文件: %s" % p)

    stats, samples = {}, {}
    def tally(cat, line):
        stats.setdefault(cat, 0)
        stats[cat] += 1
        samples.setdefault(cat, [])
        if len(samples[cat]) < 25:
            samples[cat].append(line)

    # community：只留单字（撤搜狗层）
    c_header, c_entries = read_table(com_p)
    c_kept, c_removed = clean_community(c_entries)
    for ln, line in c_removed:
        tally("community·搜狗层撤除", line)
    stats2, samples2 = stats, samples

    # core：规则删
    k_header, k_entries = read_table(core_p)
    core_kept, core_removed, protected = clean_core(k_entries)
    stats, samples = {}, {}
    for ln, line, cat in core_removed:
        tally(cat, line)
    stats3, samples3 = stats, samples

    print("== 词库清洗报告 %s ==" % ("[APPLY]" if args.apply else "[dry-run]"))
    print("community: %d → %d（撤除 %d）" % (len(c_entries), len(c_kept), len(c_removed)))
    for cat in sorted(stats2):
        print("  %-22s %d" % (cat, stats2[cat]))
        for s in samples2[cat][:8]:
            print("      %s" % s)
    print("core: %d → %d（删除 %d，学习词保护 %d）" % (
        len(k_entries), len(core_kept), len(core_removed), len(protected)))
    for cat in sorted(stats3, key=lambda c: -stats3[c]):
        print("  %-22s %d" % (cat, stats3[cat]))
        for s in samples3[cat][:10]:
            print("      %s" % s)
    if protected:
        print("  [学习词保护样本]")
        for s in protected[:10]:
            print("      %s" % s)

    if not args.apply:
        print("\n（dry-run 未写文件；--apply 执行重写）")
        return

    # newline="\n"：Windows 文本模式默认把 \n 翻成 CRLF，两机产出的词库会字节不齐
    # （2026-12-07 实况：同一清洗两机各跑一遍，仅 EOL 不同、去 \r 后逐字节一致）。
    with open(com_p, "w", encoding="utf-8", newline="\n") as f:
        f.write(COMMUNITY_HEADER + "\n" +
                "".join(line + "\n" for _, line in c_kept))
    with open(core_p, "w", encoding="utf-8", newline="\n") as f:
        f.write(CORE_HEADER + "\n" +
                "".join(line + "\n" for _, line in core_kept))
    report = d / "clean_removed_v3.tsv"
    with open(report, "w", encoding="utf-8", newline="\n") as f:
        f.write("file\tcategory\tentry\n")
        for ln, line in c_removed:
            f.write("community\tcommunity·搜狗层撤除\t%s\n" % line)
        for ln, line, cat in core_removed:
            f.write("core\t%s\t%s\n" % (cat, line))
    print("\n已重写 %s / %s；删除清单 %s" % (core_p, com_p, report))


if __name__ == "__main__":
    main()
