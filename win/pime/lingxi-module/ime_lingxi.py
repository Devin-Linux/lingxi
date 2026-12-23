# 灵犀拼音 PIME 引擎模块 v0.5（2026-11-28 ⇥ 续写撤除：AI 行带/Tab 接受/
#   轮询 enhance 半边/dictLimit/哨兵键/server-gen 代际全链清理——A14；
#   A9 重排轮询与 P0a 上文保留。历史：2026-11-26 整句撤除 A13）。
# 架构：TSF 前端（注册/组词串/焦点）由 PIME 承担；本模块做按键状态机 +
# lingxi-server 管道对话 + 自绘暗色候选窗。
# 管道协议与 Linux addon 逐字节同一套（行分隔 JSON，一问一答）：
#   -> {"op":"query","input":"nihao","limit":50,"context":"会话上文(可选)"}
#   <- {"ok":true,"candidates":[{"text":"你好","comment":null},...],
#       "rerank":"off|pending|ready"}
#   -> {"op":"commit","text":"你好","input":"nihao"}
#      （学习信号；source=voice 仅供语音类不落盘标记）
#
# 键位对齐 docs/ARCHITECTURE.md §7.2：
#   a-z 组词（组合内光标插入）；←→/Home/End 组合内移动光标（零 IPC）；
#   Backspace 删光标前字符，Delete 删光标后字符；1-9 选当前页第 1-9，
#   0 选第 10；Space 上屏当前页首选；PgUp/PgDn/↑↓/-/= 翻页（单页吞掉）；
#   满 10 条的非末页在词库行下插 "▸ 下一页（N/M）"（Linux P3-A2 同款，
#   鼠标可点、无数字键；页码由翻页行承载，拼音行不再带 1/5）；
#   Shift 点按切中英（组合态先按默认候选上屏再切）；Esc 清组合（空放行）；
#   Enter 原样上屏拼音；标点=组合先上屏再落全角标点（数字后半角句点，
#   fcitx5 标点同款规则，"3.14" 小数点不落全角）；Ctrl/Alt/Super 组合放行。
# A18 候选窗删词/置顶（2026-12-06，Linux 同款）：组合态 Shift+数字=删学习
#   条目（词库词只读→拼音行提示）、Ctrl+数字=置顶（learned 热生效+
#   overrides 持久）；动作后重查刷新（删词回退排序/置顶上首位）。
# A19 句尾联想（2026-12-06，Linux 同款搜狗模式）：组合上屏后候选窗出下一词
#   （input.conf「句尾联想」，query 回包 assoc_tail 缓存热生效）——数字 1-9
#   选词（超界=放弃收窗）、分号/空格选首位并链式（真打词间空格先 Esc 收窗）、
#   Shift+1..3 删个人联想对（词库搭配只读→提示）、Esc/字母/标点/回车清窗落
#   正常分支、Ctrl/Alt 组合放行应用窗保持。
# A22 联想筛选两阶段（2026-12-06）：assoc_next 回 filter=pending 时 tid=2
#   空闲轮询（350ms 首查、250ms 步进，A9 同口径），ready 原窗替换为筛选序；
#   窗已被交互关闭=未交互才替换。
# A24 语音遗留修复（2026-12-22，ROADMAP #32/#33 收尾轮）：
#   #32 胶囊跨线程收尾竞态=会话终结收口 _VoiceCapsule.end_session（终结代
#   _epoch+HIDE(代) 入队，UI 线程执行杀 timer/收窗；迟到的会话态 SHOW 按
#   快照代裁决丢弃，与 PostMessage 入队顺序无关）+ 错误卡自收拆独立 tid=6
#   （终结不杀、新会话开录摘除）+ _voice_poll transact 后 voice 复查；
#   候选窗降级路径不套会话代（打字窗公共 SHOW/HIDE 路径，只靠 poll 复查
#   削窗口，留观察）；编辑窗 tid 独立（1=目标刷新/2=单发延迟）无此竞态面。
#   #33 管道读侧超时（同日补洞收口）：LingxiPipe._read_line PeekNamedPipe
#   轮询等数据（5s 超窗按失败 close 重连）+ _server_alive 探测读侧同步
#   有界（修前 fd.readline() 永挂——读超时释放后的重连必经此处，首日修复
#   只护了业务读）+ 进程级熔断 _Breaker（超窗即全实例立即降级，后台每 2s
#   探测：alive/gone 都放行——server 恢复或被杀后自动回正常，无需重启
#   输入法）。server 挂死不再冻结按键/轮询、不再触发 pipe_server 60s
#   看门狗硬崩 python 引擎（编辑窗草稿随之消失的面收口；看门狗保留兜
#   引擎真死锁）。
# A21 V 模式（2026-12-06，全拼限定；双拼 v 是合法声母键位让位）：v 开头走
#   vmode_query op（数字/字母/算术符号全入 buffer **不选候选**，Space 上屏
#   首位 silent 不进学习不打点，Ctrl/Alt/Win 放行；非法 V 串=空候选原样
#   上屏兜底；Enter 原样上屏不进学习——win 不学 "v1984" 垃圾键文）。
# A24 语音输入（2026-12-08 恢复，主人拍板；11-04 首版 51e852a/11-22 撤除
#   011ac1c 的复活版，触发键按新定案改双击）：**双击 Ctrl** 开录（两次
#   干净点按 ≤0.5s 窗，input.conf「语音双击毫秒」可调，0=禁用；2026-12-08
#   晚主人再拍板 右 Alt→左 Ctrl——Alt 在 win 高冲突易误触）；录音中
#   单击 Ctrl=结束、识别中单击=取消（11-04 口径）、Esc=取消；守卫沿
#   Linux「按下→单独抬起」款——期间碰别的键/长按不算点按（Ctrl 组合
#   不受影响）。仅真正触发语音（第二击开录 / 会话中单击停或取消）时吃掉
#   keyup，首击只记账并放行抬起（保证单按 Ctrl 成对不卡键，对齐 Linux）；
#   组合态点按放行不触发（老口径：语音只从空闲态开录）。会话吞普通键。上屏
#   缺省=直接注入（2026-12-24 主人拍板：编辑窗确认制转可选——调试期工具，
#   功能成熟后日常直投，需要时配置编辑器「语音」页或 conf「语音编辑窗 = 1」
#   开回）：识别完弹可编辑窗 _VoiceEditor（全仓首个可聚焦窗），主人改字后
#   Enter 注入**当时**前台（页脚实时显示目标窗标题；Esc=取消；注入失败窗保留
#   重试，无静默丢弃路径——直注入失败也兜底弹窗带原文）。旧「前台窗口守卫：
#   切窗=放弃上屏」随直注入退役（勿恢复）。注入通道仍=SendInput
#   (KEYEVENTF_UNICODE)（11-22 撤除通道按需复活；PIME DLL 管道纯同步、
#   无异步 TSF commit 面——走注入是已实测可靠的最小面）。状态 UI=语音悬浮
#   胶囊（_VoiceCapsule，底部居中距底 80，黑色系 A27 修订）：● 录音中/
#   … 识别中/✗ 错误；胶囊缺席退化候选窗文字浮标；tid=4 轮询
#   300ms（独立 tid，不与 A22 筛选轮询共用——同 tid 会覆写回调且语音
#   收尾 cancel 会杀在途筛选，#31）。server 侧：
#   LINGXI_VOICE_RECORD_CMD=lingxi-rec.exe（存在才给）+ 静音自动停
#   LINGXI_VOICE_SILENCE_STOP_MS=2000；ASR=本地 whisper.cpp Vulkan 核显版
#   （voice\whisper\，**默认关**——2026-12-22 主人拍板：云端识别质量够
#   日用，本地备而不用；voice.json local_asr（编辑器页2 开关）开了才注入
#   LINGXI_VOICE_ASR_SERVER_URL + 允许 prewarm/开机自启拉起，exe+模型
#   齐备是第二道条件），链序与两端共同规则一致：≤60s 先打本地、失败落
#   云端识别链（cloud-asr.conf，mimo-v2.5-asr）、>60s 直走云端。
# 候选窗布局：词库 10 列网格（一行 10 条）、▸ 翻页行跟在词库行末
#   （放不下才另起一行）；行宽预算按屏幕工作区自适应。
#   历史注记：AI 行带独立分区（分隔线 + pill 底 + 续写 ⇥）已随 A14 撤除。
# 重排轮询对齐 Linux addon：query 回 rerank=pending 后空闲定时器重查
#   （首查 350ms，续查 500ms 步进），ready 后 AI↑ 已由 server 提到第 2 位
#   （同组合轮询重查不拉回页码，只钳位防越界）。
# 分页对齐 §7.3：server 一次 50 条，每页 10 个词库候选。
# 逐字/分词确认（2026-11-26，生僻词与人名——整串池全是单字拼凑的垃圾、
#   无从单选）：query 带 partial=true，server 在词库区首页（第 10 条）之后
#   下发**前缀候选**（首音节全部单字 + 之后的纯词前缀，带 partial=消耗的
#   原始键数；翻页行文案「下一页·单字」指路）。数字键/空格选中前缀候选
#   = 不结束组合：已选文本固定、剩余拼音继续查询，新列表直接停在单字区
#   （逐字连选）；最后一步选整串候选（或只剩一个音节）时连同已选段一并
#   上屏，commit 带完整拼音——server 学到的是整词，下次 zhuyuanzhang 首选
#   朱元璋。光标在剩余段头部按退格 = 撤销最后一个已选段；Esc 整体取消。
#   标点/Shift 切换这类「一次结束组合」的动作只认整串候选，不会只
#   上半个输入；Enter 原样上屏（已选字 + 剩余拼音），不进学习。
# commit 走 keyup 兑现（绕开「带 commitString 的 keydown 回包按键泄漏」）。
import json
import math
import os
import subprocess
import urllib.request
import threading
import time
import ctypes
import datetime
import msvcrt
from ctypes import wintypes

from keycodes import (VK_BACK, VK_RETURN, VK_ESCAPE, VK_SPACE, VK_CONTROL,
                      VK_MENU, VK_LWIN, VK_RWIN, VK_SHIFT)
from textService import TextService, COMMAND_MENU

VK_LSHIFT = 0xA0
VK_RSHIFT = 0xA1
VK_CAPITAL = 0x14
VK_PRIOR = 0x21    # PgUp
VK_NEXT = 0x22     # PgDn
VK_END = 0x23
VK_HOME = 0x24
VK_LEFT = 0x25
VK_UP = 0x26
VK_RIGHT = 0x27
VK_DOWN = 0x28
VK_DELETE = 0x2E
VK_OEM_MINUS = 0xBD
VK_OEM_PLUS = 0xBB   # '=' 键
VK_ADD = 0x6B        # 小键盘 +
VK_SUBTRACT = 0x6D   # 小键盘 -
VK_PACKET = 0xE7     # SendInput KEYEVENTF_UNICODE 注入的哨兵 VK（语音上屏）
SHIFT_VKS = (VK_SHIFT, VK_LSHIFT, VK_RSHIFT)
# 语音热键 = 双击 Ctrl（主人 2026-12-08 拍板：右 Alt 点按/双击均不合适——
# Alt 在 win 高冲突、易误触；改 VK_CONTROL。本机笔记本只有左 Ctrl 键，
# 不分左右；VK_CONTROL 左右同值，外接键盘右侧 Ctrl 同款触发，行为等价）

PIPE_NAME = "\\\\.\\pipe\\lingxi"
SERVER_EXE = os.path.join(os.environ.get("LOCALAPPDATA", ""), "lingxi",
                          "lingxi-server.exe")
VOICE_DIR = os.path.join(os.path.dirname(SERVER_EXE), "voice")
# A24 本地 ASR（2026-12-08 部署 whisper.cpp Vulkan 核显版）：端口/模型/参数
# 与 Linux 同款。exe+模型齐备才注入 LINGXI_VOICE_ASR_SERVER_URL——缺一
# 即 ≤60s 录音直接走云端链（两端共同链序规则的 win 退化态，server 分流不动）。
WHISPER_PORT = 9081   # 与 Linux start-whisper-server.sh 同款端口
WHISPER_EXE = os.path.join(VOICE_DIR, "whisper", "bin", "whisper-server.exe")
WHISPER_MODEL = os.path.join(VOICE_DIR, "whisper", "models",
                             "ggml-large-v3-turbo-q5_0.bin")
QUERY_LIMIT = 50     # §7.3：server 一次给 50 条
PAGE_SIZE = 10       # 每页 10 个词库候选（1-9 + 0）
DICT_COLS = 10       # 词库区每行列数（10 条一行；窄屏超预算时流式折行兜底）

# R9 双拼方案（读 input.conf 的「方案 =」行；与 server/src/input_conf.rs
# 同一文件同一键）。前端不做解码——只用来决定微软双拼的分号键是否进组合
# （mspy 的 ing 在 `;` 键）。改配置后 restart-ime.ps1 重启生效。
def _load_sp_scheme():
    try:
        p = os.path.join(os.environ.get("LOCALAPPDATA", ""), "lingxi", "input.conf")
        with open(p, "r", encoding="utf-8", errors="replace") as f:
            for line in f:
                line = line.strip()
                if not line or line.startswith("#") or "=" not in line:
                    continue
                k, v = line.split("=", 1)
                if k.strip().lower() in ("方案", "scheme", "双拼"):
                    return {"flypy": "flypy", "小鹤": "flypy", "xiaohe": "flypy",
                            "zrm": "zrm", "自然码": "zrm", "ziranma": "zrm",
                            "mspy": "mspy", "微软": "mspy", "ms": "mspy",
                            "": "quanpin", "quanpin": "quanpin", "全拼": "quanpin",
                            }.get(v.strip().lower(), "quanpin")
    except OSError:
        pass
    return "quanpin"


_SP_SCHEME = _load_sp_scheme()


# A24 双击窗时长（读 input.conf 的「语音双击毫秒」行；缺省 500ms，0=禁用
# 语音触发）。模块级读一次，restart-ime.ps1 重启生效——与 _load_sp_scheme
# 同口径（前端 conf 不做热重载，热重载只挂 server Query 臂）。
def _load_voice_dbl_ms():
    try:
        p = os.path.join(os.environ.get("LOCALAPPDATA", ""), "lingxi", "input.conf")
        with open(p, "r", encoding="utf-8", errors="replace") as f:
            for line in f:
                line = line.strip()
                if not line or line.startswith("#") or "=" not in line:
                    continue
                k, v = line.split("=", 1)
                if k.strip().lower() in ("语音双击毫秒", "voice_double_tap_ms"):
                    return max(0, int(v.strip()))
    except (OSError, ValueError):
        pass
    return 500


VOICE_DBL_MS = _load_voice_dbl_ms()


# 语音上屏编辑窗开关（读 input.conf 的「语音编辑窗」行；缺省关）。2026-12-21
# 主人提案：识别完不再直注入，先弹可编辑窗（Enter=上屏到当时前台，Esc=取消，
# 途中可改字）——当日两起丢字事故（切窗守卫弃 260 字 / 注入进不收键的控制台
# 丢 33 字）的根治。2026-12-24 主人拍板反转缺省：编辑窗是调试期工具，功能
# 成熟后日常缺省直投（无此行/=0/=false/=off/关）；确认制转可选，conf 写
# 「语音编辑窗 = 1」（或配置编辑器「语音」页选「弹出编辑窗」）开回。
# 每次语音会话现读（与 _local_asr_enabled 现读 voice.json 同口径）——配置
# 编辑器「保存即生效」，无需重启输入法。
def _load_voice_editor(path=None):
    if path is None:
        path = os.path.join(os.environ.get("LOCALAPPDATA", ""), "lingxi",
                            "input.conf")
    val = None  # None=文件无此键（落缺省关）；同键多行=后行覆盖（对齐
                # server input_conf::parse 同文件同语义）
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as f:
            for line in f:
                line = line.strip()
                if not line or line.startswith("#") or "=" not in line:
                    continue
                k, v = line.split("=", 1)
                if k.strip().lower() in ("语音编辑窗", "voice_editor"):
                    val = v.strip().lower() in ("1", "true", "on", "开")
    except OSError:
        pass
    return False if val is None else val

# 中文标点映射（微软拼音常用集；其余半角放行）。省略号/破折号两条按 fcitx5
# punctuation 的 zh_CN 表补齐（Linux 侧由该模块代劳；2026-12-03 修：此前
# 缺这两条，Shift+6 的 ^ 以半角漏给应用）
PUNCT_MAP = {
    ",": "，", ".": "。", ";": "；", ":": "：", "?": "？", "!": "！",
    "(": "（", ")": "）", "[": "【", "]": "】", "<": "《", ">": "》",
    "\\": "、", "~": "～", "^": "……", "_": "——",
}

DT_SINGLELINE = 0x20
DT_WORDBREAK = 0x10
DT_EDITCONTROL = 0x2   # 折行口径对齐 EDIT 控件（自适应量测用）
DT_CALCRECT = 0x400
DT_VCENTER = 0x04
DT_NOCLIP = 0x100
DT_END_ELLIPSIS = 0x4000
DT_DRAWFLAGS = DT_SINGLELINE | DT_VCENTER | DT_NOCLIP

# ---- SendInput 文本注入（A24 语音上屏通道，2026-11-22 撤除后按 12-08
# 恢复定案复活。历史：首版 51e852a 语音 OpenTypeless 式上屏；行带点选
# VK_PACKET 哨兵键 2026-11-28 随 ⇥ 续写撤除，不复活）----
INPUT_KEYBOARD = 1
KEYEVENTF_KEYUP = 0x2
KEYEVENTF_UNICODE = 0x4


class _KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD),
                ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD),
                ("dwExtraInfo", ctypes.c_void_p)]


class _MOUSEINPUT(ctypes.Structure):
    _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG),
                ("mouseData", wintypes.DWORD), ("dwFlags", wintypes.DWORD),
                ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_void_p)]


class _HARDWAREINPUT(ctypes.Structure):
    _fields_ = [("uMsg", wintypes.DWORD), ("wParamL", wintypes.WORD),
                ("wParamH", wintypes.WORD)]


class _INPUT_UNION(ctypes.Union):
    # 必须含 MOUSEINPUT：INPUT 的 cbSize 须与系统原生结构逐字节等大
    # （x86=28 / x64=40）。不含 MOUSEINPUT 时 x86 侧结构被撑到 36 →
    # SendInput 一律 E_INVALIDARG 返 0（11-22 冒烟 "click packet sent=0"
    # 定位，011ac1c 修复口径）。
    _fields_ = [("mi", _MOUSEINPUT), ("ki", _KEYBDINPUT),
                ("hi", _HARDWAREINPUT)]


class _INPUT(ctypes.Structure):
    _anonymous_ = ("u",)
    _fields_ = [("type", wintypes.DWORD), ("u", _INPUT_UNION)]


# 语音文本注入排水窗（截止时刻，模块级：键过滤与 SendInput 分属不同线程，
# 12-20 实测注入洪水 ~600ms 内异步到达、尾部事件晚于 SendInput 返回
# ~260ms 落地，故不能「注完即清」，须留 2s 余量自然过期）
_inject_until = 0.0


def _send_text(text):
    # KEYEVENTF_UNICODE 逐字符 down/up 注入（不经编辑会话，落点=前台窗口
    # 光标处）。前台校验在调用侧（_voice_poll done 分支）——测试桩替换本
    # 函数时守卫语义仍可独立测试。注入失败绝不崩宿主。
    # 排水窗：注入期内 _filter_down 对 VK_PACKET 一律直通（真键永远不是
    # VK_PACKET，不影响真人输入）——修 12-20 实测「语音文本里的 windows/
    # linux 英文段被自家拼音引擎吃进组合再自动提交」：大写被抹、候选窗
    # 闪组合、文本以英文结尾时组合挂起等下一键。
    global _inject_until
    try:
        events = []
        for ch in text:
            if ch == "\n":
                # 换行 = Shift+Enter 真键序列（2026-12-21 主人实测：记事本等
                # 经典 EDIT 控件不认 U+000A，裸 U+000D 在聊天框=回车发送）。
                # Shift+Enter 两头兼顾：EDIT/RichEdit 照插换行、聊天框走软
                # 换行不触发发送。逐个自含 down/up，注入中断不残留 Shift 态。
                for vk, fl in ((VK_SHIFT, 0), (VK_RETURN, 0),
                               (VK_RETURN, KEYEVENTF_KEYUP),
                               (VK_SHIFT, KEYEVENTF_KEYUP)):
                    e = _INPUT()
                    e.type = INPUT_KEYBOARD
                    e.ki = _KEYBDINPUT(vk, 0, fl, 0, None)
                    events.append(e)
                continue
            # 星形字符（>0xFFFF）须展开成 UTF-16 代理对——直接 ord(ch)&0xFFFF
            # 会把高位截掉注出错字（2026-12-09 复核 P2）
            cp = ord(ch)
            units = ((cp,) if cp <= 0xFFFF
                     else (0xD800 | ((cp - 0x10000) >> 10),
                           0xDC00 | ((cp - 0x10000) & 0x3FF)))
            for u in units:
                for flags in (KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP):
                    e = _INPUT()
                    e.type = INPUT_KEYBOARD
                    e.ki = _KEYBDINPUT(0, u & 0xFFFF, flags, 0, None)
                    events.append(e)
        arr = (_INPUT * len(events))(*events)
        _inject_until = time.time() + 2.0   # 先置：覆盖 SendInput 调用期
        sent = user32.SendInput(len(arr), arr, ctypes.sizeof(_INPUT))
        _inject_until = time.time() + 2.0   # 重置：覆盖异步排水尾
        _log("inject %d chars sent=%d" % (len(text), sent))
        return sent == len(events)
    except Exception:  # noqa: BLE001
        _log("inject fail")
        return False

# ---- ctypes.wintypes 缺失的结构体（embedded python 的 wintypes 很瘦）----
if not hasattr(wintypes, "HICON"):
    wintypes.HICON = wintypes.HANDLE
if not hasattr(wintypes, "HCURSOR"):
    wintypes.HCURSOR = wintypes.HANDLE
if not hasattr(wintypes, "HBRUSH"):
    wintypes.HBRUSH = wintypes.HANDLE

WNDPROC = ctypes.WINFUNCTYPE(ctypes.c_longlong, wintypes.HWND, wintypes.UINT,
                             wintypes.WPARAM, wintypes.LPARAM)


class _WNDCLASSEXW(ctypes.Structure):
    _fields_ = [("cbSize", wintypes.UINT), ("style", wintypes.UINT),
                ("lpfnWndProc", WNDPROC), ("cbClsExtra", ctypes.c_int),
                ("cbWndExtra", ctypes.c_int),
                ("hInstance", wintypes.HINSTANCE),
                ("hIcon", wintypes.HICON), ("hCursor", wintypes.HCURSOR),
                ("hbrBackground", wintypes.HBRUSH),
                ("lpszMenuName", wintypes.LPCWSTR),
                ("lpszClassName", wintypes.LPCWSTR),
                ("hIconSm", wintypes.HICON)]


class _GUITHREADINFO(ctypes.Structure):
    _fields_ = [("cbSize", wintypes.DWORD), ("flags", wintypes.DWORD),
                ("hwndActive", wintypes.HWND), ("hwndFocus", wintypes.HWND),
                ("hwndCapture", wintypes.HWND),
                ("hwndMenuOwner", wintypes.HWND),
                ("hwndMoveSize", wintypes.HWND), ("hwndCaret", wintypes.HWND),
                ("rcCaret", wintypes.RECT)]


class _MONITORINFO(ctypes.Structure):
    _fields_ = [("cbSize", wintypes.DWORD), ("rcMonitor", wintypes.RECT),
                ("rcWork", wintypes.RECT), ("dwFlags", wintypes.DWORD)]


class _PAINTSTRUCT(ctypes.Structure):
    _fields_ = [("hdc", wintypes.HDC), ("fErase", wintypes.BOOL),
                ("rcPaint", wintypes.RECT), ("fRestore", wintypes.BOOL),
                ("fIncUpdate", wintypes.BOOL),
                ("rgbReserved", ctypes.c_byte * 32)]


def _log(msg):
    # W2 期排障日志（UTF-8；查看用 Get-Content -Encoding UTF8）
    # 2026-11-07 补时间戳：丢首键事故（w 直通+o 进组合）无时间戳无法与
    # pipe-server.log（有戳）对齐定根因，故所有行带 [MM-DD HH:MM:SS.mmm]。
    try:
        d = os.path.dirname(SERVER_EXE)
        os.makedirs(d, exist_ok=True)
        now = datetime.datetime.now()
        with open(os.path.join(d, "ime.log"), "a", encoding="utf-8") as f:
            f.write("[%s.%03d] %s\n"
                    % (now.strftime("%m-%d %H:%M:%S"), now.microsecond // 1000,
                       msg))
    except OSError:
        pass


# ---- 孤儿 server 治理（R3，AI_PLAN-WIN §6.2；2026-11-05 随 launcher 退场落地）----
# 历史注记：spawn env 曾随 AI 开关固化，靠 server-gen.json 代际文件比对
# 触发旧 server 重拉；该开关已随 2026-11-28 ⇥ 续写撤除消亡（A14），
# gen 机制随之整删——换版由 11-24 换版定式（停服→换件→裸起）兜住。

# 管道探测 ping 读侧预算（#33 补洞）：远小于业务请求超时，探测慢=挂死证据
_PING_TIMEOUT = 1.0


def _read_line_bounded(fd, timeout):
    """按块读到换行，读侧有界（#33）。无缓冲句柄上的 readline() 是逐字节
    读的（约 0.75µs/字节）——候选不修剪后回包变大（yi 一个音节 823 个字
    ≈ 25KB，2026-12-04 实测 readline 17ms、分块读 2.3ms）。
    PeekNamedPipe 轮询等数据，超窗（timeout 秒）视为对端挂死返回 None；
    对端关管返回 b""；正常整行返回 bytes。等待自 1ms 步进到 10ms：正常
    回包毫秒级到达，零额外延迟。"""
    # Windows 句柄 32 位有效宽；get_osfhandle 在 32 位 python 下高句柄
    # 值以负 int 形态返回，mask 成无符号（c_void_p 按值收，勿再展开）
    h = msvcrt.get_osfhandle(fd.fileno()) & 0xFFFFFFFF
    deadline = time.monotonic() + timeout
    chunks = []
    wait = 0.001
    while True:
        avail = wintypes.DWORD()
        if _k32_le.PeekNamedPipe(h, None, 0, None, ctypes.byref(avail), None):
            if avail.value:
                chunk = os.read(fd.fileno(), min(avail.value, 65536))
                if not chunk:
                    return b""   # EOF：server 端已关（transact if not line 兜住）
                chunks.append(chunk)
                if chunk.endswith(b"\n"):
                    return b"".join(chunks)
        elif ctypes.get_last_error() == ERROR_BROKEN_PIPE:
            return b""           # 对端关管（EOF；named 管道报 109，匿名
                                 # 管道 os.read 报空——两态同归 b""）
        # FALSE+ERROR_NO_DATA(232)=暂无数据，继续等；其他错误码也按无数据
        # 处理等到超窗——真读失败 os.read 自会抛 OSError 走 transact 失败路径
        if time.monotonic() >= deadline:
            return None          # 超窗：server 挂死/该请求处理过慢
        time.sleep(wait)
        wait = min(wait * 2, 0.01)


def _probe_server(name):
    """三态探测："alive"=ping 通回包 / "gone"=管道名不存在（server 死透，
    WaitNamedPipe 报 FILE_NOT_FOUND）/ "hung"=连上但不回包（挂死）或实例
    忙。探测读侧同样有界（#33 补洞，2026-12-22）：修前 fd.readline() 永挂
    ——server 活着但不读管道时，业务读超时释放后的下一次重连必经此处且
    持 _io_lock，60s 后 pipe_server 看门狗照样硬崩引擎进程（#33 修复轮
    只护了业务读，测试桩掉了 _spawn_server 没测到这条路径）。"""
    if not _k32_le.WaitNamedPipeW(name, 150):
        if ctypes.get_last_error() == ERROR_FILE_NOT_FOUND:
            return "gone"
        return "hung"            # PIPE_BUSY 等：进程在，暂不可连
    h = ctypes.windll.kernel32.CreateFileW(name, 0xC0000000, 0, None,
                                           3, 0, None)
    if h in (-1, 0xFFFFFFFFFFFFFFFF, None):
        return "gone"
    try:
        fd = os.fdopen(msvcrt.open_osfhandle(h, 0), "r+b", buffering=0)
        try:
            fd.write(b'{"op":"ping"}\n')
            line = _read_line_bounded(fd, _PING_TIMEOUT)
        finally:
            fd.close()
        return "alive" if line else "hung"   # b""/None=EOF 或超窗 → 挂死
    except OSError:
        return "hung"


def _server_alive(name=PIPE_NAME):
    """真连一次 ping 验证 server 活着（WaitNamedPipe 真阳性才可信：
    幽灵管道名——server 死了但名字被残留句柄顶着——会让 spawn 永久静默
    跳过 = 永久降级，2026-11-06 夜实测踩过）。读侧有界（#33 补洞），
    挂死按「不活着」处理 → 走既有 spawn 节流路径，不再永挂。"""
    return _probe_server(name) == "alive"


def _whisper_model_path():
    """whisper 模型路径，优先级与 Linux start-whisper-server.sh 同款：
    env LINGXI_VOICE_ASR_MODEL > voice.json 的 model（配置编辑器切模型写
    这里 + 重启 whisper-server）> 默认 large-v3-turbo。voice.json 缺失/
    坏 JSON 一律落默认，拉起路径零异常。"""
    env = os.environ.get("LINGXI_VOICE_ASR_MODEL", "")
    if env:
        return env
    try:
        with open(os.path.join(VOICE_DIR, "voice.json"), "r",
                  encoding="utf-8") as f:
            m = json.load(f).get("model", "")
            if m:
                return m
    except (OSError, ValueError):
        pass
    return WHISPER_MODEL


def _local_asr_enabled():
    """本地 ASR 总开关（2026-12-22 主人拍板：默认关、备而不用——云端识别
    质量够日用；除非配置手动开启，prewarm 顺带拉起/开机自启一律不启动）。
    voice.json 的 local_asr 布尔（缺=关；编辑器页2 开关写它）；env
    LINGXI_VOICE_ASR_SERVER_URL 显式设置视为手动开启（高级用法，尊重）。
    文件缺失/坏 JSON 一律落关，开关路径零异常。"""
    if os.environ.get("LINGXI_VOICE_ASR_SERVER_URL"):
        return True
    try:
        with open(os.path.join(VOICE_DIR, "voice.json"), "r",
                  encoding="utf-8") as f:
            return bool(json.load(f).get("local_asr", False))
    except (OSError, ValueError):
        return False


def _whisper_asr_url():
    """本地 ASR 基址（开关开 + exe+模型齐备才给；缺一=None → server 侧
    ≤60s 录音直接走云端识别链、零本地试探等待，与「win=无本地直接云端」
    退化口径一致）。"""
    if not _local_asr_enabled():
        return None
    if os.path.isfile(WHISPER_EXE) and os.path.isfile(_whisper_model_path()):
        return "http://127.0.0.1:%d" % WHISPER_PORT
    return None


_whisper_spawn_lock = threading.Lock()
_whisper_last_spawn = 0.0


def _ensure_whisper_server():
    """幂等拉起 whisper-server（health 已通=活着即跳过）。两处调用：
    lingxi-server 冷启动的 prewarm 副作用线程（按键路径零等待）+ 开机自启
    launcher（HKCU Run → pythonw → voice/start-whisper.py，本函数即全部
    逻辑，参数/判定零漂移）。挂了不自救：server 侧转写失败自动落云端
    识别链（与 Linux 停服语义一致），下次登录/IME 重启时恢复。
    2026-12-22 主人拍板：默认关（备而不用）——总开关未开时本函数直接
    返回，prewarm 副作用与开机自启 launcher 都不再拉起；开关开（编辑器
    页2 / voice.json local_asr / env 显式设 ASR URL）则原行为不变。
    stdout/stderr 落文件（同 lingxi-server spawn 的教训：pythonw 下无效
    句柄 + 热路径 stderr 输出 = 静默退场）。参数与 Linux 同款（-l zh）。"""
    if not _local_asr_enabled():
        _log("whisper-server disabled (local_asr off), skip")
        return
    global _whisper_last_spawn
    with _whisper_spawn_lock:
        try:
            urllib.request.urlopen("http://127.0.0.1:%d/health" % WHISPER_PORT,
                                   timeout=1)
            _log("whisper-server alive")
            return
        except Exception:  # noqa: BLE001
            pass
        # 防并发双拉：两个 LingxiPipe 并发走 _spawn_server 时各起一个本线程
        # （「徒劳 spawn 无害」只对 server 本体成立，不管副作用线程），
        # whisper 加载模型需数秒、health 此刻必未通，仅靠 health 幂等曾双
        # 实例同占 :9081（12-08 实测两进程同挂 9081、模型白载两份）。
        # 刚拉过 = 在途，直接跳过。
        if time.time() - _whisper_last_spawn < 30.0:
            _log("whisper-server spawn in-flight, skip")
            return
        try:
            log = open(os.path.join(VOICE_DIR, "whisper",
                                    "whisper-server.log"), "ab")
            subprocess.Popen([WHISPER_EXE, "-m", _whisper_model_path(),
                              "--host", "127.0.0.1", "--port", str(WHISPER_PORT),
                              "-l", "zh"],
                             creationflags=0x08000000, stdin=subprocess.DEVNULL,
                             stdout=log, stderr=subprocess.STDOUT)
            log.close()  # 句柄已由子进程继承，父侧即关（同 _spawn_server 口径）
            _whisper_last_spawn = time.time()
            _log("whisper-server spawned")
        except OSError as e:
            _log("whisper-server spawn fail: %r" % e)

def _server_env():
    """构造 lingxi-server.exe 启动环境（IME 拉起与 spawn-server-now.py 换版
    复用同一函数，避免手动换版漏注 A24 语音 env）。"""
    env = dict(os.environ)
    # A24 语音 env（存在才给；server 启动自检缺失会明确禁用语音并给
    # 原因）：录音器=winmm 采集 16k/mono/s16le stdout；静音自动停
    # 2s（说完即停；用户显式设过则尊重）。ASR 走云端链
    # （%LOCALAPPDATA%\lingxi\cloud-asr.conf，server 自动现读）。
    rec = os.path.join(VOICE_DIR, "bin", "lingxi-rec.exe")
    if os.path.isfile(rec):
        env["LINGXI_VOICE_RECORD_CMD"] = '"%s"' % rec
    env.setdefault("LINGXI_VOICE_SILENCE_STOP_MS", "2000")
    # 本地 ASR（配置开关开才注入，2026-12-22 拍板默认关=云端直走零本地
    # 试探等待；env 显式设置视为手动开启，setdefault 尊重用户值不覆盖。
    # server 侧 ≤60s 先打本地、失败落云端链，>60s 直云端——两端共同分流
    # 规则，server 代码零改动）
    asr = _whisper_asr_url()
    if asr:
        env.setdefault("LINGXI_VOICE_ASR_SERVER_URL", asr)
    return env


class LingxiPipe:
    r"""\\.\pipe\lingxi 行 JSON 客户端（ctypes 开管道，零第三方依赖）。"""

    # 读侧超时（#33）：server 挂死时单请求最多等这么久。取 5s：所有 op 都
    # 设计成快回（慢活在 server 后台线程，pending 轮询取结果），正常回包
    # 远小于此；小于 server 侧 60s 看门狗（pipe_server._REQUEST_TIMEOUT，
    # 兜引擎自身死锁）——客户端先超时释放 _io_lock，看门狗只兜真死锁。
    # 修前曾 10s：熔断（#33 补洞）落地后超时只决定「首次命中的冻结时长」，
    # 误判代价=后台探测 2s 自恢复，故取短
    _READ_TIMEOUT = 5.0

    def __init__(self):
        self.fd = None
        # 管道名可按实例覆盖（test_logic #33 假服务用隔离名，绝不碰生产管道）
        self.pipe_name = PIPE_NAME
        self._last_spawn = 0.0   # spawn 节流（秒）——不能用一次性布尔：spawn 徒劳
                                 # （server 已在跑，新实例 bind 失败退出）后若把
                                 # server 死掉，永久标志会导致再也不拉起
        self._io_lock = threading.Lock()  # 按键线程与 UI 轮询线程共用管道

    def _spawn_server(self):
        k32 = ctypes.windll.kernel32
        # server 是独立常驻进程（不随 IME 前端退出）：已在跑就绝不 spawn。
        # 瞬时实例忙也会让探测失败，但徒劳 spawn 无害（新实例 bind 失败即退），
        # 由 _last_spawn 节流兜底。探测名随实例（test 用隔离管道名）
        if _server_alive(self.pipe_name):
            _log("spawn guard: server alive, skip")
            return
        if time.time() - self._last_spawn < 5.0 or not os.path.isfile(SERVER_EXE):
            _log("spawn guard: throttle(%s) or isfile(%s) skip"
                 % (round(time.time() - self._last_spawn, 1),
                    os.path.isfile(SERVER_EXE)))
            return
        self._last_spawn = time.time()
        try:
            env = _server_env()
            # stdout/stderr 必须落文件：pythonw 下继承空 stdio，Rust 热路径的
            # eprintln!（连接断开等）遇无效句柄 panic = server 几分钟内静默
            # 退场（2026-11-06 三连 spawn 三连 prewarm ok 后消失的根因）。
            # 顺带得到 server 侧日志，死因可直接取证。
            slog = open(os.path.join(os.path.dirname(SERVER_EXE),
                                     "server.log"), "ab")
            subprocess.Popen([SERVER_EXE], creationflags=0x08000000, env=env,
                             stdin=subprocess.DEVNULL,
                             stdout=slog, stderr=subprocess.STDOUT)
            slog.close()  # 句柄已由子进程继承，父侧即关
            _log("server spawned")
            # 后台等 server 就绪并预热（词典加载数秒，不占按键线程）：
            # 就绪后打一条 ping 让首键直接命中热 server
            def _prewarm():
                k = ctypes.windll.kernel32
                deadline = time.time() + 10
                while time.time() < deadline:
                    if k.WaitNamedPipeW(PIPE_NAME, 300):
                        try:
                            p = LingxiPipe()
                            p.transact({"op": "query", "input": "a", "limit": 1})
                            p.close()
                            _log("prewarm ok")
                            return
                        except Exception:  # noqa: BLE001
                            pass
                    time.sleep(0.2)
                _log("prewarm timeout")
            threading.Thread(target=_prewarm, daemon=True).start()
            # 本地 ASR 顺带拉起（开关开才真拉——_ensure 入口门控，默认关；
            # 幂等 health 探测；后台线程，不占按键路径）
            threading.Thread(target=_ensure_whisper_server,
                             daemon=True).start()
        except OSError as e:
            _log("server spawn fail: %r" % e)

    def _connect(self):
        if self.fd is not None:
            return True
        self._spawn_server()
        k32 = ctypes.windll.kernel32
        if not k32.WaitNamedPipeW(self.pipe_name, 400):
            return False
        h = k32.CreateFileW(self.pipe_name, 0xC0000000, 0, None, 3, 0, None)
        # 失败形态三种全挡：默认 restype(c_int) 下 = -1；pipe_server 同进程把
        # restype 设成 HANDLE 后 = 0xFFFFFFFFFFFFFFFF 或 None（ctypes windll
        # 全局共享，restype 取决于装载顺序，2026-12-09 复核 P1）
        if not h or h in (-1, 0xFFFFFFFFFFFFFFFF):
            return False
        try:
            self.fd = os.fdopen(msvcrt.open_osfhandle(h, 0), "r+b", buffering=0)
        except OSError:
            k32.CloseHandle(h)
            return False
        return True

    def close(self):
        if self.fd is not None:
            try:
                self.fd.close()
            except OSError:
                pass
            self.fd = None

    def transact(self, req):
        # 熔断打开（server 半挂死，#33 补洞）即按失败返回：按键路径零阻塞，
        # 后台探测线程恢复后自动放行。取锁前/后各查一次——等锁期间可能被
        # 其他管道实例触发
        if _Breaker.is_open():
            return None
        with self._io_lock:
            if _Breaker.is_open():
                return None
            return self._transact_locked(req)

    def _read_line(self):
        """协议一行一回包；读侧有界（#33）。实现见 _read_line_bounded。"""
        return _read_line_bounded(self.fd, self._READ_TIMEOUT)

    def _transact_locked(self, req):
        if not self._connect():
            return None
        try:
            self.fd.write((json.dumps(req, ensure_ascii=False) + "\n")
                          .encode("utf-8"))
            line = self._read_line()
            if line is None:
                # 读超窗=server 半挂死（#33 补洞）：进程级熔断——之后所有
                # transact 立即按失败返回，后台探测恢复后放行；EOF（b""）
                # 是 server 死透，走下方既有 close→重拉路径，不熔断
                self.close()
                _Breaker.trip(self.pipe_name)
                return None
            if not line:
                self.close()
                return None
            return json.loads(line.decode("utf-8"))
        except (OSError, ValueError):
            self.close()
            return None


class _Breaker(object):
    """进程级 server 熔断（#33 补洞，2026-12-22）：读侧超窗（server 半挂死）
    即打开——之后所有 LingxiPipe.transact 立即按失败返回 None，按键路径
    零阻塞（修前半挂死=每键重连再等满超时，前台每键冻 ~5-10s，单请求
    <60s 看门狗永不触发：既不恢复也不自愈）。后台守护线程每 2s 三态探测：
    alive（server 恢复）或 gone（server 死透/被杀——必须也放行，否则熔断
    永开、_connect 走不到、server 永不重拉）都关闭熔断；hung 继续。
    进程级而非实例级：挂死是 server 的属性，每个 TextService 各持一条
    LingxiPipe，任一命中全部实例立即降级。"""
    _lock = threading.Lock()
    _open_since = 0.0   # monotonic 起点浮点，0=关
    _watching = False   # 探测线程在途旗标（防多实例命中重复起线程）
    _gen = 0            # 代际：reset+重 trip 换代，过期线程不误关新熔断

    @classmethod
    def trip(cls, name):
        with cls._lock:
            if cls._open_since:
                return
            cls._open_since = time.monotonic()
            gen = cls._gen = cls._gen + 1
            first = not cls._watching
            cls._watching = True
        if first:
            threading.Thread(target=cls._watch, args=(name, gen), daemon=True,
                             name="lingxi-breaker").start()
        _log("pipe breaker tripped")

    @classmethod
    def _watch(cls, name, gen):
        # 后台探测循环：name/gen 取 trip 时刻快照——过期线程（reset+重 trip
        # 换代）探测到结果也不动新熔断，只退出
        while True:
            time.sleep(2.0)
            st = _probe_server(name)
            if st != "hung":
                with cls._lock:
                    if cls._gen == gen:
                        cls._open_since = 0.0
                        cls._watching = False
                _log("pipe breaker released (%s)" % st)
                return

    @classmethod
    def is_open(cls):
        # 热路径（每键两次），float 读原子即可，不取锁
        return cls._open_since != 0.0

    @classmethod
    def open_for(cls):
        with cls._lock:
            return ((time.monotonic() - cls._open_since)
                    if cls._open_since else 0.0)

    @classmethod
    def reset(cls):
        # 测试隔离用：强制归零（在途探测线程由代际机制自然废弃）
        with cls._lock:
            cls._open_since = 0.0
            cls._watching = False


# ---- 暗色候选窗（进程级单例，独立 UI 线程自绘）----
user32 = ctypes.windll.user32
gdi32 = ctypes.windll.gdi32
dwmapi = ctypes.windll.dwmapi
# DefWindowProcW 不设 argtypes 时 ctypes 按默认 32 位 int 传参——消息参数
# 带 64 位值（WM_DPICHANGED/WM_GETMINMAXINFO 等的 lp 是指针/结构）直接
# OverflowError（回调内被吞、消息没送到 DefWindowProc，胶囊动效期每帧
# 刷异常）。显式 64 位签名一次修好候选窗与胶囊两条 wndproc 路径。
user32.DefWindowProcW.argtypes = (wintypes.HWND, wintypes.UINT,
                                  wintypes.WPARAM, wintypes.LPARAM)
user32.DefWindowProcW.restype = ctypes.c_longlong  # LRESULT（瘦 wintypes 无此名）
# SetWindowPos 的 HWND_TOPMOST=-1 裸传 ctypes 按零扩展入参（0x00000000FFFFFFFF
# ≠ (HWND)-1）→ ERROR_INVALID_WINDOW_HANDLE：32 位 pythonw 里恰好没事
# （句柄本就 32 位），64 位 python 必失败——显式签名根治两条 wndproc 路径
user32.SetWindowPos.argtypes = (wintypes.HWND, wintypes.HWND, ctypes.c_int,
                                ctypes.c_int, ctypes.c_int, ctypes.c_int,
                                wintypes.UINT)
user32.SetWindowPos.restype = wintypes.BOOL
user32.MonitorFromPoint.argtypes = [wintypes.POINT, wintypes.DWORD]
# DPI 感知 API（Win10 1607+）：指针型句柄必须显式 restype，否则 64 位截断
if hasattr(user32, "SetThreadDpiAwarenessContext"):
    user32.SetThreadDpiAwarenessContext.restype = ctypes.c_void_p
    user32.SetThreadDpiAwarenessContext.argtypes = [ctypes.c_void_p]
if hasattr(user32, "GetDpiForWindow"):
    user32.GetDpiForWindow.restype = wintypes.UINT
    user32.GetDpiForWindow.argtypes = [wintypes.HWND]
if hasattr(user32, "LogicalToPhysicalPointForPerMonitorDPI"):
    user32.LogicalToPhysicalPointForPerMonitorDPI.restype = wintypes.BOOL
    user32.LogicalToPhysicalPointForPerMonitorDPI.argtypes = [
        wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
user32.ClientToScreen.restype = wintypes.BOOL
user32.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
# A24 前台守卫：HWND 须显式 restype，否则 64 位下截断（与 SetThreadDpiAwarenessContext 同坑）
user32.GetForegroundWindow.restype = wintypes.HWND
# 语音编辑窗（2026-12-21）焦点/前台/子类化 API 同款显式签名。SetWindowLongW
# 第三参收 c_long（32 位 pythonw 生产口径；64 位 python 会截断——本模块全部
# 窗口栈（WNDPROC c_longlong 等）一贯按生产 32 位 pythonw 调校，测试环境只
# 桩不建窗，无实际调用路径）
user32.SetForegroundWindow.restype = wintypes.BOOL
user32.SetForegroundWindow.argtypes = [wintypes.HWND]
user32.SetFocus.restype = wintypes.HWND
user32.SetFocus.argtypes = [wintypes.HWND]
user32.AttachThreadInput.restype = wintypes.BOOL
user32.AttachThreadInput.argtypes = [wintypes.DWORD, wintypes.DWORD,
                                     wintypes.BOOL]
user32.GetWindowThreadProcessId.restype = wintypes.DWORD
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND,
                                            ctypes.POINTER(wintypes.DWORD)]
user32.GetWindowTextW.restype = ctypes.c_int
user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetWindowTextLengthW.restype = ctypes.c_int
user32.GetWindowTextLengthW.argtypes = [wintypes.HWND]
user32.GetClassNameW.restype = ctypes.c_int
user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.IsWindow.restype = wintypes.BOOL
user32.IsWindow.argtypes = [wintypes.HWND]
user32.IsWindowVisible.restype = wintypes.BOOL
user32.IsWindowVisible.argtypes = [wintypes.HWND]
user32.SetWindowTextW.restype = wintypes.BOOL
user32.SetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPCWSTR]
user32.CallWindowProcW.restype = ctypes.c_longlong
user32.CallWindowProcW.argtypes = [WNDPROC, wintypes.HWND, wintypes.UINT,
                                   wintypes.WPARAM, wintypes.LPARAM]
user32.SetWindowLongW.restype = ctypes.c_long
user32.SetWindowLongW.argtypes = [wintypes.HWND, ctypes.c_int, ctypes.c_long]
user32.MoveWindow.restype = wintypes.BOOL
user32.MoveWindow.argtypes = [wintypes.HWND, ctypes.c_int, ctypes.c_int,
                              ctypes.c_int, ctypes.c_int, wintypes.BOOL]
user32.SendMessageW.restype = ctypes.c_longlong
user32.SendMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM,
                                wintypes.LPARAM]
# PeekNamedPipe 读侧超时轮询用（#33，2026-12-22）：use_last_error 独立实例
# 保证 ctypes.get_last_error() 取到的是本调用真实错误码——windll 共享实例
# 直调 GetLastError 会被 ctypes 返回路径上的其他 API 污染
_k32_le = ctypes.WinDLL("kernel32", use_last_error=True)
_k32_le.PeekNamedPipe.argtypes = (wintypes.HANDLE, ctypes.c_void_p,
                                  wintypes.DWORD, ctypes.POINTER(wintypes.DWORD),
                                  ctypes.POINTER(wintypes.DWORD),
                                  ctypes.POINTER(wintypes.DWORD))
_k32_le.PeekNamedPipe.restype = wintypes.BOOL
_k32_le.WaitNamedPipeW.restype = wintypes.BOOL
_k32_le.WaitNamedPipeW.argtypes = (wintypes.LPCWSTR, wintypes.DWORD)
ERROR_FILE_NOT_FOUND = 2  # WaitNamedPipe：管道名不存在（server 死透）
ERROR_BROKEN_PIPE = 109   # PeekNamedPipe：对端已关（server 会话终结）
ERROR_NO_DATA = 232       # PeekNamedPipe：暂无数据（阻塞管道等待中）
DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = ctypes.c_void_p(-4)

WS_POPUP = 0x80000000
WS_EX_TOPMOST = 0x00000008
WS_EX_TOOLWINDOW = 0x00000080
WS_EX_NOACTIVATE = 0x08000000
WM_APP_SHOW = 0x8001
WM_APP_HIDE = 0x8002
WM_TIMER = 0x0113
WM_MOUSEACTIVATE = 0x0021
WM_MOUSEMOVE = 0x0200
WM_LBUTTONDOWN = 0x0201
WM_PAINT = 0x000F
WM_ERASEBKGND = 0x0014
MA_NOACTIVATE = 3
DWMWA_WINDOW_CORNER_PREFERENCE = 33
DWMWCP_ROUND = 2
DWMWCP_DONOTROUND = 1
SWP_NOACTIVATE = 0x0010
SWP_SHOWWINDOW = 0x0040
SWP_NOMOVE = 0x0002
SWP_NOSIZE = 0x0001
SWP_NOZORDER = 0x0004
SWP_FRAMECHANGED = 0x0020
GWL_STYLE = -16
COLOR_BG = 0x002B2B2B      # 深灰底（BGR）
COLOR_BORDER = 0x00555555
COLOR_PY = 0x00E8E8E8      # 拼音行白（用户指定：黑底白字）
COLOR_NUM = 0x00B0B0B0     # 序号中性灰
COLOR_TEXT = 0x00E8E8E8    # 候选浅灰
COLOR_HL_BG = 0x00D47800   # 高亮蓝 #0078D4（BGR）
# 历史注记：AI 行带配色（COLOR_BAND_BG/COLOR_BAND_LINE，pill 底/分隔线）
# 已随 2026-11-28 续写撤除删除（A14）。
COLOR_WHITE = 0x00FFFFFF


def _make_font(px, bold=False):
    return gdi32.CreateFontW(-px, 0, 0, 0, 600 if bold else 400, 0, 0, 0,
                             1, 0, 0, 0, 0, "Microsoft YaHei UI")


def _text_w(hdc, font, text):
    gdi32.SelectObject(hdc, font)
    size = wintypes.SIZE()
    # 宽度按 UTF-16 单元数（len() 是码点数，星形字符代理对少算一半）
    n16 = len(text.encode("utf-16-le")) // 2
    gdi32.GetTextExtentPoint32W(hdc, text, n16, ctypes.byref(size))
    return size.cx


class _CandWindow:
    """暗色候选窗：微软拼音风格，深底浅字，页首选蓝色高亮，Win11 圆角。
    所有 TextService 实例共用一个窗口（最后写者胜）。"""

    _lock = threading.Lock()
    _inst = None

    @classmethod
    def get(cls):
        with cls._lock:
            if cls._inst is None:
                try:
                    cls._inst = _CandWindow()
                except Exception:  # noqa: BLE001 —— UI 失败绝不影响输入
                    _log("cand window init fail")
                    cls._inst = None
            return cls._inst

    def __init__(self):
        self._payload_lock = threading.Lock()
        self._payload = None
        self._layout = []   # [x, y, num, text, highlighted, w]
        self._geom = None   # (w, h, pad, py_h, row_h, pinyin)
        self._anchor = None  # DLL 捎带的插入符矩形 {"x","y","w","h"}（物理像素）
        self._hwnd = None
        self._clicks = []   # [(x1,y1,x2,y2,action)] 可点行命中矩形（UI 线程读写）：
                            # ▸ 翻页行；action 绑最后渲染的服务实例
        self._timer_cbs = {}  # tid -> 回调（重排=1 / A22 筛选=2 / toast=3 / 语音=4
                              # / 错误卡自收=6）
        self._ready = threading.Event()
        self._wndproc_ref = WNDPROC(self._wndproc)  # 显式包装 + 防回收
        threading.Thread(target=self._run, daemon=True,
                         name="lingxi-cand").start()
        self._ready.wait(2)

    # ---- UI 线程 ----
    def _run(self):
        # 本线程独占 UI 窗口：切到 per-monitor DPI aware，让窗口按物理像素
        # 渲染。否则 python 进程 DPI 无感知，整窗按 96 DPI 渲染后被 DWM
        # 位图拉伸（200% 屏上字体锯齿、模糊）。失败则维持旧行为。
        self._scale = 1.0
        try:
            user32.SetThreadDpiAwarenessContext(
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        except Exception:  # noqa: BLE001 —— 旧系统无此 API，按原样降级
            pass
        wc = _WNDCLASSEXW()
        wc.cbSize = ctypes.sizeof(wc)
        wc.lpfnWndProc = self._wndproc_ref
        wc.hInstance = ctypes.windll.kernel32.GetModuleHandleW(None)
        wc.lpszClassName = "LingxiCandDark"
        wc.hCursor = user32.LoadCursorW(None, 32512)
        if not user32.RegisterClassExW(ctypes.byref(wc)):
            _log("cand RegisterClass fail")
            self._ready.set()
            return
        hwnd = user32.CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            "LingxiCandDark", None, WS_POPUP,
            0, 0, 10, 10, None, None, wc.hInstance, None)
        if not hwnd:
            _log("cand CreateWindow fail")
            self._ready.set()
            return
        self._hwnd = hwnd
        try:
            self._scale = (user32.GetDpiForWindow(hwnd) or 96) / 96.0
        except Exception:  # noqa: BLE001
            self._scale = 1.0
        pref = ctypes.c_int(DWMWCP_ROUND)
        dwmapi.DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE,
                                     ctypes.byref(pref), 4)
        self._ready.set()
        msg = wintypes.MSG()
        while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
            user32.TranslateMessage(ctypes.byref(msg))
            user32.DispatchMessageW(ctypes.byref(msg))

    def _wndproc(self, hwnd, msg, wp, lp):
        if msg == WM_APP_SHOW:
            self._on_show()
            return 0
        if msg == WM_APP_HIDE:
            user32.ShowWindow(hwnd, 0)
            return 0
        if msg == WM_TIMER:
            tid = wp  # 1=重排轮询 2=语音轮询/延时回调
            user32.KillTimer(hwnd, tid)
            with self._payload_lock:
                cb = self._timer_cbs.pop(tid, None)
            if cb:
                try:
                    cb()
                except Exception:  # noqa: BLE001 —— 轮询失败绝不影响输入
                    _log("timer cb fail tid=%s" % tid)
            return 0
        if msg == WM_MOUSEACTIVATE:
            return MA_NOACTIVATE
        if msg == WM_MOUSEMOVE:
            # 可点行手型光标（行带点选为主的可发现性；▸ 同款）
            x = wintypes.SHORT(lp & 0xFFFF).value
            y = wintypes.SHORT((lp >> 16) & 0xFFFF).value
            hit = any(x1 <= x < x2 and y1 <= y < y2
                      for x1, y1, x2, y2, _ in self._clicks)
            user32.SetCursor(user32.LoadCursorW(None, 32649 if hit else 32512))
            return 0
        if msg == WM_LBUTTONDOWN:
            # 可点行（▸ 翻页）鼠标点选：命中回调在 UI 线程执行。
            # 纪律：翻页只动页码+刷窗，不碰组合串/commit（编辑会话属按键
            # 线程）。回调闭包绑最后渲染本窗的服务实例，实例已亡则吞掉
            #（同 timer cb）。
            x = wintypes.SHORT(lp & 0xFFFF).value
            y = wintypes.SHORT((lp >> 16) & 0xFFFF).value
            # _clicks 为 5 元组 (x1,y1,x2,y2,action)：此前按 2 元组解包，
            # 每次点击在 wndproc 里 ValueError（ctypes 回调吞栈、pythonw
            # 无 stderr）→ 翻页点选自 e25db8f 起实机从未生效（11-22
            # 主人冒烟定位）。命中后回调仍在 UI 线程执行。
            for x1, y1, x2, y2, cb in self._clicks:
                if x1 <= x < x2 and y1 <= y < y2:
                    try:
                        cb()
                    except Exception:  # noqa: BLE001 —— 点选失败绝不影响输入
                        _log("click cb fail")
                    break
            return 0
        if msg == WM_PAINT:
            self._on_paint(hwnd)
            return 0
        if msg == WM_ERASEBKGND:
            return 1
        return user32.DefWindowProcW(hwnd, msg, wp, lp)

    # ---- 对外接口（任意线程调用）----
    def show(self, pinyin, items):
        # items: [(label, text, action)]；label 为选字键（'1'-'9','0'）。
        # action 非 None 的行（▸ 翻页行）可点选，回调在 UI 线程执行。
        if not self._hwnd:
            return
        with self._payload_lock:
            self._payload = (pinyin, list(items))
        user32.PostMessageW(self._hwnd, WM_APP_SHOW, 0, 0)

    def hide(self):
        if self._hwnd:
            user32.PostMessageW(self._hwnd, WM_APP_HIDE, 0, 0)

    def _s(self, v):
        # 逻辑 px（96 DPI 基准）→ 物理 px；度量随窗口 DPI 缩放
        return max(1, round(v * self._scale))

    def _work_cap(self):
        # 窗口最大宽（逻辑 px）：所在显示器工作区物理宽 → 逻辑换算，
        # 留贴边余量；查询失败退 1280（200% 屏约半幅）
        try:
            mon = user32.MonitorFromWindow(self._hwnd, 2)  # NEAREST
            mi = _MONITORINFO()
            mi.cbSize = ctypes.sizeof(mi)
            if mon and user32.GetMonitorInfoW(mon, ctypes.byref(mi)):
                w_phys = mi.rcWork.right - mi.rcWork.left
                return max(self._s(400), int(w_phys / self._scale) - self._s(40))
        except Exception:  # noqa: BLE001 —— UI 失败绝不影响输入
            pass
        return self._s(1280)

    def arm_poll(self, delay_ms, cb, tid=1):
        # 单发定时器；cb 在 UI 线程回调（SetTimer 跨线程安全，WM_TIMER
        # 投递到窗口所属线程的消息队列）。tid 1=重排轮询 2=A22 筛选轮询
        # 3=toast 4=语音轮询/瞬态收起 6=语音错误卡自收
        with self._payload_lock:
            self._timer_cbs[tid] = cb
        if self._hwnd:
            user32.SetTimer(self._hwnd, tid, int(delay_ms), None)

    def cancel_poll(self, tid=1):
        with self._payload_lock:
            self._timer_cbs.pop(tid, None)
        if self._hwnd:
            user32.KillTimer(self._hwnd, tid)

    # ---- 布局（UI 线程）----
    def _on_show(self):
        with self._payload_lock:
            payload = self._payload
        if not payload:
            return
        pinyin, items = payload
        if not items:
            user32.ShowWindow(self._hwnd, 0)
            return

        hdc = user32.GetDC(self._hwnd)
        f_num = _make_font(self._s(12))
        f_cand = _make_font(self._s(15))
        py_w = _text_w(hdc, f_num, pinyin) if pinyin else 0
        # 分组：词库(数字/空标签) / 翻页行(▸)。
        # 历史注记：AI 行带（⇥ 续写，pill 底 + 分隔线）已随 A14 撤除。
        dict_laid, page_it = [], None
        for label, text, action in items:
            wnum = _text_w(hdc, f_num, label + " ")
            wcand = _text_w(hdc, f_cand, text)
            it = (label, text, action, wnum + wcand + self._s(20))
            if label == "\u25b8":
                page_it = it
            else:
                dict_laid.append(it)
        gdi32.DeleteObject(f_num)
        gdi32.DeleteObject(f_cand)
        user32.ReleaseDC(self._hwnd, hdc)

        # 行宽预算按所在屏幕工作区自适应；词库 10 列网格（10 条一行，
        # 窄屏单行超预算时流式折行兜底），▸ 翻页行独立成行。
        cap = self._work_cap()      # 窗口最大宽（逻辑 px）
        budget = cap - self._s(24)  # 行内容预算（两侧留白）
        rows = []
        for k in range(0, len(dict_laid), DICT_COLS):
            cur, cur_w = [], 0
            for it in dict_laid[k:k + DICT_COLS]:
                if cur and cur_w + it[3] > budget:
                    rows.append(cur)
                    cur, cur_w = [], 0
                cur.append(it)
                cur_w += it[3]
            if cur:
                rows.append(cur)
        if page_it:
            # ▸ 翻页行跟在词库行末尾同排；真放不下（窄屏）才回退另起一行
            if rows and sum(it[3] for it in rows[-1]) + page_it[3] <= budget:
                rows[-1].append(page_it)
            else:
                rows.append([page_it])
        max_w = max((sum(it[3] for it in row) for row in rows), default=0)

        pad = self._s(12)
        py_h = self._s(22) if pinyin else 0
        row_h = self._s(30)
        w = min(max(max_w, py_w) + pad * 2, cap)
        h = py_h + len(rows) * row_h + pad

        layout = []
        clicks = []   # (x1, y1, x2, y2, action)：可点行命中矩形
        y = pad + py_h
        for row in rows:
            x = pad
            for num, text, action, witem in row:
                layout.append([x, y, num, text, False, witem])
                if action is not None:
                    clicks.append((x - self._s(4), y,
                                   x - self._s(4) + witem - self._s(12),
                                   y + row_h, action))
                x += witem
            y += row_h
        if layout:
            layout[0][4] = True  # 页内首选高亮
        with self._payload_lock:
            self._layout = layout
            self._geom = (w, h, pad, py_h, row_h, pinyin)
            self._clicks = clicks

        x, y2 = self._caret_pos(w, h)
        _log("place x=%s y=%s win=%dx%d anchor=%r"
             % (x, y2, w, h, self._anchor))
        user32.SetWindowPos(self._hwnd, -1, x, y2, w, h,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW)
        user32.InvalidateRect(self._hwnd, None, True)

    def set_anchor(self, rect):
        # DLL 按键 RPC 捎带的插入符矩形（GetTextExt 物理屏幕坐标，x/y 为
        # 底线左端）。只在带字段的按键消息里刷新；缺席（init/onActivate 等
        # 非键消息）保留旧值，供重排轮询在无新键时复用。
        if rect:
            self._anchor = rect
            _log("anchor x=%s y=%s w=%s h=%s"
                 % (rect.get("x"), rect.get("y"),
                    rect.get("w"), rect.get("h")))

    def _caret_pos(self, w, h):
        pt = None
        r = self._anchor
        if r:
            # TSF 直出光标矩形：Chromium 系宿主（微信/Electron 等）自绘
            # 插入符、无系统 caret，GetGUIThreadInfo 拿不到，此矩形是
            # 它们唯一的定位来源。已换算物理像素，本窗 PMv2 直接落位。
            pt = (r["x"], r["y"] + self._s(4))
        if pt is None:
            gi = _GUITHREADINFO()
            gi.cbSize = ctypes.sizeof(gi)
            if user32.GetGUIThreadInfo(0, ctypes.byref(gi)) and gi.hwndCaret:
                p = wintypes.POINT(gi.rcCaret.left, gi.rcCaret.bottom)
                # 宿主插入符逻辑坐标 → 物理屏幕坐标：PMv2 宿主为恒等，
                # DPI 无感知宿主按其虚拟化比例换算，保证本窗口（PMv2）
                # 定位不漂移。
                user32.ClientToScreen(gi.hwndCaret, ctypes.byref(p))
                try:
                    user32.LogicalToPhysicalPointForPerMonitorDPI(
                        gi.hwndCaret, ctypes.byref(p))
                except Exception:  # noqa: BLE001
                    pass
                pt = (p.x, p.y + self._s(4))
        if pt is None:
            mi = _MONITORINFO()
            mi.cbSize = ctypes.sizeof(mi)
            mon = user32.MonitorFromWindow(self._hwnd, 1)  # PRIMARY
            user32.GetMonitorInfoW(mon, ctypes.byref(mi))
            pt = ((mi.rcWork.left + mi.rcWork.right) // 2 - w // 2,
                  mi.rcWork.bottom - h - 60)
        # 夹进最近显示器工作区
        mi = _MONITORINFO()
        mi.cbSize = ctypes.sizeof(mi)
        mon = user32.MonitorFromPoint(wintypes.POINT(pt[0], pt[1]), 2)  # NEAREST
        if user32.GetMonitorInfoW(mon, ctypes.byref(mi)):
            nx, ny = pt
            if nx + w > mi.rcWork.right:
                nx = mi.rcWork.right - w - 4
            if nx < mi.rcWork.left:
                nx = mi.rcWork.left + 4
            if ny + h > mi.rcWork.bottom:
                ny = mi.rcWork.bottom - h - 4
            if ny < mi.rcWork.top:
                ny = mi.rcWork.top + 4
            pt = (nx, ny)
        return pt

    # ---- 绘制（UI 线程）----
    def _on_paint(self, hwnd):
        ps = _PAINTSTRUCT()
        hdc = user32.BeginPaint(hwnd, ctypes.byref(ps))
        with self._payload_lock:
            layout = [list(it) for it in self._layout]
            geom = self._geom
        rc = wintypes.RECT(0, 0, 0, 0)
        user32.GetClientRect(hwnd, ctypes.byref(rc))
        bg = gdi32.CreateSolidBrush(COLOR_BG)
        user32.FillRect(hdc, ctypes.byref(rc), bg)
        gdi32.DeleteObject(bg)
        if not geom:
            user32.EndPaint(hwnd, ctypes.byref(ps))
            return
        w, h, pad, py_h, row_h, pinyin = geom
        # 1px 描边
        pen = gdi32.CreatePen(0, 1, COLOR_BORDER)
        old_pen = gdi32.SelectObject(hdc, pen)
        old_brush = gdi32.SelectObject(hdc, gdi32.GetStockObject(5))
        gdi32.Rectangle(hdc, 0, 0, w, h)
        gdi32.SelectObject(hdc, old_pen)
        gdi32.SelectObject(hdc, old_brush)
        gdi32.DeleteObject(pen)
        gdi32.SetBkMode(hdc, 1)  # TRANSPARENT
        # 拼音行（页码不再进拼音行，由翻页行"下一页（N/M）"承载，Linux 同款）
        if pinyin and py_h:
            f_py = _make_font(self._s(12))
            gdi32.SelectObject(hdc, f_py)
            gdi32.SetTextColor(hdc, COLOR_PY)
            r = wintypes.RECT(pad, self._s(2), w - pad, self._s(2) + py_h)
            user32.DrawTextW(hdc, pinyin, -1, ctypes.byref(r),
                             DT_DRAWFLAGS)
            gdi32.DeleteObject(f_py)
        # 候选项：序号灰 + 文本浅白，页首选蓝底白字。
        # 历史注记：AI 行带条目的 pill 底/分隔线绘制已随 A14 撤除。
        f_num = _make_font(self._s(12))
        f_cand = _make_font(self._s(15))
        for x, y, num, text, hi, witem in layout:
            if hi:
                brush = gdi32.CreateSolidBrush(COLOR_HL_BG)
                rr = wintypes.RECT(x - self._s(4), y + self._s(1),
                                   x - self._s(4) + witem - self._s(12),
                                   y + row_h - self._s(1))
                user32.FillRect(hdc, ctypes.byref(rr), brush)
                gdi32.DeleteObject(brush)
            wn = _text_w(hdc, f_num, num + " ")
            gdi32.SelectObject(hdc, f_num)
            gdi32.SetTextColor(hdc, COLOR_WHITE if hi else COLOR_NUM)
            r = wintypes.RECT(x, y, x + wn, y + row_h)
            user32.DrawTextW(hdc, num + " ", -1, ctypes.byref(r),
                             DT_DRAWFLAGS)
            gdi32.SelectObject(hdc, f_cand)
            gdi32.SetTextColor(hdc, COLOR_WHITE if hi else COLOR_TEXT)
            r2 = wintypes.RECT(x + wn, y, w - pad, y + row_h)
            user32.DrawTextW(hdc, text, -1, ctypes.byref(r2),
                             DT_DRAWFLAGS | DT_END_ELLIPSIS)
        gdi32.DeleteObject(f_num)
        gdi32.DeleteObject(f_cand)
        user32.EndPaint(hwnd, ctypes.byref(ps))


# ---- 语音悬浮胶囊（A27 修订版，2026-12-20；12-21 主人复核收敛）----
# 主人拍板：①形态=悬浮胶囊（底部居中距底 80 逻辑px），不是候选窗字符画
# （第一版字符画被否）；②**黑色系，不要绿色**（主人偏好，见颜色表）；
# ③小型化（初版 64 逻辑px 高、~650 宽被否「太大」）；④稳定不闪（初版每
# 次轮询重设 region+位置+直接画屏 DC，被否「一直闪烁」）；⑤结束即收，
# 不挂 ✓ 残留。独立自绘顶层窗：GDI+ 抗锯齿画形状（内存 DC 整帧 BitBlt），
# GDI 画文字；动效=40ms 重挂定时器（tid=5，与 _CandWindow 单发轮询不同
# 语义：只重画不杀）。状态机：recording=话筒圆钮+呼吸圈+波形+计时+Esc
# 提示 / processing=话筒灰+识别中+partial 次行 / error=✗ 红字+原因
# （2s 自收）。录音中点胶囊=停止，✗ 提示期点击=收起（_click_cb 服务注入）。
# GDI+ 载入失败 → get()=None，服务退化为候选窗文字浮标，语音功能不依赖本窗。
CAP_BG = 0xFF1C1C1E          # 胶囊底（近黑）
CAP_MIC_ON = 0xFF48484A      # 录音中话筒圆钮（深灰）
CAP_MIC_OFF = 0xFF3A3A3C     # 非录音态圆钮（更暗）
CAP_RING = 0x22FFFFFF        # 呼吸圈（低 alpha 白）
CAP_BAR = 0xFFD8D8DC         # 波形竖条（浅灰白）
CAP_GLYPH_ON = 0xFFF2F2F7    # 话筒白 glyph
CAP_GLYPH_OFF = 0xFF98989E
CAP_C_TEXT = 0x00E7E5E5      # GDI COLORREF：主文本（BGR）
CAP_C_SUB = 0x009E9898       # 副文本灰（本地/计时/Esc 提示）
CAP_C_ERR = 0x006B6BFF       # 错误红（唯一功能色）

# 语音上屏编辑窗（2026-12-21）配色/样式常量
EDT_BG = 0x001C1C1E          # 窗底（近黑，同胶囊色系；BGR）
EDT_BORDER = 0x00555555      # 1px 描边
EDT_C_TEXT = 0x00E7E5E5      # 主文本/EDIT 前景（浅灰白，BGR）
EDT_C_SUB = 0x009E9898       # 页脚目标窗标题灰
ES_MULTILINE = 0x0004
ES_AUTOVSCROLL = 0x0040
ES_WANTRETURN = 0x1000
WS_CHILD = 0x40000000
WS_VISIBLE = 0x10000000
WS_VSCROLL = 0x00200000
GWL_WNDPROC = -4
WM_SETFONT = 0x0030
WM_KEYDOWN = 0x0100
WM_CHAR = 0x0202
WM_COMMAND = 0x0111
WM_CTLCOLOREDIT = 0x0133
DT_CENTER = 0x0001

_gp = None
_gp_token = ctypes.c_void_p()


class _GpStartupInput(ctypes.Structure):
    _fields_ = [("version", ctypes.c_uint32), ("cb", ctypes.c_void_p),
                ("no_bg", wintypes.BOOL), ("no_codec", wintypes.BOOL)]


def _gdiplus():
    # 进程内一次（失败置 False 不重试；Win10+ 实际不会失败）
    global _gp
    if _gp is None:
        try:
            gp = ctypes.WinDLL("gdiplus")
            si = _GpStartupInput(1, None, False, False)
            if gp.GdiplusStartup(ctypes.byref(_gp_token),
                                 ctypes.byref(si), None) == 0:
                _gp = gp
            else:
                _gp = False
        except Exception:  # noqa: BLE001
            _gp = False
    return _gp


class _VoiceCapsule:
    _lock = threading.Lock()
    _inst = None

    @classmethod
    def get(cls):
        with cls._lock:
            if cls._inst is None:
                try:
                    cls._inst = _VoiceCapsule()
                except Exception:  # noqa: BLE001 —— UI 失败绝不影响输入
                    _log("voice capsule init fail")
                    cls._inst = False  # False=不再重试，get 返回 None 走退化
            return cls._inst or None

    def __init__(self):
        if not _gdiplus():
            raise OSError("gdiplus unavailable")
        self._state = None   # recording|processing|done|error|None
        self._partial = ""
        self._head = ""      # done/error 单行文本
        self._elapsed = 0
        self._max_ms = 180000
        self._levels = []    # poll 电平历史（波形数据，本窗自持）
        self._last_poll = 0.0
        self._anim = False
        self._cur_size = None   # 当前物理尺寸（region/位置只在变化时重设）
        self._layout_key = None  # (state, partial)：没变就不重排（防闪根源）
        self._wa = None          # 会话冻结的显示器工作区（开录那刻定）
        self.click_cb = None  # 录音中点击=停止；提示期点击=收起（服务注入）
        # 会话终结代（#32）：end_session 每次 +1；会话态展示 SHOW 携带提交时
        # 快照，UI 线程按「快照 < 终结代 = 迟到展示」裁决丢弃——终结与展示
        # 跨线程 PostMessage 的入队顺序不再影响结果
        self._epoch = 0
        self._timer_cbs = {}  # tid=4 语音轮询（终结收口杀）/tid=6 错误卡自收
                              # （单发；终结不杀、新会话开录取消）
        self._payload_lock = threading.Lock()
        self._hwnd = None
        self._ready = threading.Event()
        self._wndproc_ref = WNDPROC(self._wndproc)
        threading.Thread(target=self._run, daemon=True,
                         name="lingxi-voicecap").start()
        self._ready.wait(2)
        if not self._hwnd:
            raise OSError("capsule window init fail")

    # ---- UI 线程 ----
    def _run(self):
        self._scale = 1.0
        try:
            user32.SetThreadDpiAwarenessContext(
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        except Exception:  # noqa: BLE001
            pass
        wc = _WNDCLASSEXW()
        wc.cbSize = ctypes.sizeof(wc)
        wc.lpfnWndProc = self._wndproc_ref
        wc.hInstance = ctypes.windll.kernel32.GetModuleHandleW(None)
        wc.lpszClassName = "LingxiVoiceCap"
        wc.hCursor = user32.LoadCursorW(None, 32512)
        if not user32.RegisterClassExW(ctypes.byref(wc)):
            self._ready.set()
            return
        hwnd = user32.CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            "LingxiVoiceCap", None, WS_POPUP,
            0, 0, 10, 10, None, None, wc.hInstance, None)
        if not hwnd:
            self._ready.set()
            return
        self._hwnd = hwnd
        try:
            self._scale = (user32.GetDpiForWindow(hwnd) or 96) / 96.0
        except Exception:  # noqa: BLE001
            pass
        pref = ctypes.c_int(DWMWCP_DONOTROUND)
        # 胶囊是 region 裁出的果冻形：DWM 圆角偏好会沿**窗口矩形**画一圈
        # Win11 亮边框——胶囊四角外露出方形亮框（12-21 主人报「最外圈
        # 一层明显的方框」），关掉 DWM 圆角、纯 region 裁形才全透明
        dwmapi.DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE,
                                     ctypes.byref(pref), 4)
        self._ready.set()
        msg = wintypes.MSG()
        while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
            user32.TranslateMessage(ctypes.byref(msg))
            user32.DispatchMessageW(ctypes.byref(msg))

    def _wndproc(self, hwnd, msg, wp, lp):
        if msg == WM_APP_SHOW:
            self._on_show(wp, lp)  # wp=会话代快照 lp=1 终态卡（error，不裁决）
            return 0
        if msg == WM_APP_HIDE:
            # 语音会话终结收口（#32）：wp=终结代（0=显式隐藏请求：点击收起/
            # 自收到点）。tid=4 轮询在这里杀（UI 线程兜住终结与 arm_poll 的
            # 交错：SetTimer 晚于 end_session 的锁内摘除时由这里补杀）。
            # wp>0 且当前 error 态 = 终结收口迟到而错误卡在屏：跳过收窗——
            # 否则错误提示被迟到的终结闪没（#32 竞态另一半），寿命归 tid=6
            with self._payload_lock:
                if wp > self._epoch:
                    self._epoch = wp
                self._timer_cbs.pop(4, None)
                keep = bool(wp) and self._state == "error"
            user32.KillTimer(hwnd, 4)
            user32.KillTimer(hwnd, 5)  # 动效帧停（error 卡静态，keep 也要停）
            if not keep:
                user32.ShowWindow(hwnd, 0)
                self._cur_size = None
                self._layout_key = None
                self._wa = None  # 会话布局态清零（下一会话重新冻结显示器）
            with self._payload_lock:
                self._levels = []  # 波形历史清零（新会话不带上一会话尾巴）
            return 0
        if msg == WM_TIMER:
            if wp == 5:
                # 动效帧：只重画不杀（呼吸圈/波形滚动/识别三点）
                user32.InvalidateRect(hwnd, None, False)
                return 0
            user32.KillTimer(hwnd, wp)  # tid=4 单发轮询/收起
            with self._payload_lock:
                cb = self._timer_cbs.pop(wp, None)
            if cb:
                try:
                    cb()
                except Exception:  # noqa: BLE001
                    _log("cap timer cb fail tid=%s" % wp)
            return 0
        if msg == WM_MOUSEACTIVATE:
            return MA_NOACTIVATE
        if msg == WM_LBUTTONDOWN:
            cb = self.click_cb
            if cb:
                try:
                    cb()
                except Exception:  # noqa: BLE001
                    _log("cap click cb fail")
            return 0
        if msg == WM_PAINT:
            self._on_paint(hwnd)
            return 0
        if msg == WM_ERASEBKGND:
            return 1
        return user32.DefWindowProcW(hwnd, msg, wp, lp)

    # ---- 对外接口（任意线程）----
    def show_recording(self, elapsed_ms, max_ms, level):
        with self._payload_lock:
            self._levels.append(level)
            if len(self._levels) > 40:
                del self._levels[:-40]
            self._last_poll = time.time()
            self._elapsed = int(elapsed_ms)
            self._max_ms = int(max_ms)
            first = self._state != "recording"
            self._state = "recording"
        if first:
            _log("cap recording")
        self._refresh(True)

    def show_processing(self, partial):
        with self._payload_lock:
            self._state = "processing"
            self._partial = partial or ""
        _log("cap processing")
        self._refresh(True)

    def show_error(self, err):
        with self._payload_lock:
            self._state = "error"
            self._head = err or ""
        _log("cap error: %s" % (err or ""))
        self._refresh(False, final=True)  # 终态卡：终结不裁决（见 _show_stale）

    def hide(self):
        if self._hwnd:
            user32.PostMessageW(self._hwnd, WM_APP_HIDE, 0, 0)

    def end_session(self):
        # 会话终结收口（#32，2026-12-22）：key 线程不再直接 KillTimer——
        # 锁内摘 tid=4 回调 + 推进终结代后只发一条 HIDE(代)，收尾（杀轮询
        # timer/收窗）由 UI 线程按队列执行；poll 线程迟到的会话态 SHOW 带
        # 旧代快照，被 _on_show 裁决丢弃。tid=4 的 KillTimer 留给
        # WM_APP_HIDE 处理（兜住与 arm_poll 的交错：SetTimer 晚于摘除时
        # 由 UI 线程补杀）
        with self._payload_lock:
            self._timer_cbs.pop(4, None)
            self._epoch += 1
            ep = self._epoch
        if self._hwnd:
            user32.PostMessageW(self._hwnd, WM_APP_HIDE, ep, 0)

    def _show_stale(self, ep, final):
        # 迟到的会话态展示判定（#32）：快照代 < 当前终结代 = 会话已终结后
        # 的迟到展示（poll 尾段与 key 线程终结跨线程交错的 PostMessage
        # 乱序），丢弃——否则已收的胶囊以录音态重开且无人轮询（点胶囊可收
        # 的残留）。UI 线程裁决，与入队顺序无关；终态卡（error，final=1）
        # 不裁决——终结不压制错误提示。
        return not final and ep < self._epoch

    def arm_poll(self, delay_ms, cb, tid=4):
        # 单发定时器（同 _CandWindow 语义）：tid=4 语音轮询 / tid=6 错误卡自收
        with self._payload_lock:
            self._timer_cbs[tid] = cb
        if self._hwnd:
            user32.SetTimer(self._hwnd, tid, int(delay_ms), None)

    def cancel_poll(self, tid=4):
        with self._payload_lock:
            self._timer_cbs.pop(tid, None)
        if self._hwnd:
            user32.KillTimer(self._hwnd, tid)

    def _refresh(self, anim, final=False):
        with self._payload_lock:
            self._anim = anim
            ep = self._epoch  # 快照终结代：迟到的会话态 SHOW 由 UI 线程裁决
        if self._hwnd:
            user32.PostMessageW(self._hwnd, WM_APP_SHOW, ep,
                                1 if final else 0)

    def _s(self, v):
        return max(1, round(v * self._scale))

    # ---- 布局（UI 线程）----
    def _on_show(self, ep, final):
        if self._show_stale(ep, final):
            return  # 迟到的会话态展示：会话已终结（#32）
        with self._payload_lock:
            state, partial, head = self._state, self._partial, self._head
            elapsed = self._elapsed
            anim = self._anim
        if not state:
            user32.ShowWindow(self._hwnd, 0)
            return
        # 布局门：状态/文本没变就不重排（录音轮询 300ms 每拍都来）。重排里
        # 的 SetWindowRgn 每拍整窗重组、肉眼闪烁（12-21 主人报「一直闪烁」
        # 的根源①），尺寸不变时只交给动效帧重画。head 入键：连续两个不同
        # 错误文案（state/partial 相同）也要重绘（审查 #7）
        key = (state, partial, head)
        if key == self._layout_key and self._cur_size:
            if anim:
                user32.SetTimer(self._hwnd, 5, 40, None)
            return
        self._layout_key = key
        s = self._scale
        lw = lh = 0  # 逻辑 px
        self._zones = {}
        hdc = user32.GetDC(self._hwnd)
        try:
            if state == "recording":
                # [pad 话筒钮 正在听… | 波形区 | 计时 Esc 提示 pad]
                # 12-21 再缩短：去「本地/云端」标签、计时只显示已讲
                f14, f11 = _make_font(round(14 * s)), _make_font(round(11 * s))
                x = 10 + 34 + 8
                # 实测量的是物理像素（字体按 s 放大），除回 s 归逻辑口径——
                # 否则 lw 再乘 s 时二次缩放，高 DPI 下胶囊虚宽大留白（审查 #4）
                tw1 = _text_w(hdc, f14, "正在听…") / s
                tw3 = _text_w(hdc, f11, "0:00") / s + 6  # 数字宽裕量
                tw4 = _text_w(hdc, f11, "Esc 取消") / s
                bars = 80
                lw = x + tw1 + 10 + bars + 8 + tw3 + 6 + tw4 + 10
                lh = 46
                self._zones = {"bars_x": x + tw1 + 10,
                               "bars_w": bars,
                               "timer_x": x + tw1 + 10 + bars + 8,
                               "hint_x": x + tw1 + 10 + bars + 8 + tw3 + 6}
                gdi32.DeleteObject(f14)
                gdi32.DeleteObject(f11)
            elif state == "processing":
                # 整理卡=纯文字（12-21 主人定案）：小字「识别中…」+
                # 转写大字折行（≤3 行 ≈78 字），宽高按实测量
                disp = partial[:78] + ("…" if len(partial) > 78 else "")
                f11 = _make_font(round(11 * s))
                tw1 = _text_w(hdc, f11, "识别中…") / s
                gdi32.DeleteObject(f11)
                f14 = _make_font(round(14 * s))
                gdi32.SelectObject(hdc, f14)
                lw = max(200, min(24 + max(tw1, 280), 400))
                r = wintypes.RECT(round(12 * s), 0, round((lw - 12) * s), 0)
                user32.DrawTextW(hdc, disp, -1, ctypes.byref(r),
                                 DT_WORDBREAK | DT_CALCRECT)  # 折行实测高
                gdi32.DeleteObject(f14)
                lh = max(46, 8 + 16 + round(r.bottom / s) + 13)  # +13：绘制区
                # 上下留白余量（旧 +9 与 CALCRECT 只差 1 逻辑px，换行点漂移
                # 时末行可能被裁——审查 #8）
                self._zones["disp"] = disp
            else:  # error
                f13 = _make_font(round(13 * s))
                tw = _text_w(hdc, f13, "✗ " + head) / s
                gdi32.DeleteObject(f13)
                lw = min(10 + tw + 10, 360)
                lh = 42
        finally:
            user32.ReleaseDC(self._hwnd, hdc)
        w, h = max(50, round(lw * s)), round(lh * s)
        if (w, h) != self._cur_size:
            self._cur_size = (w, h)
            # 录音=果冻形（椭圆宽=高）；整理卡/错误卡=12 逻辑px 圆角
            rad = h if state == "recording" else self._s(24)
            rgn = gdi32.CreateRoundRectRgn(0, 0, w + 1, h + 1, rad, rad)
            if rgn:
                user32.SetWindowRgn(self._hwnd, rgn, True)  # 系统接管 region
        x, y = self._pos(w, h)
        user32.SetWindowPos(self._hwnd, -1, x, y, w, h,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW)
        user32.InvalidateRect(self._hwnd, None, False)
        if anim:
            user32.SetTimer(self._hwnd, 5, 40, None)
        else:
            user32.KillTimer(self._hwnd, 5)

    def _pos(self, w, h):
        # 底部居中距底 80 逻辑px（Linux kimpanel 胶囊同款）。显示器工作区
        # 按会话冻结（开录那刻的前台窗口所在屏）——中途前台变化不拖动
        # 胶囊（12-21「不稳定」修复②）
        if not self._wa:
            mi = _MONITORINFO()
            mi.cbSize = ctypes.sizeof(mi)
            mon = user32.MonitorFromWindow(user32.GetForegroundWindow(), 2) \
                or user32.MonitorFromWindow(self._hwnd, 1)
            if mon and user32.GetMonitorInfoW(mon, ctypes.byref(mi)):
                self._wa = (mi.rcWork.left, mi.rcWork.top,
                            mi.rcWork.right, mi.rcWork.bottom)
        if self._wa:
            l, t, r2, b = self._wa
            return ((l + r2) // 2 - w // 2, b - h - self._s(80))
        return (100, 100)

    # ---- 绘制（UI 线程）----
    def _on_paint(self, hwnd):
        ps = _PAINTSTRUCT()
        hdc = user32.BeginPaint(hwnd, ctypes.byref(ps))
        try:
            with self._payload_lock:
                state, head, partial = self._state, self._head, self._partial
                levels = list(self._levels)
                last_poll = self._last_poll
                elapsed, max_ms = self._elapsed, self._max_ms
            rc = wintypes.RECT()
            user32.GetClientRect(hwnd, ctypes.byref(rc))
            W, H = rc.right, rc.bottom
            if W <= 0 or H <= 0:
                return
            # 内存 DC 整帧绘制后一次 BitBlt——直接画屏 DC 在 40ms 动效下
            # 各形状先后上屏、肉眼闪烁（12-21 主人报「闪烁/不稳定」根源②）
            mem = gdi32.CreateCompatibleDC(hdc)
            bmp = gdi32.CreateCompatibleBitmap(hdc, W, H)
            old_bmp = gdi32.SelectObject(mem, bmp)
            try:
                gp = _gdiplus()
                g = ctypes.c_void_p()
                if gp and gp.GdipCreateFromHDC(mem, ctypes.byref(g)) == 0:
                    gp.GdipSetSmoothingMode(g, 2)  # SmoothingModeAntiAlias
                    try:
                        self._paint_shapes(gp, g, state, W, H,
                                           levels, last_poll, elapsed)
                    finally:
                        gp.GdipDeleteGraphics(g)
                self._paint_text(mem, state, head, partial, W, H,
                                 elapsed, max_ms)
                gdi32.BitBlt(hdc, 0, 0, W, H, mem, 0, 0, 0x00CC0020)  # SRCCOPY
            finally:
                gdi32.SelectObject(mem, old_bmp)
                gdi32.DeleteObject(bmp)
                gdi32.DeleteDC(mem)
        finally:
            user32.EndPaint(hwnd, ctypes.byref(ps))

    def _fill_round(self, gp, g, brush, x, y, w, h, r):
        path = ctypes.c_void_p()
        if gp.GdipCreatePath(0, ctypes.byref(path)) != 0:  # Alternate
            return
        r2 = 2 * r
        gp.GdipAddPathArcI(path, x, y, r2, r2,
                           ctypes.c_float(180), ctypes.c_float(90))
        gp.GdipAddPathArcI(path, x + w - r2, y, r2, r2,
                           ctypes.c_float(270), ctypes.c_float(90))
        gp.GdipAddPathArcI(path, x + w - r2, y + h - r2, r2, r2,
                           ctypes.c_float(0), ctypes.c_float(90))
        gp.GdipAddPathArcI(path, x, y + h - r2, r2, r2,
                           ctypes.c_float(90), ctypes.c_float(90))
        gp.GdipClosePathFigure(path)  # 导出名（GdipCloseFigure 不存在）
        gp.GdipFillPath(g, brush, path)
        gp.GdipDeletePath(path)

    def _paint_shapes(self, gp, g, state, W, H, levels, last_poll, elapsed):
        s = self._s
        brush = ctypes.c_void_p()
        pen = ctypes.c_void_p()

        def solid(argb):
            # ARGB 常 >0x7FFFFFFF：不包 c_uint32 会按 32 位有符号溢出
            gp.GdipCreateSolidFill(ctypes.c_uint32(argb), ctypes.byref(brush))
            return brush

        # 铺底（窗口已按胶囊 region 裁形，圆角来自 region）
        b = solid(CAP_BG)
        gp.GdipFillRectangleI(g, b, 0, 0, W, H)
        gp.GdipDeleteBrush(b)
        if state == "recording":
            d = s(34)
            cx = s(10) + d // 2
            cy = H // 2
            # 呼吸圈：慢 sine 底呼吸 + 音量增益（弱音也活）
            lvl = levels[-1] if levels else 0.0
            breath = int(s(1.5) * (1 + math.sin(time.time() * 2.62))
                         + min(1.0, lvl * 4.0) * s(3))
            b = solid(CAP_RING)
            gp.GdipFillEllipseI(g, b, cx - d // 2 - breath,
                                cy - d // 2 - breath, d + 2 * breath,
                                d + 2 * breath)
            gp.GdipDeleteBrush(b)
            b = solid(CAP_MIC_ON)
            gp.GdipFillEllipseI(g, b, cx - d // 2, cy - d // 2, d, d)
            gp.GdipDeleteBrush(b)
            # 话筒 glyph（形状画，不赌 emoji 字体）：头=竖胶囊+弧支架+杆+底座
            b = solid(CAP_GLYPH_ON)
            # 平板 API 画笔=GdipCreatePen1（GdipCreatePen 不导出）；unit=0 世界坐标
            gp.GdipCreatePen1(ctypes.c_uint32(CAP_GLYPH_ON),
                              ctypes.c_float(max(1.5, s(1.5))),
                              ctypes.c_int(0), ctypes.byref(pen))
            self._fill_round(gp, g, b, cx - s(4), cy - s(12), s(9), s(15),
                             s(4))
            gp.GdipDrawArcI(g, pen, cx - s(7), cy - s(6), s(14), s(12),
                            ctypes.c_float(0), ctypes.c_float(180))
            gp.GdipDrawLineI(g, pen, cx, cy + s(6), cx, cy + s(9))
            gp.GdipDrawLineI(g, pen, cx - s(4), cy + s(9), cx + s(4),
                             cy + s(9))
            gp.GdipDeleteBrush(b)
            gp.GdipDeletePen(pen)
            # 波形竖条：poll 电平历史 + 时间插值平滑右移，滚动峰值归一
            zones = getattr(self, "_zones", {})
            bx = s(zones.get("bars_x", 90))
            bw_zone = s(zones.get("bars_w", 110))
            step, bw = s(5), s(3)
            max_h, min_h = s(20), s(2)
            if levels:
                frac = min(1.2, (time.time() - last_poll) / 0.3)
                peak = max([abs(v) for v in levels[-30:]] + [0.12])
                n = bw_zone // step + 2
                for i in range(n):
                    p = i + frac
                    i0 = int(p)
                    a = levels[-1 - i0] if i0 < len(levels) else 0.0
                    bv = levels[-2 - i0] if i0 + 1 < len(levels) else 0.0
                    v = a + (bv - a) * (p - i0)
                    hn = min(1.0, v / peak) ** 0.6
                    bh = int(min_h + hn * (max_h - min_h))
                    x = bx + bw_zone - int(p * step) - bw
                    if x < bx - step:
                        break
                    b = solid(CAP_BAR)
                    self._fill_round(gp, g, b, x, H // 2 - bh // 2, bw, bh,
                                     bw // 2)
                    gp.GdipDeleteBrush(b)
        elif state == "processing":
            pass  # 整理卡=纯文字（12-21 主人定案），形状只铺胶囊底
        # error：纯文字行（✗ 红），无形状

    def _paint_text(self, hdc, state, head, partial, W, H, elapsed, max_ms):
        gdi32.SetBkMode(hdc, 1)  # TRANSPARENT
        s = self._scale
        zones = getattr(self, "_zones", {})

        def f(px):
            return _make_font(round(px * s))

        r = wintypes.RECT(0, 0, 0, 0)
        if state == "recording":
            ft14, ft11 = f(14), f(11)
            gdi32.SelectObject(hdc, ft14)
            gdi32.SetTextColor(hdc, CAP_C_TEXT)
            r = wintypes.RECT(round((10 + 34 + 8) * s), 0, W, H)
            user32.DrawTextW(hdc, "正在听…", -1, ctypes.byref(r),
                             DT_SINGLELINE | DT_VCENTER | DT_NOCLIP)
            gdi32.SelectObject(hdc, ft11)
            gdi32.SetTextColor(hdc, CAP_C_SUB)
            em = int(elapsed)
            timer = "%d:%02d" % (em // 60000, em // 1000 % 60)
            r = wintypes.RECT(round(zones.get("timer_x", 220) * s), 0, W, H)
            user32.DrawTextW(hdc, timer, -1, ctypes.byref(r),
                             DT_SINGLELINE | DT_VCENTER | DT_NOCLIP)
            r = wintypes.RECT(round(zones.get("hint_x", 290) * s), 0, W, H)
            user32.DrawTextW(hdc, "Esc 取消", -1, ctypes.byref(r),
                             DT_SINGLELINE | DT_VCENTER | DT_NOCLIP)
            gdi32.DeleteObject(ft14)
            gdi32.DeleteObject(ft11)
        elif state == "processing":
            # 整理卡=纯文字。两种形态（2026-12-24 拆分）：
            # 无转写文字（本地识别默认关 → partial 恒空的常态）=独占态：
            # 单行「识别中…」上下左右居中（主人令），14px 主文本色与录音态
            # 「正在听…」同级；水平按最宽形「识别中...」预留定位——动画点
            # 增减时文字主体不左右抖动。
            # 有转写文字（本地识别开才可见）=小字头+转写大字折行（Linux 同款）
            ft14 = f(14)
            if not partial:
                gdi32.SelectObject(hdc, ft14)
                gdi32.SetTextColor(hdc, CAP_C_TEXT)
                dots = "识别中" + "." * (1 + int(time.time() * 2.5) % 3)
                w_max = _text_w(hdc, ft14, "识别中...")
                r = wintypes.RECT(round((W - w_max) / 2), 0,
                                  round((W + w_max) / 2), H)
                user32.DrawTextW(hdc, dots, -1, ctypes.byref(r),
                                 DT_SINGLELINE | DT_VCENTER | DT_NOCLIP)
            else:
                ft11 = f(11)
                gdi32.SelectObject(hdc, ft11)
                gdi32.SetTextColor(hdc, CAP_C_SUB)
                dots = "识别中" + "." * (1 + int(time.time() * 2.5) % 3)
                r = wintypes.RECT(round(12 * s), round(6 * s),
                                  round(W - 12 * s), round(22 * s))
                user32.DrawTextW(hdc, dots, -1, ctypes.byref(r),
                                 DT_SINGLELINE | DT_VCENTER | DT_NOCLIP)
                gdi32.SelectObject(hdc, ft14)
                gdi32.SetTextColor(hdc, CAP_C_TEXT)
                disp = zones.get("disp") or partial[:78]
                r = wintypes.RECT(round(12 * s), round(24 * s),
                                  round(W - 12 * s), H - round(8 * s))
                user32.DrawTextW(hdc, disp, -1, ctypes.byref(r),
                                 DT_WORDBREAK)
                gdi32.DeleteObject(ft11)
            gdi32.DeleteObject(ft14)
        else:  # error
            ft = f(13)
            gdi32.SelectObject(hdc, ft)
            gdi32.SetTextColor(hdc, CAP_C_ERR)
            r = wintypes.RECT(round(10 * self._scale), 0,
                              round(W - 10 * self._scale), H)
            txt = "✗ " + head
            user32.DrawTextW(hdc, txt, -1, ctypes.byref(r),
                             DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS)
            gdi32.DeleteObject(ft)


# ---- 语音上屏编辑窗（2026-12-21 主人提案定案）----
# 识别整理成功后不再直注入：先弹这个可编辑窗，主人改字/确认后 Enter 才注入
# **当时**的前台窗口。当日两起丢字事故的根治：①录音/整理期间切窗 → 前台
# 守卫把 260 字整段丢弃；②注入进不收键的窗口（控制台）33 字无声消失——
# 现在目标窗标题实时挂在页脚上，进错窗当场可见；文本没有任何静默丢弃路径
# （注入失败窗保留重试，Esc 才丢弃）。
# 全仓第一个**可聚焦**窗：现役胶囊/候选窗刻意 NOACTIVATE，本窗有意打破
# （焦点是编辑的前提）。骨架仍抄 _VoiceCapsule：单例 False 哨兵 / WNDPROC
# 防回收 / 独立 UI 线程泵 / PostMessage 跨线程 / SetTimer tid 规约。
# 文本区=子 EDIT 控件（系统原生接 IME，v1 用系统默认输入法改字，不做
# lingxi 自动激活）；Enter/Esc 在子类化 wndproc 里拦（32 位 python 用
# SetWindowLongW/CallWindowProcW，无 SetWindowLongPtrW）。
# tid：1=目标窗刷新（300ms 常驻，隐窗时杀）；2=单发延迟（隐窗后注入）。
class _VoiceEditor:
    _lock = threading.Lock()
    _inst = None

    @classmethod
    def get(cls):
        with cls._lock:
            if cls._inst is None:
                try:
                    cls._inst = _VoiceEditor()
                except Exception:  # noqa: BLE001 —— UI 失败绝不影响输入
                    _log("voice editor init fail")
                    cls._inst = False  # False=不再重试；调用侧走直注入降级
            return cls._inst or None

    @classmethod
    def peek(cls):
        # 不建窗的只读探测（2026-12-24 互斥守卫改用）：开关关时 _voice_start
        # 不得为查一次在屏态把整窗建起来（UI 线程白起）。仅已建实例才看
        # is_open——None（未建）/False（初始化失败哨兵）均=不在屏。
        inst = cls._inst
        return bool(inst) and inst.is_open()

    def __init__(self):
        self._text = ""
        self._on_confirm = None   # (edited_text) 注入回调（服务注入）
        self._on_cancel = None
        self._confirming = False  # Enter/按钮双触发与隐窗收尾竞态闸
        self._target = None       # 注入目标 hwnd（页脚展示+归还兜底）
        self._target_title = ""
        self._wa = None           # 弹窗冻结的目标显示器工作区（会话内不跳动）
        self._timer_cbs = {}      # tid=2 单发（同胶囊 4 语义）
        self._clicks = []         # 页脚 [上屏][取消] 命中矩形（UI 线程读写）
        self._edit = None
        self._edit_old = None     # 子 EDIT 原 wndproc 地址
        self._edit_old_proc = None  # 同地址的 WNDPROC 包装（CallWindowProc 用）
        self._font = None
        self._edit_brush = None
        self._layouting = False   # EN_CHANGE 防抖：程序化 SetWindowText 期间
                                  # 不触发 _refit（_on_show 布局序列）
        self._payload_lock = threading.Lock()
        self._hwnd = None
        self._ready = threading.Event()
        self._wndproc_ref = WNDPROC(self._wndproc)      # 显式包装 + 防回收
        self._editproc_ref = WNDPROC(self._edit_wndproc)  # 同上
        threading.Thread(target=self._run, daemon=True,
                         name="lingxi-voiceedit").start()
        self._ready.wait(2)
        if not self._hwnd or not self._edit:
            raise OSError("voice editor window init fail")

    # ---- UI 线程 ----
    def _run(self):
        self._scale = 1.0
        try:
            user32.SetThreadDpiAwarenessContext(
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        except Exception:  # noqa: BLE001
            pass
        wc = _WNDCLASSEXW()
        wc.cbSize = ctypes.sizeof(wc)
        wc.lpfnWndProc = self._wndproc_ref
        wc.hInstance = ctypes.windll.kernel32.GetModuleHandleW(None)
        wc.lpszClassName = "LingxiVoiceEdit"
        wc.hCursor = user32.LoadCursorW(None, 32512)
        if not user32.RegisterClassExW(ctypes.byref(wc)):
            self._ready.set()
            return
        # 可聚焦窗：无 WS_EX_NOACTIVATE（与胶囊/候选窗唯一分歧，有意为之）
        hwnd = user32.CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            "LingxiVoiceEdit", None, WS_POPUP,
            0, 0, 10, 10, None, None, wc.hInstance, None)
        if not hwnd:
            self._ready.set()
            return
        self._hwnd = hwnd
        self._edit_brush = gdi32.CreateSolidBrush(0x00252526)  # EDIT 底（BGR）
        # 子 EDIT：多行+滚动+Enter 换行许可（换行被子类化拦成上屏，Shift+Enter
        # 才落换行）。EDIT 系统原生接 IME——改字用系统默认输入法，零额外管线
        self._edit = user32.CreateWindowExW(
            0, "EDIT", None,
            WS_CHILD | WS_VISIBLE | ES_MULTILINE | ES_AUTOVSCROLL
            | WS_VSCROLL | ES_WANTRETURN,
            0, 0, 10, 10, hwnd, None, wc.hInstance, None)
        if not self._edit:
            self._ready.set()
            return
        # 滚动条暗色主题（默认亮色滑块与黑底冲突，主人 12-21 点名匹配 UI）：
        # 失败只是回退亮色条，不阻断
        try:
            ctypes.windll.uxtheme.SetWindowTheme(self._edit,
                                                 "DarkMode_Explorer", None)
        except Exception:  # noqa: BLE001
            _log("edit dark scrollbar theme fail")
        old = user32.SetWindowLongW(
            self._edit, GWL_WNDPROC,
            ctypes.cast(self._editproc_ref, ctypes.c_void_p).value or 0)
        self._edit_old = old
        self._edit_old_proc = WNDPROC(old)  # int → 函数指针 cast
        try:
            self._scale = (user32.GetDpiForWindow(hwnd) or 96) / 96.0
        except Exception:  # noqa: BLE001
            pass
        pref = ctypes.c_int(DWMWCP_ROUND)
        dwmapi.DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE,
                                     ctypes.byref(pref), 4)
        self._ready.set()
        msg = wintypes.MSG()
        while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
            user32.TranslateMessage(ctypes.byref(msg))
            user32.DispatchMessageW(ctypes.byref(msg))

    def _wndproc(self, hwnd, msg, wp, lp):
        if msg == WM_APP_SHOW:
            self._on_show()
            return 0
        if msg == WM_APP_HIDE:
            self._on_hide()
            return 0
        if msg == WM_TIMER:
            if wp == 1:  # 目标刷新常驻帧：只刷不杀（同胶囊 tid=5 语义）
                self._refresh_target()
                return 0
            user32.KillTimer(hwnd, wp)
            with self._payload_lock:
                cb = self._timer_cbs.pop(wp, None)
            if cb:
                try:
                    cb()
                except Exception:  # noqa: BLE001
                    _log("ed timer cb fail tid=%s" % wp)
            return 0
        if msg == WM_CTLCOLOREDIT:
            # 子 EDIT 配色（暗底浅字，黑色系）
            gdi32.SetBkColor(wp, 0x00252526)
            gdi32.SetTextColor(wp, EDT_C_TEXT)
            return self._edit_brush  # LRESULT=HBRUSH（c_longlong 出参口径）
        if msg == 0x02E0:  # WM_DPICHANGED：窗被定位/移动到另一 DPI 屏
            # 拒收 suggested rect（lp；DefWindowProc 默认按它 resize——跨屏
            # 时把我们刚设的尺寸按新旧 dpi 比例缩掉，2026-12-24 探针实测：
            # 200% 主屏定位→100% 副屏，252 物理→被缩 126）。尺寸自管：换
            # scale/字体后按当前文本同步重排（不走 _refit 闸）
            dpi_x = wp & 0xFFFF
            new_scale = (dpi_x or 96) / 96.0
            if abs(new_scale - self._scale) > 0.01:
                self._scale = new_scale
                if self._font:
                    gdi32.DeleteObject(self._font)
                self._font = _make_font(self._s(14))
                user32.SendMessageW(self._edit, WM_SETFONT, self._font, 1)
                self._wa = None  # 换屏重冻工作区
                self._freeze_wa()
                try:
                    self._relayout_now()
                except Exception:  # noqa: BLE001
                    _log("ed dpichanged relayout fail")
            return 0
        if msg == WM_COMMAND:
            # 子 EDIT EN_CHANGE → 编辑中自适应重排（2026-12-24 主人令）：
            # 改字后窗随内容长高/收回。HIWORD(wp)=通知码；lp=控件 hwnd
            if ((wp >> 16) & 0xFFFF) == 0x0300 and lp == self._edit:  # EN_CHANGE
                try:
                    self._refit()
                except Exception:  # noqa: BLE001 —— 重排失败不影响打字
                    _log("ed refit fail")
            return 0
        if msg == WM_MOUSEMOVE:
            x = wintypes.SHORT(lp & 0xFFFF).value
            y = wintypes.SHORT((lp >> 16) & 0xFFFF).value
            hit = any(x1 <= x < x2 and y1 <= y < y2
                      for x1, y1, x2, y2, _ in self._clicks)
            user32.SetCursor(user32.LoadCursorW(None, 32649 if hit else 32512))
            return 0
        if msg == WM_LBUTTONDOWN:
            x = wintypes.SHORT(lp & 0xFFFF).value
            y = wintypes.SHORT((lp >> 16) & 0xFFFF).value
            for x1, y1, x2, y2, cb in self._clicks:
                if x1 <= x < x2 and y1 <= y < y2:
                    try:
                        cb()
                    except Exception:  # noqa: BLE001
                        _log("ed click cb fail")
                    break
            return 0
        if msg == WM_PAINT:
            self._on_paint(hwnd)
            return 0
        if msg == WM_ERASEBKGND:
            return 1
        return user32.DefWindowProcW(hwnd, msg, wp, lp)

    def _edit_wndproc(self, hwnd, msg, wp, lp):
        # 子 EDIT 子类化：Enter=上屏（Shift+Enter 落换行）、Esc=取消。
        # GetKeyState 在本 UI 线程读实时键态，可靠。WM_CHAR \r 二道拦：
        # TranslateMessage 不看 wndproc 吃没吃 WM_KEYDOWN，仍会投 WM_CHAR，
        # 不拦会确认后残留一个换行
        if msg == WM_KEYDOWN:
            if wp == VK_RETURN:
                if not (user32.GetKeyState(VK_SHIFT) & 0x8000):
                    self._do_confirm()
                    return 0
            elif wp == VK_ESCAPE:
                self._do_cancel()
                return 0
        elif msg == WM_CHAR and wp == 0x0D:  # '\r'
            if not (user32.GetKeyState(VK_SHIFT) & 0x8000):
                return 0
        return user32.CallWindowProcW(self._edit_old_proc, hwnd, msg, wp, lp)

    # ---- 对外接口（任意线程）----
    def open(self, text, on_confirm, on_cancel):
        # 弹窗（识别完成/注入失败重试共用）。文本与回调存本、PostMessage
        # 到 UI 线程布局（跨线程只碰 PostMessage，同胶囊纪律）
        with self._payload_lock:
            self._text = text
            self._on_confirm = on_confirm
            self._on_cancel = on_cancel
            self._confirming = False
        if self._hwnd:
            user32.PostMessageW(self._hwnd, WM_APP_SHOW, 0, 0)

    def close(self):
        # 外部收窗（现役无调用方，保留给后续服务侧强制收场）
        if self._hwnd:
            user32.PostMessageW(self._hwnd, WM_APP_HIDE, 0, 0)

    def is_open(self):
        # 任意线程：编辑窗是否在屏（_voice_start 互斥守卫用）
        return bool(self._hwnd) and bool(user32.IsWindowVisible(self._hwnd))

    def _s(self, v):
        return max(1, round(v * self._scale))

    # ---- 布局与焦点（UI 线程）----
    # 自适应量测（2026-12-24 重构，主人令「长文本不裁字」）：全程物理px 域。
    # 旧版两根因：①折行量测矩形把已是物理px 的宽又乘一次 s（scale=2 时量测
    # 宽≈真实宽 2 倍→行数低估一半）；②210 逻辑px 高度死上限（超限本应出
    # 滚动条，但行数低估后判定永远不过线）→191 字会话 3 行真值被裁。现宽=
    # 最长行实宽收紧、高=EDIT 控件自报行数（EM_GETLINECOUNT/EM_POSFROMCHAR），
    # 上限改冻结工作区高 70%，编辑中改字（EN_CHANGE）随内容长高/收回。
    def _freeze_wa(self):
        # 冻结目标显示器工作区（幂等；初建定位与上限推导共用）
        if self._wa:
            return
        mi = _MONITORINFO()
        mi.cbSize = ctypes.sizeof(mi)
        mon = user32.MonitorFromWindow(self._target or self._hwnd, 2) \
            or user32.MonitorFromWindow(self._hwnd, 1)
        if mon and user32.GetMonitorInfoW(mon, ctypes.byref(mi)):
            self._wa = (mi.rcWork.left, mi.rcWork.top,
                        mi.rcWork.right, mi.rcWork.bottom)

    def _max_w_phys(self):
        # 窗口最大宽（物理px）：冻结工作区宽 − 40 逻辑px 余量，下限 400 逻辑
        try:
            if self._wa:
                w_phys = self._wa[2] - self._wa[0]
                return max(self._s(400), w_phys - self._s(40))
        except Exception:  # noqa: BLE001
            pass
        return self._s(1280)

    def _text_w_phys(self, text):
        # 最长逻辑行实宽（物理px，按 14px 字体）
        hdc = user32.GetDC(self._hwnd)
        try:
            f14 = _make_font(self._s(14))
            gdi32.SelectObject(hdc, f14)
            lines = (text or " ").split("\n")
            tw = max(_text_w(hdc, f14, ln or " ") for ln in lines)
            gdi32.DeleteObject(f14)
            return tw
        finally:
            user32.ReleaseDC(self._hwnd, hdc)

    def _measure_fit(self):
        # EDIT 控件自报内容高（物理px）：末行 y + 行高。前提：文本已装入、
        # 宽度已就位。DrawText 估算与 EDIT 折行口径有差，高度最终以控件
        # 自报为准（DrawText 只做 provisional 初值）
        EM_GETLINECOUNT = 0x00BA
        EM_LINEINDEX = 0x00BB
        EM_POSFROMCHAR = 0x00D6

        def _y_of(line):
            idx = user32.SendMessageW(self._edit, EM_LINEINDEX, line, 0)
            pt = user32.SendMessageW(self._edit, EM_POSFROMCHAR, idx, 0)
            # restype=c_longlong（860 行既有签名）：32 位进程返回值只有 eax
            # 有效、edx 是寄存器垃圾——先截回 32 位再拆（首次消费返回值，
            # 2026-12-24 探针实测踩中：EM_GETLINECOUNT 返回 1.7e18 巨数）
            idx &= 0xFFFFFFFF
            pt &= 0xFFFFFFFF
            return ctypes.c_short((pt >> 16) & 0xFFFF).value

        n = user32.SendMessageW(self._edit, EM_GETLINECOUNT, 0, 0)
        n &= 0xFFFFFFFF
        if n < 1:
            n = 1
        y_last = _y_of(n - 1)
        line_h = (_y_of(1) - _y_of(0)) if n >= 2 else 0
        if line_h <= 0:
            # 单行：字体单行高兜底
            hdc = user32.GetDC(self._hwnd)
            try:
                f14 = _make_font(self._s(14))
                gdi32.SelectObject(hdc, f14)
                r = wintypes.RECT(0, 0, 0, 0)
                user32.DrawTextW(hdc, "字", -1, ctypes.byref(r), DT_CALCRECT)
                gdi32.DeleteObject(f14)
            finally:
                user32.ReleaseDC(self._hwnd, hdc)
            line_h = r.bottom or self._s(18)
        return y_last + line_h, line_h

    def _pos_for(self, w, h):
        # 初建定位：工作区内水平居中、底边距 80 逻辑px（12-21 定案）。
        # refit 不走这里（锚定当前窗矩形）
        if self._wa:
            l, t, r2, b = self._wa
            x = max(l + 4, min((l + r2) // 2 - w // 2, r2 - w - 4))
            return x, max(t + 4, b - h - self._s(80))
        return 100, 100

    def _layout(self, w, h_edit, needs_scroll, show, x, y):
        # 统一落位（初建与 refit 共用）：w/h_edit 物理px、(x,y)=窗口左上。
        # 窗尺寸/位置、EDIT 摆位、页脚命中矩形、滚动条按需挂摘、重绘。
        pad = self._s(10)
        footer = self._s(34)
        h = h_edit + footer + pad * 2
        user32.SetWindowPos(self._hwnd, -1, x, y, w, h,
                            SWP_NOACTIVATE | (SWP_SHOWWINDOW if show else 0))
        user32.MoveWindow(self._edit, pad, pad, w - pad * 2, h_edit, True)
        bw, bh = self._s(72), self._s(22)
        by = h - footer + (footer - bh) // 2
        bx2 = w - pad - bw                    # 取消
        bx1 = bx2 - self._s(8) - bw           # 上屏
        self._clicks = [
            (bx1, by, bx1 + bw, by + bh, self._do_confirm),
            (bx2, by, bx2 + bw, by + bh, self._do_cancel),
        ]
        try:
            style = user32.GetWindowLongW(self._edit, GWL_STYLE)
            style = (style | WS_VSCROLL) if needs_scroll else (style & ~WS_VSCROLL)
            user32.SetWindowLongW(self._edit, GWL_STYLE, style)
            user32.SetWindowPos(self._edit, 0, 0, 0, 0, 0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER
                                | SWP_FRAMECHANGED)
        except Exception:  # noqa: BLE001
            pass
        user32.InvalidateRect(self._hwnd, None, True)
        return h

    def _edit_h_cap(self):
        # 编辑区高度上限（物理px）= 冻结工作区高 70% − 页脚/内边距
        # （2026-12-24 撤 210 逻辑px 死上限——主人令长文本完整可见）
        pad = self._s(10)
        footer = self._s(34)
        if self._wa:
            wa_h = self._wa[3] - self._wa[1]
            return max(self._s(72), int(wa_h * 0.7) - footer - pad * 2)
        return self._s(210)

    def _on_show(self):
        with self._payload_lock:
            text = self._text
        # 焦点抢夺前先记初始目标：此刻前台=开语音时的输入窗（dictation 目标）
        fg = user32.GetForegroundWindow()
        if fg and fg != self._hwnd:
            self._target = fg
            self._target_title = self._get_title(fg)
        self._freeze_wa()
        s = self._scale
        pad = self._s(10)
        footer = self._s(34)
        sb = self._s(20)      # 竖滚动条占位
        # 宽 = 最长行实宽 + 内边距×2 + 滚动条预留（物理px 量测，逻辑域夹取
        # [340, max_w]——与 12-21 收紧口径一致，不再二次缩放）
        tw = self._text_w_phys(text)
        max_w = min(self._s(620), self._max_w_phys())
        w = round(max(self._s(340),
                      min(max_w, round((tw + pad * 2 + sb) / s))) * s)
        h_min = self._s(72)   # 下限 ~3 行（12-21 定案不变）
        self._layouting = True
        try:
            # 先隐窗给 provisional 尺寸 → 装文本 → EDIT 自报行数 → 终布局。
            # 程序化 SetWindowText 会触发 EN_CHANGE，_layouting 闸挡住
            self._layout(w, h_min, False, False,
                         *self._pos_for(w, h_min + footer + pad * 2))
            if self._font:
                gdi32.DeleteObject(self._font)
            self._font = _make_font(self._s(14))
            user32.SendMessageW(self._edit, WM_SETFONT, self._font, 1)
            user32.SetWindowTextW(self._edit, text)
            needed, _lh = self._measure_fit()
            cap = self._edit_h_cap()
            h_edit = max(h_min, min(cap, needed + self._s(8)))
            needs_scroll = needed + self._s(8) > cap
            self._layout(w, h_edit, needs_scroll, True,
                         *self._pos_for(w, h_edit + footer + pad * 2))
        finally:
            self._layouting = False
        self._take_focus()
        user32.SetTimer(self._hwnd, 1, 300, None)  # 目标刷新常驻帧
        self._refresh_target()

    def _refit(self):
        # 编辑中自适应（EN_CHANGE 驱动）入口：程序化布局期（_layouting）与
        # 确认中不触发。纯重排见 _relayout_now（WM_DPICHANGED 路径同步调
        # 它，不能被本闸挡——SetWindowPos 过程中 _layouting 恒 True）
        if self._layouting or self._confirming:
            return
        self._relayout_now()

    def _relayout_now(self):
        # 按当前文本重排：宽随最长行、高随行数、超上限挂滚动条。底边锚定
        # 不跳动、水平中心不变（页脚按钮不位移感）
        s = self._scale
        pad = self._s(10)
        footer = self._s(34)
        sb = self._s(20)
        n = user32.GetWindowTextLengthW(self._edit)
        buf = ctypes.create_unicode_buffer(n + 1)
        user32.GetWindowTextW(self._edit, buf, n + 1)
        text = buf.value
        tw = self._text_w_phys(text)
        max_w = min(self._s(620), self._max_w_phys())
        w = round(max(self._s(340),
                      min(max_w, round((tw + pad * 2 + sb) / s))) * s)
        rc = wintypes.RECT()
        user32.GetWindowRect(self._hwnd, ctypes.byref(rc))
        old_w, bottom = rc.right - rc.left, rc.bottom
        # 先按新宽摆 EDIT（同当前高）→ 折行按新宽发生 → 再实测
        user32.MoveWindow(self._edit, pad, pad, w - pad * 2,
                          rc.bottom - rc.top - footer - pad * 2, True)
        needed, _lh = self._measure_fit()
        h_min = self._s(72)
        cap = self._edit_h_cap()
        h_edit = max(h_min, min(cap, needed + self._s(8)))
        needs_scroll = needed + self._s(8) > cap
        h = h_edit + footer + pad * 2
        x = rc.left + (old_w - w) // 2        # 水平中心不变
        if self._wa:
            x = max(self._wa[0] + 4, min(x, self._wa[2] - w - 4))
        y = max((self._wa[1] + 4) if self._wa else 4, bottom - h)
        self._layout(w, h_edit, needs_scroll, True, x, y)

    def _take_focus(self):
        # 后台进程直调 SetForegroundWindow 会被前台锁拒绝——经典解法：
        # AttachThreadInput 借当前前台线程的输入队列搭桥再抢，失败也把
        # 焦点塞给子 EDIT（多数场景 SetForegroundWindow 舞步即成功）
        fg = user32.GetForegroundWindow()
        ok = user32.SetForegroundWindow(self._hwnd)
        if not ok and fg:
            my_tid = ctypes.windll.kernel32.GetCurrentThreadId()
            fg_tid = user32.GetWindowThreadProcessId(fg, None)
            if fg_tid and fg_tid != my_tid:
                user32.AttachThreadInput(my_tid, fg_tid, 1)
                try:
                    user32.SetForegroundWindow(self._hwnd)
                finally:
                    user32.AttachThreadInput(my_tid, fg_tid, 0)
        user32.SetFocus(self._edit)
        # 焦点自检日志（审查 #11）：两连败时主人会看到窗但打字/Enter 落宿主
        # 文档——ime.log 留痕方便定位「编辑窗体验」类反馈
        if user32.GetForegroundWindow() != self._hwnd:
            _log("voice editor focus fail fg=%r" % user32.GetForegroundWindow())

    def _force_front(self, target):
        # 隐窗后前台归还异常的兜底：把最后展示的目标窗强制拉回前台
        if not target or not user32.IsWindow(target):
            return
        my_tid = ctypes.windll.kernel32.GetCurrentThreadId()
        tgt_tid = user32.GetWindowThreadProcessId(target, None)
        cur = user32.GetForegroundWindow()
        cur_tid = user32.GetWindowThreadProcessId(cur, None) if cur else 0
        if cur_tid and cur_tid != my_tid:
            user32.AttachThreadInput(my_tid, cur_tid, 1)
        if tgt_tid and tgt_tid != my_tid:
            user32.AttachThreadInput(my_tid, tgt_tid, 1)
        try:
            user32.SetForegroundWindow(target)
        finally:
            if tgt_tid and tgt_tid != my_tid:
                user32.AttachThreadInput(my_tid, tgt_tid, 0)
            if cur_tid and cur_tid != my_tid:
                user32.AttachThreadInput(my_tid, cur_tid, 0)

    def ensure_target_front(self):
        # 确认注入前核对（编辑窗 UI 线程）：前台必须是页脚展示的目标窗。
        # 归还异常（前台空/仍本窗/陌生窗）先 force_front 拉回；拉不回返回
        # False——调用方不注入、带原文重开（进错窗比不上屏更糟，2026-12-21
        # 审查补口：旧 _fire 只挡「前台=本窗/空」，焦点归还到第三方窗时会
        # 把字注进陌生窗）。_target 为 None（未捕获）时只要求前台非本窗。
        fg = user32.GetForegroundWindow()
        if not fg or fg == self._hwnd or (self._target and fg != self._target):
            self._force_front(self._target)
            fg = user32.GetForegroundWindow()
        if self._target:
            return fg == self._target
        return bool(fg) and fg != self._hwnd

    def _get_title(self, hwnd):
        buf = ctypes.create_unicode_buffer(48)
        user32.GetWindowTextW(hwnd, buf, 48)
        if buf.value:
            return buf.value
        user32.GetClassNameW(hwnd, buf, 48)
        return buf.value

    def _refresh_target(self):
        # tid=1 常驻帧：目标=当前前台且非本窗。标题变化才重绘页脚——主人
        # 确认前始终看得到「Enter 会把字送进哪个窗」
        fg = user32.GetForegroundWindow()
        if fg and fg != self._hwnd and fg != self._target:
            self._target = fg
            self._target_title = self._get_title(fg)
            user32.InvalidateRect(self._hwnd, None, False)

    # ---- 确认/取消时序（UI 线程）----
    def _get_edit_text(self):
        n = user32.GetWindowTextLengthW(self._edit)
        buf = ctypes.create_unicode_buffer(n + 1)
        user32.GetWindowTextW(self._edit, buf, n + 1)
        # EDIT 控件取回是 \r\n：\r 在多数应用等效回车，与 \n 叠加=双重断行/
        # 聊天框提前发送（审查 #3）；统一归一成 \n 并去尾部换行（尾随注入=
        # 无意义回车，聊天框易误发送）
        return buf.value.replace("\r\n", "\n").replace("\r", "\n").rstrip("\n")

    def _do_confirm(self):
        if self._confirming:
            return
        with self._payload_lock:
            cb = self._on_confirm
        if not cb:
            return
        self._confirming = True
        text = self._get_edit_text()
        if not text:
            # 清空后确认 = 取消（丢弃）：空文本注入是「假成功关窗」——
            # SendInput 0 事件返回 0==0 判成功，屏上什么都没有
            self._confirming = False
            self._do_cancel()
            return
        user32.KillTimer(self._hwnd, 1)
        self._wa = None  # 会话布局态清零（下次会话重新冻结显示器）
        user32.ShowWindow(self._hwnd, 0)  # 先隐窗：系统把焦点还给先前前台
        def _fire():
            # 目标窗校验移入 _voice_on_confirm（ensure_target_front）——
            # 归还异常（陌生窗抢前台）在那里拦下：不注入、带原文重开
            self._confirming = False
            try:
                cb(text)
            except Exception:  # noqa: BLE001
                _log("ed confirm cb fail")
        self._arm_single(120, _fire)

    def _do_cancel(self):
        if self._confirming:
            return
        with self._payload_lock:
            cb = self._on_cancel
            self._on_confirm = None
            self._on_cancel = None
        user32.KillTimer(self._hwnd, 1)
        self._wa = None  # 会话布局态清零（下次会话重新冻结显示器）
        user32.ShowWindow(self._hwnd, 0)
        if cb:
            try:
                cb()
            except Exception:  # noqa: BLE001
                _log("ed cancel cb fail")

    def _on_hide(self):
        user32.KillTimer(self._hwnd, 1)
        user32.KillTimer(self._hwnd, 2)
        self._wa = None  # 会话布局态清零（换屏后再语音不弹旧屏，审查 #6）
        user32.ShowWindow(self._hwnd, 0)

    def _arm_single(self, delay_ms, cb, tid=2):
        # 单发延迟（隐窗→前台归还→注入 的中间步；SetTimer 跨线程安全，
        # WM_TIMER 投递到窗口所属线程队列，同胶囊 tid=4 语义）
        with self._payload_lock:
            self._timer_cbs[tid] = cb
        if self._hwnd:
            user32.SetTimer(self._hwnd, tid, int(delay_ms), None)

    # ---- 绘制（UI 线程）----
    def _on_paint(self, hwnd):
        ps = _PAINTSTRUCT()
        hdc = user32.BeginPaint(hwnd, ctypes.byref(ps))
        try:
            with self._payload_lock:
                title = self._target_title
            rc = wintypes.RECT()
            user32.GetClientRect(hwnd, ctypes.byref(rc))
            w, h = rc.right, rc.bottom
            if w <= 0 or h <= 0:
                return
            bg = gdi32.CreateSolidBrush(EDT_BG)
            user32.FillRect(hdc, ctypes.byref(rc), bg)
            gdi32.DeleteObject(bg)
            # 1px 描边（候选窗同款）
            pen = gdi32.CreatePen(0, 1, EDT_BORDER)
            old_pen = gdi32.SelectObject(hdc, pen)
            old_brush = gdi32.SelectObject(hdc, gdi32.GetStockObject(5))
            gdi32.Rectangle(hdc, 0, 0, w, h)
            gdi32.SelectObject(hdc, old_pen)
            gdi32.SelectObject(hdc, old_brush)
            gdi32.DeleteObject(pen)
            gdi32.SetBkMode(hdc, 1)  # TRANSPARENT
            s = self._scale
            footer = self._s(34)
            fy = h - footer
            # 页脚左：目标窗标题（「Enter 上屏 → 」提示 + 灰色标题）
            ft11 = _make_font(self._s(11))
            gdi32.SelectObject(hdc, ft11)
            gdi32.SetTextColor(hdc, EDT_C_SUB)
            label = "Enter 上屏 → " + (title or "（前台窗口）")
            r = wintypes.RECT(self._s(10), fy, w - self._s(10),
                              h - self._s(2))
            user32.DrawTextW(hdc, label, -1, ctypes.byref(r),
                             DT_DRAWFLAGS | DT_END_ELLIPSIS)
            # 页脚右：[Enter·上屏] [Esc·取消] 按钮（与 _clicks 同款坐标）
            bw, bh = self._s(72), self._s(22)
            by = fy + (footer - bh) // 2
            bx2 = w - self._s(10) - bw
            bx1 = bx2 - self._s(8) - bw
            for bx, txt in ((bx1, "Enter 上屏"), (bx2, "Esc 取消")):
                brush = gdi32.CreateSolidBrush(0x003A3A3C)
                rr = wintypes.RECT(bx, by, bx + bw, by + bh)
                user32.FillRect(hdc, ctypes.byref(rr), brush)
                gdi32.DeleteObject(brush)
                gdi32.SetTextColor(hdc, EDT_C_TEXT)
                r2 = wintypes.RECT(bx, by, bx + bw, by + bh)
                user32.DrawTextW(hdc, txt, -1, ctypes.byref(r2),
                                 DT_SINGLELINE | DT_CENTER | DT_VCENTER
                                 | DT_NOCLIP)
            gdi32.DeleteObject(ft11)
        finally:
            user32.EndPaint(hwnd, ctypes.byref(ps))


def _open_settings():
    """任务栏「灵」左键/右键菜单共用的设置入口：两页配置编辑器「灵犀
    输入法配置」（大模型按功能指派 + 已配置模型；cloud-llm.conf 真链路；
    tools 缺装的新机退开 conf 原文）。"""
    local = os.environ.get("LOCALAPPDATA", "")
    ps1 = os.path.join(local, "lingxi", "tools", "edit-llm-config.ps1")
    if os.path.isfile(ps1):
        # 本服务是 32 位 python：System32 会被 WOW64 重定向到 32 位 PS。
        # Sysnative 只在 32 位进程视角存在（=真 64 位 System32），64 位
        # 进程看不见该目录故自然回落 System32。（2026-12-21「点击出不来」
        # 教训：32 位 PS 跑编辑器踩过 64 位专属 API；编辑器已双向兼容，
        # 此处仍优先 64 位求一致）
        windir = os.environ.get("WINDIR", r"C:\Windows")
        ps = os.path.join(windir, "Sysnative", "WindowsPowerShell",
                          "v1.0", "powershell.exe")
        if not os.path.isfile(ps):
            ps = os.path.join(windir, "System32", "WindowsPowerShell",
                              "v1.0", "powershell.exe")
        subprocess.Popen([ps, "-NoProfile", "-ExecutionPolicy", "Bypass",
                          "-WindowStyle", "Hidden", "-File", ps1],
                         creationflags=0x08000000)  # CREATE_NO_WINDOW 防控制台闪
        return
    conf = os.path.join(local, "lingxi", "cloud-llm.conf")
    if os.path.isfile(conf):
        os.startfile(conf)


# ---- 引擎服务 ----
class LingxiTextService(TextService):
    def __init__(self, client):
        TextService.__init__(self, client)
        self.icon_dir = os.path.abspath(os.path.dirname(__file__))
        self.pipe = LingxiPipe()
        self.comp = ""    # 组合中的拼音（小写字母）
        self.cursor = 0   # 组合内光标（0..len(comp)）
        self.cands = []   # 完整候选（最多 50 条 + 前缀块）
        self.comments = []  # 与 cands 平行：机器注记（"AI↑"/''）
        self.parts = []   # 与 cands 平行：前缀候选已消耗的原始键数（逐字/分词
                          # 确认；None=整串候选）。server 只在首页 10 条之后下发
        self.picks = []   # 逐字/分词确认的已选段 [(文本, 消耗的原始键串)]；非空=逐字
                          # 确认进行中（组合未完，新列表停在单字区那一页）
        self.fixed = ""   # 已选段文本（组合串里先固定、随最后一次选择一并上屏）
        self.src_done = ""  # 已选段消耗的原始键串（最终 commit 的学习 input = src_done + comp）
        self._degraded = False  # 上次 query server 无应答（候选=原文降级，不进学习）
        self.rerank = "off"  # A9: 本地逐键级重排状态（off|pending|ready；
                             # ready=cands 已含 AI↑。历史注记：enhance 三态
                             # 与 ghost_slot 已随 A14 撤除）
        self.ctx = ""       # 会话上文（尾部 50 字；A9 重排个性化用）
        self.page = 0     # 当前页（0-based）
        self._q_comp = None  # 上次 query 的组合串（轮询保页判定用）
        self.english = False
        self._pending = None       # (text, src) 待 keyup 兑现的上屏
        self._pending_vk = None
        self._pending_tail = ""     # 组合态标点：随上屏落地但不进学习/审计的尾随文本
        self._shift_down_at = 0.0
        self._shift_used = True    # 初始 True：避免冷启动误切
        self._last_alnum = False   # 最近透传字符是 ASCII 数字/拉丁（句点半角判定）
        self._poll_delay = 350     # 重排轮询：首查 350ms，之后 500ms 步进
        self._caret_rect = None    # DLL 按键请求捎带的插入符矩形（物理像素）
        # A19 句尾联想窗（2026-12-06）：组合上屏后出现（buffer 恒空态）。
        # _assoc_on 为最近 query 回包 assoc_tail 缓存（input.conf「句尾联想」
        # 热生效）；A22 两阶段筛选在途时 tid=2 轮询替换（350/250ms）。
        self._assoc_on = False       # assoc_tail 缓存（每次 query 刷新）
        self.assoc = []              # 联想窗词条 [(text, py)]；非空=窗开
        self.assoc_prev_in = ""      # 上一词拼音（链式续查 / Shift+数字删对）
        self.assoc_prev_tx = ""      # 上一词文本
        self._assoc_pending = False  # A22 筛选在途（filter=pending）
        self._assoc_polled = False   # 轮询步进标记（首查 350，续 250）
        self._toast = ""             # 候选窗拼音行临时提示（词库词只读等）
        # A24 语音会话（Linux VOICE.md 同款三态）：None=空闲 / "recording" /
        # "processing"。Ctrl 双击状态机三件：按下时刻 / 按住期污染标记 /
        # 上一次干净点按时刻（双击窗判定）。
        self.voice = None
        self._ctrl_down_at = 0.0
        self._ctrl_used = True       # 初始 True：冷启动半截按住不误判点按
        self._ctrl_tap_at = 0.0      # 空闲态最近一次干净点按（0=无待配对）
        self._voice_cand_shown = False  # 本会话语音用过候选窗回退（收尾才收它）

    # ---- RPC 入口 ----
    def handleRequest(self, msg):
        # 按键请求捎带的光标矩形（DLL attachCaretRect 经 GetTextExt 直出，
        # 物理像素）：先存本实例，_render_window 时交给候选窗锚定。
        # Chromium 系宿主（微信/Electron 等）无系统 caret，这是唯一来源。
        self._caret_rect = msg.get("caretRect")
        return TextService.handleRequest(self, msg)

    # ---- 生命周期 ----
    def onActivate(self):
        TextService.onActivate(self)
        # 任务栏模式图标：中/英 随模式切换；唯一动作=右键弹菜单（onMenu 钩子）。
        # 不设 commandId——左键曾是直达设置（12-21 主人令撤：与右键重复、易误点）
        self.addButton("windows-mode-icon",
                       icon=os.path.join(self.icon_dir, "zhong.ico"),
                       tooltip="灵犀拼音（右键：设置）")
        _log("activated english=%s" % self.english)
        threading.Thread(target=_warmup, daemon=True).start()

    # ---- 任务栏「灵」按钮（windows-mode-icon）----
    # 右键路径：PIMELangBarButton::OnClick 对 windows-mode-icon+右键特判 →
    # onMenu RPC 拿菜单结构 → 选中项回 onCommand(id, COMMAND_MENU)。
    def onMenu(self, buttonId):
        if buttonId == "windows-mode-icon":
            return [{"id": 1, "text": "配置"}]
        return None

    def onCommand(self, commandId, commandType):
        if commandId == 1 and commandType == COMMAND_MENU:
            _open_settings()

    def onDeactivate(self):
        # 丢首键事故取证（2026-11-07）：激活周期若发生在两键之间，半截组合串
        # 留在文档里=用户看到的「w 单独输出」，必须留下 forced 终止的现场
        _log("deactivated comp=%r cands=%d" % (self.comp, len(self.cands)))
        if self.voice == "recording":
            self._voice_cancel()  # A24：失焦/换 IME 时录音作废（server 侧
            # 还有 180s 上限看门狗兜底，双保险防挂死录音会话）。processing
            # 不取消（2026-12-21 定案）：静音自动停后切窗是常态，识别结果
            # 照常 ready 弹编辑窗——旧「processing 一并取消」会整段丢字
        # 待兑现上屏作废：目标窗口已失焦，残留的 (text, vk) 带进新会话会在
        # 同键 keyup 把旧文本误上屏（2026-12-09 复核 P2；_reset 不含它——
        # 会话内 forced 终止后 keyup 仍须兑现，只在跨会话清）
        self._pending = None
        self._pending_vk = None
        self._pending_tail = ""
        self._ctrl_down_at = 0.0
        self._ctrl_used = True
        self._ctrl_tap_at = 0.0
        self._reset()
        TextService.onDeactivate(self)

    def onCompositionTerminated(self, forced):
        _log("comp terminated forced=%s comp=%r" % (forced, self.comp))
        # TSF 在**每次自然上屏后**也会发本事件（DLL commit 流程尾部必发，
        # 2026-12-07 实测根因：A19 联想窗刚在 onKeyUp 里打开就被这里的
        # _reset() 秒杀——实机全灭、管道冒烟好的差异正是探针不模拟本消息）。
        # 自然上屏尾部（comp 已空、pending 已兑现）跳过复位，联想窗存活，
        # 只随真失焦（onDeactivate）/forced（应用强拆组合）/用户交互收起。
        if forced or self.comp or self._pending is not None:
            self._reset()
        TextService.onCompositionTerminated(self, forced)

    # ---- 按键（Shift 只观察不吞；commit 全部 keyup 兑现）----
    def filterKeyDown(self, keyEvent):
        r = self._filter_down(keyEvent)
        _log("fD vk=%s comp=%r cur=%d en=%s -> %s"
             % (keyEvent.keyCode, self.comp, self.cursor, self.english, r))
        return r

    def _filter_down(self, keyEvent):
        vk = keyEvent.keyCode
        # 语音文本注入排水期（_send_text 注入后 2s）：VK_PACKET 一律直通
        # 不进组合。修 12-20 实测：注入文本里的英文段（windows/linux）被
        # 自家拼音引擎当拼音键吃进组合再自动提交——大写被抹、候选窗闪组
        # 合、文本以英文结尾时组合挂起等下一键。真键永远不是 VK_PACKET，
        # 此守卫不影响真人输入。
        if vk == VK_PACKET and time.time() < _inject_until:
            return False
        # Ctrl 记账自愈（2026-12-21 审查 #9）：宿主吃掉 Ctrl keyup / TSF 拒
        # 编辑会话时 _ctrl_down_at 残留 → 之后所有 Shift 点按被判「和弦」
        # 不再切中英。任何非 Ctrl 键事件里发现 Ctrl 实际已抬起即清账
        # （used 置位防幽灵触发）。
        if (vk != VK_CONTROL and self._ctrl_down_at
                and not keyEvent.isKeyDown(VK_CONTROL)):
            self._ctrl_down_at = 0.0
            self._ctrl_used = True
        if vk == VK_CONTROL:
            # A24 语音热键（双击 Ctrl，2026-12-08 右 Alt 改左 Ctrl）：按下只
            # 观察（放行），点按判定在 keyup（守卫沿 Linux「按下→单独抬起」
            # 同款）。组合（Ctrl+C/V、Ctrl+Shift 切换等）期间来了别的键 →
            # used 置位，不算点按也不打断窗口。
            if keyEvent.repeatCount > 1:
                return False  # 长按自动重复（Win32 repeat count：首次按下=1、
                              # 重复≥2——写 `!= 0` 会把首按也滤掉，12-08 实机
                              # 踩过：fD 日志在、双击永不触发）。Linux 版
                              # Repeat 过滤同效。
            self._ctrl_down_at = time.time()
            self._ctrl_used = False
            return False
        # 任何非 Ctrl 键按下都打断双击配对（含空闲态 Shift/空格等夹键，对齐
        # Linux ecf19dc）；Ctrl 按住期间来了别的键则顺带污染本次点按。
        self._ctrl_tap_at = 0.0
        if self._ctrl_down_at:
            self._ctrl_used = True
        if self.voice == "recording":
            return True  # 录音会话吞普通键（Esc 取消在 onKeyDown）
        if self.voice:
            # 识别整理中放行普通键（2026-12-21 定案）：静音自动停把
            # processing 变成说话间隙的常态（说完 2s 即进），吞键=主人下句
            # 输入整段消失（审查 #1）。Esc 仍拦（取消），其余透传给应用
            if vk == VK_ESCAPE:
                return True
            return False
        if vk in SHIFT_VKS:
            self._shift_down_at = time.time()
            # Ctrl 按住期间的 Shift（Ctrl+Shift 切换等）不算轻点——旧代码
            # 无条件清 _shift_used，Shift keyup 误判轻点，Ctrl+Shift 和弦
            # 被切成中英切换（2026-12-09 复核 P1）；Alt/Win+Shift 同口径
            self._shift_used = bool(self._ctrl_down_at) or self._has_ctrl_alt_win(keyEvent)
            return False  # Shift 永不吞
        self._shift_used = True  # 任何其它键按下，本次 Shift 不算轻点
        if self.english:
            return False  # 英文模式全放行
        # A19 联想窗在场：除 Ctrl/Alt/Win 组合（放行应用、窗保持）外全部
        # 吞进分派（数字/分号/空格/Esc 面板动作，其余清窗落正常分支）
        if self.assoc:
            return not self._has_ctrl_alt_win(keyEvent)
        # A18 删词/置顶（组合态限定）：修饰+数字在修饰键放行之前吞掉
        # （V 态不拦——v 开头时 Shift+9=( 是算式字符不是键位）
        if (self.comp and not self._in_vmode()
                and self._a18_target(keyEvent) is not None):
            return True
        # 带 Ctrl/Alt/Win 的组合键原样放行（浏览器 Alt+数字 等应用快捷键
        # 不受影响）。Alt+数字 同走此分支：Alt+N 键位已撤（2026-11-06 主人
        # 拍板修饰键组合实机不可靠，Linux 5597004 同款），组合串保留不动
        if self._has_ctrl_alt_win(keyEvent):
            return False
        if self.comp:
            return True   # 组合态：一切键进状态机
        if vk in (VK_BACK, VK_RETURN, VK_ESCAPE):
            return False
        ch = self._char(keyEvent)
        if ch.isascii() and ch.isalpha():
            # 中文模式下 Shift/CapsLock + 字母 = 英文直落，不组词
            if keyEvent.isKeyDown(VK_SHIFT) or keyEvent.isKeyToggled(VK_CAPITAL):
                self._last_alnum = True   # 拉丁直落：句点半角判定（"I.B.M"）
                return False
            return True   # 字母进组合
        # 中文标点（引号有配对副作用，filter 阶段只做成员判断，动作阶段才取映射）
        # 注意 ch 可能为空串："" in <任何串> 恒 True，必须先判真
        if ch and (ch in PUNCT_MAP or ch in "\"'"):
            return True
        if ch:
            # 透传字符（数字等）记账：数字后半角句点判定（fcitx5 标点同款）
            self._last_alnum = ch.isascii() and ch.isalnum()
        return False

    def onKeyDown(self, keyEvent):
        vk = keyEvent.keyCode
        r = self._on_down(keyEvent)
        _log("kD vk=%s ch=%r comp=%r cur=%d -> %s pend=%r"
             % (vk, self._char(keyEvent), self.comp,
                self.cursor, r, self._pending))
        return r

    def _on_down(self, keyEvent):
        vk = keyEvent.keyCode
        if self.voice == "recording":
            # A24 录音会话：Esc=取消（丢录音不上屏），其余普通键全吞
            # （11-04 老口径「会话吞普通键，Linux 同款」）
            if vk == VK_ESCAPE:
                self._voice_cancel()
            return True
        if self.voice and vk == VK_ESCAPE:
            # 识别整理中：Esc 仍可取消（其余键已在 filterKeyDown 放行）
            self._voice_cancel()
            return True
        if vk in SHIFT_VKS:
            return False
        if self.english:
            return False
        ch = self._char(keyEvent)
        is_letter = ch.isascii() and ch.isalpha()

        # A19 联想窗键位分派（Linux 同款，见 _assoc_key）：面板动作吞键返回；
        # 其余 bare 键清窗落正常分支；Ctrl/Alt/Win 组合放行应用窗保持。
        if self.assoc:
            if self._assoc_key(keyEvent, vk, ch):
                return True
            if self._has_ctrl_alt_win(keyEvent):
                return False
            self._assoc_close()

        # A18 删词/置顶（组合态限定，先于修饰键放行；V 态不拦）
        if self.comp and not self._in_vmode() and self._a18_key(keyEvent, vk, ch):
            return True

        if self._has_ctrl_alt_win(keyEvent):
            if self.comp:
                self._stash_raw(vk)
            return False

        if self.comp:
            # A21 V 模式态（全拼 v 开头）：数字/字母/算术符号入 buffer、
            # Space 上屏首位 silent；其余键落既有分支（Esc 清组合、Enter
            # 原样上屏、标点先上屏结果再转换——全部自然工作）
            if self._in_vmode() and self._vmode_key(keyEvent, vk, ch):
                return True
            if (keyEvent.isKeyDown(VK_SHIFT)
                    or keyEvent.isKeyToggled(VK_CAPITAL)) and is_letter:
                # Shift/CapsLock+字母：英文直落（先上屏已组拼音）
                self._stash_raw(vk)
                return False
            if vk == VK_SPACE:
                # 当前页首选（逐字确认停在单字区时 = 选中该单字、剩余拼音继续）
                self._choose(self._page_idx(0), vk)
                return True
            # 历史注记：Tab 接受续写（两段落屏）已随 A14 撤除，Tab 原样放行应用
            if vk == VK_RETURN:
                self._stash_raw(vk)
                return True
            if vk == VK_ESCAPE:
                self._reset()
                return True
            if vk == VK_BACK:
                if self.cursor > 0:
                    self.comp = (self.comp[:self.cursor - 1]
                                 + self.comp[self.cursor:])
                    self.cursor -= 1
                    if self.comp:
                        self._query()
                    elif self.picks:
                        # 剩余拼音删空：退回最后一个已选段（不能把已选字一起清掉）
                        self._undo_pick()
                    else:
                        self._reset()
                    return True
                if self.picks:
                    # 光标在剩余拼音头部 + 逐字确认中途：退格撤销最后一个已选段
                    # （放行给应用会删掉文档里组合之前的字符）
                    self._undo_pick()
                    return True
                return False  # 光标在头：退格放行给应用
            if vk == VK_DELETE:
                if self.cursor < len(self.comp):
                    self.comp = (self.comp[:self.cursor]
                                 + self.comp[self.cursor + 1:])
                    if self.comp:
                        self._query()
                    elif self.picks:
                        self._undo_pick()
                    else:
                        self._reset()
                    return True
                return False  # 光标在尾：放行
            if vk == VK_LEFT:
                if self.cursor > 0:
                    self.cursor -= 1
                    self._render()
                return True
            if vk == VK_RIGHT:
                if self.cursor < len(self.comp):
                    self.cursor += 1
                    self._render()
                return True
            if vk == VK_HOME:
                self.cursor = 0
                self._render()
                return True
            if vk == VK_END:
                self.cursor = len(self.comp)
                self._render()
                return True
            # Shift+- 是破折号（_ → ——），不算翻页：Linux 侧按 keysym 分派，
            # 带 Shift 的减号键 sym=underscore 本就不落翻页分支，这里按 VK
            # 分派须显式排除（2026-12-03，「你好——」才不用先空格上屏）。
            # 小键盘 +/- 同 -= 翻页（Linux KP_Subtract/KP_Add 同款）
            if vk in (VK_PRIOR, VK_UP, VK_SUBTRACT) or (
                    vk == VK_OEM_MINUS and not keyEvent.isKeyDown(VK_SHIFT)):
                self._page_up()
                return True
            if vk in (VK_NEXT, VK_DOWN, VK_OEM_PLUS, VK_ADD):
                self._page_down()
                return True
            if is_letter:
                if len(self.comp) < 64:
                    self.comp = (self.comp[:self.cursor] + ch.lower()
                                 + self.comp[self.cursor:])
                    self.cursor += 1
                    self._query()
                return True
            if ch and ch in "1234567890":
                # 数字选当前页词库候选（1-9、0=第 10 个）。命中前缀候选
                # （单字/分词）= 逐字确认：不结束组合（_choose）
                idx = self.page * PAGE_SIZE + (9 if ch == "0" else int(ch) - 1)
                if idx < len(self.cands):
                    self._choose(idx, vk)
                # 候选不存在：无操作（吞掉）
                return True
            # R9 撇号分音节（xi'an）：组合态 `'` 入 comp 作切分墙（server 侧
            # 落音节墙、词可跨墙）；非组合态走下方标点分支（弯引号配对不变）。
            # 微软双拼的 ing 在分号键（_SP_SCHEME=mspy 时放行入组合）。
            if ch == "'" or (ch == ";" and _SP_SCHEME == "mspy"):
                if len(self.comp) < 64:
                    self.comp = (self.comp[:self.cursor] + ch
                                 + self.comp[self.cursor:])
                    self.cursor += 1
                    self._query()
                return True
            # A19 二轮（Linux 同款搜狗全程语义）：组合态分号 = 上屏游标候选并
            # 进联想窗（shengri+; → 生日上屏+联想窗出下一词，; 再按链式续选，
            # 不落全角「；」）。微软双拼分号承担 ing（上方已入组合）、V 态
            # 分号维持标点语义，均不入此分支
            if ch == ";" and not self._in_vmode():
                self._choose(self._page_idx(0), vk)
                return True
            mapped = self._map_punct(ch)
            if mapped:
                # 先上屏默认候选再落标点。标点走 tail：随同落地但不进学习——
                # 学进去的词会是「你，」（2026-11-26 修；逐字确认的姓名同理，
                # 否则下次整词带标点回来）
                self._commit_lead(vk, tail=mapped)
                return True
            if vk in (0x14, 0x90, 0x91) or 0x70 <= vk <= 0x7B:
                return False  # 锁定键/F1-F12：放行不断组合
            self._stash_raw(vk)
            return False

        # 非组合态
        if is_letter:
            if keyEvent.isKeyDown(VK_SHIFT) or keyEvent.isKeyToggled(VK_CAPITAL):
                return False  # Shift/CapsLock+字母：大写直落
            self.comp = ch.lower()
            self.cursor = 1
            self._query()
            return True
        mapped = self._map_punct(ch)
        if mapped:
            self._stash(mapped, "", vk)
            return True
        return False

    def filterKeyUp(self, keyEvent):
        vk = keyEvent.keyCode
        if self._pending is not None and vk == self._pending_vk:
            return True  # 吃掉 keyup，让 onKeyUp 在编辑会话里兑现 commit
        if vk == VK_CONTROL:
            # A24 双击 Ctrl 点按（≤0.5s 且期间无其它键）→ 语音 开/停/取消
            # （对齐 Linux ecf19dc：仅真正触发语音时吃掉 keyup 进 onKeyUp，
            # 空闲首击只记账并放行抬起，保证单按 Ctrl 按下/抬起成对不卡键；
            # 首击即清 _ctrl_down_at，对 TSF TestKeyUp 双调用天然幂等；
            # 组合态点按放行不触发——老口径：语音只从空闲态开录）。
            if (not self._ctrl_used and self._ctrl_down_at
                    and time.time() - self._ctrl_down_at < 0.5
                    and self._pending is None
                    and (self.voice == "recording" or not self.comp)):
                now = time.time()
                if (self.voice == "recording"
                        or (self.voice is None and VOICE_DBL_MS > 0
                            and self._ctrl_tap_at
                            and now - self._ctrl_tap_at <= VOICE_DBL_MS / 1000.0)):
                    return True
                self._ctrl_down_at = 0.0
                if VOICE_DBL_MS > 0:
                    self._ctrl_tap_at = now
                return False
            self._ctrl_down_at = 0.0
            return False
        if vk in SHIFT_VKS:
            # Shift 轻点（≤0.5s 且期间无其它键）→ 切中英；
            # 组合态先按默认候选上屏再切（§7.2）；语音会话中不切（被吞）。
            # Ctrl 仍在按住（模块记账或 TSF 修饰态）→ 是和弦不是轻点
            # （2026-12-09 复核 P1 双保险，防 Ctrl keyup 先到漏记账）
            if (not self._shift_used and self._shift_down_at
                    and time.time() - self._shift_down_at < 0.5
                    and self._pending is None and not self.voice
                    and not self._ctrl_down_at
                    and not keyEvent.isKeyDown(VK_CONTROL)):
                if self.comp:
                    # 切英文前把组合按默认候选上屏（已选段 + 整串首选）
                    self._commit_lead(vk)
                if self.assoc:
                    self._assoc_close()  # 切英文态收起联想窗（Linux 同款）
                self.english = not self.english
                self._update_mode_icon()
                _log("toggled english=%s" % self.english)
            self._shift_down_at = 0.0
        return False

    def onKeyUp(self, keyEvent):
        vk = keyEvent.keyCode
        if self._pending is not None and vk == self._pending_vk:
            text, src = self._pending
            tail = self._pending_tail
            self._pending = None
            self._pending_vk = None
            self._pending_tail = ""
            if text:
                # 组合态标点（tail）随同落地，但不进 commit 请求：不学习、
                # 不打点（与独立标点同一口径），上屏的应用文本不变
                self.setCommitString(text + tail)
                req = {"op": "commit", "text": text, "input": src}
                self.pipe.transact(req)
                # P0a: 会话上文（尾部 50 字）——组合上屏都算"已打出"；
                # 独立标点（src 空）不算（对齐 Linux pushContext）。
                # 发送的是 push 前快照（A9 重排个性化用）。
                if src:
                    self.ctx = (self.ctx + text + tail)[-50:]
                    # A19 句尾联想：组合上屏后查下一词（链式选词同入口，
                    # _stash 已清窗、此处按新词重开；input=本次全量拼音，
                    # 与学习键一致）。原样拼音/独立标点 src 空不触发。
                    self._assoc_open(text, src)
                _log("commit %r <- %r (keyup) tail=%r ctx=%d"
                     % (text, src, tail, len(self.ctx)))
            return True
        if vk == VK_CONTROL and self._ctrl_down_at:
            # A24 双击 Ctrl 点按动作（已被 filterKeyUp 吃掉 keyup）：
            # 录音中单击=结束、识别中单击=取消（11-04 老口径）；
            # 空闲双击（两次干净点按 ≤0.5s 窗，conf 可调）=开录。
            self._ctrl_down_at = 0.0
            if self.voice == "recording":
                self._voice_stop()
            elif self.voice == "processing":
                pass  # 识别中单击 Ctrl 不再取消（2026-12-21 定案）：静音自动
                # 停后 processing 是说话间隙常态，误碰 Ctrl 会整段丢弃刚说
                # 的话；取消走 Esc。（现不可达——processing 的 Ctrl keyup
                # 已在 filterKeyUp 放行，防御性保留）
            elif (VOICE_DBL_MS > 0 and self._ctrl_tap_at
                  and time.time() - self._ctrl_tap_at <= VOICE_DBL_MS / 1000.0):
                self._ctrl_tap_at = 0.0
                self._voice_start()
            else:
                self._ctrl_tap_at = time.time()  # 首击记账，等第二次
            return True
        return False

    # ---- 内部 ----
    def _update_mode_icon(self):
        # 中/英 图标随模式切换；changeButton 不需要编辑会话，keyup 回包安全
        icon = os.path.join(self.icon_dir,
                            "ying.ico" if self.english else "zhong.ico")
        self.changeButton("windows-mode-icon", icon=icon)

    def _char(self, keyEvent):
        if keyEvent.isPrintableChar():
            return chr(keyEvent.charCode)
        vk = keyEvent.keyCode
        if ord("A") <= vk <= ord("Z"):
            return chr(vk + 32)
        return ""

    def _has_ctrl_alt_win(self, keyEvent):
        return (keyEvent.isKeyDown(VK_CONTROL) or keyEvent.isKeyDown(VK_MENU)
                or keyEvent.isKeyDown(VK_LWIN) or keyEvent.isKeyDown(VK_RWIN))

    def _map_punct(self, ch):
        if ch == '"':
            self._q1 = not getattr(self, "_q1", False)
            return "\u201c" if self._q1 else "\u201d"
        if ch == "'":
            self._q2 = not getattr(self, "_q2", False)
            return "\u2018" if self._q2 else "\u2019"
        if ch == "." and self._last_alnum:
            # 数字/拉丁后半角句点（fcitx5 标点同款规则）：小数点 "3.14"、
            # 英文直落后的 "." 不落全角"；"。"直接跟标点/中文时照旧全角
            return "."
        return PUNCT_MAP.get(ch, "")

    def _pages(self):
        # 分页数：按全表（词库区 + 前缀块；前缀块在首页 10 条之后自然分页）
        n = len(self.cands)
        return max(1, (n + PAGE_SIZE - 1) // PAGE_SIZE)

    def _page_idx(self, idx_in_page):
        # 页内第 idx_in_page 个候选在 cands 里的下标；越界 = -1
        idx = self.page * PAGE_SIZE + idx_in_page
        return idx if 0 <= idx < len(self.cands) else -1

    def _lead_idx(self, idx_in_page):
        # 「默认候选」类动作（组合态标点 / Shift 切换）用的下标：
        # 页首选是整串候选就用它；落在前缀块（单字/分词）上则退回首选整串
        # 候选——这些动作要一次结束组合，不能只上半个输入、丢掉剩余拼音
        idx = self._page_idx(idx_in_page)
        if 0 <= idx < len(self.parts) and self.parts[idx] is None:
            return idx
        return 0

    def _block_start(self):
        # 前缀块（逐字/分词确认的单字/分词候选）首下标；无块 = -1
        for i, n in enumerate(self.parts):
            if n is not None:
                return i
        return -1

    def _choose(self, idx, vk):
        # 选中候选 idx。前缀候选（parts 非空）只消耗输入前部 → 逐字/分词确认：
        # 已选文本固定、剩余拼音继续查询，组合不结束；最后一步选整串候选
        # （或剩余拼音只剩一个音节）时连同已选段一并上屏，commit 带完整
        # 拼音——server 学到的是「朱元璋 ↔ zhuyuanzhang」整词，下次直接可达。
        # 数字键/空格走这里；其余结束组合的动作走 _lead_idx（只认整串候选）。
        if idx < 0 or idx >= len(self.cands) or self._degraded:
            self._stash_raw(vk)
            return
        n = self.parts[idx] if idx < len(self.parts) else None
        if n is not None and 0 < n < len(self.comp):
            text = self.cands[idx]
            self.picks.append((text, self.comp[:n]))
            self.fixed += text
            self.src_done += self.comp[:n]
            self.comp = self.comp[n:]
            self.cursor = len(self.comp)
            self._query()  # picks 非空 → 新列表直接停在单字区（逐字连选）
            return
        self._stash(self.fixed + self.cands[idx], self.src_done + self.comp, vk)

    def _commit_lead(self, vk, **kw):
        # 「默认候选」类上屏（组合态标点 / Shift 切换）：已选段 + 当前页首选
        # 整串候选（_lead_idx：不落在前缀块上）。server 不可达时退化为原样
        # 上屏且不进学习——「朱yuanzhang」不是词，学了是垃圾
        if self._degraded:
            self._stash(self.fixed + self.comp, "", vk, **kw)
            return
        self._stash(self.fixed + self.cands[self._lead_idx(0)],
                    self.src_done + self.comp, vk, **kw)

    def _undo_pick(self):
        # 撤销最后一个已选段（逐字确认的退格回退）：已选文本退回、该段
        # 原始键串回到剩余拼音之前，组合串原样回来
        text, raw = self.picks.pop()
        self.fixed = self.fixed[:-len(text)]
        self.src_done = self.src_done[:-len(raw)]
        self.comp = raw + self.comp
        self.cursor = len(raw)
        self._query()

    def _stash_raw(self, vk):
        # 原样上屏拼音（Enter / 放行键前清组合）。逐字确认中途（fixed 非空）：
        # 已选字 + 剩余拼音原样落地，不进学习——「朱yuanzhang」不是词，学了是垃圾
        if self.fixed:
            self._stash(self.fixed + self.comp, "", vk)
        else:
            self._stash(self.comp, self.comp, vk)

    def _page_up(self):
        if self.page > 0:
            self.page -= 1
            self._render()
        # 首页：吞掉不误触

    def _page_down(self):
        if (self.page + 1) < self._pages():
            self.page += 1
            self._render()
        # 末页：吞掉

    def _query(self, poll=False):
        if self._in_vmode():
            self._query_vmode()
            return
        resp = self.pipe.transact({"op": "query", "input": self.comp,
                                   "limit": QUERY_LIMIT,
                                   # 逐字/分词确认：首页 10 条之后下发前缀块
                                   # （单字/分词候选，带 partial=消耗的原始键数）
                                   "partial": True,
                                   "context": self.ctx})
        if resp is None and _Breaker.is_open():
            # 熔断期间（server 半挂死，#33 补洞）降级可见：原文直出是既有
            # 语义，这里补一条原因（候选窗拼音行，2.6s 自清）；server 纯死
            # （未熔断）不提示、行为照旧
            self._toast_show("输入法服务无响应，已临时降级")
        # 局部构建 → 一次性换引用（轮询在 UI 线程跑，按键线程随时可能
        # 读这些字段；把交错窗口压到连续几条赋值指令内）
        cands, comments, parts = [], [], []
        came_from_server = False
        if resp and resp.get("ok"):
            for c in resp.get("candidates", []):
                if c.get("text"):
                    came_from_server = True
                    cands.append(c["text"])
                    comments.append(c.get("comment") or "")
                    parts.append(c.get("partial"))
        # A9: 本地重排状态（ready 时 server 已把 AI↑ 词提到第 2 位——前端
        # 只需照常渲染新顺序，无需任何重排逻辑）
        rr = (resp or {}).get("rerank", "off")
        if not cands:
            cands, comments, parts = [self.comp], [""], [None]  # 降级：原文即唯一候选
        self._degraded = not came_from_server
        self.cands, self.comments, self.parts = cands, comments, parts
        self.rerank = rr
        # A19 开关缓存（input.conf「句尾联想」，热重载即生效）；降级（server
        # 不可达）时 resp None → 关，不联想
        self._assoc_on = bool((resp or {}).get("assoc_tail"))
        # 轮询重查（同组合 pending→ready/换位次）不拉回页码，只钳位防越界；
        # 新组合（按键驱动或 comp 已变）回第 1 页——逐字确认进行中（已有
        # 已选段）除外：新列表直接停在单字区那一页，逐字连选不用每步翻页
        if poll and self.comp == self._q_comp:
            self.page = min(self.page, self._pages() - 1)
        elif self.picks:
            bs = self._block_start()
            self.page = bs // PAGE_SIZE if bs >= 0 else 0
        else:
            self.page = 0
        self._q_comp = self.comp
        if poll:
            # 轮询回调在 UI 线程：只刷候选窗，绝不动组合串（编辑会话属按键线程）
            self._render_window()
        else:
            self._render()
        self._arm_poll()

    def _arm_poll(self):
        w = _CandWindow.get()
        if not w:
            return
        # A9: 重排 pending 共用 tid=1 轮询
        if self.rerank == "pending" and self.comp:
            w.arm_poll(self._poll_delay, self._poll_rerank)
            self._poll_delay = 500
        else:
            w.cancel_poll()
            self._poll_delay = 350

    def _poll_rerank(self):
        # UI 线程定时器回调（350ms 首查 → 500ms 步进，对齐 Linux nextPhase）
        if not self.comp or self.english or self._pending is not None:
            return
        self._query(poll=True)

    # ---- A19 句尾联想窗 / A22 两阶段筛选（2026-12-06，Linux 同款）----
    def _assoc_open(self, text, input_keys):
        # 组合上屏后查下一词。触发条件对齐 Linux commit()：开关开（_assoc_on
        # = 最近 query 回包 assoc_tail）+ 上屏文本首字是 CJK（原样拼音/纯
        # 标点不是词，不联想）。items 空 = 无词收窗不打扰。
        if not self._assoc_on or not text or self.english:
            return
        if not ("\u4e00" <= text[0] <= "\u9fff"):
            return
        r = self.pipe.transact({"op": "assoc_next", "input": input_keys,
                                "text": text, "context": self.ctx})
        items = [(it.get("text"), it.get("py") or "")
                 for it in ((r or {}).get("items") or []) if it.get("text")]
        if not items:
            return
        self.assoc = items
        self.assoc_prev_in = input_keys
        self.assoc_prev_tx = text
        self._assoc_pending = (r or {}).get("filter") == "pending"
        self._assoc_polled = False
        self._toast = ""
        self._render_assoc()
        self._arm_assoc_poll()
        _log("assoc open %r <- %r items=%d filter=%s"
             % (text, input_keys, len(items), (r or {}).get("filter")))

    def _assoc_key(self, keyEvent, vk, ch):
        # 联想窗面板键位（buffer 恒空态）。返回 True=已吞键；False=调用方
        # 清窗后落正常分支（字母进组合等）。对齐 Linux addon：数字 1-9 选词
        # （超界=放弃收窗）、分号/空格选首位并链式（空格对齐「空格=选首位」
        # 惯例，六轮主人拍板；真打词间空格先 Esc 收窗）、Esc 清窗吞键、
        # Shift+1..3 删个人联想对（A19 四轮）、字母/标点/回车清窗落正常分支。
        if getattr(keyEvent, "repeatCount", 1) > 1:
            return False
        ctrl = keyEvent.isKeyDown(VK_CONTROL)
        alt = keyEvent.isKeyDown(VK_MENU)
        win_ = keyEvent.isKeyDown(VK_LWIN) or keyEvent.isKeyDown(VK_RWIN)
        if keyEvent.isKeyDown(VK_SHIFT) and not (ctrl or alt or win_):
            # Shift+1..3：删「上一词→该词」个人邻接边（内存移除 + tombstone
            # 落盘防 seed 挖回）；词库成组词条目不在个人表 → 拼音行提示
            d = self._digit_idx(keyEvent, ch)
            if d is not None and 1 <= d <= 3 and d - 1 < len(self.assoc):
                text = self.assoc[d - 1][0]
                r = self.pipe.transact({"op": "assoc_remove",
                                        "input": self.assoc_prev_in,
                                        "prev": self.assoc_prev_tx,
                                        "next": text})
                if (r or {}).get("removed"):
                    del self.assoc[d - 1]
                    self._assoc_pending = False  # 在途筛选作废（池已变）
                    if self.assoc:
                        self._render_assoc()
                    else:
                        self._assoc_close()
                else:
                    self._toast_show("「%s」来自词库搭配，不是个人联想记录，"
                                     "无法删除" % text)
                return True
            return False  # Shift+4..0：清窗落正常分支（符号照旧）
        if ctrl or alt or win_:
            return False  # 修饰组合放行应用（窗保持）
        if ch and ch in "123456789":
            idx = int(ch) - 1
            if idx < len(self.assoc):
                self._assoc_pick(idx, vk)
            else:
                self._assoc_close()  # 超界数字 = 放弃联想
            return True
        if ch == ";" or vk == VK_SPACE:
            self._assoc_pick(0, vk)
            return True
        if vk == VK_ESCAPE:
            self._assoc_close()
            return True
        return False

    def _assoc_pick(self, idx, vk):
        # 上屏+学习同普通 commit 口径（input=联想词拼音去空格——server 学到
        # 「快乐 ↔ kuaile」；keyup 兑现纪律不变）。commit 落地后 onKeyUp 里
        # _assoc_open 链式续查（毫秒级 IPC；空 = 无词，窗保持收起）
        text, py = self.assoc[idx]
        self._stash(text, "".join(py.split()), vk)

    def _assoc_close(self):
        # 显式收窗清状态（A19 五轮：不带残渲染）。在途筛选作废（A22）。
        self.assoc = []
        self.assoc_prev_in = ""
        self.assoc_prev_tx = ""
        self._assoc_pending = False
        w = _CandWindow.get()
        if w:
            w.hide()
            w.cancel_poll(2)

    def _render_assoc(self):
        # 联想窗复用自绘候选窗：拼音行=「联想」（或提示行），条目数字 1-n
        items = [(str(i + 1), t, None) for i, (t, _py) in enumerate(self.assoc)]
        w = _CandWindow.get()
        if w:
            w.set_anchor(self._caret_rect)
            w.show(self._toast or "联想", items)

    def _arm_assoc_poll(self):
        w = _CandWindow.get()
        if not w:
            return
        if self._assoc_pending and self.assoc:
            # A22 两阶段：pending → 空闲续查（350ms 首查、250ms 步进，A9
            # 同口径）；ready 原窗替换；off/判负 → 停
            w.arm_poll(250 if self._assoc_polled else 350, self._poll_assoc,
                       tid=2)
            self._assoc_polled = True
        else:
            w.cancel_poll(2)
            self._assoc_polled = False

    def _poll_assoc(self):
        # UI 线程定时器（A22：查的是「上一词」——两阶段之间上一词不变，
        # 变了窗就关了）。窗已被交互关闭 = assoc 空，结果作废不打扰。
        if not self.assoc or self.comp or self._pending is not None:
            return
        r = self.pipe.transact({"op": "assoc_next",
                                "input": self.assoc_prev_in,
                                "text": self.assoc_prev_tx,
                                "context": self.ctx})
        f = (r or {}).get("filter")
        if f == "ready":
            items = [(it.get("text"), it.get("py") or "")
                     for it in ((r or {}).get("items") or []) if it.get("text")]
            if items:
                self._assoc_pending = False
                self.assoc = items
                self._render_assoc()
        elif f != "pending":
            self._assoc_pending = False  # off / 判负：停
        self._arm_assoc_poll()

    # ---- A24 语音会话（Linux VOICE.md 同款 op；上屏缺省直投，编辑窗可选）----
    def _voice_start(self):
        # 编辑窗互斥：窗在屏时忽略新语音触发（单例窗只有一份文本区，新
        # 会话 ready 重开会覆盖未确认草稿）。Esc 收窗 / Enter 上屏后再说。
        # 2026-12-24 起与开关值解耦（开关关也用 peek 探测——防主人切到
        # 直投后，在屏编辑窗里的未确认草稿被新会话覆盖）；peek 只读不建窗，
        # 探到在屏才 get()（此时必有已建实例，get 只回不建）
        ed = None
        if _VoiceEditor.peek():
            ed = _VoiceEditor.get()
        elif _load_voice_editor():
            ed = _VoiceEditor.get()
        if ed is not None and ed.is_open():
            _log("voice start blocked: editor open")
            cap = _VoiceCapsule.get()
            if cap:
                cap.show_error("先收编辑窗（Enter 上屏 / Esc 取消）")
                self._arm_voice_hide()
            return
        r = self.pipe.transact({"op": "voice_start"})
        if r is None and _Breaker.is_open():
            # 熔断期间（server 半挂死，#33 补洞）：报真因，别再误报「未启用」
            self._voice_error("输入法服务无响应")
            return
        if r and r.get("ok"):
            self.voice = "recording"
            self._voice_cand_shown = False  # 新会话清回退标记
            cap = _VoiceCapsule.get()
            if cap:
                cap.click_cb = self._voice_click
                cap.show_recording(0, 180000, 0.0)
            else:
                self._voice_show("● 录音中…（Esc 取消 / 单击左 Ctrl 停）")
            self._arm_voice_poll()
            _log("voice start")
        else:
            err = (r or {}).get("error", "语音输入未启用")
            self._voice_error(err)

    def _voice_click(self):
        # 胶囊点击（UI 线程回调）：录音中=停止并整理（Linux 胶囊同款）；
        # ✓/✗ 提示期（voice 已 None）=立即收起；识别中不响应（防误停）
        if self.voice == "recording":
            self._voice_stop()
        elif self.voice is None:
            cap = _VoiceCapsule.get()
            if cap:
                cap.hide()

    def _voice_stop(self):
        r = self.pipe.transact({"op": "voice_stop"})
        if r and r.get("ok"):
            self.voice = "processing"
            # 识别中状态只在胶囊缺席时走候选窗回退——胶囊在役时这句曾经
            # 无条件写候选窗（12-21 主人报「文本上屏后框不消失」的真凶：
            # 该候选窗无人收尾、一直挂在光标边）
            if not _VoiceCapsule.get():
                self._voice_show("… 识别中")
            _log("voice stop")
        else:
            self._voice_error((r or {}).get("error", "结束录音失败"))
            self.voice = None

    def _voice_cancel(self):
        self.pipe.transact({"op": "voice_cancel"})
        self._voice_end()
        _log("voice cancel")

    def _voice_end(self):
        self.voice = None
        # 会话终结即收窗（12-21 主人定案「结束即消失」）：胶囊必收；候选窗
        # 只在本会话被语音回退用过时才收（不能盲收——联想窗等正常候选同住
        # 此窗）。「… 识别中」残留事故：胶囊在役时 _voice_stop 曾无条件走
        # 候选窗回退，该窗无人收尾
        cap = _VoiceCapsule.get()
        if cap:
            cap.end_session()  # #32 收口：终结代+HIDE 入队，UI 线程执行收尾
        if self._voice_cand_shown:
            # 候选窗回退路径（胶囊缺席）：同款竞态残余面更窄（_voice_poll
            # 中段 voice 复查已堵 transact 期间终结的主窗口；候选窗 SHOW/
            # HIDE 同时承载打字主流，不套会话代以免手术面扩大），留观察
            w = _CandWindow.get()
            if w:
                w.cancel_poll(4)
                w.hide()
        self._voice_cand_shown = False

    def _arm_voice_poll(self):
        # 轮询挂胶囊（缺席退化候选窗）。300ms：胶囊动效的数据节拍（电平/
        # 计时）+ready 感知（旧 900ms 压到 300）；poll 只读状态，_io_lock
        # 与按键线程互斥，录音中无键争用。开录/续挂前先摘 tid=6 错误卡
        # 自收——错误卡 2s 窗口内开新会话，否则到点自收会把录音胶囊藏掉
        w = _VoiceCapsule.get() or _CandWindow.get()
        if w:
            w.cancel_poll(6)
            w.arm_poll(300, self._voice_poll, tid=4)

    def _voice_poll(self):
        # UI 线程回调：状态机推进 + 胶囊刷新（不改组合串）。轮询走同一
        # LingxiPipe（_io_lock 与按键线程互斥，300ms 一次开销可忽略）
        if not self.voice:
            return
        r = self.pipe.transact({"op": "voice_poll"})
        if not self.voice:
            # transact 让出 GIL 期间会话被 key 线程终结（Esc 等，#32）：迟到
            # 回包不得再展示/续挂——否则已收的胶囊以录音态重开且无人轮询；
            # Esc 后迟到的 ready 也不再弹编辑窗（取消意图优先）
            return
        if not r or not r.get("ok"):
            # 熔断已开 >10s = server 半挂死而非瞬时抖动（#33 补洞）：不再
            # 假装「正在听…」轮到天荒地老，收会话明示失败；10s 内容忍
            # （_voice_poll_retry 照转，瞬时抖动不杀录音）
            if _Breaker.open_for() > 10.0:
                self._voice_end()
                self._voice_error("输入法服务无响应")
                return
            self._voice_poll_retry()
            return
        st = r.get("state", "idle")
        cap = _VoiceCapsule.get()
        if st == "recording":
            if cap:
                cap.show_recording(r.get("elapsed_ms") or 0,
                                   r.get("max_ms") or 180000,
                                   r.get("level") or 0.0)
            else:
                self._voice_show("● 录音中…（Esc 取消）")
            self._arm_voice_poll()
        elif st == "processing":
            self.voice = "processing"
            if cap:
                cap.show_processing(r.get("partial") or "")
            else:
                self._voice_show("… 识别中")
            self._arm_voice_poll()
        elif st == "ready":
            # 状态串现役="ready"（Phase::Ready::as_str）。11-04 老代码判
            # "done"——Linux 侧后续轮次改过枚举名，照搬会静默丢结果（考古
            # 发现的坑，此处按现役 server 口径）
            text = r.get("text") or ""
            if text and not r.get("multiline_commit", True):
                # 「语音多行提交 = 0」（server 随 poll 下发，win 此前不消费、
                # 开关无效——审查 #2）：整理输出的换行压平成空格，对齐 Linux
                # （注入通道无 TSF commit 面，\n 在聊天框等应用等效回车）
                text = " ".join(
                    ln.strip() for ln in text.splitlines() if ln.strip())
            llm = 1 if r.get("llm_used") else 0
            self._voice_end()
            if not text:
                self._voice_error("没有识别到语音")
                return
            # 2026-12-21 编辑窗确认制定案：ready 即弹可编辑窗，主人改字/
            # 确认后 Enter 才注入**当时**前台。旧「前台守卫：窗口已切换，
            # 放弃上屏」随直注入一并退役（当日两起丢字事故的根因①）；
            # 注入失败窗保留重试，无静默丢弃路径
            self._voice_present(text, llm)
        elif st == "error":
            self._voice_end()
            self._voice_error(r.get("error") or "语音识别失败")
        else:  # idle
            if self.voice == "processing":
                # processing 中收到 idle = ready/error 回包在管道层丢失
                # （server 已交付归 Idle）或 server 重启：静默收窗=无声丢字
                # （审查 #5），按错误明示
                self._voice_end()
                self._voice_error("识别结果丢失（请重说）")
                return
            self._voice_end()
            # 录音中 idle：静音自动停/超时看门狗后未及 poll 的窗口——若 PCM
            # 已识别完 server 会先给 processing→ready；这里直接 idle=会话被
            # 吞，静默收窗。

    def _voice_present(self, text, llm):
        # 识别完成呈现（2026-12-24 缺省直投）：conf「语音编辑窗」开（或配置
        # 编辑器「语音」页选「弹出编辑窗」）→弹窗等确认；关=直注入。
        # 无静默丢弃路径：直注入失败也兜底弹窗带原文（主人可改后重试），
        # 窗口初始化失败（get()=None 哨兵）才退回纯 ✗ 提示。on_confirm/
        # on_cancel 在编辑窗 UI 线程回调——_voice_poll 本就跑在胶囊/候选
        # 窗 UI 线程，pipe._io_lock 串行，同线程序
        if _load_voice_editor():
            ed = _VoiceEditor.get()
            if ed is not None:
                ed.open(text, self._voice_on_confirm, self._voice_on_cancel)
                _log("voice editor open %d 字 llm=%d" % (len(text), llm))
                return
            _log("voice editor absent, direct inject fallback")
        if _send_text(text):
            self._voice_commit(text)
            _log("voice done %d 字 llm=%d" % (len(text), llm))
            return
        _log("direct inject fail, editor fallback reopen")
        self._voice_error("文本注入失败（前台窗口可能拒绝输入）")
        ed = _VoiceEditor.get()
        if ed is not None:
            ed.open(text, self._voice_on_confirm, self._voice_on_cancel)

    def _voice_commit(self, text):
        # 上屏兑现（旧 ready 分支原样搬来）：语音走普通 commit（input 空
        # =语音类）——server 跳过落盘/学习（2026-11-05 定案），ctx 照常衔接
        self.pipe.transact({"op": "commit", "text": text})
        self.ctx = (self.ctx + text)[-50:]

    def _voice_on_confirm(self, text):
        # 编辑窗 UI 线程回调：窗已隐、前台应已归还，text=主人确认（可能改过）
        # 的最终文本。目标窗校验不过 / 注入失败 → ✗ 提示+编辑窗原地重开
        # （文本还在，可改后重试；没有静默丢弃路径）。重开不判开关——回调
        # 发生时编辑窗必在役（会话已选了确认制路径）
        ed = _VoiceEditor.get()
        if ed is not None and not ed.ensure_target_front():
            _log("voice editor confirm target lost, reopen")
            self._voice_error("目标窗口未能回到前台，未注入")
            ed.open(text, self._voice_on_confirm, self._voice_on_cancel)
            return
        if _send_text(text):
            self._voice_commit(text)
            _log("voice editor confirm %d 字 inject ok" % len(text))
            return
        _log("voice editor confirm inject fail, reopen")
        self._voice_error("上屏失败：目标窗口可能拒绝输入")
        if ed is not None:
            ed.open(text, self._voice_on_confirm, self._voice_on_cancel)

    def _voice_on_cancel(self):
        _log("voice editor cancel")

    def _voice_poll_retry(self):
        # 瞬时失败（管道忙/实例交接窗口）不影响会话，继续轮
        if self.voice:
            self._arm_voice_poll()

    def _voice_show(self, text):
        # 文字退化路径：胶囊不可用时语音状态走候选窗浮标
        self._voice_cand_shown = True  # 收尾 _voice_end 据此收候选窗
        w = _CandWindow.get()
        if w:
            w.show("", [("", text, None)])

    def _voice_error(self, err):
        cap = _VoiceCapsule.get()
        w = cap or _CandWindow.get()
        if w:
            if cap:
                cap.show_error(err)
            else:
                w.show("", [("", "✗ " + err, None)])
            w.cancel_poll(4)  # 杀轮询防迟到拍再展示；tid=6 自收不受影响（#32）
        _log("voice error: %s" % err)
        self._arm_voice_hide()
        self.voice = None

    def _arm_voice_hide(self):
        # ✗ 错误提示 2s 后收起（✓ 已随上屏即收，12-21 定案）。tid=6 独立于
        # 轮询 tid=4：会话终结收口（end_session）只杀 4——同 tid 曾被 poll
        # 收尾 cancel 连带杀掉自收，错误提示一闪即没（#32 竞态另一半）；
        # 也不可复用 A22 的 tid=2（#31：同 tid 覆写回调+重置会吞在途筛选）。
        # tid=6 与轮询生命周期可能短暂并存（错误卡在屏时开新会话），由
        # _arm_voice_poll 开头显式摘除
        def _hide():
            w2 = _VoiceCapsule.get() or _CandWindow.get()
            if w2:
                w2.hide()
        w = _VoiceCapsule.get() or _CandWindow.get()
        if w:
            w.arm_poll(2000, _hide, tid=6)

    def _toast_show(self, msg):
        # 候选窗拼音行临时提示（2.6s 自清，tid=3；组合态/联想窗在场才可见）
        self._toast = msg
        if self.comp:
            self._render_window()
        elif self.assoc:
            self._render_assoc()
        w = _CandWindow.get()
        if w:
            w.cancel_poll(3)
            w.arm_poll(2600, self._toast_clear, tid=3)

    def _toast_clear(self):
        if self._toast:
            self._toast = ""
            if self.comp:
                self._render_window()
            elif self.assoc:
                self._render_assoc()

    # ---- A18 候选窗删词/置顶（2026-12-06，组合态限定；Linux 同款）----
    _SYM2DIGIT = {"!": 1, "@": 2, "#": 3, "$": 4, "%": 5, "^": 6,
                  "&": 7, "*": 8, "(": 9}

    def _digit_idx(self, keyEvent, ch):
        # 主键区/小键盘数字与 Shift 符号键统一映射 0-9（A18/A19 同款口径）
        vk = keyEvent.keyCode
        if 0x30 <= vk <= 0x39:
            return vk - 0x30
        if 0x60 <= vk <= 0x69:
            return vk - 0x60
        return self._SYM2DIGIT.get(ch)

    def _a18_target(self, keyEvent):
        # A18 目标候选下标（无副作用判定，filter/on_down 两处共用）：组合态、
        # 非 V 态、单修饰（Ctrl=置顶 / Shift=删词，不带 Alt/Win）、数字键
        # 在场且当前页该位有候选。长按重复不拦（连删失控）。
        if not self.comp or self._in_vmode():
            return None
        if getattr(keyEvent, "repeatCount", 1) > 1:
            return None
        ctrl = keyEvent.isKeyDown(VK_CONTROL)
        alt = keyEvent.isKeyDown(VK_MENU)
        win_ = keyEvent.isKeyDown(VK_LWIN) or keyEvent.isKeyDown(VK_RWIN)
        if not ((ctrl and not (alt or win_))
                or (keyEvent.isKeyDown(VK_SHIFT)
                    and not (ctrl or alt or win_))):
            return None
        d = self._digit_idx(keyEvent, self._char(keyEvent))
        if d is None:
            return None
        idx = self.page * PAGE_SIZE + (9 if d == 0 else d - 1)
        return idx if 0 <= idx < len(self.cands) else None

    def _a18_key(self, keyEvent, vk, ch):
        # Shift+数字 = 删学习条目（热删；词库词 core 只读 → 拼音行提示）；
        # Ctrl+数字 = 置顶（learned 满次数热生效 + overrides 持久层，server
        # 重启恒顶）。input 口径 = 已选段+剩余拼音（与 commit 学习键一致；
        # Linux 用裸 buffer，逐字确认中途对不上学习条目——win 取全量更准）。
        # 动作后重查刷新（删词回退排序 / 置顶上首位）。返回 True=已吞键。
        idx = self._a18_target(keyEvent)
        if idx is None:
            return False
        text = self.cands[idx]
        src = self.src_done + self.comp
        if keyEvent.isKeyDown(VK_CONTROL):
            self.pipe.transact({"op": "override_boost", "input": src,
                                "text": text})
        else:
            r = self.pipe.transact({"op": "learn_remove", "input": src,
                                    "text": text})
            if not (r or {}).get("removed"):
                self._toast_show("「%s」是词库词（只读），只有学习过的词可删"
                                 % text)
                return True
        self._query()
        return True

    # ---- A21 V 模式（2026-12-06，全拼限定；Linux A21 同款）----
    _VMODE_CHARS = "0123456789+-*/=.()^:"

    def _in_vmode(self):
        # 拼音无 v 声母，全拼下 v 开头零冲突；双拼方案里 v 是合法声母键位
        # （flypy=zh 等），让位不进 V 态
        return (bool(self.comp) and self.comp[0] == "v"
                and _SP_SCHEME == "quanpin")

    def _vmode_key(self, keyEvent, vk, ch):
        # 数字/字母/算术符号全部入 buffer 组算式或快接词（数字键**不选候选**
        # ——算式连续性优先）；Space 上屏首位候选（silent：src 空 → server
        # 零学习零审计，日期/计算结果不是词）；Ctrl/Alt/Win 组合放行应用
        # （vmode 无删词/置顶语义）。Esc/Enter/退格/翻页/标点落既有分支。
        # 返回 True=已吞键。
        if self._has_ctrl_alt_win(keyEvent):
            return False
        ins = None
        if ch.isascii() and ch.isalpha() and not keyEvent.isKeyDown(VK_SHIFT):
            ins = ch.lower()
        elif ch == "=":
            ins = "+"  # = 与 + 同作加号（= 主位免 Shift；v3=4 即 v3+4）
        elif ch and ch in self._VMODE_CHARS:
            ins = ch
        elif 0x30 <= vk <= 0x39:
            ins = chr(vk)      # 主键区数字无 charCode 时兜底
        elif 0x60 <= vk <= 0x69:
            ins = chr(0x30 + vk - 0x60)  # 小键盘数字
        if ins:
            if len(self.comp) < 32:
                self.comp = (self.comp[:self.cursor] + ins
                             + self.comp[self.cursor:])
                self.cursor += 1
                self._query()
            return True
        if vk == VK_RETURN:
            # Enter 原样上屏（win：src 空 silent 不进学习——"v1984" 不是词，
            # 学了是垃圾；Linux 裸 buffer 学习口径在此不取）
            self._stash(self.comp, "", vk)
            return True
        if vk == VK_SPACE:
            text = self.cands[0] if self.cands else self.comp
            self._stash(text, "", vk)
            self.ctx = (self.ctx + text)[-50:]  # pushContext 同普通 commit
            return True
        return False

    def _query_vmode(self):
        # vmode_query 直查（纯本地规则，不走 engine beam；无重排无联想）。
        # 空候选 = 非法 V 串原样上屏兜底（Space/Enter 静默落地）。
        resp = self.pipe.transact({"op": "vmode_query", "input": self.comp})
        items = [it for it in ((resp or {}).get("items") or []) if it]
        self._degraded = False
        self._assoc_on = False
        self.rerank = "off"
        if items:
            self.cands = items
            self.comments = [""] * len(items)
            self.parts = [None] * len(items)
        else:
            self.cands = [self.comp]
            self.comments = [""]
            self.parts = [None]
        self.page = 0
        self._q_comp = self.comp
        w = _CandWindow.get()
        if w:
            w.cancel_poll()  # 旧重排轮询作废（vmode 无重排）
        self._render()

    def _render(self):
        # 逐字确认中途：组合串 = 已选字（固定）+ 剩余拼音，光标落在剩余段内
        self.setCompositionString(self.fixed + self.comp)
        self.setCompositionCursor(self.cursor + len(self.fixed))
        self._render_window()

    def _render_window(self):
        items = []
        start = self.page * PAGE_SIZE
        for i, text in enumerate(self.cands[start:start + PAGE_SIZE]):
            items.append((str((i + 1) % 10), text, None))
        pages = self._pages()
        # 翻页行（Linux P3-A2 同款）：满 10 条的非末页在词库行下方插
        # "▸ 下一页（N/M）"——无数字键、鼠标可点（键翻页照旧），短末页不插。
        # 页码不再进拼音行（Linux preedit 不动），由翻页行文案承载。
        # 下一页起首是前缀块（逐字确认的单字区）时文案带「·单字」提示
        # （单字固定在首页之后一页，这是它唯一的入口提示）
        if len(items) == PAGE_SIZE and (self.page + 1) < pages:
            nxt = self._page_idx(PAGE_SIZE)
            # 只在"下一页正是单字区开头"时提示（单字区自己翻页不再重复提示）
            in_block = nxt >= 0 and nxt == self._block_start()
            items.append(("\u25b8",
                          "下一页%s（%d/%d）" % ("·单字" if in_block else "",
                                                self.page + 2, pages),
                          self._click_next_page))
        py = self._toast or (self.fixed + self.comp)
        w = _CandWindow.get()
        if w:
            w.set_anchor(self._caret_rect)
            w.show(py, items)
        _log("render %r -> %d cands page %d/%d rerank=%s"
             % (self.comp, len(self.cands), self.page + 1, pages, self.rerank))

    def _click_next_page(self):
        # 翻页行点选回调（UI 线程）：同重排轮询纪律——只动页码+刷候选窗，
        # 绝不动组合串（编辑会话属按键线程）
        if (self.page + 1) < self._pages():
            self.page += 1
            self._render_window()

    def _reset(self):
        self.comp = ""
        self.cursor = 0
        self.cands = []
        self.comments = []
        self.parts = []
        self.picks = []
        self.fixed = ""
        self.src_done = ""
        self._degraded = False  # 上次 query server 无应答（候选=原文降级）
        self.rerank = "off"
        self.page = 0
        self._poll_delay = 350
        # _assoc_on 不在此复位：它是 input.conf 配置缓存（Linux 同款），只随
        # 每次 query 回包刷新；keyup commit 在 _reset 之后才查联想，必须活着
        self.assoc = []
        self.assoc_prev_in = ""
        self.assoc_prev_tx = ""
        self._assoc_pending = False
        self._assoc_polled = False
        self._toast = ""
        self.setCompositionString("")
        w = _CandWindow.get()
        if w:
            w.hide()
            w.cancel_poll()
            w.cancel_poll(2)  # A22 联想筛选轮询
            w.cancel_poll(3)  # 提示行清场

    def _stash(self, text, src, vk, tail=""):
        # keydown 只记录，keyup 兑现（commitString 不进 keydown 回包）；
        # tail = 组合态标点，随 text 落应用，但不进 commit 请求
        self._pending = (text, src)
        self._pending_vk = vk
        self._pending_tail = tail
        # 句点半角判定基准随上屏文本更新：上屏尾字符是 ASCII 数字/拉丁则
        # 后续"."保持半角（"3.14"、上屏"haha"后接"."），中文/标点则回全角
        shown = text + tail
        self._last_alnum = shown[-1:].isascii() and shown[-1:].isalnum()
        self._reset()

def _warmup():
    pipe = LingxiPipe()
    try:
        pipe.transact({"op": "query", "input": "a", "limit": 1})
        pipe.close()
    except Exception:  # noqa: BLE001
        pass
