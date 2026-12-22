# -*- coding: utf-8 -*-
r"""逐字/分词确认的隔离联调：前端状态机（ime_lingxi，真 LingxiPipe）× 真
lingxi-server × 真实词库。test_logic.py 用脚本桩验状态机，本脚本验的是
"前端切出来的剩余键串 server 认不认、学习落盘是不是整词"这一段真链路。

**全程隔离，绝不碰生产**（生产 = 管道 \\.\pipe\lingxi、%LOCALAPPDATA%\lingxi
下的学习/记忆/日志）：
  - server 另起实例：--socket lingxi-e2e-<pid>，LINGXI_* 四个状态文件指到
    临时目录，LLM 与本地重排关（只测词库 + 前缀块）；
  - 前端重定向 PIPE_NAME 到隔离管道，并**桩掉 LingxiPipe._spawn_server**——
    隔离 server 生命周期由本脚本自管（wait_pipe 等就绪、atexit 收尸），
    桩掉杜绝前端 spawn 守卫意外触碰生产管道/生产 server；
  - _log / SERVER_EXE 都指到临时目录，不写生产 ime.log。

用法（PIME 自带 python；本机 `python` 不在 PATH）：
  "C:\Program Files (x86)\PIME\python\python3\python.exe" e2e_partial.py ^
      [server.exe] [quanpin|flypy]
  server.exe 缺省 = %LOCALAPPDATA%\lingxi\lingxi-server.exe（在役版本）。
退出码 0 = 全过。脚本无论如何退出都会收掉隔离 server——孤儿进程会锁住
target\release 的 exe，后续 cargo build --release 报 os error 5。
"""
import atexit
import ctypes
import os
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, r"C:\Program Files (x86)\PIME\python")
sys.path.insert(0, r"D:\dev\lingxi\win\pime\lingxi-module")
sys.stdout.reconfigure(encoding="utf-8", errors="replace")

args = [a for a in sys.argv[1:] if a]
mode = args[0] if args and args[0] in ("quanpin", "flypy") else "quanpin"
exe_args = [a for a in args if a not in ("quanpin", "flypy")]
exe = exe_args[0] if exe_args else os.path.join(
    os.environ.get("LOCALAPPDATA", ""), "lingxi", "lingxi-server.exe")

tmp = tempfile.mkdtemp(prefix="lingxi-e2e-")
pipe_name = "lingxi-e2e-%d" % os.getpid()
env = dict(os.environ)
env.update({
    "LINGXI_LEARNED_PATH": os.path.join(tmp, "learned.dict.yaml"),
    "LINGXI_LOG_PATH": os.path.join(tmp, "commits.log"),
    "LINGXI_LOCAL_AI": "0",
})
if mode == "flypy":
    conf = os.path.join(tmp, "input.conf")
    with open(conf, "w", encoding="utf-8") as f:
        f.write("# e2e\n方案 = 小鹤\n模糊音 =\n")
    env["LINGXI_INPUT_CONF"] = conf

log = open(os.path.join(tmp, "server.log"), "wb")
srv = subprocess.Popen([exe, "--socket", pipe_name], env=env,
                       stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                       creationflags=0x08000000)
atexit.register(lambda: (srv.kill(), srv.wait()))

import msvcrt  # noqa: E402
import ime_lingxi as m  # noqa: E402

k32 = ctypes.windll.kernel32
k32.CreateFileW.restype = ctypes.c_void_p


def wait_pipe():
    deadline = time.time() + 40
    while time.time() < deadline:
        if k32.WaitNamedPipeW("\\\\.\\pipe\\" + pipe_name, 300):
            return
        time.sleep(0.2)
    raise SystemExit("隔离 server 未就绪（词典加载约 1–2s）: %s" % srv.poll())


wait_pipe()
m.PIPE_NAME = "\\\\.\\pipe\\" + pipe_name
m.SERVER_EXE = os.path.join(tmp, "lingxi-server.exe")   # 不存在 → 不 spawn
m.LingxiPipe._spawn_server = lambda self: None          # spawn 守卫不接管隔离 server（生命周期归本脚本）
m._log = lambda msg: None                               # 不写生产 ime.log


class FakeWindow(object):
    """候选窗桩（test_logic 同款）：只记录调用。"""

    def __init__(self):
        self.shows = []
        self.cbs = {}

    def show(self, pinyin, items):
        self.shows.append((pinyin, list(items)))

    def set_anchor(self, rect):
        pass

    def hide(self):
        pass

    def arm_poll(self, delay_ms, cb, tid=1):
        self.cbs[tid] = cb

    def cancel_poll(self, tid=1):
        self.cbs.pop(tid, None)


class KE(object):
    def __init__(self, vk, ch=""):
        self.keyCode = vk
        self.charCode = ord(ch) if ch else 0
        self.keyStates = bytearray(256)

    def isKeyDown(self, code):
        return False

    def isKeyToggled(self, code):
        return False

    def isPrintableChar(self):
        return 0x1F < self.charCode != 0x7F


svc = m.LingxiTextService({})
win = FakeWindow()
m._CandWindow.get = lambda: win
reqs = []
_transact = svc.pipe.transact
svc.pipe.transact = lambda req: (reqs.append(req), _transact(req))[1]
fails = []


def press(vk, ch=""):
    ke, ku = KE(vk, ch), KE(vk)
    if svc.filterKeyDown(ke):
        svc.onKeyDown(ke)
    svc.filterKeyUp(ku)
    if svc.filterKeyUp(ku):
        svc.onKeyUp(ku)


def type_str(s):
    for c in s:
        press(0xDE if c == "'" else ord(c.upper()), c)


def pick(text):
    """在当前候选列表里选中 text：自动翻到所在页，数字键落选。"""
    idx = svc.cands.index(text)
    while svc.page < idx // m.PAGE_SIZE:
        press(0x22)   # PgDn
    pos = idx - svc.page * m.PAGE_SIZE
    press(ord(str((pos + 1) % 10)), str((pos + 1) % 10))


def fresh():
    svc._reset()
    svc.commitString = ""
    svc.ctx = ""
    reqs.clear()


def check(name, got, want):
    ok = got == want
    print("%-34s got=%r want=%r %s" % (name, got, want, "OK" if ok else "** FAIL **"))
    if not ok:
        fails.append(name)


def show(tag):
    items = win.shows[-1][1]
    print("  [%s] preedit=%r page=%d -> %s" % (
        tag, svc.compositionString, svc.page + 1,
        " ".join(it[0] + "." + it[1] if len(it[0]) == 1 else it[1] for it in items)))


def commits():
    return [(r.get("text"), r.get("input")) for r in reqs if r.get("op") == "commit"]


def first_cand(inp):
    p = m.LingxiPipe()
    r = p.transact({"op": "query", "input": inp, "limit": 50})
    p.close()
    return r["candidates"][0]["text"]


def learned_rows():
    rows = []
    with open(env["LINGXI_LEARNED_PATH"], encoding="utf-8") as f:
        for line in f:
            if "\t" in line and not line.startswith("#"):
                rows.append(line.rstrip("\n").split("\t"))
    return rows


def run():
    if mode == "flypy":
        # 小鹤：vu=zhu yr=yuan vh=zhang —— 前缀块切的是**键数**，不是全拼字母数
        fresh()
        type_str("vuyrvh")
        show("F1 输入完")
        pick("朱")
        show("F2 选朱后")
        check("F2 朱 picked（剩原始键）", (svc.fixed, svc.comp), ("朱", "yrvh"))
        pick("德")
        check("F3 元 picked", (svc.fixed, svc.comp), ("朱元", "vh"))
        pick("伟")
        check("F4 整词上屏、学习带完整键串",
              (svc.commitString, commits()), ("朱元璋", [("朱元璋", "vuyrvh")]))
        check("F5 下次首选", first_cand("vuyrvh"), "朱元璋")
        # 学习键经 canonical_input 归一为全拼音节
        check("F6 学习落盘拼音归一", [r[:2] for r in learned_rows()],
              [["朱元璋", "zhu yuan zhang"]])
        return

    # ---- 全拼 ----
    # A. zhuyuanzhang → 朱 + 元 + 璋（全逐字）
    fresh()
    type_str("zhuyuanzhang")
    show("A1 输入完")
    check("A1 翻页行提示单字", win.shows[-1][1][-1][1].startswith("下一页·单字"), True)
    pick("朱")
    show("A2 选朱后")
    check("A2 朱 picked（不上屏）", (svc.fixed, svc.comp, svc.commitString),
          ("朱", "yuanzhang", ""))
    pick("德")
    show("A3 选元后")
    check("A3 元 picked；单音节回首页", (svc.fixed, svc.comp, svc.page),
          ("朱元", "zhang", 0))
    pick("伟")
    check("A4 整词上屏、学习带完整拼音", (svc.commitString, commits()),
          ("朱元璋", [("朱元璋", "zhuyuanzhang")]))
    check("A5 下次首选", first_cand("zhuyuanzhang"), "朱元璋")

    # B. wangxiaoming → 王 + 小明（单字 + 整串词收尾）
    fresh()
    type_str("wangxiaoming")
    pick("王")
    show("B2 选王后")
    press(0x21)   # PgUp：新列表停在单字区，回首页取整串首选「小明」
    pick("小明")
    check("B3 整词上屏", (svc.commitString, commits()),
          ("王小明", [("王小明", "wangxiaoming")]))

    # C. beijingzhake → 北京 + 炸 + 客（纯词前缀 + 逐字）
    fresh()
    type_str("beijingzhake")
    pick("北京")
    check("C1 纯词前缀 picked", (svc.fixed, svc.comp), ("北京", "zhake"))
    pick("炸")
    pick("客")
    check("C2 整词上屏", (svc.commitString, commits()),
          ("北京炸客", [("北京炸客", "beijingzhake")]))

    # D. 标点收尾：标点随上屏落地，但不进学习文本
    fresh()
    type_str("zhuyuanzhang")
    pick("朱")
    pick("德")
    pick("伟")
    fresh()
    type_str("zhuyuanzhang")      # 此时「朱元璋」已是首选
    press(0xBC, ",")
    check("D1 标点上屏但不学进词", (svc.commitString, commits()),
          ("朱元璋，", [("朱元璋", "zhuyuanzhang")]))

    # E. 普通词 + 标点（既有习惯）不再学出「X，」
    fresh()
    type_str("shijian")
    press(0xBC, ",")
    check("E1 时间，", (svc.commitString, commits()), ("时间，", [("时间", "shijian")]))

    # G. 候选不修剪（2026-12-04）：单字溢出 = 首音节块里放不下的其余有字频
    #    单字，带 partial 追加在列表末尾。yisheng 翻到末页选「忆」（从前在
    #    beam 外、翻不到）→ 剩 sheng → 收尾整词上屏，学习带完整拼音
    fresh()
    type_str("yisheng")
    partials = [i for i, n in enumerate(svc.parts) if n is not None]
    # 2026-12-08 适配：整串区条数随词库/核心词档漂移（12-07 组合层三档把
    # 一乘/一眚级低频真词也送进池，块起点 10→12）——断言改「块存在于整串区
    # 之后 + 块首带 partial=2」，不写死整串数（Linux 合并轮 E2E 适配同类）
    bs = svc._block_start()
    check("G1 块存在于整串区之后",
          (bs >= 10, svc.parts[bs] if bs >= 0 else None), (True, 2))
    check("G1b 块后仍有溢出", len(partials) > 20, True)
    show("G1 输入完")
    pick("忆")
    check("G2 溢出字 picked（不上屏）", (svc.fixed, svc.comp, svc.commitString),
          ("忆", "sheng", ""))
    pick("生")
    check("G3 整词上屏、学习带完整拼音", (svc.commitString, commits()),
          ("忆生", [("忆生", "yisheng")]))
    # A25 学习键归一（learn_key 剥空格连写，Linux E2E 同口径改连写）——
    # 本断言 win 侧漏跟，2026-12-20 语音修复轮补齐
    check("G4 学习落盘", [r[:2] for r in learned_rows() if r[0] == "忆生"],
          [["忆生", "yisheng"]])
    # 协议层：词库词全留且在前（多氟多）；逐字确认走到第二个音节（选 多 后
    # 剩 fuduo）时，fu 的其余单字在溢出里（氟，从前在 beam 外翻不到）
    def ask(inp):
        p = m.LingxiPipe()
        r = p.transact({"op": "query", "input": inp, "limit": 50, "partial": True})
        p.close()
        return ([c["text"] for c in r["candidates"] if "partial" not in c],
                [c["text"] for c in r["candidates"] if "partial" in c])

    whole, _ = ask("duofuduo")
    check("G5 词库词在前", "多氟多" in whole[:3], True)
    _, over = ask("fuduo")
    check("G5b 氟 在第二音节的溢出里", "氟" in over, True)
    # 单音节全量：fu 不再封顶 50 个字
    p = m.LingxiPipe()
    r = p.transact({"op": "query", "input": "fu", "limit": 50, "partial": True})
    p.close()
    check("G6 单音节全量", (len(r["candidates"]) > 400, r["candidates"][-1]["text"] != "服"),
          (True, True))

    print("learned:", [(r[0], r[2]) for r in learned_rows()])


run()
print()
print("RESULT:", "ALL PASS" if not fails else "FAILED: %r" % fails)
sys.exit(1 if fails else 0)
