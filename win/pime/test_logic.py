# -*- coding: utf-8 -*-
# 离线逻辑仿真 v0.5：W2-3 键位 + A9 重排轮询 + 逐字/分词确认 + 会话上文。
# 历史注记：W3 AI 段（⇥ 续写槽/行带点选/Tab 续写/AI 数字纯词库）已随
# 2026-11-28 master A14 撤除，用例同步退役；重排（rerank）用例保留。
import json
import os
import shutil
import sys
import tempfile
import threading
import time

sys.path.insert(0, r"C:\Program Files (x86)\PIME\python")
sys.path.insert(0, r"D:\dev\lingxi\win\pime\lingxi-module")

import ime_lingxi as m

# GBK 控制台兜底：断言输出含 ⇥/✗ 等非 GBK 字符时以 replace 落地不炸
sys.stdout.reconfigure(encoding="utf-8", errors="replace")

VK_SHIFT = 0x10
VK_MENU = 0x12
VK_CONTROL = 0x11
VK_PRIOR = 0x21
VK_NEXT = 0x22
VK_UP = 0x26
VK_DOWN = 0x28
VK_HOME = 0x24
VK_END = 0x23
VK_LEFT = 0x25
VK_RIGHT = 0x27
VK_DELETE = 0x2E
VK_OEM_MINUS = 0xBD
VK_OEM_1 = 0xBA      # ';:' 键（R9 mspy ing）
VK_SPACE = 0x20
VK_ESCAPE = 0x1B
VK_BACK = 0x08
VK_RETURN = 0x0D
VK_OEM_PLUS = 0xBB
VK_TAB = 0x09


class FakeWindow:
    """候选窗/语音胶囊桩：记录调用，不建真窗口。"""

    def __init__(self):
        self.shows = []       # (pinyin, items)  items=(label, text, action)
        self.hides = 0
        self.ends = 0         # end_session 次数（胶囊终结收口，#32）
        self.armed = []       # (tid, delay_ms)
        self.polls_cancelled = []
        self.cbs = {}
        self.cap_calls = []   # 胶囊状态调用序列（rec/proc/done/err）

    def show(self, pinyin, items):
        self.shows.append((pinyin, list(items)))

    # 胶囊接口桩（_VoiceCapsule 同款；服务层经 get() 调用）
    def show_recording(self, em, mm, lvl):
        self.cap_calls.append(("rec", em, mm, lvl))

    def show_processing(self, partial):
        self.cap_calls.append(("proc", partial))

    def show_error(self, e):
        self.cap_calls.append(("err", e))

    def set_anchor(self, rect):
        pass  # DLL 捎带插入符矩形：桩只记录不锚定

    def hide(self):
        self.hides += 1

    def end_session(self):
        # 胶囊终结收口桩（#32）：真窗=锁内摘 tid=4 回调+推进终结代+PostMessage
        # HIDE(代)（UI 线程执行杀 timer/收窗）；桩同步记录等价效果——终结必
        # 收窗（error 自持例外在真窗 _wndproc，不在桩面）
        self.cbs.pop(4, None)
        self.polls_cancelled.append(4)
        self.ends += 1
        self.hides += 1

    def arm_poll(self, delay_ms, cb, tid=1):
        self.armed.append((tid, delay_ms))
        self.cbs[tid] = cb

    def cancel_poll(self, tid=1):
        self.polls_cancelled.append(tid)
        self.cbs.pop(tid, None)


class FakeEditor:
    """语音编辑窗桩（2026-12-21 编辑窗确认制）：记录 open/is_open，确认/
    取消回调可手动触发（confirm 模拟主人改字后 Enter——真窗先隐窗还焦点
    再回调；桩直接回调，焦点时序不在离线测试面）。"""

    def __init__(self):
        self.opened = []    # (text, on_confirm, on_cancel)
        self.visible = False

    def open(self, text, on_confirm, on_cancel):
        self.opened.append((text, on_confirm, on_cancel))
        self.visible = True

    def is_open(self):
        return self.visible

    def ensure_target_front(self):
        # 目标窗校验桩（2026-12-21 审查补口）：离线测试面恒 True（真窗的
        # 归还/拉回时序不在离线面），行为由服务侧 target lost 分支的
        # 重开路径测试覆盖
        return True

    def confirm(self, text):
        cb = self.opened[-1][1]
        self.visible = False
        cb(text)

    def cancel(self):
        cb = self.opened[-1][2]
        self.visible = False
        cb()


class FakePipe:
    """管道桩：按脚本应答（耗尽重复末个）或按 input 路由，记录全部请求。"""

    def __init__(self, replies=None, router=None):
        self.replies = list(replies or [])
        self.router = router  # f(req)->resp；None 回落脚本序列
        self.reqs = []

    def transact(self, req):
        self.reqs.append(req)
        if self.router is not None:
            r = self.router(req)
            if r is not None:
                return r
        if self.replies:
            if len(self.replies) > 1:
                return self.replies.pop(0)
            return self.replies[0]
        return {"ok": True}

    def close(self):
        pass


class KE:
    def __init__(self, vk, ch="", shift=False, ctrl=False, caps=False,
                 alt=False):
        self.keyCode = vk
        self.charCode = ord(ch) if ch else 0
        st = bytearray(256)
        if shift:
            st[VK_SHIFT] = 0x80
        if ctrl:
            st[VK_CONTROL] = 0x80
        if alt:
            st[VK_MENU] = 0x80
        if caps:
            st[0x14] = 1  # toggled 位
        self.keyStates = st
        self.repeatCount = 0  # 真 KeyEvent 有此字段（Ctrl 守卫防长按重复用）

    def isKeyDown(self, code):
        return bool(self.keyStates[code] & 0x80)

    def isKeyToggled(self, code):
        return bool(self.keyStates[code] & 1)

    def isPrintableChar(self):
        return self.charCode > 0x1F and self.charCode != 0x7F


svc = m.LingxiTextService({})
fails = []


fake_win = FakeWindow()
fake_cap = FakeWindow()  # 语音胶囊桩
fake_pipe = None


def install_ai_stubs(replies):
    """AI/语音用例：按脚本序列应答（耗尽重复末个）。"""
    global fake_pipe
    fake_pipe = FakePipe(replies)
    svc.pipe = fake_pipe
    m._CandWindow.get = lambda: fake_win
    m._VoiceCapsule.get = lambda: fake_cap


def dict_reply(req):
    """词库稳定应答（按 input 路由）：首条语义项 + 填充到 50 条。

    全仿真离线（2026-11-06 起早期用例不再走真管道）：真 server 的持久学习
    会把用例的 commit 学进用户真实 learned.dict（实害案例：ni→你，），
    且真实词库内容漂移会让断言变脆。
    """
    if req.get("op") != "query":
        return None
    inp = req.get("input", "")
    if inp == "haha":  # 用例 18：单页形态（≤10 条）
        return {"ok": True, "candidates":
                [{"text": "哈哈"}, {"text": "哈哈笑"}]}
    head = {"nihao": "你好", "ni": "你", "ling": "灵"}.get(inp, inp)
    return {"ok": True, "candidates":
            [{"text": head}]
            + [{"text": "%s%02d" % (inp, i)} for i in range(1, 50)]}


# 早期词库用例也走桩（按 input 路由）；svc.__init__ 构造的真管道对象从未
# 发起连接（连接在 transact 时才发生），此处替换后全程零真管道。
fake_pipe = FakePipe([], router=dict_reply)
svc.pipe = fake_pipe
m._CandWindow.get = lambda: fake_win


def press(vk, ch="", shift=False, ctrl=False, caps=False, alt=False):
    ke = KE(vk, ch, shift, ctrl, caps, alt)
    ku = KE(vk, "", shift, ctrl, caps, alt)
    if svc.filterKeyDown(ke):
        svc.onKeyDown(ke)
    # libIME2 真实时序：keyup 的 filterKeyUp 被调两次（TestKeyUp 观察 +
    # OnKeyUp 复测），pending 的兑现靠第二次返回 True 后进 onKeyUp
    svc.filterKeyUp(ku)
    if svc.filterKeyUp(ku):
        svc.onKeyUp(ku)
    return ke


def check(name, got, want):
    ok = got == want
    print("%-30s got=%r want=%r %s" % (name, got, want, "OK" if ok else "** FAIL **"))
    if not ok:
        fails.append(name)


def clear():
    svc._reset()          # 清模块组合态（防用例间泄漏）
    svc.commitString = ""
    svc.ctx = ""
    svc._last_alnum = False
    # A24 语音隔离：Ctrl 点按状态机一并归零——套件毫秒级跑完，上一块
    # 留下的首击时间戳仍在 500ms 双击窗内，不清会把跨块点按误配成对
    svc._ctrl_tap_at = 0.0
    svc._ctrl_down_at = 0.0
    svc._ctrl_used = True
    svc.voice = None


def type_str(s):
    for c in s:
        press(ord(c.upper()), c)


# 1. nihao + 空格 → 你好
clear()
type_str("nihao")
check("cands fetched", len(svc.cands) > 10, True)   # limit=50
press(0x20, " ")
check("space commit", svc.commitString, "你好")

# 2. 翻页：ni → '=' 下一页 → page=1 → 空格上屏第 11 个候选
clear()
type_str("ni")
pages = (len(svc.cands) + 9) // 10
check("pages>1", pages > 1, True)
check("page1 py no indicator", fake_win.shows[-1][0], "ni")
check("page1 row", fake_win.shows[-1][1][-1][:2],
      ("\u25b8", "下一页（2/%d）" % pages))
check("page1 row clickable", callable(fake_win.shows[-1][1][-1][2]), True)
press(VK_OEM_PLUS, "=")
check("page down", svc.page, 1)
check("page2 row", fake_win.shows[-1][1][-1][:2],
      ("\u25b8", "下一页（3/%d）" % pages))
expect = svc.cands[10]
press(0x20, " ")
check("space commits page2-first", svc.commitString, expect)

# 2b. 点翻页行翻页；末页无翻页行、再按 '=' 吞掉
clear()
type_str("ni")
fake_win.shows[-1][1][-1][2]()   # 点 ▸ 行
check("click row flips page", svc.page, 1)
for _ in range((len(svc.cands) + m.PAGE_SIZE - 1) // m.PAGE_SIZE - 2):
    press(VK_OEM_PLUS, "=")
check("last page", svc.page, (len(svc.cands) + m.PAGE_SIZE - 1) // m.PAGE_SIZE - 1)
check("last page no row", fake_win.shows[-1][1][-1][0], "0")
check("last page no cb", fake_win.shows[-1][1][-1][2], None)
press(VK_OEM_PLUS, "=")   # 末页再按：吞掉
check("last page swallow", svc.page, (len(svc.cands) + m.PAGE_SIZE - 1) // m.PAGE_SIZE - 1)

# 3. '-' 与 PgUp 回上页
clear()
type_str("ni")
press(VK_NEXT, "")   # PgDn
check("pgdn", svc.page, 1)
press(VK_OEM_MINUS, "-")
check("minus page up", svc.page, 0)
press(VK_UP, "")
check("up at first page", svc.page, 0)
press(VK_DOWN, "")
check("down page", svc.page, 1)
press(VK_PRIOR, "")
check("pgup", svc.page, 0)

# 4. 0 选第 10 个
clear()
type_str("nihao")
expect10 = svc.cands[9]
press(0x30, "0")
check("zero selects 10th", svc.commitString, expect10)

# 5. 数字越界：无操作（吞掉）
clear()
type_str("ni")
n = len(svc.cands)
press(0x39, "9")   # page1 idx9 = 全局 18（ni 有 50 条，存在）
if len(svc.cands) > 18:
    check("digit9 on page2", svc.commitString, svc.cands[18])

# 6. 组合内光标：nih → Home → 'a' 插在头部
clear()
type_str("nih")
press(VK_HOME, "")
check("home cursor", svc.cursor, 0)
press(0x41, "a")
check("insert at head", svc.comp, "anih")
check("cursor after insert", svc.cursor, 1)

# 7. ←→ 移动光标（零 IPC，不上屏原文）
clear()
type_str("nih")
press(VK_LEFT, "")
check("left cursor", svc.cursor, 2)
press(VK_RIGHT, "")
check("right cursor", svc.cursor, 3)
check("arrows keep comp", svc.comp, "nih")
check("arrows no commit", svc.commitString, "")

# 8. Delete 删光标后字符
clear()
type_str("nih")
press(VK_HOME, "")
press(VK_DELETE, "")
check("delete after cursor", svc.comp, "ih")
press(VK_END, "")
press(VK_DELETE, "")
check("delete at end no-op", svc.comp, "ih")

# 9. Backspace 删光标前字符
clear()
type_str("nihao")
press(VK_LEFT, "")
press(VK_LEFT, "")
press(0x08, "")   # Backspace：光标在 o 前两位，删 'h' → niao
check("backspace before cursor", svc.comp, "niao")

# 10. Shift 点按（组合态）→ 先上屏默认候选再切英文
clear()
type_str("nihao")
time.sleep(0.05)
press(0x10)
check("shift tap commits cand", svc.commitString, svc.cands[0] if svc.cands else "你好")
check("shift tap toggles", svc.english, True)

# 11. Shift 点按切回中文
time.sleep(0.05)
press(0x10)
check("shift tap back", svc.english, False)

# 12/13. 中文模式 CapsLock 大写直落（组合态为空时）
clear()
ke = KE(0x41, "A", caps=True)
check("cn caps+A passes", svc.filterKeyDown(ke), False)

# 14. Esc 清组合
clear()
type_str("ni")
press(0x1B, "")
check("esc clears", svc.comp, "")

# 15. 组合态标点 = 首选+全角标点
clear()
type_str("ni")
press(0xBC, ",")
check("composing punct", svc.commitString, "你，")

# 16. 独立标点
clear()
press(0xBE, ".")
check("standalone period", svc.commitString, "。")

# 16b. 数字后半角句点（fcitx5 标点同款规则："3.14" 小数点不落全角）
clear()
press(0x33, "3")   # 数字透传（不吃键、不进组合）
press(0xBE, ".")
check("digit then dot halfwidth", svc.commitString, ".")
# 已上屏文本以 ASCII 数字结尾（词库候选如 "3D"）同样半角；中文尾回全角
clear()
svc._stash("3D", "3d", 0x20)
svc.commitString = ""
press(0xBE, ".")
check("alnum text then dot", svc.commitString, ".")
clear()
svc._stash("三点", "sandian", 0x20)
svc.commitString = ""
press(0xBE, ".")
check("cn text then dot fullwidth", svc.commitString, "。")
# 拉丁直落（CapsLock）后半角
clear()
svc.filterKeyDown(KE(0x41, "A", caps=True))   # A 直落（不进组合）
press(0xBE, ".")
check("latin then dot halfwidth", svc.commitString, ".")

# 16c. 省略号/破折号：Shift+6 → ^ → ……、Shift+- → _ → ——（fcitx5 zh_CN 标点表
#      与微软拼音同款映射；2026-12-03 修：此前两条不在映射表，半角漏给应用）
clear()
press(0x36, "^", shift=True)
check("caret -> ellipsis", svc.commitString, "……")
clear()
press(VK_OEM_MINUS, "_", shift=True)
check("underscore -> dash", svc.commitString, "——")
# 组合态 Shift+6：A18 删词接管（2026-12-06 Linux 同款取舍——A18 数字映射含
# asciicircum→6，组合态省略号快捷键让位；独立态/非组合态照旧，破折号 _
# 不在数字映射不受影响）。dict_reply 路由不识 learn_remove → 回默认
# {"ok":True}（removed 缺省=假）→ 词库只读 toast、不重查、组合保留
clear()
type_str("ni")
press(0x36, "^", shift=True)
check("composing caret now A18", (svc.commitString, svc.comp),
      ("", "ni"))
check("composing caret A18 toast", fake_win.shows[-1][0].find("只读") >= 0, True)
clear()
type_str("ni")
press(VK_OEM_MINUS, "_", shift=True)
check("composing dash", svc.commitString, "你——")
# 不带 Shift 的 - 仍是上一页（首页吞掉、不上屏）
clear()
type_str("ni")
press(VK_OEM_MINUS, "-")
check("plain minus still page-up",
      (svc.commitString, svc.page, svc.comp), ("", 0, "ni"))

# 17. Enter 原文上屏
clear()
type_str("haha")
press(0x0D, "")
check("enter raw", svc.commitString, "haha")

# 18. 单页形态（haha 特例 2 条）：无翻页行、翻页键吞掉
clear()
type_str("haha")
check("single page no row", fake_win.shows[-1][1][-1][0], "2")
press(VK_NEXT, "")
check("single page swallow", svc.page, 0)

# ==================== 重排轮询 / 会话上文（FakePipe/FakeWindow 桩）====================

def last_commit_req():
    for r in reversed(fake_pipe.reqs):
        if r.get("op") == "commit":
            return r
    return {}


def query_reqs():
    return [r for r in fake_pipe.reqs if r.get("op") == "query"]


# 21. Alt+N 撤键守卫（Linux 5597004 同款拍板：修饰键组合实机不可靠）：
#     组合态 Alt+数字 原样放行应用——不吞键、不上屏、组合串保留
#     （历史注记：原为 AI 行带在场守卫，A14 后守卫逻辑仍通用）
clear()
install_ai_stubs([{"ok": True, "candidates": [{"text": "你好"}]}])
type_str("ni")
check("alt1 released", svc.filterKeyDown(KE(0x31, "1", alt=True)), False)
press(0x31, "1", alt=True)
check("alt1 no commit", svc.commitString, "")
check("alt1 comp kept", svc.comp, "ni")
check("alt6 released comp kept", svc.comp, "ni")

# 21c. 非组合态 Alt+1：不拦（应用快捷键不受影响）
clear()
ke = KE(0x31, "1", alt=True)
check("alt1 idle passes filter", svc.filterKeyDown(ke), False)

# 24c. 同组合轮询重查不拉回页码（A9 rerank pending 驱动）：pending 期翻到
#      页 2，定时器到点仍留页 2
clear()
install_ai_stubs([{"ok": True, "rerank": "pending",
                   "candidates": [{"text": "词库%02d" % i, "comment": None}
                                  for i in range(1, 12)]}])
type_str("jtt")
press(VK_NEXT, "")
check("pending page2", svc.page, 1)
fake_pipe.replies = [{"ok": True, "rerank": "ready",
                      "candidates": [{"text": "词库%02d" % i, "comment": None}
                                     for i in range(1, 12)]}]
fake_win.cbs[1]()  # 模拟 WM_TIMER 到点重查（ready）
check("poll keeps page", svc.page, 1)
check("poll rerender page2", fake_win.shows[-1][0], "jtt")
check("poll rerender page2 first", fake_win.shows[-1][1][0][1], "词库11")

# 25. 会话上文：上屏后 push（尾部 50 字）
clear()
install_ai_stubs([{"ok": True, "candidates": [{"text": "你好"}]}])
type_str("nihao")
press(0x20, " ")
check("ctx pushed", svc.ctx, "你好")
check("commit carries input", last_commit_req().get("input"), "nihao")
# 第二句：ctx 继续积累（clear 会重置 ctx，这里只清组合态）
svc._reset()
svc.commitString = ""
type_str("nihao")
press(0x20, " ")
check("ctx accumulates", svc.ctx, "你好你好")

# 26. query 请求带 context 字段（P0a；A14 后现役消费方 = A9 重排个性化）
clear()
svc.ctx = "前文内容"
type_str("ni")
check("query carries context", query_reqs()[-1].get("context"), "前文内容")
clear()

# 27. 轮询：rerank pending → 装 350ms 定时器；到点重查 ready → AI↑ 词已在
#     server 侧排好的候选序里（前端照常渲染新顺序）
clear()
install_ai_stubs([{"ok": True, "rerank": "pending",
                   "candidates": [{"text": "你好", "comment": None},
                                  {"text": "你好啊朋友", "comment": None}]}])
arm_base = len(fake_win.armed)
type_str("nihoa")
check("pending arms 350 first", fake_win.armed[arm_base], (1, 350))
check("pending arms 500 later", fake_win.armed[-1], (1, 500))
check("poll cb set", fake_win.cbs.get(1) is not None, True)
fake_pipe.replies = [{"ok": True, "rerank": "ready", "candidates": [
    {"text": "你好", "comment": None},
    {"text": "你好啊朋友", "comment": "AI↑"}]}]
fake_win.cbs[1]()  # 模拟 WM_TIMER 到点
check("poll ready rerank", svc.rerank, "ready")
check("poll ai-up in cands", "你好啊朋友" in svc.cands, True)
check("poll rerendered labels", [it[0] for it in fake_win.shows[-1][1]],
      ["1", "2"])
check("poll cancelled timer", len(fake_win.polls_cancelled) > 0, True)

# 28. 上文截尾 50 字
clear()
svc.ctx = "前" * 60
type_str("ni")
press(0x20, " ")
check("ctx trimmed to 50", len(svc.ctx), 50)

# 41. R9 撇号分音节：组合态 `'` 入 comp（server 侧落墙），query 原样带撇号；
#     退格跨撇号、Enter 提交原样组合串
clear()
type_str("xi")
press(0xDE, "'")
check("apostrophe in comp", svc.comp, "xi'")
check("apostrophe query carries", query_reqs()[-1].get("input"), "xi'")
type_str("an")
check("xi'an comp", svc.comp, "xi'an")
press(VK_BACK, "\b")
check("backspace deletes letter", svc.comp, "xi'a")
press(VK_BACK, "\b")
check("backspace crosses quote", svc.comp, "xi'")
press(VK_BACK, "\b")
check("backspace to xi", svc.comp, "xi")
# 注意：type_str 的 vk=ord(c) 对 `'` 会落到 VK_RIGHT(0x27)，撇号须显式
# press(0xDE)（真实键盘 VK_OEM_7）
press(0xDE, "'")
type_str("an")
check("xi'an rebuilt", svc.comp, "xi'an")
press(VK_RETURN, "\r")
check("enter commits raw with quote", svc.commitString, "xi'an")
# 撇号进学习路径：commit op 的 input 原样（server normalize 剥离，零改动）
check("commit input carries quote", last_commit_req().get("input"), "xi'an")

# 42. 非组合态 `'` = 弯引号提交（既有行为不变；R9 只改组合态）
clear()
press(0xDE, "'")
check("empty-comp apostrophe commits quote", svc.commitString, "\u2018")

# 43. R9 双拼原始键透传：前端不解码（解码在 server），query 恒为原始键串
clear()
type_str("nihk")
check("shuangpin raw keys passthrough", query_reqs()[-1].get("input"), "nihk")

# 44. R9 mspy 分号：方案=微软时分号入组合（模块级 _SP_SCHEME 打桩）；
#     其他方案分号=A19 二轮联想键（组合态提交候选+进联想窗、不落「；」，
#     2026-12-07 对账改——此前的「提交候选+全角分号」正是 Linux 二轮修掉的形态）
orig_scheme = m._SP_SCHEME
try:
    m._SP_SCHEME = "mspy"
    clear()
    type_str("j")
    press(VK_OEM_1, ";")
    check("mspy semicolon in comp", svc.comp, "j;")
    check("mspy semicolon query", query_reqs()[-1].get("input"), "j;")
    m._SP_SCHEME = "flypy"
    clear()
    type_str("j")
    press(VK_OEM_1, ";")
    check("non-mspy semicolon no punct",
          svc.commitString.endswith("\uff1b"), False)
    check("non-mspy semicolon ends comp", svc.comp, "")
finally:
    m._SP_SCHEME = orig_scheme

# ==================== A9 本地逐键级通道（rerank 字段；assoc 已撤除）====================

def a9_router_factory():
    """lingsi 重排的脚本路由：首查 pending、再查 ready（AI↑ 在第 2 位）。
    其余回落 dict_reply。"""
    n = {"q": 0}
    def router(req):
        op = req.get("op")
        if op == "query" and req.get("input") == "lingsi":
            n["q"] += 1
            if n["q"] == 1:
                return {"ok": True, "rerank": "pending",
                        "candidates": [{"text": "临时"}, {"text": "灵犀"},
                                       {"text": "灵思"}]}
            return {"ok": True, "rerank": "ready",
                    "candidates": [{"text": "临时"},
                                   {"text": "灵犀", "comment": "AI↑"},
                                   {"text": "灵思"}]}
        return None  # 回落 dict_reply
    return router


def a9_install():
    router = a9_router_factory()
    def merged(req):
        r = router(req)
        return r if r is not None else dict_reply(req)
    global fake_pipe
    fake_pipe = FakePipe([], router=merged)
    svc.pipe = fake_pipe
    m._CandWindow.get = lambda: fake_win
    m._VoiceCapsule.get = lambda: fake_cap


# 45. A9 重排：末键 query pending 武装 tid=1 轮询 → 重查 ready 后候选顺序
#     已是 server 排好的（AI↑ 词在第 2 位）；组合串/第 1 位不动
clear()
a9_install()
type_str("lingsi")
check("a9 pending arms tid1", fake_win.armed[-1], (1, 350))
fake_win.cbs[1]()          # 轮询回调（UI 线程重查）
last_items = fake_win.shows[-1][1]
check("a9 ready first stays", last_items[0][1], "临时")
check("a9 ready ai-second", last_items[1][1], "灵犀")
check("a9 comp untouched", svc.comp, "lingsi")
check("a9 rerank state", svc.rerank, "ready")

# ==================== 逐字/分词确认（前缀候选，2026-11-26）====================

def partial_reply(req):
    """前缀候选脚本路由：zhuyuanzhang / dewei 的首页是整串垃圾，第 11 条起是
    前缀块（partial=消耗的原始键数）；zhang 单音节无块。其余回落 dict_reply。"""
    if req.get("op") != "query":
        return None
    inp = req.get("input", "")
    junk = ["%s整%02d" % (inp, i) for i in range(1, 11)]
    if inp == "zhuyuanzhang":
        return {"ok": True, "candidates":
                [{"text": t} for t in junk]
                + [{"text": "朱", "partial": 3}, {"text": "珠", "partial": 3},
                   {"text": "朱元", "partial": 7}]}
    if inp.startswith("yuanzhang"):
        return {"ok": True, "candidates":
                [{"text": t} for t in junk]
                + [{"text": "圆", "partial": 4}, {"text": "原", "partial": 4},
                   {"text": "元", "partial": 4}]}
    if inp == "zhang":
        return {"ok": True, "candidates":
                [{"text": t} for t in ["张", "章", "掌", "璋"]]}
    return None


def partial_install():
    def merged(req):
        r = partial_reply(req)
        return r if r is not None else dict_reply(req)
    global fake_pipe
    fake_pipe = FakePipe([], router=merged)
    svc.pipe = fake_pipe
    m._CandWindow.get = lambda: fake_win
    m._VoiceCapsule.get = lambda: fake_cap


# 46. query 恒带 partial=true（server 只在声明支持时下发前缀块）
clear()
partial_install()
type_str("zhuyuanzhang")
check("partial flag in query", query_reqs()[-1].get("partial"), True)

# 47. 前缀块位置与入口提示：首页 10 条照旧，第 11 条起 = 单字/分词；
#     翻页行文案带「·单字」
check("block page1 items unchanged",
      [it[1] for it in fake_win.shows[-1][1][:10]],
      ["zhuyuanzhang整%02d" % i for i in range(1, 11)])
check("block page row hint", fake_win.shows[-1][1][-1][:2],
      ("▸", "下一页·单字（2/2）"))
check("block parts parallel", svc.parts[9:13], [None, 3, 3, 7])
check("block start", svc._block_start(), 10)

# 48. 逐字连选：翻到单字区 → 1 选朱（不结束组合）→ 新列表直接停在 dewei 的
#     单字区 → 3 选元 → 剩 zhang（单音节无块，回首页）→ 4 选璋 → 整词上屏；
#     commit 带完整拼音 zhuyuanzhang（整词进学习，下次直接可达）
press(VK_NEXT, "")
check("block page reached", svc.page, 1)
press(0x31, "1")
check("pick teng not committed", svc.commitString, "")
check("pick teng comp rest", svc.comp, "yuanzhang")
check("pick teng fixed", svc.fixed, "朱")
check("pick teng preedit", svc.compositionString, "朱yuanzhang")
check("pick teng jump to block", svc.page, 1)
check("pick teng next block items", [it[1] for it in fake_win.shows[-1][1][:3]],
      ["圆", "原", "元"])
press(0x33, "3")
check("pick de comp rest", svc.comp, "zhang")
check("pick de fixed", svc.fixed, "朱元")
check("single syllable back to page1", svc.page, 0)
check("wei items", [it[1] for it in fake_win.shows[-1][1]], ["张", "章", "掌", "璋"])
press(0x34, "4")
check("name committed whole", svc.commitString, "朱元璋")
check("name commit full pinyin",
      (last_commit_req().get("text"), last_commit_req().get("input")),
      ("朱元璋", "zhuyuanzhang"))
check("picks cleared after commit",
      (svc.picks, svc.fixed, svc.src_done, svc.comp), ([], "", "", ""))
check("name ctx pushed", svc.ctx, "朱元璋")

# 48b. 逐字确认进行中，列表"黏"在单字区：手动翻回首页后再输入字母，新列表
#      仍停在单字区（不用每步翻页）；已选段全部撤销后恢复"回首页"
clear()
partial_install()
type_str("zhuyuanzhang")
press(VK_NEXT, "")
press(0x31, "1")          # 朱 → 剩 dewei，停在单字区
press(VK_PRIOR, "")       # 手动翻回首页看整串候选
check("picks manual page up", svc.page, 0)
press(0x58, "x")          # 继续输入 → deweix
check("sticky block page after typing", (svc.comp, svc.page), ("yuanzhangx", 1))
press(VK_BACK, "\b")
press(VK_HOME, "")
press(VK_BACK, "\b")      # 撤销朱 → 无已选段
check("no picks back to page1", (svc.picks, svc.comp, svc.page),
      ([], "zhuyuanzhang", 0))

# 49. 空格在单字区 = 选中该页首选单字（页首选语义），剩余拼音继续
clear()
partial_install()
type_str("zhuyuanzhang")
press(VK_NEXT, "")
press(0x20, " ")
check("space on block picks single",
      (svc.commitString, svc.fixed, svc.comp), ("", "朱", "yuanzhang"))

# 50. 「默认候选」类动作只认整串候选：停在单字区按标点 → 整串首选 + 标点，
#     剩余拼音不丢；标点不进 commit 请求
clear()
partial_install()
type_str("zhuyuanzhang")
press(VK_NEXT, "")
press(0xBC, ",")
check("punct on block uses full first", svc.commitString, "zhuyuanzhang整01，")
check("punct on block learn req",
      (last_commit_req().get("text"), last_commit_req().get("input")),
      ("zhuyuanzhang整01", "zhuyuanzhang"))

# 50b. 逐字确认中途按标点：已选段 + 剩余拼音的整串首选 + 标点；
#      学习文本不带标点、拼音是完整的
clear()
partial_install()
type_str("zhuyuanzhang")
press(VK_NEXT, "")
press(0x31, "1")
press(0xBC, ",")
check("punct mid-pick commits", svc.commitString, "朱yuanzhang整01，")
check("punct mid-pick learn req",
      (last_commit_req().get("text"), last_commit_req().get("input")),
      ("朱yuanzhang整01", "zhuyuanzhang"))

# 51. 普通组合态标点同样不把标点学进词（应用上屏文本不变）
clear()
partial_install()
type_str("ni")
press(0xBC, ",")
check("plain punct commit text", svc.commitString, "你，")
check("plain punct learn req",
      (last_commit_req().get("text"), last_commit_req().get("input")),
      ("你", "ni"))

# 52. 退格撤销：选了朱后光标移到剩余段头部再退格 = 撤回朱，组合串原样回来
clear()
partial_install()
type_str("zhuyuanzhang")
press(VK_NEXT, "")
press(0x31, "1")
press(VK_HOME, "")
check("cursor at rest head", (svc.cursor, svc.compositionCursor), (0, 1))
press(VK_BACK, "\b")
check("backspace undoes pick",
      (svc.picks, svc.fixed, svc.src_done, svc.comp), ([], "", "", "zhuyuanzhang"))
check("undo cursor after restored seg", svc.cursor, 4)
check("undo no commit", svc.commitString, "")

# 52b. 剩余拼音删空 ≠ 清组合：退回最后一个已选段（已选字不能被退格带走）
clear()
partial_install()
type_str("zhuyuanzhang")
press(VK_NEXT, "")
press(0x31, "1")
for _ in range(5):
    press(VK_BACK, "\b")
check("backspace to empty undoes pick",
      (svc.picks, svc.fixed, svc.comp, svc.cursor), ([], "", "teng", 4))
check("backspace to empty keeps composing", svc.compositionString, "teng")
# Delete 删空同理
clear()
partial_install()
type_str("zhuyuanzhang")
press(VK_NEXT, "")
press(0x31, "1")
press(VK_HOME, "")
for _ in range(5):
    press(VK_DELETE, "")
check("delete to empty undoes pick", (svc.fixed, svc.comp), ("", "teng"))

# 53. Esc 整体取消（已选段一并丢弃）；Enter 中途原样上屏且不进学习
clear()
partial_install()
type_str("zhuyuanzhang")
press(VK_NEXT, "")
press(0x31, "1")
press(0x1B, "")
check("esc cancels picks",
      (svc.picks, svc.fixed, svc.comp, svc.compositionString), ([], "", "", ""))
clear()
partial_install()
type_str("zhuyuanzhang")
press(VK_NEXT, "")
press(0x31, "1")
press(VK_RETURN, "\r")
check("enter mid-pick raw", svc.commitString, "朱yuanzhang")
check("enter mid-pick no learn",
      (last_commit_req().get("text"), last_commit_req().get("input")),
      ("朱yuanzhang", ""))

# 54. 不带 partial 字段的响应（旧 server）：无前缀块，行为同前
clear()
type_str("ni")
check("no block without partial", (svc._block_start(), svc.parts[:1]), (-1, [None]))

# 55. 重排 AI↑ 与前缀块共存：AI↑ 词在第 2 位（comment），前缀块仍插在
#     词库区第 10 条之后、页 2 首条；选中后新列表照常（无行带概念）
RR_PARTIAL = {"ok": True, "rerank": "ready", "candidates":
              [{"text": "词库01"}, {"text": "词库02", "comment": "AI↑"}]
              + [{"text": "词库%02d" % i} for i in range(3, 11)]
              + [{"text": "朱", "partial": 3}]}
clear()
install_ai_stubs([RR_PARTIAL])
type_str("jintian")
check("rr+block page1 labels", [it[0] for it in fake_win.shows[-1][1]],
      ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "▸"])
check("rr+block first2", [it[1] for it in fake_win.shows[-1][1][:2]],
      ["词库01", "词库02"])
check("rr+block page row", fake_win.shows[-1][1][10][:2],
      ("▸", "下一页·单字（2/2）"))
press(VK_NEXT, "")
check("rr+block page2 labels", [it[0] for it in fake_win.shows[-1][1]],
      ["1"])
press(0x31, "1")
check("rr+block pick", (svc.fixed, svc.comp), ("朱", "tian"))

# ==================== 候选不修剪（单字溢出，2026-12-04）====================

def overflow_reply(req):
    """yisheng 脚本：整串 10 条 + 首音节块 10 条（第 11 条起）+ 单字溢出 6 条
    （列表末尾，同样带 partial）——server「候选不修剪」的下发形态。"""
    if req.get("op") != "query" or req.get("input") != "yisheng":
        return None
    return {"ok": True, "candidates":
            [{"text": "整%02d" % i} for i in range(1, 11)]
            + [{"text": t, "partial": 2} for t in "一以已意衣亿易依义异"]
            + [{"text": t, "partial": 2} for t in "疑议医伊移忆"]}


def overflow_install():
    def merged(req):
        r = overflow_reply(req)
        return r if r is not None else dict_reply(req)
    global fake_pipe
    fake_pipe = FakePipe([], router=merged)
    svc.pipe = fake_pipe
    m._CandWindow.get = lambda: fake_win
    m._VoiceCapsule.get = lambda: fake_cap


# 56. 溢出段：带 partial 的候选追加在列表末尾——首页与块照旧；页数按全长；
#     「·单字」入口提示只在下一页正是块首时出现；溢出页上的字可逐字选中；
#     页首落在溢出字上时「默认候选」类动作退回整串首选
clear()
overflow_install()
type_str("yisheng")
check("overflow total len", len(svc.cands), 26)
check("overflow pages", svc._pages(), 3)
check("overflow page1 unchanged",
      [it[1] for it in fake_win.shows[-1][1][:11]],
      ["整%02d" % i for i in range(1, 11)] + ["下一页·单字（2/3）"])
check("overflow block start", svc._block_start(), 10)
check("overflow parts", (svc.parts[9], svc.parts[10], svc.parts[19], svc.parts[20], svc.parts[25]),
      (None, 2, 2, 2, 2))
press(VK_NEXT, "")
check("overflow page2 is block",
      [it[1] for it in fake_win.shows[-1][1][:11]],
      list("一以已意衣亿易依义异") + ["下一页（3/3）"])
press(VK_NEXT, "")
check("overflow page3 items", [it[1] for it in fake_win.shows[-1][1]], list("疑议医伊移忆"))
check("overflow page3 labels", [it[0] for it in fake_win.shows[-1][1]],
      ["1", "2", "3", "4", "5", "6"])
check("overflow lead idx falls back to whole", svc._lead_idx(0), 0)
press(0x33, "3")
check("overflow pick char", (svc.fixed, svc.comp, svc.commitString), ("医", "sheng", ""))

# 56b. 溢出页按标点：页首是溢出字 → 上屏整串首选 + 标点（不丢剩余拼音）
clear()
overflow_install()
type_str("yisheng")
press(VK_NEXT, "")
press(VK_NEXT, "")
press(0xBC, ",")            # 逗号
check("overflow page punct commits whole lead",
      (svc.commitString, svc.fixed), ("整01，", ""))

# 57. 管道读取按块读到换行：候选不修剪后回包可达 25KB（yi 823 个字），无缓冲
#     句柄上的 readline() 是逐字节读的（2026-12-04 实测 17ms vs 分块 2.3ms）。
#     匿名管道缓冲只有 4KB：写入放线程，免得大回包把同步写堵死
r, w = os.pipe()
p = m.LingxiPipe()
p.fd = os.fdopen(r, "rb", buffering=0)
payload = (json.dumps({"ok": True, "candidates": [{"text": "字%d" % i} for i in range(823)]},
                      ensure_ascii=False) + "\n").encode("utf-8")
half = len(payload) // 2
writer = threading.Thread(
    target=lambda: (os.write(w, payload[:half]), os.write(w, payload[half:]), os.close(w)))
writer.start()
got = p._read_line()
writer.join(timeout=5)
check("read_line big payload", (len(got), json.loads(got.decode("utf-8"))["candidates"][822]["text"]),
      (len(payload), "字822"))
check("read_line eof", p._read_line(), b"")
check("transact on dead pipe", p.transact({"op": "ping"}), None)
check("dead pipe closed", p.fd, None)

# ==================== A19/A22/A21/A18（2026-12-07 同步轮，Linux 同款语义）====================
ASSOC3 = [{"py": "kuai le", "text": "快乐"},
          {"py": "li wu", "text": "礼物"},
          {"py": "dan gao", "text": "蛋糕"}]


def op_router(queues, query_reply=None):
    """按 op 的队列出应答（队列空回落默认）；query 缺省单候选+assoc_tail 开。"""
    def router(req):
        op = req.get("op")
        q = queues.get(op)
        if q:
            return q.pop(0)
        if op == "query":
            base = query_reply or {"candidates": [{"text": "你好"}]}
            r = {"ok": True, "rerank": "off", "assoc_tail": True}
            r.update(base)
            return r
        if op == "vmode_query":
            return {"ok": True, "items": []}
        return {"ok": True}
    return router


# 58. 组合上屏开联想窗（assoc_tail 缓存 + items 渲「联想」行 + 数字标签）
p = FakePipe([], router=op_router({"assoc_next": [{"ok": True, "items": ASSOC3,
                                                   "filter": "off"}]}))
svc.pipe = p
clear()
type_str("nihao")
press(VK_SPACE)
check("assoc open after commit",
      (svc.commitString, bool(svc.assoc), fake_win.shows[-1][0]),
      ("你好", True, "联想"))
check("assoc items rendered", [it[1] for it in fake_win.shows[-1][1]],
      ["快乐", "礼物", "蛋糕"])

# 59. 空格=选首位并链式（input=联想词拼音去空格；链式 items 空=收窗）
press(VK_SPACE)
check("assoc space picks+chains",
      (svc.commitString, svc.assoc, fake_win.shows[-1][0]),
      ("快乐", [], "联想"))
check("assoc chain req",
      [r for r in p.reqs if r.get("op") == "assoc_next"][-1],
      {"op": "assoc_next", "input": "kuaile", "text": "快乐",
       "context": "你好快乐"})

# 60. 数字选词（2=第 2 条）
p = FakePipe([], router=op_router({"assoc_next": [{"ok": True, "items": ASSOC3,
                                                   "filter": "off"}]}))
svc.pipe = p
clear()
type_str("nihao")
press(VK_SPACE)
press(0x32, "2")
check("assoc digit picks", svc.commitString, "礼物")

# 61. Shift+数字删个人联想对（removed=true：内存移除、窗保持、在途筛选作废）
p = FakePipe([], router=op_router({
    "assoc_next": [{"ok": True, "items": ASSOC3, "filter": "off"}],
    "assoc_remove": [{"ok": True, "removed": True}]}))
svc.pipe = p
clear()
type_str("nihao")
press(VK_SPACE)
press(0x32, "@", shift=True)
check("assoc shift+2 removes", ([t for t, _ in svc.assoc], svc.commitString),
      (["快乐", "蛋糕"], "你好"))
check("assoc remove req", [r for r in p.reqs if r.get("op") == "assoc_remove"][0],
      {"op": "assoc_remove", "input": "nihao", "prev": "你好", "next": "礼物"})

# 62. 词库搭配不可删（removed=false → 拼音行提示，词条保留）。删对队列耗尽
#     回默认 {"ok":True}（removed 缺省假）→ 走不可删分支；Shift+3 越界
#     （只剩 2 条）是「放弃收窗」，与 Linux 同款，不用例
press(0x31, "!", shift=True)
check("assoc remove dict toast", fake_win.shows[-1][0].find("无法删除") >= 0, True)
check("assoc remove dict kept", len(svc.assoc), 2)

# 63. Esc 清窗吞键
press(VK_ESCAPE)
check("assoc esc closes", (svc.assoc, fake_win.hides > 0), ([], True))

# 64. 字母清窗进组合；Ctrl+数字放行应用且窗保持
p = FakePipe([], router=op_router({"assoc_next": [{"ok": True, "items": ASSOC3,
                                                   "filter": "off"}]}))
svc.pipe = p
clear()
type_str("nihao")
press(VK_SPACE)
press(0x31, "1", ctrl=True)
check("assoc ctrl digit passes", bool(svc.assoc), True)
press(ord("H"), "h")
check("assoc letter clears+composes", (svc.assoc, svc.comp), ([], "h"))

# 65. A22 两阶段：pending 挂 tid=2 轮询（350ms）→ ready 原窗替换 → 停轮询
p = FakePipe([], router=op_router({"assoc_next": [
    {"ok": True, "items": ASSOC3, "filter": "pending"},
    {"ok": True, "items": [{"py": "li wu", "text": "礼物"},
                           {"py": "kuai le", "text": "快乐"}],
     "filter": "ready"}]}))
svc.pipe = p
clear()
type_str("nihao")
press(VK_SPACE)
check("assoc pending armed", fake_win.armed[-1], (2, 350))
fake_win.cbs[2]()
check("assoc ready replaced", [t for t, _ in svc.assoc], ["礼物", "快乐"])
check("assoc ready stops poll", fake_win.polls_cancelled[-1], 2)

# 66. A21 V 模式：v 前缀路由 vmode_query、数字入 buffer 不选词、Space 上屏
#     首位 silent（input 空 = server 零学习零审计）、不联想
def vmode_router(req):
    if req.get("op") == "vmode_query":
        return ({"ok": True, "items": ["一千九百八十四", "壹仟玖佰捌拾肆元整"]}
                if req.get("input") == "v1984" else {"ok": True, "items": []})
    if req.get("op") == "query":
        return {"ok": True, "candidates": [{"text": "你"}],
                "assoc_tail": False, "rerank": "off"}
    return {"ok": True}


p = FakePipe([], router=vmode_router)
svc.pipe = p
clear()
for c in "v1984":
    press(ord(c.upper()), c)
check("vmode digits in buffer", svc.comp, "v1984")
check("vmode items", svc.cands, ["一千九百八十四", "壹仟玖佰捌拾肆元整"])
press(VK_SPACE)
check("vmode space silent", (svc.commitString, p.reqs[-1]),
      ("一千九百八十四", {"op": "commit", "text": "一千九百八十四",
                          "input": ""}))
check("vmode no assoc", any(r.get("op") == "assoc_next" for r in p.reqs), False)

# 67. 非法 V 串=空候选原样上屏兜底；Enter silent 不学 "vqz" 垃圾键文
clear()
type_str("vqz")
check("vmode illegal fallback", svc.cands, ["vqz"])
press(VK_RETURN)
check("vmode enter silent raw", (svc.commitString, p.reqs[-1]["input"]),
      ("vqz", ""))

# 68. 双拼让位（flypy 里 v 是合法声母键位）：v 开头走普通 query
m._SP_SCHEME = "flypy"
clear()
press(ord("V"), "v")
check("vmode yields to shuangpin", p.reqs[-1]["op"], "query")
m._SP_SCHEME = orig_scheme

# 69. A18 组合态 Shift+数字=删学习条目（热删 + 重查刷新）
p = FakePipe([], router=op_router(
    {"learn_remove": [{"ok": True, "removed": True}]},
    query_reply={"candidates": [{"text": "你"}]
                 + [{"text": "ni%02d" % i} for i in range(1, 50)]}))
svc.pipe = p
clear()
type_str("ni")
press(0x31, "!", shift=True)
check("a18 shift+1 removes", [r for r in p.reqs if r.get("op") == "learn_remove"][0],
      {"op": "learn_remove", "input": "ni", "text": "你"})
check("a18 re-queries", sum(1 for r in p.reqs if r.get("op") == "query") >= 3, True)

# 70. 词库词只读（removed=false → toast，不重查）
p = FakePipe([], router=op_router(
    {"learn_remove": [{"ok": True, "removed": False}]},
    query_reply={"candidates": [{"text": "你"}]
                 + [{"text": "ni%02d" % i} for i in range(1, 50)]}))
svc.pipe = p
clear()
type_str("ni")
press(0x31, "!", shift=True)
check("a18 dict toast", fake_win.shows[-1][0].find("只读") >= 0, True)
check("a18 no re-query", sum(1 for r in p.reqs if r.get("op") == "query"), 2)

# 71. Ctrl+数字=置顶（override_boost + 重查；置顶后 server 把词提到首位）
p = FakePipe([], router=op_router(
    {"override_boost": [{"ok": True, "boosted": True, "created": True}]},
    query_reply={"candidates": [{"text": "你"}]
                 + [{"text": "ni%02d" % i} for i in range(1, 50)]}))
svc.pipe = p
clear()
type_str("ni")
press(0x31, "1", ctrl=True)
check("a18 ctrl+1 boosts", [r for r in p.reqs if r.get("op") == "override_boost"][0],
      {"op": "override_boost", "input": "ni", "text": "你"})
check("a18 boost re-queries", sum(1 for r in p.reqs if r.get("op") == "query") >= 3, True)

# 72. A19 二轮（2026-12-07 对账补齐，Linux 同款）：组合态分号 = 上屏首选并进
#     联想窗，不落全角「；」（微软双拼分号=ing 已在 R9 用例覆盖、V 态=73 例）
p = FakePipe([], router=op_router({"assoc_next": [{"ok": True, "items": ASSOC3,
                                                   "filter": "off"}]}))
svc.pipe = p
clear()
type_str("shengri")
press(0xBA, ";")
check("comp semicolon commits+assocs",
      (svc.commitString, bool(svc.assoc), fake_win.shows[-1][0]),
      ("你好", True, "联想"))
check("comp semicolon no punct tail",
      [(r.get("text"), r.get("input")) for r in p.reqs
       if r.get("op") == "commit"][-1], ("你好", "shengri"))

# 73. V 态分号维持标点语义（Linux 同款排除；先上屏结果再落全角「；」）
p = FakePipe([], router=vmode_router)
svc.pipe = p
clear()
for c in "v1984":
    press(ord(c.upper()), c)
press(0xBA, ";")
check("vmode semicolon stays punct",
      (svc.commitString, svc.assoc), ("一千九百八十四；", []))

# 74. 小键盘 +/- 同 -= 翻页（Linux KP_Subtract/KP_Add 同款）
p = FakePipe([], router=op_router(
    {}, query_reply={"candidates": [{"text": "你"}]
                     + [{"text": "ni%02d" % i} for i in range(1, 50)]}))
svc.pipe = p
clear()
type_str("ni")
press(0x6B, "+")
check("kp plus pages down", svc.page, 1)
press(0x6D, "-")
check("kp subtract pages up", svc.page, 0)

# 75. A19 实测根因回归（2026-12-07）：TSF 每次自然上屏后都发
#     onCompositionTerminated(forced=False)，不得连带收掉刚开的联想窗
#     （此前 _reset() 秒杀窗=实机全灭、管道冒烟好的差异所在）
p = FakePipe([], router=op_router({"assoc_next": [{"ok": True, "items": ASSOC3,
                                                   "filter": "off"}]}))
svc.pipe = p
clear()
type_str("nihao")
press(VK_SPACE)
check("assoc open before term", bool(svc.assoc), True)
svc.onCompositionTerminated(False)
check("assoc survives natural term", bool(svc.assoc), True)
check("assoc natural term keeps window", fake_win.shows[-1][0], "联想")
svc.onCompositionTerminated(True)
check("assoc forced term closes", svc.assoc, [])
check("assoc forced term hides", fake_win.hides > 0, True)

# ==================== A24 语音（2026-12-08 双击左 Ctrl 恢复）====================
VK_CONTROL = m.VK_CONTROL
# 桩：_send_text 捕获不真注入（真 SendInput 会打进测试进程所在窗口）；
# GetForegroundWindow 替换为可控值（前台守卫用，2026-12-21 守卫已退役，
# 保留给切窗用例与降级路径）；编辑窗为 FakeEditor（不建真窗口）。
_inject = []
FG = [0x1234]
m._send_text = lambda t: (_inject.append(t), True)[1]
m.user32.GetForegroundWindow = lambda: FG[0]
fake_ed = FakeEditor()
m._VoiceEditor.get = lambda: fake_ed
# 开关桩（2026-12-24 撤 VOICE_EDITOR_ON 常量改现读）：段首默认开保持既有
# 确认制用例语义（产品缺省已反转直投——关态/缺省行为见 96/98b 专项）
_memo_loader = m._load_voice_editor
m._load_voice_editor = lambda path=None: True
VCleared = []


def voice_router(states):
    """voice op 路由：start/stop/cancel 固定 ok；poll 按脚本出队（耗尽重复末个）。"""
    polls = list(states)

    def router(req):
        op = req.get("op")
        if op == "voice_start":
            return {"ok": True, "state": "recording"}
        if op == "voice_stop":
            return {"ok": True, "state": "processing"}
        if op == "voice_poll":
            return polls.pop(0) if len(polls) > 1 else polls[0]
        return {"ok": True}  # voice_cancel 等
    return router


def dbl_tap():
    press(VK_CONTROL)
    press(VK_CONTROL)


clear()
_inject.clear()
p = FakePipe([], router=voice_router(
    [{"ok": True, "state": "recording"},
     {"ok": True, "state": "processing"},
     {"ok": True, "state": "ready", "text": "你好世界"}]))
svc.pipe = p

# 76. 双击左 Ctrl 开录：首击只记账（无 voice_start），次击开录进 recording
# 语音状态 UI 走胶囊（A27 修订版；fake_cap 记录 cap_calls）
dbl_tap()
check("v dbltap starts", svc.voice, "recording")
check("v start op once", sum(1 for r in p.reqs if r.get("op") == "voice_start"), 1)
check("v capsule recording", fake_cap.cap_calls[-1][0], "rec")

# 77. 录音中单击左 Ctrl = 结束（进入 processing 识别中）
press(VK_CONTROL)
check("v single tap stops", svc.voice, "processing")
check("v stop op", sum(1 for r in p.reqs if r.get("op") == "voice_stop"), 1)

# 78. poll ready → 编辑窗确认制（2026-12-21 定案）：ready 即弹可编辑窗，
# 不注入不 commit；确认回调（模拟主人改字后 Enter）才注入+commit+ctx
fake_ed.opened.clear()
fake_cap.cbs[4]()  # recording 态轮询（重挂 300ms）
fake_cap.cbs[4]()  # processing 态轮询（重挂）
fake_cap.cbs[4]()  # ready 态轮询（交付→弹编辑窗）
check("v editor opens", [t for t, _, _ in fake_ed.opened], ["你好世界"])
check("v editor no inject", _inject, [])
check("v editor no commit", [r for r in p.reqs if r.get("op") == "commit"], [])
# 结束即收（12-21 主人定案）：无 ✓ 残留态，胶囊已随会话收尾隐藏
check("v no done toast", [c[0] for c in fake_cap.cap_calls if c[0] == "done"], [])
check("v capsule hidden", fake_cap.hides >= 1, True)
check("v session ended", svc.voice, None)
fake_ed.confirm("你好世界!")   # 主人改字后 Enter（窗已隐、前台已归还）
check("v editor inject edited", _inject, ["你好世界!"])
commit_reqs = [r for r in p.reqs if r.get("op") == "commit"]
check("v commit no input", commit_reqs[-1], {"op": "commit", "text": "你好世界!"})
check("v ctx grows", len(svc.ctx) > 0, True)

# 78b. 注入排水窗（2026-12-20）：VK_PACKET 在窗内直通不进组合（修语音
# 文本英文段被拼音引擎吃字），窗过期后真键照常组合。真键永远不是
# VK_PACKET，此守卫不影响真人输入。
clear()
_inject.clear()
m._inject_until = time.time() + 60.0
press(m.VK_PACKET, "W")
check("v drain vk_packet passthrough", svc.comp, "")
m._inject_until = 0.0
press(0x57, "W")
check("v drain expired real key composes", svc.comp, "w")
clear()

# 79. 组合态左 Ctrl 点按放行：不触发、不吞（语音只从空闲态开录，老口径）
clear()
p.reqs.clear()
type_str("nihao")
press(VK_CONTROL)
check("v comp tap no start", svc.voice, None)
check("v comp tap not eaten",
      sum(1 for r in p.reqs if r.get("op") == "voice_start"), 0)
check("v comp intact", svc.comp, "nihao")
svc._reset(); clear()

# 80. 组合态双击同样不开录（首击可被吃、但动作分支拦在 voice or not comp）
clear()
p.reqs.clear()
type_str("nihao")
dbl_tap()
check("v comp dbl no start", svc.voice, None)
check("v comp dbl intact", svc.comp, "nihao")
svc._reset(); clear()

# 81. 连击打断（tap-其他键-tap 不成对）：首击 → 字母 → 单击，只算零散点按
clear()
p.reqs.clear()
press(VK_CONTROL)        # 首击记账
type_str("b")          # 字母打断连击对（_ctrl_tap_at 清零）
press(VK_CONTROL)        # 单击（comp 态放行、不成对）
check("v no start across keys", svc.voice, None)
check("v no start2",
      sum(1 for r in p.reqs if r.get("op") == "voice_start"), 0)

# 82. 双击窗超时（>500ms 两击不开录）
import time as _t
clear()
p.reqs.clear()
press(VK_CONTROL)
_t.sleep(0.6)
press(VK_CONTROL)
check("v window timeout", svc.voice, None)
check("v timeout no start", sum(1 for r in p.reqs if r.get("op") == "voice_start"), 0)

# 83. conf「语音双击毫秒=0」禁用触发
_memo = m.VOICE_DBL_MS
m.VOICE_DBL_MS = 0
dbl_tap()
check("v dbl ms 0 off", svc.voice, None)
m.VOICE_DBL_MS = _memo

# 84. 识别整理中（processing）键行为（2026-12-21 定案改，审查 #1）：单击
# Ctrl 不再取消、普通键放行——静音自动停把 processing 变成说话间隙常态，
# 吞键=下句输入整段消失；Esc 仍取消
clear()
p.reqs.clear()
dbl_tap()              # 开录
press(VK_CONTROL)        # 停录 → processing
check("v stop to processing", svc.voice, "processing")
press(VK_CONTROL)        # 单击 → 放行不取消
check("v processing tap no cancel", svc.voice, "processing")
check("v processing no cancel op",
      sum(1 for r in p.reqs if r.get("op") == "voice_cancel"), 0)
# 普通键放行：processing 期打字直达应用（不再吞键）
check("v processing key passes",
      svc.filterKeyDown(KE(0x58, "x")), False)
# Esc 仍取消
svc.filterKeyDown(KE(VK_ESCAPE, ""))
svc.onKeyDown(KE(VK_ESCAPE, ""))
check("v processing esc cancels", svc.voice, None)
check("v processing cancel op",
      sum(1 for r in p.reqs if r.get("op") == "voice_cancel"), 1)

# 84b. 语音多行提交=0：整理输出的换行压平成空格再交编辑窗（win 此前不消费
# 该开关——审查 #2）；缺省（开关开）保留换行原样由 78 覆盖
clear()
fake_ed.opened.clear()
p6 = FakePipe([], router=voice_router(
    [{"ok": True, "state": "recording"},
     {"ok": True, "state": "ready", "text": "1. 甲\n2. 乙",
      "llm_used": True, "multiline_commit": False}]))
svc.pipe = p6
dbl_tap()
fake_cap.cbs[4]()      # recording 轮询
fake_cap.cbs[4]()      # ready 轮询（压平后弹编辑窗）
check("v multiline flatten", [t for t, _, _ in fake_ed.opened], ["1. 甲 2. 乙"])
fake_ed.cancel()       # 收窗（编辑窗在屏会互斥掉下一块的语音触发）

# 84c. processing 中收到 idle = ready 回包在管道层丢失/server 重启（审查 #5）：
# 按错误明示，不再静默收窗=无声丢字
clear()
p7 = FakePipe([], router=voice_router(
    [{"ok": True, "state": "recording"},
     {"ok": True, "state": "processing"},
     {"ok": True, "state": "idle"}]))
svc.pipe = p7
fake_cap.cap_calls.clear()
dbl_tap()
fake_cap.cbs[4]()      # recording 轮询
fake_cap.cbs[4]()      # processing 轮询
fake_cap.cbs[4]()      # idle 轮询 → 识别结果丢失
check("v idle in processing errors", svc.voice, None)
check("v idle loss toast", fake_cap.cap_calls[-1],
      ("err", "识别结果丢失（请重说）"))

# 85. poll error 态 → ✗ 提示 + 会话清（独立管道防脚本串扰）
clear()
p4 = FakePipe([], router=voice_router(
    [{"ok": True, "state": "recording"},
     {"ok": True, "state": "error", "error": "麦克风"}]))
svc.pipe = p4
dbl_tap()
check("v err start", svc.voice, "recording")
fake_cap.cbs[4]()      # recording 轮询
fake_cap.cbs[4]()      # error 轮询
check("v poll error clears", svc.voice, None)
check("v err shown", fake_cap.cap_calls[-1], ("err", "麦克风"))

# 86. 切窗不再丢字（2026-12-21 定案）：识别期间前台变化 → 编辑窗照常弹出
#（旧「前台守卫：窗口已切换，放弃上屏」已退役——260 字事故根因）；落点由
# 主人在编辑窗页脚看到目标窗标题后确认，测试面只证：不注入、无 ✗
clear()
_inject.clear()
fake_ed.opened.clear()
FG[0] = 0xAAAA
p5 = FakePipe([], router=voice_router(
    [{"ok": True, "state": "recording"},
     {"ok": True, "state": "ready", "text": "你好"}]))
svc.pipe = p5
dbl_tap()
FG[0] = 0xBBBB         # 识别期间用户切窗
fake_cap.cbs[4]()      # recording 轮询
fake_cap.cbs[4]()      # ready 轮询（弹编辑窗，不注入）
check("v switch editor opens", [t for t, _, _ in fake_ed.opened], ["你好"])
check("v switch no inject", _inject, [])
check("v switch no commit", [r for r in p5.reqs if r.get("op") == "commit"], [])
check("v switch no error", fake_cap.cap_calls[-1][0] == "err", False)
fake_ed.cancel()       # Esc 收窗：不注入不 commit
check("v switch cancel clean",
      (len(_inject), [r for r in p5.reqs if r.get("op") == "commit"]),
      (0, []))
FG[0] = 0x1234
svc.pipe = p

# 87. 语音会话吞普通键（recording 中字母不进组合、不发 query）
clear()
dbl_tap()
type_str("ab")
check("v swallow keys", svc.comp, "")
check("v swallow no query", any(r.get("op") == "query" for r in p.reqs[-3:]), False)
press(VK_ESCAPE)
check("v cleanup", svc.voice, None)

# 88. 首击放行 keyup 不卡键（对齐 Linux ecf19dc）：仅第二击/会话中单击吞 keyup
clear()
p.reqs.clear()
ke_c = KE(VK_CONTROL)
svc.filterKeyDown(ke_c)
ku1_a = svc.filterKeyUp(ke_c)   # TestKeyUp：首击记账并放行
ku1_b = svc.filterKeyUp(ke_c)   # 复测幂等：不误当第二击
check("v tap1 keyup pass", (ku1_a, ku1_b, svc.voice), (False, False, None))
svc.filterKeyDown(ke_c)
ku2_a = svc.filterKeyUp(ke_c)   # 第二击：命中窗、吞 keyup
ku2_b = svc.filterKeyUp(ke_c)   # 复测仍 True
if ku2_b:
    svc.onKeyUp(ke_c)
check("v tap2 keyup eaten+start", (ku2_a, ku2_b, svc.voice), (True, True, "recording"))
svc.filterKeyDown(ke_c)
ku3 = svc.filterKeyUp(ke_c)     # 录音中单击：吞 keyup 停录
if ku3:
    svc.onKeyUp(ke_c)
check("v stop keyup eaten", (ku3, svc.voice), (True, "processing"))
press(VK_ESCAPE)

# 89. 夹非组合键（Shift / 空格）打断连击：不依赖 comp 态也必须清 _ctrl_tap_at
clear()
p.reqs.clear()
press(VK_CONTROL)
press(m.VK_SHIFT)               # Shift 放行且不进 comp，必须打断连击
press(VK_CONTROL)
check("v shift breaks dbltap", svc.voice, None)
clear()
press(VK_CONTROL)
press(VK_SPACE, " ")            # 空闲空格不进 comp，同样必须打断连击
press(VK_CONTROL)
check("v space breaks dbltap", svc.voice, None)

# 90. 失焦 onDeactivate 清 Ctrl 连击态：切窗不跨窗凑双击
clear()
press(VK_CONTROL)
svc.onDeactivate()
press(VK_CONTROL)
check("v deactivate clears tap", svc.voice, None)

# 91. _server_env() 合同：默认注入静音自动停 2000ms 且尊重已有 env 覆盖
_orig_sil = os.environ.pop("LINGXI_VOICE_SILENCE_STOP_MS", None)
try:
    check("server_env default silence",
          m._server_env().get("LINGXI_VOICE_SILENCE_STOP_MS"), "2000")
    os.environ["LINGXI_VOICE_SILENCE_STOP_MS"] = "3500"
    check("server_env respects override",
          m._server_env().get("LINGXI_VOICE_SILENCE_STOP_MS"), "3500")
finally:
    if _orig_sil is None:
        os.environ.pop("LINGXI_VOICE_SILENCE_STOP_MS", None)
    else:
        os.environ["LINGXI_VOICE_SILENCE_STOP_MS"] = _orig_sil

# 91b. 本地 ASR 总开关（2026-12-22 拍板：默认关、备而不用——voice.json
# local_asr 缺=关；关时 _whisper_asr_url=None、_server_env 不注入
# LINGXI_VOICE_ASR_SERVER_URL；开时 exe+模型齐备才给 URL；env 显式设置
# 视为手动开启且 _server_env 尊重用户值不覆盖）
_orig_vd = m.VOICE_DIR
_orig_wexe = m.WHISPER_EXE
_orig_asr_env = os.environ.pop("LINGXI_VOICE_ASR_SERVER_URL", None)
try:
    m.VOICE_DIR = tempfile.mkdtemp(prefix="lingxi-asr-t")
    m.WHISPER_EXE = os.path.join(m.VOICE_DIR, "no-such-whisper.exe")
    check("asr off default (no voice.json)", m._local_asr_enabled(), False)
    check("asr off url none", m._whisper_asr_url(), None)
    check("asr off no env inject",
          m._server_env().get("LINGXI_VOICE_ASR_SERVER_URL"), None)
    _vj = os.path.join(m.VOICE_DIR, "voice.json")
    with open(_vj, "w", encoding="utf-8") as f:
        f.write('{"model": "x.bin"}')            # 只有 model 无开关 → 关
    check("asr off model-only json", m._local_asr_enabled(), False)
    with open(_vj, "w", encoding="utf-8") as f:
        f.write('{"model": "x.bin", "local_asr": true}')
    check("asr on via json", m._local_asr_enabled(), True)
    check("asr on url none when exe missing", m._whisper_asr_url(), None)
    m.WHISPER_EXE = os.path.join(m.VOICE_DIR, "fake-whisper.exe")
    open(m.WHISPER_EXE, "wb").close()            # exe + 模型齐备 → 给 URL
    _fm = os.path.join(m.VOICE_DIR, "fake-model.bin")
    open(_fm, "wb").close()
    with open(_vj, "w", encoding="utf-8") as f:
        f.write('{"model": "%s", "local_asr": true}'
                % _fm.replace("\\", "\\\\"))
    check("asr on url given", m._whisper_asr_url(),
          "http://127.0.0.1:%d" % m.WHISPER_PORT)
    check("asr on env inject", m._server_env().get("LINGXI_VOICE_ASR_SERVER_URL"),
          "http://127.0.0.1:%d" % m.WHISPER_PORT)
    os.environ["LINGXI_VOICE_ASR_SERVER_URL"] = "http://127.0.0.1:9999"
    check("asr on via env", m._local_asr_enabled(), True)
    check("asr env user value kept", m._server_env().get("LINGXI_VOICE_ASR_SERVER_URL"),
          "http://127.0.0.1:9999")
    os.environ.pop("LINGXI_VOICE_ASR_SERVER_URL", None)
    m.VOICE_DIR = os.path.join(m.VOICE_DIR, "gone")   # voice.json 读不到
    check("asr off broken json dir", m._local_asr_enabled(), False)
finally:
    m.VOICE_DIR = _orig_vd
    m.WHISPER_EXE = _orig_wexe
    if _orig_asr_env is None:
        os.environ.pop("LINGXI_VOICE_ASR_SERVER_URL", None)
    else:
        os.environ["LINGXI_VOICE_ASR_SERVER_URL"] = _orig_asr_env

# 92. Ctrl+Shift 和弦不是 Shift 轻点：不切中英（2026-12-09 复核 P1 回归——
# 旧代码 fD 的 Shift 分支无条件清 _shift_used，Ctrl 按住时的 Shift 抬起
# 被判轻点，Ctrl+Shift 切换输入法的和弦误触发中英切换）
clear()
svc.english = False
svc.filterKeyDown(KE(VK_CONTROL))            # Ctrl 按下（双击语音记账）
svc.filterKeyDown(KE(VK_SHIFT, ctrl=True))   # Ctrl 按住期间的 Shift
svc.filterKeyUp(KE(VK_CONTROL, ctrl=True))   # Ctrl 先抬（期间有键=非点按）
svc.filterKeyUp(KE(VK_SHIFT, ctrl=True))     # Shift 抬起
check("ctrl+shift not a tap", svc.english, False)
# 对照：Ctrl 抬起后单独轻点 Shift 仍切英文（原语义不受影响），再点切回
svc.filterKeyDown(KE(VK_SHIFT))
svc.filterKeyUp(KE(VK_SHIFT))
check("shift tap after ctrl still toggles", svc.english, True)
svc.filterKeyDown(KE(VK_SHIFT))
svc.filterKeyUp(KE(VK_SHIFT))
check("shift tap back", svc.english, False)
clear()

# 93. _voice_end 即收浮窗：静音自动停/超时后 poll 见 idle（会话被吞）时
# 浮窗必须收起，不得永远停在「录音中…」（2026-12-09 复核 P1 回归）
clear()
fake_win.shows.clear()
install_ai_stubs([{"ok": True, "state": "idle"}])
svc.voice = "recording"
svc._voice_poll()
check("voice idle teardown hides", (svc.voice, fake_win.hides >= 1), (None, True))
svc.voice = None

# 94. #31 tid 拆分：A22 筛选轮询（tid=2）与语音（tid=4）互不顶掉——
#     联想窗 A22 pending 在途时开录，语音挂 tid=4 不覆写筛选回调；
#     语音收尾只 cancel 4，A22 续查照活（修前同 tid 覆写回调+收尾
#     cancel 2 会把在途筛选杀掉，筛选永卡 pending）
clear()
p = FakePipe([], router=op_router({"assoc_next": [
    {"ok": True, "items": ASSOC3, "filter": "pending"}]}))
svc.pipe = p
type_str("nihao")
press(VK_SPACE)
check("t31 a22 armed", fake_win.armed[-1], (2, 350))
a22_cb = fake_win.cbs.get(2)
check("t31 a22 cb present", a22_cb is not None, True)
pv = FakePipe([], router=voice_router(
    [{"ok": True, "state": "recording"},
     {"ok": True, "state": "idle"}]))
svc.pipe = pv
dbl_tap()
# 2026-12-20 语音状态走胶囊（tid=4 定时器随胶囊挂，300ms 动效节拍不变）；
# 本用例仍证 tid=2（候选窗 A22）与 tid=4（胶囊语音）互不顶掉
check("t31 voice arms tid4", fake_cap.armed[-1], (4, 300))
check("t31 a22 cb intact after arm", fake_win.cbs.get(2) is a22_cb, True)
fake_cap.cbs[4]()      # recording 轮询（重挂）
check("t31 a22 cb intact after poll", fake_win.cbs.get(2) is a22_cb, True)
fake_cap.cbs[4]()      # idle → 会话收尾（cancel 4 + 收窗）
check("t31 voice ended", svc.voice, None)
check("t31 cancel hits 4 only", fake_cap.polls_cancelled[-1], 4)
check("t31 a22 cb alive at end", fake_win.cbs.get(2) is a22_cb, True)
svc.pipe = p

# 95. 编辑窗缺席（初始化失败哨兵 get()=None）→ 直注入降级（宁可注入不丢字）
clear()
_inject.clear()
fake_ed.opened.clear()
m._VoiceEditor.get = lambda: None
p6 = FakePipe([], router=voice_router(
    [{"ok": True, "state": "recording"},
     {"ok": True, "state": "ready", "text": "降级直注"}]))
svc.pipe = p6
dbl_tap()
fake_cap.cbs[4]()
fake_cap.cbs[4]()
check("v fallback injects", _inject, ["降级直注"])
check("v fallback commit",
      [r for r in p6.reqs if r.get("op") == "commit"],
      [{"op": "commit", "text": "降级直注"}])

# 96. conf「语音编辑窗=0」→ 直注入（2026-12-24 起也是产品缺省行为，98b 专测）
clear()
_inject.clear()
fake_ed.opened.clear()
m._load_voice_editor = lambda path=None: False
m._VoiceEditor.get = lambda: fake_ed
p7 = FakePipe([], router=voice_router(
    [{"ok": True, "state": "recording"},
     {"ok": True, "state": "ready", "text": "关开关直注"}]))
svc.pipe = p7
dbl_tap()
fake_cap.cbs[4]()
fake_cap.cbs[4]()
check("v conf off no editor", fake_ed.opened, [])
check("v conf off injects", _inject, ["关开关直注"])
m._load_voice_editor = lambda path=None: True

# 97. 编辑窗在屏时双击触发被忽略（互斥：单例窗只有一份文本区，防新会话
#     ready 重开覆盖未确认草稿）
clear()
p.reqs.clear()
fake_ed.opened.clear()
fake_ed.visible = True
dbl_tap()
check("v mutex no start",
      sum(1 for r in p.reqs if r.get("op") == "voice_start"), 0)
check("v mutex toast", fake_cap.cap_calls[-1],
      ("err", "先收编辑窗（Enter 上屏 / Esc 取消）"))
fake_ed.visible = False

# 98. 注入失败 → ✗ 提示 + 编辑窗原地重开（文本保留可改后重试，无静默丢弃）
clear()
_inject.clear()
fake_ed.opened.clear()
p8 = FakePipe([], router=voice_router(
    [{"ok": True, "state": "recording"},
     {"ok": True, "state": "ready", "text": "重试文本"}]))
svc.pipe = p8
_memo_send = m._send_text
m._send_text = lambda t: (_inject.append(t), False)[1]
dbl_tap()
fake_cap.cbs[4]()
fake_cap.cbs[4]()
check("v fail editor opens", [t for t, _, _ in fake_ed.opened], ["重试文本"])
fake_ed.confirm("重试文本")   # 注入失败路径（_send_text 桩返 False）
check("v fail reopen", [t for t, _, _ in fake_ed.opened],
      ["重试文本", "重试文本"])
check("v fail err toast", fake_cap.cap_calls[-1],
      ("err", "上屏失败：目标窗口可能拒绝输入"))
m._send_text = _memo_send
fake_ed.cancel()              # 清场：Esc 收窗
check("v fail cancel no commit",
      [r for r in p8.reqs if r.get("op") == "commit"], [])
svc.pipe = p
m._load_voice_editor = _memo_loader

# 98b. 缺省直投（2026-12-24 主人拍板：编辑窗确认制转可选、缺省关）：
#      ready 直接注入+commit+ctx，不开编辑窗
clear()
_inject.clear()
fake_ed.opened.clear()
m._load_voice_editor = lambda path=None: False
p9 = FakePipe([], router=voice_router(
    [{"ok": True, "state": "recording"},
     {"ok": True, "state": "ready", "text": "缺省直投"}]))
svc.pipe = p9
_ctx_memo = svc.ctx
dbl_tap()
fake_cap.cbs[4]()      # recording 轮询
fake_cap.cbs[4]()      # ready 轮询（直投）
check("v default direct no editor", fake_ed.opened, [])
check("v default direct injects", _inject, ["缺省直投"])
check("v default direct commit",
      [r for r in p9.reqs if r.get("op") == "commit"],
      [{"op": "commit", "text": "缺省直投"}])
check("v default direct ctx", len(svc.ctx) > len(_ctx_memo), True)

# 98c. 缺省直投 + 注入失败 → ✗ 提示 + 编辑窗兜底带原文（无静默丢弃路径
#      随直投模式保留；窗也建不起来才纯 ✗）
clear()
_inject.clear()
fake_ed.opened.clear()
p9.reqs.clear()        # 98b 的 commit 断言已验过，清账再跑失败路径
_memo_send = m._send_text
m._send_text = lambda t: (_inject.append(t), False)[1]
dbl_tap()
fake_cap.cbs[4]()      # 轮询（脚本驻留 ready=首次轮询即交付 → 直投失败路径）
check("v direct fail no commit",
      [r for r in p9.reqs if r.get("op") == "commit"], [])
check("v direct fail editor fallback",
      [t for t, _, _ in fake_ed.opened], ["缺省直投"])
check("v direct fail toast", fake_cap.cap_calls[-1],
      ("err", "文本注入失败（前台窗口可能拒绝输入）"))
m._send_text = _memo_send
fake_ed.cancel()       # 清场收窗

# 98d. 编辑窗在屏 + 开关已切直投 → 双击仍互斥（peek 只读探测与开关值
#      解耦——防在屏草稿被新会话覆盖；peek 不建窗）
clear()
p.reqs.clear()
fake_ed.opened.clear()
_memo_peek = m._VoiceEditor.peek
m._VoiceEditor.peek = lambda: fake_ed.visible
fake_ed.visible = True
dbl_tap()
check("v mutex off-switch no start",
      sum(1 for r in p.reqs if r.get("op") == "voice_start"), 0)
fake_ed.visible = False
m._VoiceEditor.peek = _memo_peek   # 恢复真 classmethod（del 会连真的一并删掉）
m._load_voice_editor = lambda path=None: True
svc.pipe = p

# 98e. _load_voice_editor 合同（2026-12-24）：缺省关；1/true/on/开（中文键与
#      voice_editor 别名）=开；0/false/off/关=关；未知值落缺省；注释行/
#      未知键不生效；后行覆盖前行
m._load_voice_editor = _memo_loader   # 撤桩：合同用例必须打真函数
_vd = tempfile.mkdtemp(prefix="lingxi-ve-t")
_vp = os.path.join(_vd, "input.conf")
check("v loader missing file", m._load_voice_editor(_vp), False)
for _body, _want in (
    ("", False),
    ("# 语音编辑窗 = 1\n", False),
    ("方案 = 全拼\n语音编辑窗 = 1\n", True),
    ("方案 = 全拼\nvoice_editor = on\n", True),
    ("语音编辑窗 = true\n", True),
    ("语音编辑窗 = 开\n", True),
    ("语音编辑窗 = 0\n", False),
    ("voice_editor = off\n", False),
    ("语音编辑窗 = 关\n", False),
    ("语音编辑窗 = 也许\n", False),
    ("语音编辑窗 = 1\n语音编辑窗 = 0\n", False),
):
    with open(_vp, "w", encoding="utf-8") as f:
        f.write(_body)
    check("v loader case", m._load_voice_editor(_vp), _want)
shutil.rmtree(_vd, ignore_errors=True)

# ---- ROADMAP #32/#33 收尾轮（2026-12-22）键驱回归 --------------------------
# 99. #32 迟到 poll：transact 让出 GIL 期间 key 线程终结（Esc）——修前迟到
#     回包以录音态重开胶囊并续挂轮询（残留「正在听…」无人收，点胶囊才消）；
#     修后 poll 中段 voice 复查拦住（真窗侧还有终结代裁决兜 PostMessage 乱序）
class HookPipe(FakePipe):
    """transact 返回后触发钩子：模拟对端线程在 GIL 让出窗口内抢先执行。"""

    def __init__(self, replies, hook=None):
        super().__init__(replies)
        self.hook = hook

    def transact(self, req):
        r = super().transact(req)
        if self.hook:
            self.hook(req)
        return r


clear()
p99 = HookPipe([], hook=lambda req: svc._voice_end()
               if req.get("op") == "voice_poll" else None)
svc.pipe = p99
svc.voice = "recording"
_n0 = (len(fake_cap.cap_calls), len(fake_cap.armed))
svc._voice_poll()
check("t32 late poll no reopen",
      (svc.voice, len(fake_cap.cap_calls), len(fake_cap.armed)),
      (None, _n0[0], _n0[1]))
check("t32 late poll teardown", fake_cap.ends >= 1, True)

# 100. #32 show 与 arm 之间终结（审查插桩点）：poll 尾段先展示后挂轮询，
#      key 线程收尾插在两步之间——续挂落在终结之后，timer 下一拍按
#      voice=None 空转；展示本身在真窗被终结代裁决丢弃（101 单元）
clear()
svc.voice = "recording"
_memo_rec = fake_cap.show_recording


def _rec_then_end(em, mm, lvl):
    _memo_rec(em, mm, lvl)
    svc._voice_end()   # 模拟 key 线程抢在 show_recording 与 arm_poll 之间收尾


fake_cap.show_recording = _rec_then_end
p100 = FakePipe([], router=voice_router([{"ok": True, "state": "recording"}]))
svc.pipe = p100
svc._voice_poll()
check("t32 end between show+arm", (svc.voice, fake_cap.ends >= 1), (None, True))
_n1 = (len(fake_cap.cap_calls), len(fake_cap.armed))
fake_cap.cbs[4]()      # 续挂 timer 到点：voice=None → 静默 return（单发死）
check("t32 rearm spins silent",
      (len(fake_cap.cap_calls), len(fake_cap.armed)), (_n1[0], _n1[1]))
fake_cap.show_recording = _memo_rec

# 101. #32 终结代裁决单元（真窗 _wndproc 的 UI 线程逻辑抽纯函数）：快照代
#      < 终结代 = 迟到的会话态展示，丢弃；终态卡（error）不裁决——终结
#      不压制错误提示
cap_real = m._VoiceCapsule.__new__(m._VoiceCapsule)  # 不建窗，只测纯逻辑
cap_real._epoch = 3
check("t32 stale old-ep dropped", cap_real._show_stale(2, False), True)
check("t32 fresh ep kept", cap_real._show_stale(3, False), False)
check("t32 final never stale", cap_real._show_stale(2, True), False)

# 102. #32 错误卡自收 tid=6 与轮询 tid=4 分家：poll 收尾（idle → end_session
#      → _voice_error 重挂自收）不再连带杀自收定时器（修前同 tid=4 被收尾
#      cancel，错误提示一闪即没）
clear()
svc.voice = "processing"
svc._arm_voice_hide()          # 模拟 key 线程 _voice_error 已挂 tid=6 自收
check("t32 selfhide tid6", fake_cap.armed[-1], (6, 2000))
p102 = FakePipe([], router=voice_router([{"ok": True, "state": "idle"}]))
svc.pipe = p102
svc._voice_poll()              # processing 见 idle → 收尾 + 错误提示重挂
check("t32 teardown kills 4 only",
      (fake_cap.cbs.get(6) is not None, fake_cap.polls_cancelled[-1]),
      (True, 4))
check("t32 tid6 alive", fake_cap.cbs.get(6) is not None, True)

# 103. 错误卡 2s 窗口内开新会话：开录先摘 tid=6（修后新引入面回归——
#      否则自收到点把刚开的录音胶囊藏掉）
clear()
svc._arm_voice_hide()
svc._arm_voice_poll()
check("t32 new session drops 6", fake_cap.polls_cancelled[-1], 6)
check("t32 new session arms 4", fake_cap.armed[-1], (4, 300))
check("t32 tid6 cb gone", fake_cap.cbs.get(6), None)

# 104. #33 管道读侧超时：隔离命名管道假服务（名字带 pid，绝不碰生产
#      \\.\pipe\lingxi；客户端 _spawn_server 桩掉绝不 spawn 生产 server）——
#      服务端读请求后不回包（挂死模拟）→ transact 按 _READ_TIMEOUT 返回
#      None 且 fd 关闭；换新实例回包 → 既有 close 重连语义恢复服务
import ctypes as _ct

_tk = _ct.WinDLL("kernel32", use_last_error=True)
_tk.CreateNamedPipeW.restype = _ct.c_void_p
_tk.CreateNamedPipeW.argtypes = [_ct.c_wchar_p, _ct.c_uint32, _ct.c_uint32,
                                 _ct.c_uint32, _ct.c_uint32, _ct.c_uint32,
                                 _ct.c_uint32, _ct.c_void_p]
_tk.ConnectNamedPipe.restype = _ct.c_int
_tk.ConnectNamedPipe.argtypes = [_ct.c_void_p, _ct.c_void_p]
_tk.ReadFile.restype = _ct.c_int
_tk.ReadFile.argtypes = [_ct.c_void_p, _ct.c_void_p, _ct.c_uint32,
                         _ct.POINTER(_ct.c_uint32), _ct.c_void_p]
_tk.WriteFile.restype = _ct.c_int
_tk.WriteFile.argtypes = [_ct.c_void_p, _ct.c_char_p, _ct.c_uint32,
                          _ct.POINTER(_ct.c_uint32), _ct.c_void_p]
_tk.DisconnectNamedPipe.restype = _ct.c_int
_tk.DisconnectNamedPipe.argtypes = [_ct.c_void_p]
_tk.CloseHandle.restype = _ct.c_int
_tk.CloseHandle.argtypes = [_ct.c_void_p]



class _TestSrvM:
    """多连接假服务（#33 补洞用例面）：accept 循环每连接一线程，按 op 出队
    应答——script[op] 队列耗尽后 ping 恒回 ok、其余静默；出队值为 None=
    该次静默不回包（挂死模拟）。kill() 置停机位并连一次自身管道唤醒
    accept 线程，由 accept 线程统一收句柄（修前主线程 DisconnectNamedPipe
    打在正被 ConnectNamedPipe 等待的句柄上=调用方卡死，本机实测）。"""

    def __init__(self, name, script=None):
        self.name = name
        self.script = dict(script or {})
        self.reqs = []        # 收到的 op 序列（含探测 ping）
        self.handles = []
        self._busy = set()    # _serve 线程在用的句柄（阻塞 ReadFile，不关）
        self.dead = False
        threading.Thread(target=self._accept_loop, daemon=True).start()

    def _open(self):
        h = _tk.CreateNamedPipeW(self.name, 0x3, 0x4 | 0x2, 255,
                                 65536, 65536, 0, None)
        assert h not in (None, 0, 0xFFFFFFFF, 0xFFFFFFFFFFFFFFFF), \
            "CreateNamedPipe fail err=%d" % _ct.get_last_error()
        self.handles.append(h)
        return h

    def _accept_loop(self):
        while not self.dead:
            h = self._open()
            ok = _tk.ConnectNamedPipe(h, None)
            if not ok and _ct.get_last_error() != 535:
                if self.dead:
                    break
                continue
            if self.dead:   # kill 的唤醒连接：立即收摊
                break
            threading.Thread(target=self._serve, args=(h,), daemon=True).start()
        self._close_all()

    def _serve(self, h):
        self._busy.add(h)
        try:
            buf = _ct.create_string_buffer(65536)
            n = _ct.c_uint32(0)
            while not self.dead:
                ok = _tk.ReadFile(h, buf, 65536, _ct.byref(n), None)
                err = _ct.get_last_error()
                if not ok and err != 234:  # ERROR_MORE_DATA
                    return
                try:
                    op = json.loads(buf.raw[:n.value].decode("utf-8")).get("op")
                except ValueError:
                    return
                self.reqs.append(op)
                reply = None
                q = self.script.get(op)
                if q:
                    r = q.pop(0)
                    if r is not None:
                        reply = (r if isinstance(r, bytes) else
                                 json.dumps(r, ensure_ascii=False).encode("utf-8"))
                elif op == "ping":
                    reply = b'{"ok":true}'   # 队列耗尽后探测 ping 恒通
                # reply None = 静默不回包（挂死模拟）
                if reply is not None:
                    data = reply if reply.endswith(b"\n") else reply + b"\n"
                    m2 = _ct.c_uint32(0)
                    _tk.WriteFile(h, data, len(data), _ct.byref(m2), None)
        finally:
            self._busy.discard(h)

    def _close_all(self):
        for h in list(self.handles):
            if h in self._busy:
                continue   # _serve 阻塞在 ReadFile：随 daemon 线程收，别碰
            _tk.DisconnectNamedPipe(h)
            _tk.CloseHandle(h)
        self.handles = []

    def kill(self):
        # 连一次自身管道唤醒阻塞中的 ConnectNamedPipe（同步等待无法被
        # CloseHandle/DisconnectNamedPipe 安全打断），accept 线程自己收摊
        self.dead = True
        k = _ct.windll.kernel32
        h = k.CreateFileW(self.name, 0xC0000000, 0, None, 3, 0, None)
        if h not in (-1, 0xFFFFFFFFFFFFFFFF, None):
            k.CloseHandle(h)
        # 等句柄收干净（管道名消失，probe 才会判 gone）
        _dl = time.monotonic() + 2
        while self.handles and time.monotonic() < _dl:
            time.sleep(0.01)


class _TestPipe(m.LingxiPipe):
    """隔离管道客户端：绝不 spawn 生产 server、绝不连 \\.\pipe\lingxi。"""

    def __init__(self):
        m.LingxiPipe.__init__(self)
        self.pipe_name = _SRV_NAME

    def _spawn_server(self):
        pass


_SRV_NAME = "\\\\.\\pipe\\lingxi-test-logic-%d" % os.getpid()
_memo_timeout = m.LingxiPipe._READ_TIMEOUT
m.LingxiPipe._READ_TIMEOUT = 0.4
m._Breaker.reset()
# 熔断语义（补洞轮）：超窗即 trip，重连恢复=后台探测放行后走 _connect——
# 剧本：业务首拍静默（挂死）→ 超窗 trip → 探测 ping（script 无 ping 键恒
# 回 ok）alive 释放 → query 剧本换成回包 → 重连成功
srv = _TestSrvM(_SRV_NAME, script={"query": [None]})
tp = _TestPipe()
_t0 = time.monotonic()
_r = tp.transact({"op": "query"})
check("t33 timeout returns none", _r, None)
check("t33 timeout waits floor", time.monotonic() - _t0 >= 0.4, True)
check("t33 timeout closes fd", tp.fd, None)
check("t33 srv got request", "query" in srv.reqs, True)
check("t33 trips breaker", m._Breaker.is_open(), True)
srv.script["query"] = [{"ok": True, "echo": 7}]
_r2 = None
_dl = time.monotonic() + 8
while time.monotonic() < _dl:
    _r2 = tp.transact({"op": "query"})
    if _r2 and _r2.get("ok"):
        break
    time.sleep(0.2)
check("t33 reconnect serves", (_r2 or {}).get("echo"), 7)
check("t33 fd reconnected", tp.fd is not None, True)
srv.kill()
tp.close()
m.LingxiPipe._READ_TIMEOUT = _memo_timeout
m._Breaker.reset()

# ---- #33 补洞轮（2026-12-22 晚）：重连探测有界化 + 进程级熔断 --------------
# 上一轮只护了业务读：_server_alive 的 fd.readline() 仍无界（读超时释放后
# 的重连必经），且半挂死时每键重连再等满超时=每键冻 ~10s。修=_probe_server
# 三态（alive/gone/hung，ping 读 1s 有界）+ _Breaker（超窗全实例立即降级，
# 后台每 2s 探测，alive/gone 都放行——gone 必须放行否则 server 被杀后熔断
# 永开、_connect 走不到、server 永不重拉）。本组用例跑真实 _spawn_server
# 路径（上一轮漏测点）：m.SERVER_EXE 指向不存在路径=spawn 必 skip，绝不
# Popen 生产 server；管道名带 pid 绝不碰生产 \\.\pipe\lingxi。
_memo_SRV_EXE = m.SERVER_EXE
_SRV_DEAD_EXE = _SRV_NAME + "-no-such-server.exe"

try:
    m.SERVER_EXE = _SRV_DEAD_EXE

    # 105. _server_alive 读侧有界：挂死假服务（ping 静默）→ ~1s 返回 False。
    #      修前 fd.readline() 永挂——放线程跑，join 超时即 FAIL（修前挂死
    #      会让测试跟着挂）
    clear()
    srv105 = _TestSrvM(_SRV_NAME + "A", script={"ping": [None]})
    alive = []
    th105 = threading.Thread(target=lambda: alive.append(
        m._server_alive(_SRV_NAME + "A")), daemon=True)
    th105.start()
    th105.join(timeout=5)
    check("t105 probe bounded", (th105.is_alive(), alive), (False, [False]))
    srv105.kill()

    # 106. 重连路径不挂死（上一轮漏测的真实路径）：首个请求读超时返回 None
    #      并触发熔断；第二个请求立即失败（不再重连再等满超时）
    m._Breaker.reset()
    srvR = _TestSrvM(_SRV_NAME + "R", script={"query": [None]})
    tpR = m.LingxiPipe()
    tpR.pipe_name = _SRV_NAME + "R"
    _t0 = time.monotonic()
    _r1 = tpR.transact({"op": "query", "input": "a"})
    _e1 = time.monotonic() - _t0
    check("t106 first times out", (_r1, _e1 >= 0.4), (None, True))
    check("t106 breaker tripped", m._Breaker.is_open(), True)
    _t1 = time.monotonic()
    _r2 = tpR.transact({"op": "query", "input": "b"})
    check("t106 reconnect bounded",
          (_r2, time.monotonic() - _t1 < 3.0), (None, True))
    check("t106 only one biz req", srvR.reqs.count("query"), 1)

    # 107. 熔断进程级：另一条全新 LingxiPipe 同样立即失败（挂死是 server
    #      的属性，不是单条管道的）
    tpX = m.LingxiPipe()
    tpX.pipe_name = _SRV_NAME + "R"
    _t2 = time.monotonic()
    _r3 = tpX.transact({"op": "query"})
    check("t107 breaker process-wide",
          (_r3, time.monotonic() - _t2 < 0.2), (None, True))
    check("t107 no new req", srvR.reqs.count("query"), 1)

    # 108. 自动恢复：假服务回包恢复 → 后台探测 alive 关熔断 → transact 正常
    srvR.script["query"] = [{"ok": True, "candidates": [{"text": "恢复"}]}]
    _r4 = None
    _dl = time.monotonic() + 8
    while time.monotonic() < _dl:
        _r4 = tpR.transact({"op": "query", "input": "c"})
        if _r4 and _r4.get("ok"):
            break
        time.sleep(0.2)
    check("t108 auto recovery", (_r4 or {}).get("ok"), True)
    check("t108 breaker closed", m._Breaker.is_open(), False)
    srvR.kill()
    m._Breaker.reset()
finally:
    m.SERVER_EXE = _memo_SRV_EXE

# 109. server 死透（gone）也必须关熔断：否则熔断永开、_connect 走不到、
#      server 永不重拉。修后 kill 假服务 → 探测 gone → 放开 → 下一个
#      transact 走到 _spawn_server（exe 缺失 skip）→ WaitNamedPipe 快失败
try:
    m.SERVER_EXE = _SRV_DEAD_EXE
    m._Breaker.reset()
    srvG = _TestSrvM(_SRV_NAME + "G", script={"query": [None]})
    tpG = m.LingxiPipe()
    tpG.pipe_name = _SRV_NAME + "G"
    check("t109 trips", tpG.transact({"op": "query"}), None)
    check("t109 open", m._Breaker.is_open(), True)
    srvG.kill()
    _released = False
    _dl = time.monotonic() + 8
    while time.monotonic() < _dl and not _released:
        time.sleep(0.2)
        _released = not m._Breaker.is_open()
    check("t109 gone releases", _released, True)
    _t3 = time.monotonic()
    _r5 = tpG.transact({"op": "query"})
    check("t109 post-release fast fail",
          (_r5, time.monotonic() - _t3 < 2.0), (None, True))
    srvG.kill()
    m._Breaker.reset()
finally:
    m.SERVER_EXE = _memo_SRV_EXE

# 110. 降级可见：熔断期间打字出候选窗提示（原文直出是既有语义，补原因）；
#      语音开录报「服务无响应」不再误报「未启用」；录音中熔断超 10s 收
#      会话报错，不再假装「正在听…」轮到天荒地老
class _NullPipe:
    """熔断态呈现用桩：一切请求按失败返回 None（真管道熔断开时 transact
    即此行为；FakePipe 空脚本默认回 ok，测不到降级分支）。"""

    def transact(self, req):
        return None


clear()
m._Breaker.reset()
with m._Breaker._lock:   # 手工开熔断不起探测线程：用例时序完全可控
    m._Breaker._open_since = time.monotonic() - 11.0
_memo_svc_pipe = svc.pipe
svc.pipe = _NullPipe()
svc.comp = "a"
svc._query()
check("t110 toast reason", "无响应" in svc._toast, True)
svc.voice = None
svc._voice_start()
check("t110 voice start err", fake_cap.cap_calls[-1],
      ("err", "输入法服务无响应"))
check("t110 voice no session", svc.voice, None)
svc.voice = "recording"
svc._voice_poll()
check("t110 poll gives up", (svc.voice, fake_cap.cap_calls[-1]),
      (None, ("err", "输入法服务无响应")))
m._Breaker.reset()
svc.voice = None
svc.pipe = _memo_svc_pipe

print()
print("RESULT:", "ALL PASS" if not fails else "FAILED: %r" % fails)
sys.exit(1 if fails else 0)
