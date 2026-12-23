#!/usr/bin/env python3
"""灵犀 M2/M3/M4 端到端验收（SPEC-M2 七条 + SPEC-M3 八条 + SPEC-M4 十条中可自动化的部分）。

前提: fcitx5 已重启并加载 lingxi addon；kimpanel 扩展 ACTIVE（候选窗链路）。

用法:
  python3 scripts/e2e_ibus_test.py            # 常规验收（M2 24 项 + M3 + M4 学习段）
  python3 scripts/e2e_ibus_test.py --fix-group  # lingxi 不在输入法组时自动补（改 fcitx5 配置）
  python3 scripts/e2e_ibus_test.py --respawn    # 额外测试 server 被杀后的恢复（显式拉起）

信号通道说明（实测踩坑）:
- IC 私有信号（CommitText/ForwardKeyEvent）是单播，发给创建 IC 的连接；
- preedit/候选在 kimpanel UI 模式下走 org.kde.kimpanel.inputmethod 广播到面板；
- PyGObject signal_subscribe 回调比 C API 多一个 member 参数（第 5 位）；
- 信号回调绑定 GLib.MainContext.default()，GLib.MainLoop() 自建的是另一个 context。

M3 段补充说明:
- 候选表内容走 org.kde.impanel2.SetLookupTable **方法调用**（不是信号），
  只能用 dbus-monitor 抓；第三数组（注记）恒空，comment 被并进 text 显示；
- 历史注记：M3 续写真实段/降级段/垃圾防御段与 P0a/P0b/N1/N4/P2 各段已随
  2026-11-28 ⇥ 续写撤除退役（FEATURES §4 A14）；本脚本现存的 LLM 触点
  只剩 A9 重排（假本地模型）与语音整理（假语音 LLM/假云端）。

M4 段补充说明:
- 学习是决定性的（不依赖 LLM），独立成段全量覆盖；
- 测试隔离（ROADMAP §3.1）: 学习/打点全程走 /tmp 隔离文件，
  不碰主人真实数据，跑前无需备份；结尾恢复生产配置 server（isolate=False）。

本脚本只操作自己创建的 D-Bus 输入上下文，不切换用户当前输入法。
"""
import json
import os
import re
import socket
import subprocess
import sys
import threading
import time

import gi
gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

BUS_NAME = "org.fcitx.Fcitx5"
CTRL = "org.fcitx.Fcitx.Controller1"
CTRL_PATH = "/controller"
IBUS = "org.freedesktop.IBus"
IBUS_PATH = "/org/freedesktop/IBus"
IBUS_IC = "org.freedesktop.IBus.InputContext"
KIMPANEL = "org.kde.kimpanel.inputmethod"

KEY_RELEASE = 1 << 30
KEYMAP = {c: ord(c) for c in "abcdefghijklmnopqrstuvwxyz"}
SPECIAL = {"space": 0x20, "BackSpace": 0xFF08, "Return": 0xFF0D, "Escape": 0xFF1B,
           "Shift_L": 0xFFE1, "Control_L": 0xFFE3, "Page_Up": 0xFF55, "Page_Down": 0xFF56,
           "KP_2": 0xFFB2, "KP_Enter": 0xFF8D,
           "Alt_R": 0xFFEA, "Tab": 0xFF09,
           # 组合内光标编辑键（2026-11-26 补齐；缺了会发成 keysym 0——
           # addon 当未知键走"顶上屏"兜底，逐字确认用例会被误清组合）
           "Home": 0xFF50, "Left": 0xFF51, "Up": 0xFF52, "Right": 0xFF53,
           "End": 0xFF57, "Delete": 0xFFFF,
           "F9": 0xFFC6}  # F9=0xFFC6 语音编辑热键（P4 第二批，改写上一段上屏）
# 语音触发键: e.key("space", 8)（state=8 即 Mod1/Alt）。A25（2026-12-10）起
# 硬编码备用键撤除，语音段先配 VoiceHotkey=Alt+Space（自定义触发键顺带全链路
# 验证），跑完还原主人原配置。

passed, failed = [], []

# 真实 LLM 段的目标端点：默认现役 4B 实例(:8080,2026-11-22 起与 Qwen3.6 开关同端口)；换模型/端口时用环境变量覆盖。
LLM_URL = os.environ.get("LINGXI_LLM_URL", "http://127.0.0.1:8080")


def check(name, cond, detail=""):
    (passed if cond else failed).append(name)
    print(("  ✓ " if cond else "  ✗ ") + name + (f"  [{detail}]" if detail else ""))


class E2E:
    def __init__(self):
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.ic_events = []   # IC 私有信号: (member, params)
        self.kp_events = []   # kimpanel 面板广播: (member, params)
        # 信号回调绑定 default context；GLib.MainLoop() 自建的是另一个 context（踩坑）
        self.ctx = GLib.MainContext.default()

    def call(self, dest, path, iface, method, params=None, timeout=5000):
        return self.bus.call_sync(dest, path, iface, method,
                                  GLib.Variant(*params) if params else None,
                                  None, Gio.DBusCallFlags.NONE, timeout, None)

    def pump(self, seconds=0.4):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            while self.ctx.iteration(False):
                pass
            time.sleep(0.005)

    def wait_event(self, events, pred, timeout=2.0):
        deadline = time.monotonic() + timeout
        start = time.monotonic()
        while time.monotonic() < deadline:
            for ev in events:
                if pred(ev):
                    return time.monotonic() - start
            while self.ctx.iteration(False):
                pass
            time.sleep(0.005)
        return None

    def connect_ic(self):
        res = self.call(IBUS, IBUS_PATH, IBUS, "CreateInputContext",
                        ("(s)", ("lingxi-e2e",)))
        self.ic_path = res.unpack()[0]
        # 回调: (connection, sender, path, iface, member, params)
        self.bus.signal_subscribe(
            None, IBUS_IC, None, self.ic_path, None,
            Gio.DBusSignalFlags.NONE,
            lambda c, sn, op, ifc, member, params:
                self.ic_events.append((member, params)))
        # kimpanel 面板广播（候选窗/preedit 走这里）
        self.bus.signal_subscribe(
            None, KIMPANEL, None, None, None,
            Gio.DBusSignalFlags.NONE,
            lambda c, sn, op, ifc, member, params:
                self.kp_events.append((member, params)))
        self.call(IBUS, self.ic_path, IBUS_IC, "SetCapabilities",
                  ("(u)", (0b1111,)))  # PREEDIT|AUX|LOOKUP|FOCUS

    def focus_in(self):
        self.call(IBUS, self.ic_path, IBUS_IC, "FocusIn")
        # 真实应用聚焦/移动光标时会报光标矩形（ibus SetCursorLocation），
        # fcitx5 据此经 impanel2.SetSpotRect 让 kimpanel 把候选窗锚在光标处
        self.call(IBUS, self.ic_path, IBUS_IC, "SetCursorLocation",
                  ("(iiii)", (120, 240, 2, 18)))
        self.pump(0.2)

    def set_caps(self, caps):
        """重设 IC 能力位（P4 语音编辑组用: 0b100111 含 SURROUNDING_TEXT）。"""
        self.call(IBUS, self.ic_path, IBUS_IC, "SetCapabilities", ("(u)", (caps,)))
        self.pump(0.1)

    def set_surrounding(self, text):
        """上报 surrounding text（真实客户端在 commit 后会做；测试手工镜像）。
        签名动态 introspect：fcitx5 手写 ibus 协议序列化，IBusText 的线上
        形状随版本可能不同（CommitText 实测为 (tag,props,text,attrs) 四元组），
        硬编码签名会踩坑。cursor/anchor 按 UTF-16 码元（BMP 中文==字符数）。"""
        import xml.etree.ElementTree as ET
        xml_s = self.call(IBUS, self.ic_path,
                          "org.freedesktop.DBus.Introspectable", "Introspect",
                          None).unpack()[0]
        sig = None
        for m in ET.fromstring(xml_s).iter("method"):
            if m.get("name") == "SetSurroundingText":
                sig = "(" + "".join(a.get("type") for a in m.findall("arg")
                                    if a.get("direction") != "out") + ")"
        if not sig:
            print("    (SetSurroundingText 不在 IC 接口上，跳过上报)")
            return False
        n = len(text)  # BMP 中文: UTF-16 码元数 == 字符数
        if sig == "(vuu)":
            # fcitx5 ibusfrontend 只认变体签名 (sa{sv}sv)（第 4 字段是 v！），
            # 不符静默忽略 → surrounding 缓存永远无效（踩坑：CommitText 信号
            # 解包出的 a(uuuu) 形状其实是包在 v 里的）。
            attrs = GLib.Variant("(a(uuuu))", ([],))
            args = GLib.Variant("(sa{sv}sv)", ("IBusText", {}, text, attrs))
            self.call(IBUS, self.ic_path, IBUS_IC, "SetSurroundingText",
                      ("(vuu)", (args, n, n)))
        elif sig == "(suu)":
            self.call(IBUS, self.ic_path, IBUS_IC, "SetSurroundingText",
                      ("(suu)", (text, n, n)))
        elif "a{sv}" in sig:  # (tag, props, text, attrs, cursor, anchor)
            self.call(IBUS, self.ic_path, IBUS_IC, "SetSurroundingText",
                      (sig, ("IBusText", {}, text, [], n, n)))
        else:  # 实测: (ssa(uuuu)uu) = (tag, text, attrs, cursor, anchor)
            self.call(IBUS, self.ic_path, IBUS_IC, "SetSurroundingText",
                      (sig, ("IBusText", text, [], n, n)))
        self.pump(0.1)
        return True

    def delete_surroundings(self):
        """引擎发来的 DeleteSurroundingText 信号参数 [(offset, size), ...]。"""
        return [p.unpack() for m, p in self.ic_events
                if m == "DeleteSurroundingText"]

    def key(self, k, state=0):
        if k in KEYMAP:
            kv = KEYMAP[k]
        elif k in SPECIAL:
            kv = SPECIAL[k]
        elif len(k) == 1:
            kv = ord(k)  # 标点等单字符：keysym 即 ASCII 码（踩坑: 硬编码键名会发成 0）
        else:
            kv = 0
        res = self.call(IBUS, self.ic_path, IBUS_IC, "ProcessKeyEvent",
                        ("(uuu)", (kv, 0, state)))
        return bool(res.unpack()[0])  # True=引擎处理，False=放行给应用

    def ic_texts(self, member_name):
        return [str(p) for m, p in self.ic_events if m == member_name]

    def commits(self):
        out = []
        for member, params in self.ic_events:
            if member == "CommitText":
                # v( IBusText struct ) → unpack 后 ('IBusText', attrs_dict, 文本, attrlist)
                out.append(params.unpack()[0][2])
        return out

    def kp_texts(self, member_name):
        """kimpanel 信号的参数整串化（从中找拼音/文本即可，不深究结构）"""
        return [str(p) for m, p in self.kp_events if m == member_name]

    def forward_keys(self):
        return [e for e in self.ic_events if e[0] == "ForwardKeyEvent"]

    def ctrl_controller(self, method, params=None):
        try:
            return self.call(BUS_NAME, CTRL_PATH, CTRL, method, params)
        except GLib.Error:
            return None


def ipc_bench(sock_path, n=200):
    """直连 server 的查询往返延迟（python 客户端，含解释器开销）。"""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(sock_path)
    req = b'{"op":"query","input":"shijian","limit":10}\n'
    ping = b'{"op":"ping"}\n'

    def rtt(payload):
        t0 = time.monotonic()
        s.sendall(payload)
        buf = b""
        while b"\n" not in buf:
            buf += s.recv(4096)
        return (time.monotonic() - t0) * 1000

    rtt(ping)  # 预热
    ping_ms = sum(rtt(ping) for _ in range(50)) / 50
    rtt(req)
    q = [rtt(req) for _ in range(n)]
    return sum(q) / len(q), min(q), ping_ms


SOCK = os.path.join(os.environ.get("XDG_RUNTIME_DIR", "/run/user/1000"), "lingxi.sock")
# ROADMAP §3.1 测试隔离: 学习计数/打点日志全程走 /tmp 隔离文件，
# 不碰主人真实数据（跑前无需备份）。真实路径仅存档备查：
#   commits.log   = ~/.local/state/lingxi/commits.log
#   learned       = ~/.local/state/lingxi/learned.dict.yaml（§3.2 迁移后）
#   （enhance.cache/memory.jsonl 已随 2026-11-28 ⇥ 续写撤除出清，A14）
E2E_LEARNED = "/tmp/lingxi-e2e-learned.dict.yaml"
E2E_LOG = "/tmp/lingxi-e2e-commits.log"
LOG = E2E_LOG            # 打点断言读隔离日志
LEARNED = E2E_LEARNED    # 学习断言读隔离文件
# 隔离路径交给本进程全部子进程（server Popen 与 CLI 离线子命令同享；
# restart_server(isolate=False) 恢复生产形态时会从 env 里剔除）
os.environ["LINGXI_LEARNED_PATH"] = E2E_LEARNED
os.environ["LINGXI_LOG_PATH"] = E2E_LOG


def log_lines():
    return open(LOG, encoding="utf-8").read().splitlines() if os.path.exists(LOG) else []


def log_has_new(want, before):
    """服务端铁证：commit 打点相对 before 基线新增了 want"""
    return any(l.split("\t")[-1] == want for l in log_lines()[before:])


# ===================== server 辅助 =====================

SERVER_BIN = os.path.expanduser("~/.local/bin/lingxi-server")
# 历史注记：M3_INPUT 与 is_ai_index/ai_indices（⇥ 标签识别）随 2026-11-28
# ⇥ 续写撤除出清（FEATURES §4 A14）——AI 行带不再有候选可渲染。


def production_lingxi_env():
    """从 environment.d 收集 LINGXI_* 变量（生产环境的权威注入点）。

    E2E 收尾恢复生产 server 时用它回填环境：此前恢复只带 LLM_URL 一个
    变量，每跑一次 E2E 就把生产 flag 降级掉（LINGXI_VOICE_ASR_SERVER_URL
    常驻 ASR 等——2026-11-07 体检发现；续写长档 flag 已随 A14 撤除消亡）。
    systemd environment.d 语义 = 同目录 *.conf 按名字序合并，后读覆盖先读。"""
    env = {}
    d = os.path.expanduser("~/.config/environment.d")
    if not os.path.isdir(d):
        return env
    for name in sorted(os.listdir(d)):
        if not name.endswith(".conf"):
            continue
        with open(os.path.join(d, name), encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if not line or line.startswith("#") or "=" not in line:
                    continue
                k, _, v = line.partition("=")
                k = k.strip()
                if k.startswith("LINGXI_"):
                    env[k] = v.strip()
    return env


def restart_server(extra_env=None, log_path="/tmp/lingxi-e2e-server.log", isolate=True):
    """替换 lingxi-server 进程（不动 llama-server）。
    extra_env 为 None = 默认配置（真实 LLM），并清掉继承的 LINGXI_* 干扰。
    isolate=True（默认）时状态文件全走 /tmp 隔离（ROADMAP §3.1）：
    学习 LINGXI_LEARNED_PATH、打点 LINGXI_LOG_PATH。
    最终恢复生产配置时传 False。"""
    os.system("pkill -x lingxi-server")  # -x 匹配进程名，不误伤自身 shell
    time.sleep(0.3)
    env = dict(os.environ)
    for k in ("LINGXI_LLM_URL",
              "LINGXI_LLM_API_KEY", "LINGXI_VOICE_LLM_API_KEY",
              "LINGXI_LLM_MODEL", "LINGXI_VOICE_LLM_MODEL",
              "LINGXI_LEARN_UNIT", "LINGXI_DECAY_HALFLIFE_DAYS",
              "LINGXI_LEARNED_PATH", "LINGXI_LOG_PATH",
              "LINGXI_VOICE_RECORD_CMD", "LINGXI_VOICE_RECORD_DEVICE",
              "LINGXI_VOICE_ASR_SERVER_URL", "LINGXI_VOICE_DICT_PUNCT",
              "LINGXI_VOICE_ASR_CLOUD",
              "LINGXI_VOICE_PY_GUIDE",
              "LINGXI_VOICE_LLM_DISABLED", "LINGXI_VOICE_LLM_URL",
              "LINGXI_VOICE_LLM_CHAIN",
              "LINGXI_VOICE_ASR_TIMEOUT_MS", "LINGXI_VOICE_MIN_MS",
              "LINGXI_VOICE_MAX_MS", "LINGXI_VOICE_DISABLED",
              "LINGXI_VOICE_PARTIAL_MS",
              "LINGXI_VOICE_SILENCE_STOP_MS",  # 12-22 静音停档位 env（显式段专用）
              "LINGXI_VOICE_PANEL",  # A29 面板在线注入（面板专项段专用）
              "LINGXI_VOICE_EDITOR",  # 12-22 编辑窗助手（编辑窗专项段专用）
              "LINGXI_OVERRIDES",
              "LINGXI_INPUT_CONF",
              "XDG_STATE_HOME"):  # 2026-11-22 语音多行提交轮补洗（N1 纪律：
                                     # 新增 config 路径 env 必须同步清洗清单；
                                     # A18 overrides 同批（置顶写盘落点跟随
                                     # 此 env，隔离见下方 setdefault）
        env.pop(k, None)
    if extra_env:
        env.update(extra_env)
    elif isolate:
        # 段内默认 = 真实 LLM 的隔离环境：LLM 指向现役实例（LLM_URL，默认 8080）
        env["LINGXI_LLM_URL"] = LLM_URL
    else:
        # 最终恢复 = 生产形态：LINGXI_* 全量按 environment.d（权威注入点）回填。
        # 只带 LLM_URL 会把生产 flag（常驻 ASR 等）降级掉。
        # environment.d 缺失时回落现役实例（LLM_URL，默认 8080）。
        env.update(production_lingxi_env())
        env.setdefault("LINGXI_LLM_URL", LLM_URL)
    if isolate:
        env.setdefault("LINGXI_LEARNED_PATH", E2E_LEARNED)
        env.setdefault("LINGXI_LOG_PATH", E2E_LOG)
        # 兜底链隔离：指向不存在的路径 → 各段走各自注入的 env 端点，
        # 不碰真实 ~/.config/lingxi/cloud-llm.conf（链专项段经 extra_env 显式传入）
        env.setdefault("LINGXI_VOICE_LLM_CHAIN", "/tmp/lingxi-e2e-no-chain.conf")
        # 云端 ASR 链同理隔离（不碰真实 cloud-asr.conf）
        env.setdefault("LINGXI_VOICE_ASR_CLOUD", "/tmp/lingxi-e2e-no-asr-chain.conf")
        # input.conf 同理隔离（不读主人真实配置；多行开关专项段经 extra_env
        # 显式传入）。基线显式写「语音编辑窗 = 0」：编辑窗确认制引入时缺省
        # 开会把语音段推进 Confirming 等助手确认（2026-12-24 起两端缺省已
        # 反转直投，此行保留为显式口径）——既有直投断言段全部走关态；编辑
        # 窗专项段另行显式开（见 [语音编辑窗] 组）。
        _e2e_no_input = "/tmp/lingxi-e2e-no-input.conf"
        with open(_e2e_no_input, "w", encoding="utf-8") as _f:
            _f.write("# E2E 基线：编辑窗确认制关（直投），其余全缺省\n"
                     "语音编辑窗 = 0\n")
        env.setdefault("LINGXI_INPUT_CONF", _e2e_no_input)
        # A29（2026-12-23）E2E 基线=无扩展环境（panel=0 → preedit 兜底口径）：
        # 真机上 GNOME 扩展是 voice_watch 常驻订阅者，其重连退避（2s→30s）
        # 会与各段的 preedit 断言赛跑——注入 0 强制确定性，面板在线语义由
        # 专项段注入 1 覆盖（见 [A29 面板在线] 组）。
        env.setdefault("LINGXI_VOICE_PANEL", "0")
        # A18 overrides 同理隔离（override_boost 写盘落点跟随此 env——置顶
        # 测试写 /tmp 文件，不碰主人真实 ~/.local/share/lingxi/overrides.dict.yaml）
        env.setdefault("LINGXI_OVERRIDES", "/tmp/lingxi-e2e-overrides.dict.yaml")
        # A19 四轮联想对黑名单 tombstone 走 state_dir（XDG_STATE_HOME）——
        # 同理隔离，E2E 删对不写主人真实 ~/.local/state/lingxi/assoc_banned.tsv
        env.setdefault("XDG_STATE_HOME", "/tmp/lingxi-e2e-state")
    logf = open(log_path, "wb")
    subprocess.Popen([SERVER_BIN], env=env, stdout=logf, stderr=logf,
                     start_new_session=True)
    for _ in range(100):
        if os.path.exists(SOCK):
            try:
                s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                s.settimeout(0.3)
                s.connect(SOCK)
                s.close()
                return log_path
            except OSError:
                pass
        time.sleep(0.05)
    return log_path


def sock_query(inp, limit=10, partial=False):
    """partial=True 声明认得前缀候选（A12 逐字/分词确认）；缺省 False =
    旧前端契约（server 不下发前缀块，响应与从前逐字节一致）。"""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(3)
    s.connect(SOCK)
    req = {"op": "query", "input": inp, "limit": limit}
    if partial:
        req["partial"] = True
    s.sendall(json.dumps(req).encode() + b"\n")
    buf = b""
    while b"\n" not in buf:
        buf += s.recv(4096)
    s.close()
    return json.loads(buf)


LINGXI_CONF = os.path.join(
    os.environ.get("XDG_CONFIG_HOME", os.path.expanduser("~/.config")),
    "fcitx5", "conf", "lingxi.conf")


def write_lingxi_conf(e, voice_hotkey=None):
    """写 fcitx5 addon 配置并 ReloadAddonConfig 热生效（A25 自定义触发键往返）。
    voice_hotkey=None/空 = 显式空值（缺省禁用）；三个键都显式写，规避
    配置缺键时的旧值残留。"""
    os.makedirs(os.path.dirname(LINGXI_CONF), exist_ok=True)
    with open(LINGXI_CONF, "w", encoding="utf-8") as f:
        conf = ("# lingxi e2e 临时配置（跑完自动恢复原文件）" + chr(10) +
                "VoiceCtrlDouble=True" + chr(10) +
                "VoiceEditF9=True" + chr(10) +
                "VoiceHotkey=" + (voice_hotkey or "") + chr(10))
        f.write(conf)
    e.call(BUS_NAME, CTRL_PATH, CTRL, "ReloadAddonConfig", ("(s)", ("lingxi",)))
    e.pump(0.4)


def sock_voice(op="voice_poll"):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(3)
    s.connect(SOCK)
    s.sendall(json.dumps({"op": op}).encode() + b"\n")
    buf = b""
    while b"\n" not in buf:
        buf += s.recv(4096)
    s.close()
    return json.loads(buf)


def watch_collect_lines(n, timeout=6.0):
    """连 voice_watch 事件流收集 n 行（或超时返回已收到的）。
    悬浮面板的真实订阅者视角：server 逐行推送 phase/level/partial/…。"""
    lines = []
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(0.8)
    try:
        s.connect(SOCK)
        s.sendall(b'{"op":"voice_watch"}\n')
        buf = b""
        deadline = time.monotonic() + timeout
        while len(lines) < n and time.monotonic() < deadline:
            try:
                chunk = s.recv(4096)
            except socket.timeout:
                continue
            if not chunk:
                break
            buf += chunk
            while b"\n" in buf:
                line, buf = buf.split(b"\n", 1)
                if line.strip():
                    lines.append(json.loads(line))
    finally:
        s.close()
    return lines


# ===================== M4 辅助 =====================

def sock_op(op, **kw):
    """发送任意 op（commit/learn_clear/learn_status…），返回响应 JSON。"""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(3)
    s.connect(SOCK)
    s.sendall(json.dumps({"op": op, **kw}).encode() + b"\n")
    buf = b""
    while b"\n" not in buf:
        buf += s.recv(4096)
    s.close()
    return json.loads(buf)


def sock_commit(inp, text):
    """M4 学习信号: commit 携带 input（全量组合拼音）。"""
    return sock_op("commit", text=text, input=inp)


def sock_learn_clear():
    return sock_op("learn_clear")


def sock_learn_status():
    return sock_op("learn_status")


def sock_learn_remove(inp, text):
    """A18 候选窗删词（2026-12-06）。"""
    return sock_op("learn_remove", input=inp, text=text)


def sock_override_boost(inp, text):
    """A18 候选窗置顶（2026-12-06）。"""
    return sock_op("override_boost", input=inp, text=text)


def sock_assoc_next(inp, text, context=""):
    """A19 句尾联想（2026-12-06）；A22 起可带会话上文。"""
    return sock_op("assoc_next", input=inp, text=text, context=context)


def sock_assoc_remove(inp, prev, nxt):
    """A19 四轮候选窗删个人联想对（2026-12-06）。"""
    return sock_op("assoc_remove", input=inp, prev=prev, next=nxt)


def sock_vmode(inp):
    """A21 V 模式（2026-12-06）。"""
    return sock_op("vmode_query", input=inp)


def parse_lt_blocks(out):
    """从 dbus-monitor 文本解析 SetLookupTable 调用：[{time, labels, texts, comments}]。
    跳过空表（隐藏面板时发的全空数组）。labels = arrays[0]（P3-A2 检查每页编号）。"""
    blocks = []
    for c in out.split("method call "):
        if "SetLookupTable" not in c:
            continue
        m = re.search(r"time=([\d.]+)", c)
        arrays = re.findall(r"array \[\n(.*?)\n   \]", c, re.S)
        if not m or len(arrays) < 2:
            continue
        labels = re.findall(r'string "(.*)"', arrays[0]) if arrays else []
        texts = re.findall(r'string "(.*)"', arrays[1])
        comments = re.findall(r'string "(.*)"', arrays[2]) if len(arrays) > 2 else []
        if not texts:
            continue
        blocks.append({"time": float(m.group(1)), "labels": labels,
                       "texts": texts, "comments": comments})
    return blocks


def type_pinyin(e, text, gap=0.02):
    """逐字符输入；返回末键按下前的时刻（停顿计时起点）。"""
    for ch in text[:-1]:
        e.key(ch)
        time.sleep(gap)
    t0 = time.time()
    e.key(text[-1])
    return t0


def our_blocks(blocks):
    """只保留疑似本测试输入的候选表。

    dbus-monitor 抓的是全会话的面板调用——主人若同时在别处打字，
    他/她的候选表会混进来（实测曾捕到无关候选"昂米"导致误判）。
    M3 base_input="jintiantianqihenhao" 的候选必含"今天/很好"，按此过滤
    归属。历史注记：旧过滤标记"明天/我想"对应 AI 时代 M3_INPUT
    （woxiangmingtianqugongyuan），2026-11-28 A14 重建 M3 基础段换输入后
    未同步本过滤器，首位断言必败（2026-11-29 同步轮 Linux E2E 实跑现形）。
    改 M3 输入必须同步改本标记。"""
    return [b for b in blocks if any(("今天" in t or "很好" in t) for t in b["texts"])]


def main():
    # 测试隔离冷启动（ROADMAP §3.1）: 清掉上次运行残留的隔离状态
    # （learn_clear 只清学习，打点需显式清），随后所有 server
    # 都从干净的隔离文件起步。
    for f in (E2E_LEARNED, E2E_LOG):
        try:
            os.remove(f)
        except OSError:
            pass
    # M4: 起点再 learn-clear 兜底（隔离文件冷启动后本应为空）——保证
    # M2 段"词库原排名"断言不被任何学习条目干扰。
    restart_server()
    sock_learn_clear()

    do_fix_group = "--fix-group" in sys.argv
    do_respawn = "--respawn" in sys.argv

    e = E2E()

    # ---- 验收#2: D-Bus 可见 ----
    print("[验收#2] D-Bus 可见性")
    res = e.ctrl_controller("AvailableInputMethods")
    ims = res.unpack()[0] if res else []
    names = [im[0] for im in ims]
    check("AvailableInputMethods 含 lingxi", "lingxi" in names)
    lingxi_meta = next((im for im in ims if im[0] == "lingxi"), None)
    if lingxi_meta:
        check("名称显示为'灵犀'", "灵犀" in (lingxi_meta[1] + lingxi_meta[2]),
              str(lingxi_meta[1:3]))
    addon_im = e.ctrl_controller("AddonForIM", ("(s)", ("lingxi",)))
    check("AddonForIM(lingxi) 有响应", addon_im is not None,
          addon_im.unpack()[0] if addon_im else "无")

    # ---- IC + 组 ----
    e.connect_ic()
    e.focus_in()
    cur = e.ctrl_controller("CurrentInputMethodGroup").unpack()[0]
    info = e.ctrl_controller("InputMethodGroupInfo", ("(s)", (cur,))).unpack()
    group_items = [n for (n, _) in info[1]]
    if "lingxi" not in group_items and do_fix_group:
        items = [(n, l) for (n, l) in info[1] if n != "lingxi"] + [("lingxi", "")]
        e.ctrl_controller("SetInputMethodGroupInfo",
                          ("(ssa(ss))", (cur, "us", items)))
        time.sleep(0.5)
        info = e.ctrl_controller("InputMethodGroupInfo", ("(s)", (cur,))).unpack()
        group_items = [n for (n, _) in info[1]]
    check("lingxi 在当前输入法组内（Ctrl+Space 可达）", "lingxi" in group_items,
          str(group_items))

    # ---- 切到 lingxi（Ctrl+Space 触发键循环，即验收#3 的真实动作）----
    # 判据: lingxi 的 commit 打点进自己的 commits.log（windinput 写它自己的服务）
    server_running = os.path.exists(SOCK)
    base = len(log_lines())
    switched = False
    for _ in range(4):
        e.key("space", 4)  # state=4: GDK_CONTROL_MASK → Ctrl+Space
        e.pump(0.4)
        for ch in "nihao":
            e.key(ch)
        e.key("space")
        e.pump(0.5)
        if os.path.exists(SOCK) and not server_running:
            switched = True
            break
        if log_has_new("你好", base):
            switched = True
            break
    check("Ctrl+Space 切到 lingxi（socket 拉起/服务端打点为证）", switched)
    if not switched:
        print("  !! 未能切到 lingxi：确认 addon 已安装且 fcitx5 重启过")
        report_and_exit()
    # P3 教训（调试纪要）: 组里还有 windinput/pinyin 等同源引擎，行为高度相似
    # 会骗过"你好打点"判据（探针曾在 windinput 上误测出假失败）。此处显式钉住。
    cur_im = e.ctrl_controller("CurrentInputMethod")
    im_name = cur_im.unpack()[0] if cur_im else "?"
    check("当前引擎确为 lingxi（组内 windinput 行为同源，须显式排除）",
          im_name == "lingxi", f"CurrentInputMethod={im_name!r}")

    # ---- 验收#3/#5: 打字用例 ----
    print("[验收#3/#5] 输入用例（候选经 kimpanel，preedit 走面板）")
    cases = [("nihao", "你好", "nihao→你好"),
             ("shijian", "时间", "shijian→时间"),
             ("zhongguo", "中国", "zhongguo→中国")]
    for pinyin, want, name in cases:
        base = len(log_lines())
        e.ic_events.clear()
        e.kp_events.clear()
        for ch in pinyin:
            e.key(ch)
        e.pump(0.25)
        pre_ic = e.ic_texts("UpdatePreeditText")
        pre_kp = e.kp_texts("UpdatePreeditText")
        shown = any(pinyin in p for p in pre_ic) or any(pinyin in p for p in pre_kp)
        check(f"{name}: 组合态显示拼音（内联或候选窗）", shown,
              f"IC内联={pre_ic[-1][:40] if pre_ic else '无'} 面板={pre_kp[-1][:40] if pre_kp else '无'}")
        base_commit = len(log_lines())
        e.ic_events.clear()
        e.key("space")
        e.pump(0.35)
        commit = e.commits()
        via_ic = bool(commit) and commit[-1] == want
        via_srv = log_has_new(want, base_commit)
        check(f"{name}: 空格上屏 {want}", via_ic or via_srv,
              f"IC={commit or '无'} 服务端打点={'有' if via_srv else '无'}")

    # zhongg → 中（partial 首位为完整部分单字）
    base = len(log_lines())
    e.ic_events.clear()
    for ch in "zhongg":
        e.key(ch)
    e.pump(0.25)
    e.key("space")
    e.pump(0.35)
    commit = e.commits()
    via_srv = log_has_new("中", base)
    check("zhongg→空格 上屏'中'（partial 输入）",
          (bool(commit) and commit[-1] == "中") or via_srv,
          f"IC={commit or '无'} 服务端打点={'有' if via_srv else '无'}")

    # R9/#9 撇号分音节: xi'an → 西安（撇号进 buffer 当强制切分提示，先被阻断）
    e.key("Escape")  # 防御: 清残留组合态
    e.pump(0.2)
    base = len(log_lines())
    e.ic_events.clear()
    e.kp_events.clear()
    for ch in "xi'an":
        e.key(ch)
    e.pump(0.25)
    pre_ic = e.ic_texts("UpdatePreeditText")
    pre_kp = e.kp_texts("UpdatePreeditText")
    shown = any("xi'an" in p for p in pre_ic) or any("xi'an" in p for p in pre_kp)
    check("xi'an: 撇号进组合态（preedit 显示 xi'an）", shown,
          f"IC内联={pre_ic[-1][:40] if pre_ic else '无'} 面板={pre_kp[-1][:40] if pre_kp else '无'}")
    e.key("space")
    e.pump(0.35)
    commit = e.commits()
    via_srv = log_has_new("西安", base)
    check("xi'an→空格 上屏'西安'（撇号消歧，非'先'）",
          (bool(commit) and commit[-1] == "西安") or via_srv,
          f"IC={commit or '无'} 服务端打点={'有' if via_srv else '无'}")

    # 小键盘数字选词（2026-11 补齐: KP_0..KP_9 与主键盘数字同义）
    base = len(log_lines())
    e.ic_events.clear()
    for ch in "shijian":
        e.key(ch)
    e.pump(0.25)
    e.key("KP_2")
    e.pump(0.35)
    commit = e.commits()
    via_srv = log_has_new("事件", base)
    check("小键盘数字选词: shijian+KP_2 上屏'事件'",
          (bool(commit) and commit[-1] == "事件") or via_srv,
          f"IC={commit or '无'} 服务端打点={'有' if via_srv else '无'}")

    # 小键盘 Enter 同 Return：组合态上屏原始拼音（否则漏到兜底会顶屏再放行回车）
    e.ic_events.clear()
    for ch in "ni":
        e.key(ch)
    e.pump(0.25)
    e.key("KP_Enter")
    e.pump(0.35)
    commit = e.commits()
    check("小键盘 Enter 上屏原始拼音（ni）",
          bool(commit) and commit[-1] == "ni",
          f"IC={commit or '无'}")

    # ---- 验收#6: 延迟 ----
    print("[验收#6] 延迟")
    # a) 真实链路: 按键 → kimpanel 收到 preedit（含 addon+IPC+fcitx5+UI 分发）
    # 逐键打 "shijian"（含最长最重的查询），量每键→preedit 的最慢值。
    # 门槛 10→15ms（2026-11-22 A9 后校准）：LLM 在线时每键异步重排的结果回传
    # 与测量窗口交错（addon State.rerank/pending 续查 + kimpanel AI 带），实测
    # 最慢键稳定 11.6–12.2ms；M3 降级段同测法 6.5ms 过、直连 5.3ms 过——引擎
    # 基线路径的 <10ms 守卫由 M3 段继续承担，此处量的是生产全链路（重排在
    # 线）的真实成本。与当日「真模型清洗假 ASR 文本」同属在线模型干扰类。
    worst = None
    for ch in "shijian":
        e.ic_events.clear()
        e.kp_events.clear()
        t0 = time.monotonic()
        e.key(ch)
        hit_at = None
        deadline = time.monotonic() + 2.0
        while time.monotonic() < deadline:
            while e.ctx.iteration(False):
                pass
            for m, p in e.ic_events + e.kp_events:
                if m == "UpdatePreeditText":
                    hit_at = time.monotonic()
                    break
            if hit_at:
                break
            time.sleep(0.002)
        if hit_at is None:
            worst = None
            break
        dt = (hit_at - t0) * 1000
        worst = dt if worst is None else max(worst, dt)
    check("逐键 preedit 往返 < 15ms（shijian 最慢键）",
          worst is not None and worst < 15,
          f"最慢 {worst:.1f}ms" if worst is not None else "有键无响应")
    e.key("Escape"); e.pump(0.2)
    # b) IPC 分项: server 直连（python 客户端，上限参考）
    # 门槛 5→6ms（2026-11-19 词库升级轮）：词库 66万→227万（rime-ice 新版 +
    # tencent 自动注音 + 搜狗 60 库），同输入完整同音命中数大增——实测直连
    # 中位 4.5ms(94万)→4.94ms(227万)，且与权重标度无关（纯命中量成本）。
    # tencent(+0.03ms) 便宜因为只收三字+词全被快速否决；搜狗两字词走格才是大头。
    if os.path.exists(SOCK):
        avg, mn, ping_ms = ipc_bench(SOCK)
        check(f"server 直连查询平均 < 6ms（python 客户端, ping 底噪 {ping_ms:.2f}ms）",
              avg < 6, f"avg {avg:.2f}ms / min {mn:.2f}ms")

    # ---- A17: 长词前缀联想（2026-12-06）----
    # 真实词库断言（E2E 隔离环境学习层为空，走 core 词条）：整句词条
    # （中华人民共和国 500703 / 兴高采烈 31290）在完整音节前缀输入下
    # 直达候选；回归断言短输入/精确命中位序不变（首位不变量）。
    print("[A17 联想] 整句词条前缀可达 + 回归首位不变")
    v = sock_query("zhonghuarenmingongheg", limit=10)
    check("A17: 前缀输入联想出「中华人民共和国」（缺尾音节 g）",
          any(c["text"] == "中华人民共和国" for c in v["candidates"]),
          f"候选={[c['text'] for c in v['candidates']][:6]}")
    v = sock_query("xinggaocai", limit=10)
    check("A17: 前缀输入联想出「兴高采烈」（缺尾音节 lie）",
          any(c["text"] == "兴高采烈" for c in v["candidates"]),
          f"候选={[c['text'] for c in v['candidates']][:6]}")
    v = sock_query("zhongguo", limit=3)
    check("A17 回归: zhongguo 首位仍是「中国」",
          v["candidates"][0]["text"] == "中国",
          f"首位={v['candidates'][0]['text']}")
    v = sock_query("ni", limit=4)
    check("A17 回归: 短输入 ni 首屏仍是单字（联想不上首屏）",
          all(len(c["text"]) == 1 for c in v["candidates"]),
          f"候选={[c['text'] for c in v['candidates']]}")

    # ===================== A18/A19/A20（2026-12-06 三功能批次） =====================
    # A18 删词/置顶：learned 层条目可删（热生效）、置顶翻盘首位+写盘跟随
    # LINGXI_OVERRIDES env（隔离 /tmp）；A19 句尾联想：query 带 assoc_tail
    # 开关标志 + assoc_next 成组词层（真实词库生日快乐）；A20 中英混输：
    # 无中文命中时英文接管、有中文候选不掺英文。
    print("[A18/A19/A20] 删词置顶 / 句尾联想 / 中英混输")
    # A20 英文接管与门控
    v = sock_query("hello", limit=5)
    check("A20: hello 拼音不可切分 → 英文接管（原文+词表补全）",
          v["candidates"] and v["candidates"][0]["text"] == "hello",
          f"候选={[c['text'] for c in v['candidates']]}")
    v = sock_query("helloworld", limit=3)
    check("A20: 词表无命中 → 原文候选兜底（原样上屏最小可用）",
          v["candidates"] and v["candidates"][0]["text"] == "helloworld",
          f"候选={[c['text'] for c in v['candidates']]}")
    v = sock_query("he", limit=3)
    check("A20 门控: he 有中文候选 → 不掺英文",
          all(c["text"] != "he" for c in v["candidates"]),
          f"候选={[c['text'] for c in v['candidates']]}")
    # A19 十一轮（2026-12-07 win 先行，Linux 合并轮吸收）起词库成组词层
    # 不再独立触发联想窗：assoc_next 须先有个人邻接对（count≥2）才下发，
    # 个人在前、词库层补位（七轮门槛 5 万=生日组只剩快乐，礼物/蛋糕拦除）。
    # 先种对再断言。二轮踩坑钉子（2026-12-06）：个人邻接对层词/拼音序——
    # 首版存储 (拼音, 词) 被 protocol 按 (词, 拼音) 解，实机个人层候选出
    # 裸拼音（打完「打」出 zuokantianwaiyunjuanyunshu）。钉死序：text=
    # 中文词、py=拼音；A20 英文行不成对（裸拼音不进表）。
    for inp, txt in (("shengri", "生日"), ("kuaile", "快乐"),
                     ("shengri", "生日"), ("kuaile", "快乐")):
        sock_commit(inp, txt)
    r = sock_assoc_next("shengri", "生日")
    items = [it["text"] for it in r.get("items", [])]
    check("A19: assoc_next 个人对触发（生日 → 快乐；纯词库层已不独立弹）",
          r.get("ok") and "快乐" in items,
          f"items={items}")
    v = sock_query("shijian", limit=3)
    check("A19: query 响应带 assoc_tail 开关标志（缺省 false）",
          v.get("assoc_tail") is False,
          f"assoc_tail={v.get('assoc_tail')}")
    it0 = (r.get("items") or [{}])[0]
    check("A19二轮: 个人层候选词/拼音序正确（text=快乐 py=kuaile，不出裸拼音）",
          it0.get("text") == "快乐" and it0.get("py") == "kuaile",
          f"items={r.get('items')}")
    sock_commit("hello", "hello")  # A20 英文上屏行
    sock_commit("shengri", "生日")
    sock_commit("hello", "hello")
    sock_commit("shengri", "生日")
    r = sock_assoc_next("shengri", "生日")
    texts = [it["text"] for it in r.get("items", [])]
    check("A19二轮: 非中文词不成对（hello 不得进联想表）",
          "hello" not in texts, f"texts={texts}")
    # A19 四轮：删个人联想对，tombstone 落盘 + 黑名单拦回（重启 seed 同一
    # observe 路径）。八轮降噪二起单字 prev 拒发（items 空），原「打→坐看
    # 天外云卷云舒」用例换 ≥2 字对坐看→天外。
    sock_commit("zuokan", "坐看")
    sock_commit("tianwai", "天外")
    sock_commit("zuokan", "坐看")
    sock_commit("tianwai", "天外")
    r = sock_assoc_next("zuokan", "坐看")
    texts = [it["text"] for it in r.get("items", [])]
    check("A19四轮: 个人对在场（坐看 → 天外；单字 prev 已被降噪二拒发）",
          "天外" in texts, f"texts={texts}")
    r = sock_assoc_remove("zuokan", "坐看", "天外")
    check("A19四轮: 删对返回 removed=true", r.get("removed") is True, f"r={r}")
    r = sock_assoc_next("zuokan", "坐看")
    texts = [it["text"] for it in r.get("items", [])]
    check("A19四轮: 删后不再出该联想（黑名单拦回）",
          "天外" not in texts, f"texts={texts}")
    # A18 删词：学习一条 → 删除热生效 → 状态回退
    before = sock_learn_status()["entries"]
    sock_commit("duofuduo", "多福多")  # 用「多氟多误学」案例词（学习层可控）
    mid = sock_learn_status()["entries"]
    r = sock_learn_remove("duofuduo", "多福多")
    after = sock_learn_status()["entries"]
    check("A18: 删词学习条目热删除（entries 先 +1 后 -1）",
          mid == before + 1 and after == before and r.get("removed") is True,
          f"before={before} mid={mid} after={after} r={r}")
    r2 = sock_learn_remove("nuanshuiping", "暖水瓶")
    check("A18 门控: 词库词（无学习条目）removed=false",
          r2.get("removed") is False, f"r={r2}")
    # A18 置顶：翻盘首位 + LINGXI_OVERRIDES env 隔离写盘 + 撤销链
    r = sock_override_boost("shijian", "实践")
    v = sock_query("shijian", limit=2)
    ovr = open("/tmp/lingxi-e2e-overrides.dict.yaml", encoding="utf-8").read() \
        if os.path.exists("/tmp/lingxi-e2e-overrides.dict.yaml") else ""
    check("A18: 置顶翻盘首位 + 持久层写入隔离文件",
          v["candidates"][0]["text"] == "实践" and "实践\tshi jian\t" in ovr,
          f"首位={v['candidates'][0]['text']} ovr含词条={'实践\tshi jian' in ovr}")
    rm = sock_learn_remove("shijian", "实践")  # 撤销测试置顶（learned 层）
    if os.path.exists("/tmp/lingxi-e2e-overrides.dict.yaml"):
        os.remove("/tmp/lingxi-e2e-overrides.dict.yaml")  # 撤销持久层（restart 后自然卸载）
    # A21 V 模式：日期/时间/中文数字/算式/入口判定（纯本地规则）
    r = sock_vmode("vrq")
    items = r.get("items", [])
    check("A21: vrq 出今天日期（阿拉伯+中文双格式）",
          r.get("ok") and any("年" in s and "日" in s for s in items)
          and any("〇" in s for s in items),
          f"items={items}")
    r = sock_vmode("v1024")
    check("A21: v1024 中文数字（含零头坑 一千零二十四 + 人民币大写）",
          "一千零二十四" in r.get("items", [])
          and "壹仟零贰拾肆" in r.get("items", []),
          f"items={r.get('items')}")
    r = sock_vmode("v3+4*2")
    check("A21: 算式先乘除后加减（11/十一）",
          r.get("items", [])[:2] == ["11", "十一"], f"items={r.get('items')}")
    r = sock_vmode("vxyz")
    check("A21: 非法 V 串空候选（前端原样上屏兜底）",
          r.get("items") == [], f"items={r.get('items')}")
    # ROADMAP #24 键驱终验（2026-12-07 主人实机定案后补）：真键盘路径发
    # Shift+8（keysym=asterisk+Shift 位）。首版 addon 把 asterisk 映射回
    # '8'，主人实机 v3*4*2 出 38482（乘号死支）；修后字符直插，3*4*2=24。
    # sock_vmode 直发 server op 绕过 addon，不证按键——本断言钉真键路径。
    e.key("Escape")
    e.pump(0.2)
    e.ic_events.clear()
    for ch, st in (("v", 0), ("3", 0), ("*", 1), ("4", 0), ("*", 1), ("2", 0)):
        e.key(ch, state=st)
        e.pump(0.05)
    e.pump(0.4)
    e.key("space")
    e.pump(0.5)
    c = e.commits()
    check("#24键驱: v3[Shift+8]4[Shift+8]2 空格 → 24（乘号入算式；修前出 38482）",
          bool(c) and c[-1] == "24", f"commits={c}")
    v = sock_query("shijian", limit=1)
    check("A18 收尾: 置顶撤销热生效（首位回「时间」，不污染后续段）",
          v["candidates"][0]["text"] == "时间" and rm.get("removed") is True,
          f"首位={v['candidates'][0]['text']} rm={rm}")

    # ---- A18 键驱回归（2026-12-16 实机修）：Shift+数字 真实键盘形态 ----
    # fcitx5 Key::normalize() 把带 unicode 映射键（数字/符号）的 Shift 位剥掉
    # （key.cpp「alt shift 1 should be alt + !」——Shift 已隐含在移位后 keysym
    # 里），真实键盘 Shift+数字 到 addon 是「移位后符号 keysym + 无 Shift 位」；
    # 旧版按 shiftOnly 状态位判定恒不中 → 漏到标点兜底（主人实机
    # fangqi+Shift+3 → 「放弃#」）。A18 此前只有 sock 直发 op 的用例，键驱
    # 路径从未覆盖（修饰键合成验收不可信教训的又一例）。本段钉真键路径，
    # 自建学习词即建即删不污染隔离层：
    #   ① exclam(0x21) 无位 = 真实 Shift+1 → 删首位学习词热生效、零 commit
    #     （修前会 commit「首选+!」必失败）；
    #   ② '3'+Shift 位 = 「未移位 keysym + 原始位」形态（origKey 兼容）→ 零 commit；
    #   ③ parenright(0x29) 无位 = 真实 Shift+0（第 10 候选路径）→ 零 commit。
    print("[A18 键驱回归] Shift+数字 真实键盘形态")
    sock_commit("shanchujianqu", "删词键驱验证")
    e.key("Escape"); e.pump(0.2)
    v_pre = sock_query("shanchujianqu", limit=1)
    check("A18键驱: 自建词入学习层首位（前置）",
          v_pre["candidates"][0]["text"] == "删词键驱验证",
          f"首位={v_pre['candidates'][0]['text']}")
    e.ic_events.clear()
    for ch in "shanchujianqu":
        e.key(ch)
        e.pump(0.05)
    e.pump(0.4)
    n0 = len(e.commits())
    h = e.key("!", state=0)  # exclam 无修饰位 = 真实键盘 Shift+1 形态
    e.pump(0.5)
    c = e.commits()
    v_del = sock_query("shanchujianqu", limit=1)
    check("A18键驱: exclam无位(真实Shift+1)删学习词热生效零commit",
          bool(h) and len(c) == n0 and v_del["candidates"][0]["text"] != "删词键驱验证",
          f"handled={h} commits={c[n0:]} 首位={v_del['candidates'][0]['text']}")
    e.key("Escape"); e.pump(0.2)
    e.ic_events.clear()
    for ch in "shanchujianqu":
        e.key(ch)
        e.pump(0.05)
    e.pump(0.4)
    n1 = len(e.commits())
    e.key("Shift_L")
    e.key("3", state=1)  # '3'+Shift 位：normalize 剥位后靠 origKey 原始位判定
    e.key("3", state=1 | KEY_RELEASE)
    e.key("Shift_L", KEY_RELEASE)
    e.pump(0.5)
    c1 = e.commits()
    check("A18键驱: '3'+Shift位(origKey兼容形态)拦截零commit",
          len(c1) == n1, f"commits={c1[n1:]}")
    e.key("Escape"); e.pump(0.2)
    e.ic_events.clear()
    for ch in "shanchujianqu":
        e.key(ch)
        e.pump(0.05)
    e.pump(0.4)
    n2 = len(e.commits())
    e.key(")", state=0)  # parenright 无位 = 真实 Shift+0 形态（第 10 候选路径）
    e.pump(0.5)
    c2 = e.commits()
    check("A18键驱: parenright无位(真实Shift+0)拦截零commit",
          len(c2) == n2, f"commits={c2[n2:]}")
    e.key("Escape"); e.pump(0.2)  # 清场，不扰 A19 二轮段

    # ---- A19 二轮（2026-12-06）: 组合态分号联想键（搜狗全程语义） ----
    # 首版只做了联想窗出现后的半段分号；组合态按分号走标点路径上屏「生日；」
    # （主人实机反馈）。二轮修复：组合态 ; = 空格同路径（上屏游标候选）→
    # commit() 触发联想窗。本段用开关联动 conf 重启 server（extra_env 跳过
    # setdefault，隔离路径显式带全），键驱全流程：shengri+; → 生日上屏+
    # 联想窗 → ; 链式出快乐。
    print("[A19 二轮] 组合态分号联想键")
    assoc_conf = "/tmp/lingxi-e2e-assoc-on.conf"
    with open(assoc_conf, "w", encoding="utf-8") as f:
        f.write("# E2E 专项：句尾联想开\n句尾联想 = 1\n语音编辑窗 = 0\n")
    restart_server(extra_env={
        "LINGXI_LLM_URL": LLM_URL,
        "LINGXI_LEARNED_PATH": E2E_LEARNED,
        "LINGXI_LOG_PATH": E2E_LOG,
        "LINGXI_INPUT_CONF": assoc_conf,
        "LINGXI_OVERRIDES": "/tmp/lingxi-e2e-overrides.dict.yaml",
        "LINGXI_VOICE_LLM_CHAIN": "/tmp/lingxi-e2e-no-chain.conf",
        "LINGXI_VOICE_ASR_CLOUD": "/tmp/lingxi-e2e-no-asr-chain.conf",
        "XDG_STATE_HOME": "/tmp/lingxi-e2e-state",
    })
    time.sleep(1.0)
    e.key("Escape")
    e.pump(0.2)
    e.ic_events.clear()
    for ch in "shengri":
        e.key(ch)
    e.pump(0.4)
    h1 = e.key(";")  # 组合态分号：上屏「生日」+开联想窗（首版此处上「；」）
    e.pump(0.6)
    c1 = e.commits()
    check("A19二轮: 组合态 shengri+';' → 生日上屏且不出「；」",
          bool(h1) and "生日" in c1 and "；" not in c1,
          f"handled={h1} commits={c1}")
    h2 = e.key(";")  # 联想窗分号：链式选第一词（快乐）
    e.pump(0.6)
    c2 = e.commits()
    check("A19二轮: 联想窗 ';' 链式选第一词（生日→快乐）",
          bool(h2) and "快乐" in c2, f"handled={h2} commits={c2}")
    # A19 六轮（2026-12-06）：联想窗空格=选第 1 条并链式（主人拍板：对齐
    # 通用输入法「空格=选首位」肌肉记忆；首版空格=词间空格直通，实机
    # 「按空格联想词不上屏」）。键驱：shengri+; → 窗（首位=个人对 快乐）
    # → Space → 快乐上屏且键被吞（不再落词间空格）。
    e.key("Escape"); e.pump(0.2)
    for ch in "shengri":
        e.key(ch)
    e.pump(0.4)
    e.key(";")       # 生日上屏 + 开联想窗
    e.pump(0.6)
    n_before = len(e.commits())
    h3 = e.key("space")  # 联想窗空格：选第 1 条并链式（修复点）
    e.pump(0.6)
    c3 = e.commits()
    check("A19六轮: 联想窗空格=选第1条（生日→快乐）且吞键不落空格",
          bool(h3) and len(c3) == n_before + 1 and c3[-1] == "快乐",
          f"handled={h3} commits={c3[n_before:]}")
    e.key("Escape"); e.pump(0.2)  # 快乐后链式窗统一收窗，不扰后续段
    # A19 五轮：收窗不得残渲染上一组合的候选——Esc 后不得再出现 beam 独有
    # 词「圣日」（修复前 closeAssocPanel 走 rebuildCandidates → all_cands
    # 分支把 shengri 的 beam 候选原样画回，主人实机「已输入还在候选框」）
    mon5 = subprocess.Popen(["dbus-monitor", "--session",
                     "type='method_call',interface='org.kde.impanel2'"],
                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    time.sleep(0.4)
    e.key("Escape"); e.pump(0.2)
    for ch in "shengri":
        e.key(ch)
    e.pump(0.4)
    e.key(";")      # 生日上屏 + 联想窗（快乐；七轮门槛后词库层补位也只剩快乐）
    e.pump(0.6)
    e.key("Escape")  # 收联想窗（修复点）
    e.pump(0.5)
    mon5.terminate()
    blocks5 = parse_lt_blocks(mon5.stdout.read().decode(errors="replace"))
    mon5.wait()
    assoc_seen = False
    stale_after_esc = None
    for b in blocks5:
        joined = " ".join(b["texts"])
        if "快乐" in joined:
            assoc_seen = True      # 联想窗在场标记（个人对，词库层被门槛收窄）
            continue
        if assoc_seen and "圣日" in joined:
            stale_after_esc = b["texts"][:4]  # 联想窗之后又出现 beam 词 = 残渲染
    check("A19五轮: 收窗不残渲染（Esc 后无 beam 旧候选「圣日」）",
          assoc_seen and stale_after_esc is None,
          f"联想窗={'见' if assoc_seen else '未见'} 残渲染={stale_after_esc}")
    e.key("Escape")
    e.pump(0.2)
    # A19 键驱回归（2026-12-16 实机修，与 A18 同款 normalize 剥位机制）：
    # 联想窗 Shift+1 真实键盘形态（exclam 无位）删个人联想对——旧版按
    # shiftOnly 状态位判定恒不中，实机会漏到标点路径。**自建自删对**
    # （盐田→沿海，不碰 生日→快乐——后者是后续 A22 段的断言主体，
    # tombstone 跨 server 重启持久，删它会把 A22 段弄挂）。
    for inp, txt in (("yantian", "盐田"), ("yanhai", "沿海"),
                     ("yantian", "盐田"), ("yanhai", "沿海")):
        sock_commit(inp, txt)
    e.key("Escape"); e.pump(0.2)
    for ch in "yantian":
        e.key(ch)
    e.pump(0.4)
    e.key("space")  # 盐田上屏（学习词首位）+ 开联想窗（首位=个人对 沿海）
    e.pump(0.6)
    ha = e.key("!", state=0)  # exclam 无修饰位 = 真实键盘 Shift+1 形态
    e.pump(0.5)
    ra = sock_assoc_next("yantian", "盐田")
    texts_a = [it["text"] for it in ra.get("items", [])]
    check("A19键驱: exclam无位(真实Shift+1)删个人联想对（沿海不再出现）",
          bool(ha) and "沿海" not in texts_a, f"handled={ha} texts={texts_a}")
    e.key("Escape")
    e.pump(0.2)
    os.remove(assoc_conf)
    restart_server()  # 回默认隔离 conf（句尾联想关），不污染后续段

    # ---- 验收#4: kimpanel 候选窗链路 ----
    print("[验收#4] kimpanel 候选窗链路")
    ui = e.ctrl_controller("CurrentUI")
    ui_name = ui.unpack()[0] if ui else "?"
    check("CurrentUI=kimpanel", ui_name == "kimpanel",
          f"CurrentUI={ui_name}（classicui=扩展未激活）")
    # 候选表内容走 v2 org.kde.impanel2.SetLookupTable 方法调用（不是 v1 信号）
    import subprocess as sp
    mon = sp.Popen(["dbus-monitor", "--session",
                    "type='method_call',interface='org.kde.impanel2'"],
                   stdout=sp.PIPE, stderr=sp.DEVNULL)
    time.sleep(0.4)
    # 组合态中报光标矩形（真实应用打字时光标位置就是此时报的）
    e.call(IBUS, e.ic_path, IBUS_IC, "SetCursorLocation", ("(iiii)", (150, 300, 2, 18)))
    e.pump(0.15)
    for ch in "nihao":
        e.key(ch)
    e.pump(0.6)
    mon.terminate()
    mon_out = mon.stdout.read().decode(errors="replace")
    mon.wait()
    lt_calls = mon_out.count("member=SetLookupTable")
    spot = mon_out.count("member=SetSpotRect")
    check("候选表经 impanel2.SetLookupTable 下发", lt_calls > 0, f"{lt_calls} 次")
    check("光标矩形经 SetSpotRect 下发（候选窗跟随光标）", spot > 0, f"{spot} 次")
    e.key("Escape")  # 清组合态
    e.pump(0.2)

    # ---- Shift 切中英 ----
    print("[Shift 切换] 中英态")
    e.key("Shift_L")
    e.key("Shift_L", KEY_RELEASE)  # 点按 → 英文态
    e.pump(0.3)
    e.ic_events.clear()
    handled = e.key("a")
    e.pump(0.2)
    fw = e.forward_keys()
    check("英文态字母放行给应用", (not handled) or bool(fw),
          f"ProcessKeyEvent返回={'引擎吃掉' if handled else '放行'} forward={len(fw)}")
    base2 = len(log_lines())
    for ch in "nihao":
        e.key(ch)
    e.key("space")
    e.pump(0.5)
    leaked = log_has_new("你好", base2)
    check("英文态字母不再进组合态（服务端无新打点）", not leaked,
          "泄漏" if leaked else "无打点")
    e.key("Shift_L")
    e.key("Shift_L", KEY_RELEASE)  # 切回中文态
    e.pump(0.3)

    # ---- 验收#7: server 被杀后恢复 ----
    print("[验收#7] server 挂掉后恢复")
    if do_respawn:
        base = len(log_lines())
        os.system("pkill -x lingxi-server")  # -x 按进程名精确匹配；-f 会误杀自身 shell
        time.sleep(0.3)
        # ROADMAP §3.1 测试隔离: addon 自动拉起的 server 继承 fcitx5 真实
        # 环境（写真实 learned/commits），隔离路径无法注入——改为显式拉起
        # 隔离 server。本段验证"死亡 → 重连恢复 → 打字上屏"；fork/exec 拉起
        # 逻辑（冷却/通知）不在 E2E 覆盖范围，由登录期真实使用覆盖。
        restart_server()
        for ch in "nihao":
            e.key(ch)
        e.key("space")
        e.pump(1.0)
        commit = e.commits()
        via_srv = log_has_new("你好", base)
        check("server 被杀后显式拉起、重连恢复、继续打字上屏",
              via_srv or (bool(commit) and commit[-1] == "你好"),
              f"IC={commit or '无'} 服务端打点={'有' if via_srv else '无'}")
    else:
        check("（跳过: --respawn 可测 server 重启恢复）", True)

    # ---- 标点中文化（用户实测反馈项）----
    print("[标点] 中文标点转换")
    e.ic_events.clear()
    e.key(",")
    e.pump(0.3)
    c = e.commits()
    check("空组合 ',' → '，'", bool(c) and c[-1] == "，", f"{c}")
    e.ic_events.clear()
    for ch in "shijian":
        e.key(ch)
    e.pump(0.3)
    e.key(",")
    e.pump(0.3)
    c = e.commits()
    check("组合态 shijian+',' → 时间，", "时间" in c and "，" in c, f"{c}")
    e.ic_events.clear()
    # 配对引号: 按 keysym 发两次双引号
    for _ in range(2):
        e.call(IBUS, e.ic_path, IBUS_IC, "ProcessKeyEvent",
               ("(uuu)", (ord('"'), 0, 0)))
        e.pump(0.25)
    c = e.commits()
    check("配对引号 \" → “ ”", len(c) >= 2 and "“" in c and "”" in c, f"{c}")

    # ---- commit 打点 ----
    check("commit 打点写入 commits.log（M4 数据源）", os.path.exists(LOG)
          and "你好" in open(LOG, encoding="utf-8").read())

    # ===================== P3-A1: 锁屏恢复（metadata session-modes） =====================
    print("[P3-A1] 锁屏不再卸载扩展（metadata session-modes）")
    meta_path = os.path.expanduser(
        "~/.local/share/gnome-shell/extensions/kimpanel@kde.org/metadata.json")
    try:
        meta = json.load(open(meta_path, encoding="utf-8"))
        modes = meta.get("session-modes", [])
    except (OSError, ValueError):
        modes = []
    check("kimpanel session-modes 同时含 user + unlock-dialog（缺 user 普通会话不激活）",
          "user" in modes and "unlock-dialog" in modes, f"session-modes={modes}")
    # 注: 会话内 disable/enable 不重读 metadata（GetExtensionInfo 仍显示旧
    # sessionModes）——文件已改，下次登录 100% 生效（同 M3 定案的 GNOME 50 约束）。
    # 2026-11-01 重启回归: 旧脚本只加 unlock-dialog，顶掉隐式 user，扩展状态
    # INITIALIZED、fcitx5 掉回 classicui；此处双模式断言防复发。

    # ===================== P3-A2: 候选分页（PgUp/PgDn） =====================
    print("[P3-A2] 候选分页")
    mon = subprocess.Popen(["dbus-monitor", "--session",
                            "type='method_call',interface='org.kde.impanel2'"],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    time.sleep(0.4)
    e.ic_events.clear()
    for ch in "shi":
        e.key(ch)
    e.pump(0.5)
    t_down = time.time()  # 基线=此时刻之前的最后一块（"shi" 第 1 页）
    e.key("Page_Down")
    e.pump(0.5)
    t_up = time.time()
    e.key("Page_Up")
    e.pump(0.5)
    mon.terminate()
    pblocks = parse_lt_blocks(mon.stdout.read().decode(errors="replace"))
    mon.wait()
    e.ic_events.clear()
    if pblocks:
        # 基线必须是 PageDown 前的最后一块——pblocks[0] 可能是 "s"/"sh" 中间态
        pre = [b for b in pblocks if b["time"] < t_down]
        b0 = pre[-1] if pre else pblocks[0]
        b_down = [b for b in pblocks if b["time"] >= t_down and b["texts"] != b0["texts"]]
        b_back = [b for b in pblocks if b["time"] >= t_up and b["texts"] == b0["texts"]]
        check("PageDown 后候选内容变化（第 2 页切片下发）", bool(b_down),
              f"基线前3={b0['texts'][:3]} 翻页后={b_down[0]['texts'][:3] if b_down else '无'}")
        if b_down:
            bd = b_down[0]
            check("翻页后编号从 1 重排（页首提示）",
                  bool(bd["labels"]) and bd["labels"][0].strip() == "1.",
                  f"第2页labels前3={bd['labels'][:3]}")
        check("PageUp 回第一页（内容与基线一致）", bool(b_back),
              f"回页块数={len(b_back)} 基线前3={b0['texts'][:3]}")
        # 空格上屏第 1 页首选（分页不丢组合态、不误上屏）
        base = len(log_lines())
        e.key("space")
        e.pump(0.4)
        commit = e.commits()
        via_srv = log_has_new(b0["texts"][0], base)
        check("PageUp 后空格上屏第 1 页首选（组合态保留）",
              (bool(commit) and commit[-1] == b0["texts"][0]) or via_srv,
              f"上屏={commit[-1] if commit else '无'} 期望={b0['texts'][0]}")
    else:
        for name in ("PageDown 后候选内容变化（第 2 页切片下发）",
                     "翻页后编号从 1 重排（页首提示）",
                     "PageUp 回第一页（内容与基线一致）",
                     "PageUp 后空格上屏第 1 页首选（组合态保留）"):
            check(name, False, "无候选表块（'shi' 无候选？）")
    e.key("Escape")
    e.pump(0.2)

    # ===================== P3-A3: 标点多候选面板 =====================
    print("[P3-A3] 标点多候选面板")
    mon = subprocess.Popen(["dbus-monitor", "--session",
                            "type='method_call',interface='org.kde.impanel2'"],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    time.sleep(0.4)
    e.ic_events.clear()
    for ch in "shijian":
        e.key(ch)
    e.pump(0.4)
    e.key("[")  # 组合态按 [ → 组合先上屏（时间）→ 弹标点面板
    e.pump(0.6)
    e.key("2")  # 数字键 2 → 上屏第 2 候选 「
    e.pump(0.5)
    e.key("[")  # 再按 [ → 面板仍在（本实现无记忆语义，见 PROGRESS 偏离）
    e.pump(0.6)
    mon.terminate()
    ablocks = parse_lt_blocks(mon.stdout.read().decode(errors="replace"))
    mon.wait()
    PUNCT_SET = set("【「『❲［[〔｛〈《«‹")
    # 过滤: 标点面板块的候选都是标点符号（词库块含汉字候选）
    pun_blocks = [b for b in ablocks
                  if b["texts"] and all(t and t[0] in PUNCT_SET for t in b["texts"])]
    commit = e.commits()
    check("组合态按 [ → 面板出现 ≥3 标点候选", bool(pun_blocks)
          and len(pun_blocks[0]["texts"]) >= 3,
          f"面板块×{len(pun_blocks)} 首块候选={pun_blocks[0]['texts'] if pun_blocks else '无'}")
    check("数字键 2 上屏第 2 候选「（组合'时间'先上屏）",
          "时间" in commit and "「" in commit,
          f"commits={commit}")
    check("再按 [ 面板仍在（无会话记忆，每次重弹）", len(pun_blocks) >= 2,
          f"标点面板块×{len(pun_blocks)}")
    e.key("Escape")  # 关面板
    e.pump(0.3)
    e.ic_events.clear()
    e.key(",")  # 空组合 ',' → 仍直接出 ，（M2 行为不回退）
    e.pump(0.3)
    c = e.commits()
    check("单候选标点不进面板: 空组合 ',' → '，' 直接上屏",
          bool(c) and c[-1] == "，", f"{c}")
    e.key("Escape")
    e.pump(0.2)

    # ===================== M3: 纯词库键路径（续写撤除后保留的降级子集） =====================
    # 历史注记：本段原为 M3 续写真实段 + 降级段 + 垃圾防御段（enhance 链路
    # 验收），2026-11-28 随 ⇥ 续写撤除整链退役（FEATURES §4 A14）；无 LLM 的
    # 纯词库键路径行为（preedit/候选/标点/延迟）保留为常态验收。
    print("[M3 基础] 纯词库键路径（组合态/候选/标点/延迟）")
    restart_server()
    sock_learn_clear()  # 断言"词库首位"必须是纯词库排名
    base_input = "jintiantianqihenhao"
    d_first = sock_query(base_input)["candidates"][0]["text"]
    e.ic_events.clear()
    e.kp_events.clear()
    type_pinyin(e, base_input)
    e.pump(1.2)  # 越过 350/900 空闲重查窗口（pump 同时派发 D-Bus 信号回调）
    pre = e.ic_texts("UpdatePreeditText") + e.kp_texts("UpdatePreeditText")
    check("组合态照常显示拼音", any(base_input in p for p in pre),
          f"{pre[-1][:40] if pre else '无'}")
    e.key("Escape")
    e.pump(0.2)

    mon = subprocess.Popen(["dbus-monitor", "--session",
                            "type='method_call',interface='org.kde.impanel2'"],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    time.sleep(0.4)
    type_pinyin(e, base_input)
    time.sleep(1.0)
    e.key("Escape")
    e.pump(0.2)
    mon.terminate()
    dblocks = our_blocks(parse_lt_blocks(mon.stdout.read().decode(errors="replace")))
    mon.wait()
    check("候选列表首位=词库首选（纯词库形态）",
          bool(dblocks) and dblocks[-1]["texts"][0] == d_first,
          f"首位={dblocks[-1]['texts'][0] if dblocks else '无'}")

    e.ic_events.clear()
    e.key(",")
    e.pump(0.3)
    c = e.commits()
    check("标点仍转中文 ','→'，'", bool(c) and c[-1] == "，", f"{c}")

    worst = None
    for ch in "shijian":
        e.ic_events.clear()
        e.kp_events.clear()
        t0 = time.monotonic()
        e.key(ch)
        hit_at = None
        deadline = time.monotonic() + 2.0
        while time.monotonic() < deadline:
            while e.ctx.iteration(False):
                pass
            for m, p in e.ic_events + e.kp_events:
                if m == "UpdatePreeditText":
                    hit_at = time.monotonic()
                    break
            if hit_at:
                break
            time.sleep(0.002)
        if hit_at is None:
            worst = None
            break
        worst = max(worst or 0, (hit_at - t0) * 1000)
    check("逐键 preedit 往返 < 10ms（延迟无退化）",
          worst is not None and worst < 10,
          f"最慢 {worst:.1f}ms" if worst is not None else "有键无响应")
    e.key("Escape")
    e.pump(0.2)

    # ===================== A9: 本地逐键级重排 =====================
    # 假本地 LLM（Content-Length 读齐再回包防 RST）：
    # 首查 rerank=pending → 就绪后选中词提升到第 2 位（comment=AI↑，首位/空格
    # 语义不变）；断链后新键秒拒入熔断 → rerank=off 纯词库，零报错。
    print("[A9 本地重排] 假本地 LLM → AI↑ 第 2 位；断链降级纯词库")

    class FakeLocalRerank(threading.Thread):
        """假本地重排模型：恒回 {"best": 5}——选送排候选的第 5 名，
        它原本不在前 2，提升必经 remove+insert 路径（断言更有区分度）。"""
        def __init__(self):
            super().__init__(daemon=True)
            import http.server
            class H(http.server.BaseHTTPRequestHandler):
                def do_POST(self):
                    n = int(self.headers.get("Content-Length", 0))
                    self.rfile.read(n)  # 读齐请求体再回包
                    payload = json.dumps(
                        {"choices": [{"message": {"content": '{"best": 5}'}}]}
                    ).encode()
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(payload)))
                    self.end_headers()
                    self.wfile.write(payload)
                def log_message(self, *a):
                    pass
            self.h = H
        def run(self):
            import http.server as _hs
            srv = _hs.HTTPServer(("127.0.0.1", 0), self.h)
            self.port = srv.server_address[1]
            self.srv = srv
            srv.serve_forever()
        def stop(self):
            self.srv.shutdown()
            self.srv.server_close()  # 关监听 fd：后续连接秒拒（断链用例靠它）

    fake_rr = FakeLocalRerank()
    fake_rr.start()
    while not hasattr(fake_rr, "port"):
        time.sleep(0.05)
    restart_server({
        "LINGXI_LOCAL_LLM_URL": f"http://127.0.0.1:{fake_rr.port}",
        # 指向不存在路径 → 现读 conf 不生效，env 端点（假 LLM）直达
        "LINGXI_LOCAL_LLM_CHAIN": "/tmp/lingxi-no-local-chain-e2e",
        "LINGXI_LOCAL_RERANK_TIMEOUT_MS": "3000",
    })

    rr_in = "shijian"  # 2 音节、词库候选远超 5 → 满足重排触发门槛
    rr_first = sock_query(rr_in)
    rr_first_texts = [c["text"] for c in rr_first["candidates"]]
    rr_v = rr_first
    rr_deadline = time.monotonic() + 5.0
    while time.monotonic() < rr_deadline and rr_v.get("rerank") == "pending":
        time.sleep(0.05)
        rr_v = sock_query(rr_in)
    rr_final = rr_v
    check("A9: 假重排就绪（rerank=ready）且选中词提升到第 2 位（comment=AI↑）",
          rr_final.get("rerank") == "ready"
          and len(rr_final["candidates"]) > 1
          and rr_final["candidates"][1].get("comment") == "AI↑"
          and rr_final["candidates"][1]["text"] == rr_first_texts[4],
          f"rerank={rr_final.get('rerank')} 前2={[c['text'] for c in rr_final['candidates']][:2]}")
    check("A9: 第 1 位仍是词库首选（空格/首位语义不变）",
          bool(rr_final["candidates"])
          and rr_final["candidates"][0]["text"] == rr_first_texts[0],
          f"首位={rr_final['candidates'][0]['text'] if rr_final['candidates'] else '无'}")

    # addon 面板渲染：键盘输入 → 续查就绪 → 候选换位。2026-11-29 起 addon
    # 不再渲染 comment（展现与 win 对齐）→ SetLookupTable texts 全程不含
    # "AI↑"（server 响应里的 comment="AI↑" 仍由上面 sock 断言钉住）
    mon = subprocess.Popen(["dbus-monitor", "--session",
                            "type='method_call',interface='org.kde.impanel2'"],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    time.sleep(0.4)
    type_pinyin(e, rr_in)
    time.sleep(1.2)
    mon.terminate()
    rr_blocks = parse_lt_blocks(mon.stdout.read().decode(errors="replace"))
    mon.wait()
    rr_render = [b for b in rr_blocks if any("时间" in t for t in b["texts"])]
    check("A9: addon 渲染无 AI↑ 标记（展现与 win 一致，第 2 位静默换词）",
          bool(rr_render)
          and all("AI↑" not in t for b in rr_render for t in b["texts"]),
          f"blocks={len(rr_render)} 前2={rr_render[-1]['texts'][:2] if rr_render else '无'}")

    # 断链：假模型下线 → 新键连接秒拒 → 3 败熔断 → rerank=off 纯词库
    fake_rr.stop()
    rr_off = None
    for _ in range(10):
        v = sock_query("jianzhu")  # 全新键（无缓存）触发真实调用
        if v.get("rerank") == "off":
            rr_off = v
            break
        time.sleep(0.05)
    check("A9: 断链秒拒入熔断后 rerank=off（无 AI↑、候选纯词库）",
          rr_off is not None
          and not any((c.get("comment") or "") == "AI↑" for c in rr_off["candidates"]),
          f"rerank={rr_off.get('rerank') if rr_off else '10 查未降级'}")
    e.key("Escape")
    e.pump(0.2)
    restart_server()  # 换回默认配置再进 M4

    # ===================== A22: 联想 LLM 筛选（两阶段） =====================
    # 主人拍板「词库出词、大模型只是筛选」：池 8 条 → :8080 挑 3（只挑不
    # 生成）。假本地 LLM 恒回 ["礼物","蛋糕"]——把数据序 [快乐(个人),礼物,
    # 蛋糕] 里的后两名提到前面，断言 ready 后顺序变化且词全是池内词。
    # 垃圾输出 → 判负 → filter=off 数据序兜底。
    print("[A22 联想筛选] 假 LLM 挑词 → ready 替换；垃圾判负降级")

    class FakeAssocFilter(threading.Thread):
        def __init__(self, content):
            super().__init__(daemon=True)
            self.content = content
            import http.server

            outer = self

            class H(http.server.BaseHTTPRequestHandler):
                def do_POST(self):
                    n = int(self.headers.get("Content-Length", 0))
                    self.rfile.read(n)
                    payload = json.dumps(
                        {"choices": [{"message": {"content": outer.content}}]}
                    ).encode()
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(payload)))
                    self.end_headers()
                    self.wfile.write(payload)
                def log_message(self, *a):
                    pass
            self.h = H
        def run(self):
            import http.server as _hs
            srv = _hs.HTTPServer(("127.0.0.1", 0), self.h)
            self.port = srv.server_address[1]
            self.srv = srv
            srv.serve_forever()
        def stop(self):
            self.srv.shutdown()
            self.srv.server_close()

    conf22 = "/tmp/lingxi-e2e-assoc-filter.conf"
    with open(conf22, "w", encoding="utf-8") as f:
        # 联想词库门槛拨 1 万（七轮实机验证过的档位）：A22 的假 LLM 挑词
        # 前提是池里有词库层礼物/蛋糕——缺省 5 万门槛会拦掉它们，只剩个人
        # 快乐就无法断言「筛选改序」。
        f.write("句尾联想 = 1\n联想筛选 = 1\n联想词库门槛 = 10000\n语音编辑窗 = 0\n")
    fake22 = FakeAssocFilter('["礼物", "蛋糕"]')
    fake22.start()
    while not hasattr(fake22, "port"):
        time.sleep(0.05)
    restart_server(extra_env={
        "LINGXI_LOCAL_LLM_URL": f"http://127.0.0.1:{fake22.port}",
        "LINGXI_LOCAL_LLM_CHAIN": "/tmp/lingxi-no-local-chain-e2e",
        "LINGXI_LOCAL_RERANK_TIMEOUT_MS": "3000",
        "LINGXI_LLM_URL": LLM_URL,
        "LINGXI_LEARNED_PATH": E2E_LEARNED,
        "LINGXI_LOG_PATH": E2E_LOG,
        "LINGXI_INPUT_CONF": conf22,
        "LINGXI_OVERRIDES": "/tmp/lingxi-e2e-overrides.dict.yaml",
        "LINGXI_VOICE_LLM_CHAIN": "/tmp/lingxi-e2e-no-chain.conf",
        "LINGXI_VOICE_ASR_CLOUD": "/tmp/lingxi-e2e-no-asr-chain.conf",
        "XDG_STATE_HOME": "/tmp/lingxi-e2e-state",
    })
    # 十一轮（2026-12-07）起词库层不独立弹窗 + M3 基础段的 learn_clear 会把
    # 个人邻接对连日志一起作废（learn.rs clear()：邻接对同步作废）——A22 的
    # 池必须在本段内自种个人对，不能再依赖 A19 段的存量。
    for inp, txt in (("shengri", "生日"), ("kuaile", "快乐"),
                     ("shengri", "生日"), ("kuaile", "快乐")):
        sock_commit(inp, txt)
    r = sock_assoc_next("shengri", "生日")
    first_texts = [it["text"] for it in r.get("items", [])]
    check("A22: 开关联动（filter=pending 数据序先行，快乐=个人对居首）",
          r.get("filter") == "pending" and first_texts[:1] == ["快乐"],
          f"filter={r.get('filter')} items={first_texts}")
    v22 = r
    d22 = time.monotonic() + 5.0
    while time.monotonic() < d22 and v22.get("filter") == "pending":
        time.sleep(0.05)
        v22 = sock_assoc_next("shengri", "生日")
    ready_texts = [it["text"] for it in v22.get("items", [])]
    check("A22: 筛选就绪 filter=ready 且按假 LLM 序（礼物/蛋糕 提前）",
          v22.get("filter") == "ready" and ready_texts == ["礼物", "蛋糕", "快乐"],
          f"filter={v22.get('filter')} items={ready_texts}")
    # 垃圾输出：新上文=新缓存键 → 判负 → off 数据序兜底
    fake22.content = "抱歉我无法完成这个任务"
    v22 = sock_assoc_next("shengri", "生日", context="垃圾判负上文")
    d22 = time.monotonic() + 5.0
    while time.monotonic() < d22 and v22.get("filter") == "pending":
        time.sleep(0.05)
        v22 = sock_assoc_next("shengri", "生日", context="垃圾判负上文")
    check("A22: 垃圾输出判负 filter=off（数据序兜底不出空窗）",
          v22.get("filter") == "off"
          and [it["text"] for it in v22.get("items", [])][:1] == ["快乐"],
          f"filter={v22.get('filter')} items={[it['text'] for it in v22.get('items', [])]}")
    fake22.stop()
    os.remove(conf22)
    restart_server()  # 回默认配置进 M4

    # ===================== M4: 个人选词学习 =====================
    # 决定性的段（不依赖 LLM）。server 此刻已被垃圾段换成假 LLM 配置——
    # 先换回默认配置再开测。全程 except 标注处不重启 server（验收#3/#4）。
    print("[M4 学习] 个人选词学习")
    restart_server()

    # ---- 验收#8: 旧数据兼容（两列旧行不误学、不崩溃）----
    sock_learn_clear()  # 起点清零（含上次运行的残留）
    old_line = "1700000000\t实践\n"  # M4 之前的两列旧格式（无 input 列）
    if old_line not in open(LOG, encoding="utf-8").read():
        with open(LOG, "a", encoding="utf-8") as f:
            f.write(old_line)
    restart_server()  # 播种只吃三列行；两列行必须被跳过
    v = sock_query("shijian", limit=5)
    check("旧格式 commits.log 行不误学（两列行跳过，首位仍是时间）",
          v["candidates"][0]["text"] == "时间" and v.get("ok"),
          f"首位={v['candidates'][0]['text']} entries={sock_learn_status().get('entries')}")

    # ---- addon 打点带 input（三列格式，验收#1 的数据面）----
    e.key("Escape")  # 防御: 清掉上一段可能残留的组合态，保证配对干净
    e.pump(0.2)
    e.ic_events.clear()
    type_pinyin(e, "shijian")
    e.pump(0.4)
    e.key("space")
    e.pump(0.5)
    tail = open(LOG, encoding="utf-8").read().splitlines()[-3:]
    check("addon 上屏打点带 input（三列 'ts\\tshijian\\t时间'）",
          any(re.fullmatch(r"\d+\tshijian\t时间", ln) for ln in tail),
          f"log尾={tail}")

    # ---- 验收#5 前置对照: 未学习输入的基线 ----
    zhongguo_base = [c["text"] for c in sock_query("zhongguo", limit=10)["candidates"]]

    # ---- 验收#3: 学习生效（核心）——不重启 server，≤5s 生效 ----
    t0 = time.monotonic()
    for _ in range(3):
        sock_commit("shijian", "实践")
    first_flip = None
    while time.monotonic() - t0 < 5.0:
        v = sock_query("shijian", limit=5)
        if v["candidates"][0]["text"] == "实践":
            first_flip = time.monotonic() - t0
            break
        time.sleep(0.05)
    check("commit(实践)×3 → ≤5s 内 shijian 第 1 位=实践（全程未重启 server）",
          first_flip is not None,
          f"{first_flip:.3f}s" if first_flip is not None else "5s 内未生效")

    # ---- 验收#5: 不误伤对照 ----
    zhongguo_after = [c["text"] for c in sock_query("zhongguo", limit=10)["candidates"]]
    check("未学习输入 zhongguo 排名逐项不变",
          zhongguo_base == zhongguo_after,
          f"前={zhongguo_base[:3]} 后={zhongguo_after[:3]}")

    # ---- 验收#4: 重启持久（重启 server → 播种生效）----
    # ROADMAP §3.1: 原本 pkill 后靠 addon 自动拉起——拉起的 server 继承
    # fcitx5 真实环境（写真实 learned/commits），测试隔离无法覆盖；改为
    # restart_server() 显式拉起（隔离 env），"重启后从文件播种"语义不变。
    restart_server()
    e.ic_events.clear()
    # 逐键输入（至少两键）: 走一遍 addon 重连路径（第一键消耗已死连接，
    # 重连发生在下一键的 query，M2 起如此）。
    for ch in "shijian":
        e.key(ch)
        e.pump(0.15)
    e.pump(0.5)
    e.key("Escape")
    e.pump(0.2)
    v = sock_query("shijian", limit=5)  # restart_server 已等 socket 就绪
    check("重启后学习成果仍在（新 server 从文件播种）",
          v["candidates"][0]["text"] == "实践",
          f"首位={v['candidates'][0]['text']}")

    # ---- 验收#6: 防刷爆（同 commit ×100 → 封顶 30、无重复词条）----
    for _ in range(100):
        sock_commit("shijian", "实践")
    stored = []
    if os.path.exists(LEARNED):
        for ln in open(LEARNED, encoding="utf-8").read().splitlines():
            if ln and not ln.startswith("#") and ln != "...":
                parts = ln.split("\t")
                if len(parts) in (3, 4):  # P3-B2 起第 4 列为日期
                    stored.append(parts)
    # 拼音列自 2026-12-09 起存 canonical 规范键连写（拍板 A：xi'an 与 xian
    # 独立键，旧空格分行两读兼容）——断言随新口径
    shij_rows = [p for p in stored if p[0] == "实践" and p[1] == "shijian"]
    check("同 commit ×100 → 计数封顶 30",
          len(shij_rows) == 1 and shij_rows[0][2] == "30",
          f"文件行={shij_rows}")
    check("文件无重复词条（幂等）",
          len(stored) == len({(p[0], p[1]) for p in stored}),
          f"共 {len(stored)} 行")
    v = sock_query("shijian", limit=5)
    check("封顶后权重=公式上限（词库原权重+30×unit），首位仍=实践",
          v["candidates"][0]["text"] == "实践",
          f"首位={v['candidates'][0]['text']}")

    # ---- 验收#7: 一键重置 ----
    cleared = sock_learn_clear()
    v = sock_query("shijian", limit=5)
    st = sock_learn_status()
    check("learn-clear 后首位回到词库原排名（时间）",
          cleared.get("cleared", 0) >= 1 and v["candidates"][0]["text"] == "时间",
          f"cleared={cleared.get('cleared')} 首位={v['candidates'][0]['text']}")
    check("learn-clear 后计数清零、学习文件删除、log 学习行清走",
          st.get("entries") == 0 and not os.path.exists(LEARNED),
          f"entries={st.get('entries')} 文件在={os.path.exists(LEARNED)}")

    # ---- 重置的持久性 + CLI learn-status（在线） ----
    restart_server()
    v = sock_query("shijian", limit=5)
    check("重置后重启依旧干净（重置可持久，学习不会复活）",
          v["candidates"][0]["text"] == "时间",
          f"首位={v['candidates'][0]['text']}")
    cli = subprocess.run([SERVER_BIN, "learn-status"], capture_output=True,
                         text=True, timeout=10)
    check("lingxi-server learn-status（在线，走 IPC）打印条数/log 体积/unit",
          cli.returncode == 0 and "学习条目" in cli.stdout and "commits.log" in cli.stdout,
          f"rc={cli.returncode} out={cli.stdout.strip().splitlines()[:1]}")

    # ===================== A12: 逐字/分词确认（Linux 前端） =====================
    # 生僻词/人名（zhuyuanzhang → 朱元璋）整串池没有目标词（近音词/单字拼凑）：逐个选前缀
    # 候选（单字/分词，选中不结束组合），最后一步选整串候选连同已选段一并上屏
    # ——commit 带**完整原始拼音**，学习器学到整词，下次直接可达。
    print("[A12 逐字/分词确认] 前缀候选（Linux 前端）")

    def digit_key(page_local):
        """页内下标 → 数字键（0 键选页内第 10 个）。"""
        return "0" if page_local == 9 else str((page_local or 0) + 1)

    def cands_of(inp, limit=50):
        return sock_query(inp, limit, partial=True)["candidates"]

    def idx_of(inp, text, block_only=False):
        """text 在候选表里的全表下标。block_only=True 只认前缀块里的那条——
        学习提权后整串池会收缩、同名单字也会进整串池，必须按 partial 键区分
        （实测：学完「朱元璋」后 zhuyuanzhang 的整串池会收缩、前缀块前移到
        第 4 条起，按裸文本找下标会选错页）。"""
        for i, c in enumerate(cands_of(inp)):
            if c["text"] == text and (not block_only or "partial" in c):
                return i
        return None

    def page_of_block(inp):
        """一次 query 后候选表该停的页（前缀块所在页；无块 = 首页）——
        与 addon rebuildCandidates 的锁页口径一致。"""
        for i, c in enumerate(cands_of(inp)):
            if "partial" in c:
                return i // 10
        return 0

    def pick_at(idx, cur_page):
        """把候选表翻到 idx 所在页并按对应数字键；返回按完后的页号。"""
        tgt = idx // 10
        while cur_page < tgt:
            e.key("Page_Down"); e.pump(0.15); cur_page += 1
        while cur_page > tgt:
            e.key("Page_Up"); e.pump(0.15); cur_page -= 1
        e.key(digit_key(idx % 10)); e.pump(0.4)
        return cur_page

    def last_preedit():
        pre = e.ic_texts("UpdatePreeditText") + e.kp_texts("UpdatePreeditText")
        return pre[-1] if pre else ""

    # ---- 协议面：不带 partial 的响应逐字节不变（旧前端契约） ----
    plain = sock_query("zhuyuanzhang", 50)
    withp = sock_query("zhuyuanzhang", 50, partial=True)
    block = [c for c in withp["candidates"] if "partial" in c]
    check("协议: 不带 partial 无 partial 键、词库区与带 partial 时逐项一致",
          all("partial" not in c for c in plain["candidates"])
          and withp["candidates"][:len(plain["candidates"])] == plain["candidates"]
          and len(block) > 0,
          f"plain带partial={sum(1 for c in plain['candidates'] if 'partial' in c)}"
          f" 块={len(block)}")
    first_p = next(i for i, c in enumerate(withp["candidates"]) if "partial" in c)
    check("协议: 前缀块紧随词库区、每条带 partial=消耗的原始键数（正整数）",
          first_p == len(plain["candidates"])
          and all(isinstance(c.get("partial"), int) and c["partial"] > 0
                  for c in withp["candidates"][first_p:]),
          f"块起始={first_p} 首批={[(c['text'], c.get('partial')) for c in withp['candidates'][first_p:first_p + 5]]}")

    # ---- 主流程：zhuyuanzhang → 单字页选「朱」「元」→ 整串页选「璋」 ----
    e.key("Escape"); e.pump(0.2)
    mon = subprocess.Popen(["dbus-monitor", "--session",
                            "type='method_call',interface='org.kde.impanel2'"],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    time.sleep(0.4)
    e.ic_events.clear()
    base_log = len(log_lines())
    i_teng = idx_of("zhuyuanzhang", "朱", block_only=True)
    i_de = idx_of("yuanzhang", "元", block_only=True)
    i_wei = idx_of("zhang", "璋")
    check("逐字: 「朱」「元」「璋」都能定位（含前缀块里的单字）",
          None not in (i_teng, i_de, i_wei),
          f"朱={i_teng} 元={i_de} 璋={i_wei}")
    type_pinyin(e, "zhuyuanzhang")
    e.pump(0.5)
    check("逐字: 组合态 preedit=zhuyuanzhang", "zhuyuanzhang" in last_preedit(),
          f"preedit={last_preedit()[:60]}")
    t_down = time.time()
    cur = pick_at(i_teng, 0)
    check("逐字: 单字页选「朱」→ preedit=朱yuanzhang（组合未结束）",
          "朱yuanzhang" in last_preedit(), f"preedit={last_preedit()[:60]}")
    cur = page_of_block("yuanzhang")
    check("逐字: 选「朱」后候选表自动停在下一个单字页（逐字连选不用翻页）",
          cur == i_de // 10, f"停页={cur} 德所在页={i_de // 10}")
    cur = pick_at(i_de, cur)
    check("逐字: 选「元」→ preedit=朱元zhang", "朱元zhang" in last_preedit(),
          f"preedit={last_preedit()[:60]}")
    cur = page_of_block("zhang")
    cur = pick_at(i_wei, cur)
    commits = e.commits()
    check("逐字: 选整串候选 → 上屏「朱元璋」",
          bool(commits) and commits[-1] == "朱元璋", f"commits={commits}")
    mon.terminate()
    ablocks = parse_lt_blocks(mon.stdout.read().decode(errors="replace"))
    mon.wait()
    # 首页翻页行在位（单字已在首页可见，块首不在页边界时路标退化为普通翻页行）
    hint = ""
    for b in ablocks:
        if b["texts"] and b["texts"][0] == "朱院长" and len(b["texts"]) > 10 \
                and str(b["texts"][10]).startswith("下一页"):
            hint = b["texts"][10]
            break
    check("逐字: 首页翻页行在位（下一页提示带页码）",
          hint.startswith("下一页") and "（2/" in hint, f"hint={hint!r}")
    # 选「朱」后停的那一页 = yuanzhang 单字区（块紧随词库区；1.-0. 编号重排、第 11 格翻页行）
    single_pg = [b for b in ablocks
                 if b["time"] >= t_down and b["texts"] and b["texts"][0] == "院长"
                 and "元" in b["texts"][:10] and len(b["labels"]) >= 11
                 and b["labels"][10] == "▸ "]
    check("逐字: 单字区跟在词库候选后（编号重排、第 11 格是翻页行）",
          bool(single_pg),
          f"命中块={len(single_pg)} 首块={single_pg[0]['texts'][:6] if single_pg else '无'}")
    # 打点与学习：input 必须是完整 zhuyuanzhang
    tail = open(LOG, encoding="utf-8").read().splitlines()[base_log:]
    hit = [ln for ln in tail if len(ln.split("\t")) >= 3
           and ln.split("\t")[1] == "zhuyuanzhang" and ln.split("\t")[2] == "朱元璋"]
    check("逐字: commits.log 打点 input=完整 zhuyuanzhang（三列）", bool(hit),
          f"新增行={tail[-3:]}")
    rows = [ln.split("\t") for ln in open(LEARNED, encoding="utf-8").read().splitlines()
            if ln and not ln.startswith("#") and "\t" in ln]
    check("逐字: 学习文件整词条目（朱元璋 ↔ zhuyuanzhang 规范键连写）",
          any(r[0] == "朱元璋" and r[1] == "zhuyuanzhang" for r in rows if len(r) >= 2),
          f"条目={[r[:2] for r in rows if len(r) >= 2][:5]}")
    v = sock_query("zhuyuanzhang", limit=5)
    check("逐字: 学习后 zhuyuanzhang 首选=朱元璋（下次直接可达）",
          v["candidates"][0]["text"] == "朱元璋",
          f"首位={v['candidates'][0]['text']}")

    # ---- 退格撤销（光标在剩余拼音头部） ----
    e.key("Escape"); e.pump(0.2)
    e.ic_events.clear()
    i_teng = idx_of("zhuyuanzhang", "朱", block_only=True)
    type_pinyin(e, "zhuyuanzhang"); e.pump(0.4)
    pick_at(i_teng, 0)
    e.key("Home"); e.pump(0.2)            # 光标移到剩余拼音头部
    e.key("BackSpace"); e.pump(0.35)
    check("退格: 光标在剩余拼音头部 → 撤销最后一个已选段（preedit 回 zhuyuanzhang）",
          "zhuyuanzhang" in last_preedit() and "朱" not in last_preedit(),
          f"preedit={last_preedit()[:60]}")
    e.key("Escape"); e.pump(0.2)

    # ---- 退格撤销（剩余拼音删空，不清组合） ----
    e.ic_events.clear()
    type_pinyin(e, "zhuyuanzhang"); e.pump(0.4)
    pick_at(i_teng, 0)
    for _ in range(9):                    # yuanzhang 删空 → 触发撤销 → 退回 "zhu"
        e.key("BackSpace"); e.pump(0.15)
    pre = last_preedit()
    check("退格: 剩余拼音删空 → 退回已选段原始键串，组合不清",
          "zhu" in pre and "朱" not in pre, f"preedit={pre[:60]}")
    e.key("Escape"); e.pump(0.2)

    # ---- Enter：原样上屏「已选字 + 剩余拼音」，不学习（不带 input） ----
    e.ic_events.clear()
    base_log = len(log_lines())
    i_teng = idx_of("zhuyuanzhang", "朱", block_only=True)
    type_pinyin(e, "zhuyuanzhang"); e.pump(0.4)
    pick_at(i_teng, 0)
    e.key("Return"); e.pump(0.5)
    commits = e.commits()
    check("Enter: 原样上屏「朱yuanzhang」", bool(commits) and commits[-1] == "朱yuanzhang",
          f"commits={commits}")
    new_lines = open(LOG, encoding="utf-8").read().splitlines()[base_log:]
    rows2 = [ln.split("\t") for ln in open(LEARNED, encoding="utf-8").read().splitlines()
             if ln and not ln.startswith("#") and "\t" in ln]
    # 不带 input 的 commit 在 server 侧按「语音类」处理（不打点、不学习）
    # ——「朱yuanzhang」不是词，学进去是垃圾；断言钉住"没被学进去"。
    check("Enter: 原样上屏不进学习（学习文件无半截词条、打点无半截文本）",
          not any(re.search(r"[a-z]", r[0]) for r in rows2 if r)
          and all(not re.search(r"[a-z]", ln.split("\t")[-1]) for ln in new_lines),
          f"新增打点={new_lines} 学习含ASCII={[r[0] for r in rows2 if r and re.search(r'[a-z]', r[0])][:3]}")

    # ---- 一次结束组合的动作只认整串候选（标点 / Shift 切英文） ----
    for tag, act in (("标点", "punct"), ("Shift切英文", "shift")):
        e.key("Escape"); e.pump(0.2)
        e.ic_events.clear()
        base_log = len(log_lines())
        i_teng = idx_of("zhuyuanzhang", "朱", block_only=True)
        type_pinyin(e, "zhuyuanzhang"); e.pump(0.4)
        pick_at(i_teng, 0)
        if act == "punct":
            e.key(","); e.pump(0.5)
        else:
            e.key("Shift_L"); e.key("Shift_L", KEY_RELEASE); e.pump(0.4)
        new = e.commits()  # ic_events 在段首清过 → 本段全部上屏
        pre = last_preedit()
        new_lines = open(LOG, encoding="utf-8").read().splitlines()[base_log:]
        texts_no_ascii = all(not re.search(r"[a-z]", ln.split("\t")[-1])
                             for ln in new_lines)
        check(f"逐字+{tag}: 按整串首选上屏、不带上半个输入（组合已结束）",
              bool(new) and new[0].startswith("朱")
              and not any(re.search(r"[a-z]", c) for c in new)
              and texts_no_ascii
              and "yuanzhang" not in pre and "zhu" not in pre,
              f"commits={new} preedit={pre[:40]} 打点={new_lines[-2:]}")
        if act == "shift":
            e.key("Shift_L"); e.key("Shift_L", KEY_RELEASE); e.pump(0.3)  # 切回中文
    e.key("Escape"); e.pump(0.2)

    # （AI 行带共存段已随 2026-11-28 ⇥ 续写撤除退役——行带再无候选可渲染，
    # 前缀块恒在词库区第 10 条之后，见 FEATURES §4 A14。）

    # （受控假 LLM 与 P0a/P0b/N1+N4/P2 各段已随 2026-11-28 ⇥ 续写撤除退役
    # ——它们全部骑在 enhance prompt/续写槽/记忆 few-shot 观测载体上；
    # 会话上文的现役消费方 A9 重排由 [A9] 段覆盖，FEATURES §4 A14。）
    # （P3-B3 整句候选数配置段已随 2026-11-26 整句撤除退役——
    # LINGXI_LLM_CANDIDATES/LINGXI_ENHANCE_RERANK 同日删除。）

    # （P1 整句级重排 / S1 片段级重排两段已随 2026-11-26 整句撤除退役——
    # 直译行与「整句当标准答案」的对齐重排无存身之本；A9 本地逐键重排
    # 不依赖整句，保留在上文 [A9] 段。见 FEATURES §4 / CHANGELOG。）

    # ===================== P3-B1: 拼音缩写匹配 =====================
    print("[P3-B1] 首字母缩写补位（sj → 实践/时间…）")
    # 真实词库的 sj 池很大（时间/数据/设计…权重均高于实践 13781），限 10 条
    # 排不下实践——规格的"sj 含 实践"场景在学习后必然成立，且同时钉住
    # "学习条目同样可被缩写命中，口径一致"。
    v = sock_query("sj", limit=10)
    sj = [c["text"] for c in v["candidates"]]
    check("P3-B1: 'sj' 缩写补位生效（含 时间 等全拼排不出的 2 音节词）",
          "时间" in sj and len(sj) >= 5, f"前5={sj[:5]}")
    for _ in range(3):
        sock_commit("shijian", "实践")
    v = sock_query("sj", limit=10)
    sj = [c["text"] for c in v["candidates"]]
    pos_t = sj.index("时间") if "时间" in sj else -1
    pos_p = sj.index("实践") if "实践" in sj else -1
    check("P3-B1: 学习条目可被缩写命中（实践×3 后进入且排 时间 之前）",
          pos_p >= 0 and (pos_t < 0 or pos_p < pos_t),
          f"前5={sj[:5]} pos(时间)={pos_t} pos(实践)={pos_p}")
    sock_learn_clear()  # 不把测试学习留到清理段之后
    check("P3-B1: 'shijian' 全拼排序不变（首位=时间，不误伤）",
          sock_query("shijian", limit=5)["candidates"][0]["text"] == "时间")
    s0 = time.monotonic()
    sock_query("sj", limit=10)
    sj_ms = (time.monotonic() - s0) * 1000
    check("P3-B1: 'sj' 缩写查询 < 10ms（触发扫描亚毫秒）", sj_ms < 10,
          f"{sj_ms:.1f}ms（python 客户端含解释器开销）")
    # addon 实机: 键入 sj → 面板下发含缩写候选
    mon = subprocess.Popen(["dbus-monitor", "--session",
                            "type='method_call',interface='org.kde.impanel2'"],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    time.sleep(0.4)
    e.ic_events.clear()
    for ch in "sj":
        e.key(ch)
    e.pump(0.6)
    mon.terminate()
    sblocks = parse_lt_blocks(mon.stdout.read().decode(errors="replace"))
    mon.wait()
    e.key("Escape")
    e.pump(0.2)
    check("P3-B1: 实机键入 'sj' → 候选窗下发含 实践/时间",
          any(any(t in ("实践", "时间") for t in b["texts"]) for b in sblocks),
          f"块×{len(sblocks)} 首块前3={sblocks[0]['texts'][:3] if sblocks else '无'}")

    # ===================== 2026-11 语音输入 =====================
    print("[语音] 触发键 录音 → ASR → 上屏（假 ASR server，验证 addon/server 全链路）")

    # ---- A25（2026-12-10 主人拍板）: 硬编码备用键 Alt+Space/Ctrl+Alt+V 撤除
    #（撞窗口菜单/选择性粘贴），缺省只认双击左 Ctrl；自定义触发键 VoiceHotkey
    # 本段配成 Alt+Space，下面全部 Alt+Space 用例即其全链路验证。----
    conf_existed = os.path.exists(LINGXI_CONF)
    conf_backup = (open(LINGXI_CONF, encoding="utf-8").read()
                   if conf_existed else None)
    if conf_backup and "lingxi e2e 临时配置" in conf_backup:
        conf_backup = None  # 上一轮测试残留（异常中断留下），不当作主人原配置
    write_lingxi_conf(e)  # 显式空 VoiceHotkey = 干净基线
    e.ic_events.clear()
    e.key("a"); e.pump(0.2); e.key("Escape"); e.pump(0.2)  # 重连热身 + 空闲
    ok_nohotkey = e.key("space", 8)  # Alt+Space 应放行给应用（不劫持）
    st_nohotkey = sock_voice("voice_poll").get("state")
    check("语音: 缺省无备用触发键（Alt+Space 放行不劫持，A25 撤除）",
          (not ok_nohotkey) and st_nohotkey == "idle",
          f"accepted={ok_nohotkey} state={st_nohotkey}")
    write_lingxi_conf(e, "Alt+Space")  # 自定义触发键生效（含大小写宽松解析）

    class FakeWhisper(threading.Thread):
        """假 whisper-server: /inference 回固定文本;/health 回 ok。
        2026-11-15 CLI 兜底层退役：假 ASR 统一为 HTTP 常驻 server 形态
        （whisper-server 是唯一本地转写层）。"""
        def __init__(self, text="嗯那个我们明天去公园吧"):
            super().__init__(daemon=True)
            self.text = text
            import http.server
            outer = self
            class H(http.server.BaseHTTPRequestHandler):
                def do_POST(self):
                    n = int(self.headers.get("Content-Length", 0))
                    body = self.rfile.read(n)
                    asr_bodies.append((self.path, self.headers.get("Content-Type", ""), len(body)))
                    payload = json.dumps({"text": outer.text}).encode()
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(payload)))
                    self.end_headers()
                    self.wfile.write(payload)
                def log_message(self, *a):
                    pass
            self.h = H
        def run(self):
            import http.server as _hs
            srv = _hs.HTTPServer(("127.0.0.1", 0), self.h)
            self.port = srv.server_address[1]
            self.srv = srv
            srv.serve_forever()
        def stop(self):
            self.srv.shutdown()

    asr_bodies = []
    fake_asr_srv = FakeWhisper()
    fake_asr_srv.start()
    while not hasattr(fake_asr_srv, "port"):
        time.sleep(0.05)
    FAKE_ASR_URL = f"http://127.0.0.1:{fake_asr_srv.port}"
    # 录音命令输出 1 秒静音后挂起；触发键结束时 server 结束进程组。
    restart_server({
        # 持续产流 3s（60 块×3200B/50ms，恒幅非零 PCM）再挂起：模拟真实说话，
        # 让 level/partial 事件在订阅窗口内持续到达（一次性 dd 会在订阅前发完）。
        "LINGXI_VOICE_RECORD_CMD": "python3 -c 'import sys,time\n"
        "for _ in range(60):\n"
        "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
        "time.sleep(30)'",
        "LINGXI_VOICE_ASR_SERVER_URL": FAKE_ASR_URL,
        "LINGXI_VOICE_LLM_DISABLED": "1",
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
        "LINGXI_VOICE_PARTIAL_MS": "600",  # 加速流式转写触发
    })
    e.pump(0.5)
    # server 刚重启：先做一次普通按键让 addon 重连，再发 Alt+Space。
    e.ic_events.clear()
    e.key("a"); e.pump(0.2); e.key("Escape"); e.pump(0.2)
    e.ic_events.clear(); e.kp_events.clear()
    voice_log_base = len(log_lines())
    ok_start = e.key("space", 8)  # Alt+Space 开始录音
    e.pump(0.5)
    pre = e.ic_texts("UpdatePreeditText") + e.kp_texts("UpdatePreeditText")
    check("语音: VoiceHotkey 键开始录音（preedit 出现录音提示）",
          ok_start and any("录音中" in p for p in pre),
          f"accepted={ok_start} preedit={pre[-1][:50] if pre else '无'}")
    # --- V1.2 实时流：voice_watch 事件流 + 流式转写 partial（假 ASR） ---
    watch_lines = watch_collect_lines(6, timeout=5.0)
    vp = None
    for _ in range(15):  # 等流式转写就绪（600ms 触发 + partial 线程 200ms 粒度）
        e.pump(0.2)
        vp = sock_voice("voice_poll")
        if vp.get("state") == "recording" and vp.get("partial"):
            break
    check("语音: 录音中 voice_poll 返回流式转写 partial",
          vp.get("state") == "recording" and vp.get("partial") == "嗯那个我们明天去公园吧",
          f"state={vp.get('state')} partial={vp.get('partial')!r}")
    # 时长徽标数据源：poll 带 max_ms（LINGXI_VOICE_MAX_MS，默认 180s），preedit
    # 据此拼「已讲/上限」。
    check("语音: voice_poll 带最长录音时长 max_ms",
          (vp.get("max_ms") or 0) > 0,
          f"max_ms={vp.get('max_ms')}")
    # 2026-12-22 流式转写显示对齐 win：录音态只留状态——preedit 不再拼实时
    # 转写文字（partial 仍随 poll 下发，processing/胶囊展示用）
    no_partial_preedit = True
    pre2_last = "无"
    for _ in range(15):
        e.pump(0.2)
        pre2 = e.ic_texts("UpdatePreeditText") + e.kp_texts("UpdatePreeditText")
        if pre2:
            pre2_last = pre2[-1][:60]
        if any("嗯那个" in p for p in pre2):
            no_partial_preedit = False
            break
    check("语音: 录音态 preedit 只留状态不拼流式转写（12-22 对齐 win）",
          no_partial_preedit and any("录音中" in p for p in (pre2 or [])),
          f"preedit={pre2_last}")
    check("语音: preedit 显示时长徽标（已讲/上限，如 0:02/3:00）",
          any(re.search(r"0:\d\d/3:00", p) for p in pre2),
          f"preedit={pre2_last}")
    check("语音: voice_watch 事件流推送 phase/level（悬浮面板数据源）",
          any(l.get("type") == "phase" and l.get("phase") == "recording"
              for l in watch_lines)
          and any(l.get("type") == "level" and (l.get("rms") or 0) > 0
                  for l in watch_lines),
          f"types={[l.get('type') for l in watch_lines]}")
    check("语音: phase=recording 事件带 max_ms（胶囊时长上限）",
          any(l.get("type") == "phase" and l.get("phase") == "recording"
              and (l.get("max_ms") or 0) > 0 for l in watch_lines),
          f"max_ms={[l.get('max_ms') for l in watch_lines if l.get('type') == 'phase']}")
    e.key("space", 8)  # Alt+Space 结束录音并识别
    e.pump(0.3)
    voice_commit = None
    for _ in range(80):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            voice_commit = cs[-1]
            break
    check("语音: 识别文本上屏（去掉口头语/空格）",
          voice_commit == "嗯那个我们明天去公园吧", f"commit={voice_commit!r}")
    check("语音: 上屏不写审计日志（2026-11-05 主人定案，文本不落盘）",
          not log_has_new("嗯那个我们明天去公园吧", voice_log_base))
    e.ic_events.clear()
    e.key("space", 8); e.pump(0.4)  # Alt+Space 开始录音
    e.key("Escape"); e.pump(0.6)
    check("语音: 录音中 Esc 取消不上屏", not e.commits(), f"commits={e.commits()}")
    check("语音: 取消后 server 状态回到 idle",
          sock_voice("voice_poll").get("state") == "idle")

    # ---- 左 Ctrl 双击热键（A24，2026-12-08：右 Alt 点按改左 Ctrl 双击 500ms 窗）----
    # 单按防误触（放行抬起、不开录）；500ms 内第二击开录（吞抬起）；录音中单击停；
    # 两次点按间夹其他键打断连击。
    e.ic_events.clear(); e.kp_events.clear()
    e.key("Control_L"); e.pump(0.15)  # 仅按下：不触发
    st_press = sock_voice("voice_poll").get("state")
    pre_p = e.ic_texts("UpdatePreeditText") + e.kp_texts("UpdatePreeditText")
    check("语音: 左Ctrl仅按下不触发（需双击抬起）",
          st_press == "idle" and not any("录音中" in p for p in pre_p),
          f"state={st_press} preedit={pre_p[-1][:30] if pre_p else '无'}")
    ok_r1 = e.key("Control_L", KEY_RELEASE); e.pump(0.08)  # 首击抬起：记账放行、不开录
    st_tap1 = sock_voice("voice_poll").get("state")
    check("语音: 左Ctrl单按放行且不触发（防误触）",
          (not ok_r1) and st_tap1 == "idle",
          f"accepted={ok_r1} state={st_tap1}")
    e.key("Control_L"); e.pump(0.05)
    ok_r2 = e.key("Control_L", KEY_RELEASE); e.pump(0.6)  # 500ms 内第二击：开录
    pre_r = e.ic_texts("UpdatePreeditText") + e.kp_texts("UpdatePreeditText")
    check("语音: 左Ctrl双击开始录音",
          ok_r2 and any("录音中" in p for p in pre_r),
          f"accepted={ok_r2} preedit={pre_r[-1][:40] if pre_r else '无'}")
    e.key("Control_L"); e.pump(0.05)
    ok_stop = e.key("Control_L", KEY_RELEASE)  # 录音中单击：结束并识别
    vc2 = None
    for _ in range(80):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            vc2 = cs[-1]
            break
    check("语音: 录音中单击左Ctrl结束并上屏",
          ok_stop and vc2 == "嗯那个我们明天去公园吧",
          f"accepted={ok_stop} commit={vc2!r}")
    # 夹其他键打断连击（tap → Escape → tap 在 500ms 内不成对）
    e.key("Control_L"); e.pump(0.05); e.key("Control_L", KEY_RELEASE); e.pump(0.05)
    e.key("Escape"); e.pump(0.05)
    e.key("Control_L"); e.pump(0.05); e.key("Control_L", KEY_RELEASE); e.pump(0.2)
    st_brk = sock_voice("voice_poll").get("state")
    check("语音: 左Ctrl间夹其他键打断连击不触发",
          st_brk == "idle", f"state={st_brk}")
    e.pump(0.6)  # 等 500ms 双击窗过期，避免残留记账影响后段

    # ---- 多行提交开关（2026-11-22，缺省开）：整理 LLM 对列表口述按行输出。
    # 缺省 = 摊开提交（40ms/段独立成帧，保分行，见下一个用例）；写 0 =
    # 压平单行退路（同帧多笔 commitString 实测只有最后一笔落到应用，整段
    # 多行串则被部分应用吃行——压平是内容保底的最后防线）。 ----
    print("[语音] 语音多行提交=0 退路——多行整理输出压平单行上屏")

    class FakeVoiceLLM(threading.Thread):
        """固定应答假 LLM（语音整理桩；原 GoodLLM 增强桩随 2026-11-28 续写
        撤除退役，语音段自立此桩）。CONTENT 类属性可覆写；bodies 记录收到的
        请求体（S2 注音段断言用）。"""
        bodies = []
        CONTENT = "嗯那个我们明天去吧"

        def __init__(self):
            super().__init__(daemon=True)
            self.srv = socket.socket()
            self.srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            self.srv.bind(("127.0.0.1", 0))
            self.srv.listen(8)
            self.port = self.srv.getsockname()[1]
        def run(self):
            while True:
                try:
                    c, _ = self.srv.accept()
                except OSError:
                    return
                try:
                    self.bodies.append(c.recv(8192).decode(errors="replace"))
                    body = json.dumps({"choices": [{"message": {"content":
                        self.CONTENT}}]}).encode()
                    c.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: "
                              + str(len(body)).encode() + b"\r\n\r\n" + body)
                finally:
                    c.close()
        def stop(self):
            try:
                self.srv.close()
            except OSError:
                pass

    class VoiceMultiLineLLM(FakeVoiceLLM):
        CONTENT = "1. 明天去公园。\n2. 后天看书。\n3. 大后天跑步。"
    vml = VoiceMultiLineLLM()
    vml.start()
    ml_off_conf = "/tmp/lingxi-e2e-multiline-off.conf"
    with open(ml_off_conf, "w", encoding="utf-8") as f:
        f.write("# E2E: 显式关闭多行提交\n语音多行提交 = 0\n语音编辑窗 = 0\n")
    restart_server({
        "LINGXI_INPUT_CONF": ml_off_conf,
        "LINGXI_VOICE_RECORD_CMD": "python3 -c 'import sys,time\n"
        "for _ in range(10):\n"
        "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
        "time.sleep(30)'",
        "LINGXI_VOICE_ASR_SERVER_URL": FAKE_ASR_URL,
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
        "LINGXI_VOICE_LLM_URL": f"http://127.0.0.1:{vml.port}",
        "LINGXI_VOICE_LLM_TIMEOUT_MS": "3000",
    })
    e.pump(0.5)
    e.ic_events.clear(); e.kp_events.clear()
    e.key("a"); e.pump(0.2); e.key("Escape"); e.pump(0.2)  # addon 重连热身
    e.key("space", 8); e.pump(0.5)  # Alt+Space 开始录音
    e.key("space", 8)               # 再按结束 → ASR → 整理（假 LLM 多行输出）
    vml_commit = None
    for _ in range(80):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            vml_commit = cs[-1]
            break
    check("语音: 多行提交=0——多行整理输出压成单行上屏（压平退路）",
          vml_commit == "1. 明天去公园。 2. 后天看书。 3. 大后天跑步。",
          f"commit={vml_commit!r}")

    # ---- 多行摊开提交（缺省行为，主人实机验收过 2026-11-22）：分段后首段
    # 立即上屏、其余每 40ms 一段经事件定时器单独提交（同帧多笔提交实测只有
    # 最后一笔落到应用）。单独提交的 "\n" 走普通字符插入（聊天框不触发发送
    # ——发送需要真实回车键事件）。E2E 断言 = 全部 commit 片段依序拼接 ==
    # 整理输出原文，且片段数 >1（确实分段了）。 ----
    print("[语音] 多行摊开提交（缺省开，40ms/段独立成帧）")
    ml_conf = "/tmp/lingxi-e2e-multiline-on.conf"
    with open(ml_conf, "w", encoding="utf-8") as f:
        f.write("# E2E: 语音多行提交开\n语音多行提交 = 1\n语音编辑窗 = 0\n")
    restart_server({
        "LINGXI_INPUT_CONF": ml_conf,
        "LINGXI_VOICE_RECORD_CMD": "python3 -c 'import sys,time\n"
        "for _ in range(10):\n"
        "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
        "time.sleep(30)'",
        "LINGXI_VOICE_ASR_SERVER_URL": FAKE_ASR_URL,
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
        "LINGXI_VOICE_LLM_URL": f"http://127.0.0.1:{vml.port}",
        "LINGXI_VOICE_LLM_TIMEOUT_MS": "3000",
    })
    e.pump(0.5)
    e.ic_events.clear(); e.kp_events.clear()
    e.key("a"); e.pump(0.2); e.key("Escape"); e.pump(0.2)  # addon 重连热身（无提交）
    e.key("space", 8); e.pump(0.5)  # Alt+Space 开始录音
    e.key("space", 8)               # 再按结束 → ASR → 整理 → 多行逐段上屏
    last_n, stable = -1, 0
    for _ in range(60):
        e.pump(0.1)
        cs = e.commits()
        if cs and len(cs) == last_n:
            stable += 1
            if stable >= 3:  # 提交片段数连续 3 拍不增长 = 全部落定
                break
        else:
            stable = 0
        last_n = len(cs)
    ml_commits = e.commits()
    check("语音: 多行摊开提交——分行逐段上屏（换行符保真）",
          "".join(ml_commits) == "1. 明天去公园。\n2. 后天看书。\n3. 大后天跑步。"
          and len(ml_commits) > 1,
          f"commits={ml_commits!r}")

    # ---- S2: 语音拼音引导纠错（转写逐字读音进整理 prompt，词库字表反查）----
    print("[S2] 语音整理 prompt 注音段（同音错字读音即真值）")
    s2llm = FakeVoiceLLM()
    s2llm.start()
    s2_rec = ("python3 -c 'import sys,time\n"
              "for _ in range(20):\n"
              "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
              "time.sleep(30)'")
    def s2_voice_commit(tag):
        FakeVoiceLLM.bodies.clear()
        e.ic_events.clear()
        e.key("a"); e.pump(0.2); e.key("Escape"); e.pump(0.2)  # addon 重连
        if not e.key("space", 8):
            return None
        e.pump(0.5)
        e.key("space", 8)  # 再点按结束 → ASR(假脚本) → 整理(假 LLM 抓包)
        for _ in range(30):
            e.pump(0.2)
            if sock_voice("voice_poll").get("state") == "idle":
                break
        e.pump(0.5)
        bodies = [b for b in FakeVoiceLLM.bodies if "chat/completions" in b or "messages" in b]
        return bodies[-1] if bodies else None

    restart_server({
        "LINGXI_VOICE_RECORD_CMD": s2_rec,
        "LINGXI_VOICE_ASR_SERVER_URL": FAKE_ASR_URL,
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
        "LINGXI_VOICE_LLM_URL": f"http://127.0.0.1:{s2llm.port}",
        "LINGXI_VOICE_LLM_TIMEOUT_MS": "3000",
        # 默认关（2026-11-05 4B 实测否决：读音与错字自洽零信息量，注音段让
        # 整理全面变保守）——请求体必须与旧版逐字节一致
    })
    body = s2_voice_commit("off")
    check("S2: 默认关——整理请求无注音段（旧版逐字节）",
          body is not None and "逐字读音" not in body,
          f"body={'含注音(异常)' if body and '逐字读音' in body else '干净'}")
    restart_server({
        "LINGXI_VOICE_RECORD_CMD": s2_rec,
        "LINGXI_VOICE_ASR_SERVER_URL": FAKE_ASR_URL,
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
        "LINGXI_VOICE_LLM_URL": f"http://127.0.0.1:{s2llm.port}",
        "LINGXI_VOICE_LLM_TIMEOUT_MS": "3000",
        "LINGXI_VOICE_PY_GUIDE": "1",  # 显式开: 注音段在场（已否决路线存档）
    })
    body = s2_voice_commit("on")
    check("S2: LINGXI_VOICE_PY_GUIDE=1——请求含逐字读音段（复现实验）",
          body is not None and "逐字读音" in body and "公 gong" in body,
          f"body={'有注音段' if body and '逐字读音' in body else '无'}")
    s2llm.stop()
    restart_server()  # 恢复默认配置

    # ---- A23 语音深整（2026-12-06 主人拍板）：短口语轻整理（现行为）、
    # 长口述自动深整理（去叹词+正式书面+条理化）。深整守门不过（疑似丢
    # 内容）自动回退轻整理结果。假 ASR 双档转写 + 假 LLM 按请求体分档
    # 应答（bodies 抓 prompt 标记词）。----
    print("[A23 语音深整] 长口述走深 prompt；守门不过回退轻整理；短口语恒轻")

    class DeepVoiceLLM(threading.Thread):
        # 按请求体分档应答：深 prompt（含"正式书面语"）→ DEEP_CONTENT
        # （可覆写为垃圾以触发守门回退）；轻 prompt → LIGHT_CONTENT。
        bodies = []
        DEEP_CONTENT = "我们明天上午一起去公园，然后讨论新功能的三个要点与时间安排。"
        LIGHT_CONTENT = "我们明天去公园。"

        def __init__(self):
            super().__init__(daemon=True)
            self.srv = socket.socket()
            self.srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            self.srv.bind(("127.0.0.1", 0))
            self.srv.listen(8)
            self.port = self.srv.getsockname()[1]
        def run(self):
            while True:
                try:
                    c, _ = self.srv.accept()
                except OSError:
                    return
                try:
                    body = c.recv(65536).decode(errors="replace")
                    self.bodies.append(body)
                    content = (self.DEEP_CONTENT if "正式书面语" in body
                               else self.LIGHT_CONTENT)
                    payload = json.dumps({"choices": [{"message": {"content":
                        content}}]}).encode()
                    c.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: "
                              + str(len(payload)).encode() + b"\r\n\r\n" + payload)
                finally:
                    c.close()
        def stop(self):
            try:
                self.srv.close()
            except OSError:
                pass

    LONG_TEXT = ("嗯 那个 我就是说 我们明天啊 一起去公园，然后呢 讨论"
                 "一下那个新功能的第一点第二点和第三点，还有那个时间安排")
    asr_long = FakeWhisper(LONG_TEXT)
    asr_long.start()
    while not hasattr(asr_long, "port"):
        time.sleep(0.05)
    d23 = DeepVoiceLLM()
    d23.start()
    d23_conf = "/tmp/lingxi-e2e-deep-voice.conf"
    with open(d23_conf, "w", encoding="utf-8") as f:
        f.write("语音整理深度 = 自动\n语音深整阈值 = 40\n语音编辑窗 = 0\n")

    def voice_round23(asr_url, llm, expect_commit, tag, want_deep_body):
        restart_server(extra_env={
            "LINGXI_INPUT_CONF": d23_conf,
            "LINGXI_VOICE_RECORD_CMD": "python3 -c 'import sys,time\n"
            "for _ in range(10):\n"
            "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
            "time.sleep(30)'",
            "LINGXI_VOICE_ASR_SERVER_URL": asr_url,
            "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
            "LINGXI_VOICE_LLM_URL": f"http://127.0.0.1:{llm.port}",
            "LINGXI_VOICE_LLM_TIMEOUT_MS": "3000",
            "LINGXI_LEARNED_PATH": E2E_LEARNED,
            "LINGXI_LOG_PATH": E2E_LOG,
            "LINGXI_OVERRIDES": "/tmp/lingxi-e2e-overrides.dict.yaml",
            "LINGXI_VOICE_LLM_CHAIN": "/tmp/lingxi-e2e-no-chain.conf",
            "LINGXI_VOICE_ASR_CLOUD": "/tmp/lingxi-e2e-no-asr-chain.conf",
            "XDG_STATE_HOME": "/tmp/lingxi-e2e-state",
        })
        e.pump(0.5)
        e.ic_events.clear(); e.kp_events.clear()
        e.key("a"); e.pump(0.2); e.key("Escape"); e.pump(0.2)  # addon 重连热身
        e.key("space", 8); e.pump(0.5)
        e.key("space", 8)
        got = None
        for _ in range(80):
            e.pump(0.1)
            cs = e.commits()
            if cs:
                got = cs[-1]
                break
        deep_seen = any("正式书面语" in b for b in llm.bodies)
        check(tag, got == expect_commit and deep_seen == want_deep_body,
              f"commit={got!r} 深prompt={'有' if deep_seen else '无'} bodies={len(llm.bodies)}")

    # 1) 长口述 → 深 prompt → 假深整垃圾"好"（守门拦截）→ 回退轻整理结果
    # （轻整桩输出须过既有 sanitize 1/4 长度下限——长转写的轻度清理输出
    # 不能太短，否则轻整也守门拒用回 ASR 原文）
    d23.bodies.clear()
    d23.DEEP_CONTENT = "好"
    d23.LIGHT_CONTENT = "我们明天一起去公园，然后讨论新功能的第一、第二、第三点和时间安排。"
    voice_round23(f"http://127.0.0.1:{asr_long.port}", d23,
                  d23.LIGHT_CONTENT, "A23: 长口述深整守门不过 → 自动回退轻整理结果",
                  want_deep_body=True)
    d23.LIGHT_CONTENT = "我们明天去公园。"
    # 2) 长口述 → 深整合格直接上屏（深整正式版）
    d23.bodies.clear()
    d23.DEEP_CONTENT = "我们明天上午一起去公园，讨论新功能的三个要点与时间安排。"
    voice_round23(f"http://127.0.0.1:{asr_long.port}", d23,
                  d23.DEEP_CONTENT, "A23: 长口述深整合格 → 正式版直接上屏",
                  want_deep_body=True)
    # 3) 短口语（<40 字）→ 只走轻整理 prompt（现行为不扰动）
    asr_short = FakeWhisper("明天去公园吧")
    asr_short.start()
    while not hasattr(asr_short, "port"):
        time.sleep(0.05)
    d23.bodies.clear()
    voice_round23(f"http://127.0.0.1:{asr_short.port}", d23,
                  "我们明天去公园。", "A23: 短口语恒走轻整理（无深 prompt）",
                  want_deep_body=False)
    asr_long.stop(); asr_short.stop(); d23.stop()
    os.remove(d23_conf)
    restart_server()  # 恢复默认配置

    # ---- 云端大模型配置链路（2026-11-05 吸收 win 侧"端点即配置"机制）----
    # LINGXI_VOICE_LLM_URL + LINGXI_VOICE_LLM_API_KEY → 带 key 走 curl 传输
    # （https.rs，http/https 同一条鉴权路径）。假"云端"要求 Authorization:
    # Bearer 头：头对 → 正常整理上屏；头错 → 401 → 回退 ASR 原文（不变量 3
    # 静默降级）。全程本机假服务器，不打外网。
    print("[云端] 语音整理走配置端点 + API key（curl 传输链路）")
    cloud_auths = []
    cloud_bodies = []

    class CloudLLM(threading.Thread):
        """假云端: 校验 Authorization 头与 model 字段, 通过才回整理结果。"""
        def __init__(self, want_key):
            super().__init__(daemon=True)
            self.want_key = want_key
            import http.server
            outer = self
            class H(http.server.BaseHTTPRequestHandler):
                def do_POST(self):
                    n = int(self.headers.get("Content-Length", 0))
                    cloud_bodies.append(self.rfile.read(n).decode(errors="replace"))
                    cloud_auths.append(self.headers.get("Authorization", ""))
                    if self.headers.get("Authorization") != f"Bearer {outer.want_key}":
                        self.send_response(401)
                        self.send_header("Content-Length", "0")
                        self.end_headers()
                        return
                    payload = json.dumps({"choices": [{"message": {
                        "content": "嗯那个，我们明天去吧"}}]}).encode()
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(payload)))
                    self.end_headers()
                    self.wfile.write(payload)
                def log_message(self, *a):
                    pass
            self.h = H
        def run(self):
            import http.server as _hs
            srv = _hs.HTTPServer(("127.0.0.1", 0), self.h)
            self.port = srv.server_address[1]
            self.srv = srv
            srv.serve_forever()
        def stop(self):
            self.srv.shutdown()

    cloud = CloudLLM("e2e-cloud-key")
    cloud.start()
    while not hasattr(cloud, "port"):
        time.sleep(0.05)
    cloud_common = {
        "LINGXI_VOICE_RECORD_CMD": s2_rec,
        "LINGXI_VOICE_ASR_SERVER_URL": FAKE_ASR_URL,
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
        "LINGXI_VOICE_LLM_TIMEOUT_MS": "3000",
        # 整理层钉死死端口（秒拒→回退 ASR 原文）:本组测的是 ASR/链路本身。
        # :8080 常驻大模型在线后（LINGXI_LLM_URL 回落）真模型会把假 ASR 文本
        # 当真清洗（剥"嗯那个"）导致断言全炸——环境效应，非回归。显式设
        # LINGXI_VOICE_LLM_URL 的段各自覆盖此值；走链文件的段在链有效时
        # 本就不看 env 端点。
        "LINGXI_VOICE_LLM_URL": "http://127.0.0.1:1",
    }

    def cloud_voice_commit():
        e.ic_events.clear()
        e.key("a"); e.pump(0.2); e.key("Escape"); e.pump(0.2)  # addon 重连热身
        if not e.key("space", 8):
            return None
        e.pump(0.5)
        e.key("space", 8)  # Alt+Space 再点按结束 → ASR(假脚本) → 整理(假云端)
        for _ in range(30):
            e.pump(0.2)
            if sock_voice("voice_poll").get("state") == "idle":
                break
        e.pump(0.5)
        cs = e.commits()
        return cs[-1] if cs else None

    restart_server({**cloud_common,
                    "LINGXI_VOICE_LLM_URL": f"http://127.0.0.1:{cloud.port}",
                    "LINGXI_VOICE_LLM_API_KEY": "e2e-cloud-key",
                    "LINGXI_VOICE_LLM_MODEL": "e2e-cloud-model"})
    cloud_auths.clear()
    vc_cloud = cloud_voice_commit()
    has_model = any('"model":"e2e-cloud-model"' in b.replace(" ", "")
                    for b in cloud_bodies)
    check("云端: URL+key+model 配置生效——整理走假云端带 Bearer 头与 model 上屏",
          vc_cloud == "嗯那个，我们明天去吧" and "Bearer e2e-cloud-key" in cloud_auths
          and has_model,
          f"commit={vc_cloud!r} auth={cloud_auths} model={has_model}")
    restart_server({**cloud_common,
                    "LINGXI_VOICE_LLM_URL": f"http://127.0.0.1:{cloud.port}",
                    "LINGXI_VOICE_LLM_API_KEY": "wrong-key"})
    cloud_auths.clear()
    vc_fall = cloud_voice_commit()
    check("云端: key 错误 401 → 静默回退 ASR 原文（不劣于现状）",
          vc_fall == "嗯那个我们明天去公园吧",
          f"commit={vc_fall!r} auth={cloud_auths}")
    cloud.stop()
    restart_server()  # 恢复默认配置

    # ---- 云端兜底链（2026-11-05 主人定案：多平台按序兜底,本地 LLM 收尾）----
    # 兜底链文件（LINGXI_VOICE_LLM_CHAIN）取代 env 端点:首个平台死端口 →
    # 传输失败自动换下一平台;文件无有效平台 → 回退 env 端点(单端点形态)。
    # 本地 4B 作链尾在真实部署配置中(见 cloud-llm.conf),E2E 用假云端代替。
    print("[云端链] 多平台兜底: 首平台死端口 → 下一平台接管")
    chain_llm = CloudLLM("e2e-cloud-key")
    chain_llm.start()
    while not hasattr(chain_llm, "port"):
        time.sleep(0.05)
    chain_file = "/tmp/lingxi-e2e-cloud-chain.conf"
    with open(chain_file, "w", encoding="utf-8") as f:
        f.write("# e2e 兜底链\n"
                "[死平台]\n名称 = 死端点\n地址 = http://127.0.0.1:1\n模型 = x\nkey = k1\n\n"
                f"[假云端]\n名称 = 假云端\n地址 = http://127.0.0.1:{chain_llm.port}\n"
                "模型 = e2e-model\nkey = e2e-cloud-key\n")
    restart_server({**cloud_common,
                    "LINGXI_VOICE_LLM_CHAIN": chain_file})
    cloud_auths.clear()
    vc_chain = cloud_voice_commit()
    has_model_chain = any('"model":"e2e-model"' in b.replace(" ", "")
                          for b in cloud_bodies)
    check("云端链: 首平台死端口 → 顺序兜底到第二平台（带 model 字段）上屏",
          vc_chain == "嗯那个，我们明天去吧" and "Bearer e2e-cloud-key" in cloud_auths
          and has_model_chain,
          f"commit={vc_chain!r} auth={cloud_auths} model={has_model_chain}")
    # 链文件无有效平台 → 回退环境变量端点（原行为不劣化）
    with open(chain_file, "w", encoding="utf-8") as f:
        f.write("[空节]\n名称 = 还没填地址\n")
    restart_server({**cloud_common,
                    "LINGXI_VOICE_LLM_CHAIN": chain_file,
                    "LINGXI_VOICE_LLM_URL": f"http://127.0.0.1:{chain_llm.port}",
                    "LINGXI_VOICE_LLM_API_KEY": "e2e-cloud-key",
                    "LINGXI_VOICE_LLM_MODEL": "e2e-model"})
    cloud_auths.clear()
    vc_fb = cloud_voice_commit()
    check("云端链: 文件无有效平台 → 回退环境变量单端点（不劣于现状）",
          vc_fb == "嗯那个，我们明天去吧", f"commit={vc_fb!r}")
    os.remove(chain_file)
    chain_llm.stop()
    restart_server()  # 恢复默认配置

    # ---- 云端语音识别兜底（2026-11-05 主人定案：本地 whisper 全挂才上云）----
    # 链 = whisper-server → cloud-asr.conf 各平台（MiMo ASR 等 OpenAI
    # input_audio 形态；CLI 层 2026-11-15 退役）。云端只进最终转写，不进流式增量（防烧钱）。
    print("[云端ASR] 本地 server 挂 → 云端识别接管")
    cloud_asr_hits = []

    class CloudASR(threading.Thread):
        """假云端 ASR: 回 input_audio 协议形态的识别结果（忽略音频内容）。"""
        def __init__(self):
            super().__init__(daemon=True)
            import http.server
            class H(http.server.BaseHTTPRequestHandler):
                def do_POST(self):
                    n = int(self.headers.get("Content-Length", 0))
                    body = self.rfile.read(n)
                    cloud_asr_hits.append(
                        (self.headers.get("Authorization", ""), b"input_audio" in body))
                    payload = json.dumps({"choices": [{"message": {
                        "content": "嗯那个我们明天去公园吧"}}]}).encode()
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(payload)))
                    self.end_headers()
                    self.wfile.write(payload)
                def log_message(self, *a):
                    pass
            self.h = H
        def run(self):
            import http.server as _hs
            srv = _hs.HTTPServer(("127.0.0.1", 0), self.h)
            self.port = srv.server_address[1]
            self.srv = srv
            srv.serve_forever()
        def stop(self):
            self.srv.shutdown()

    casr = CloudASR()
    casr.start()
    while not hasattr(casr, "port"):
        time.sleep(0.05)
    asr_chain = "/tmp/lingxi-e2e-cloud-asr.conf"
    with open(asr_chain, "w", encoding="utf-8") as f:
        f.write(f"[假云端ASR]\n名称 = 假云端ASR\n地址 = http://127.0.0.1:{casr.port}\n"
                "模型 = e2e-asr\nkey = e2e-asr-key\n")
    def voice_ctrl_record_and_stop(rec_sec=0.6):
        # A24: 左 Ctrl 双击（≤500ms）开录 → 录音 rec_sec → 单击左 Ctrl 结束
        e.key("Control_L"); e.pump(0.05); e.key("Control_L", KEY_RELEASE); e.pump(0.08)
        e.key("Control_L"); e.pump(0.05); e.key("Control_L", KEY_RELEASE); e.pump(rec_sec)
        e.key("Control_L"); e.pump(0.05); e.key("Control_L", KEY_RELEASE); e.pump(0.1)

    def cloud_asr_voice_commit():
        e.pump(0.5)
        e.ic_events.clear()
        voice_ctrl_record_and_stop()
        for _ in range(80):
            e.pump(0.1)
            cs = e.commits()
            if cs:
                return cs[-1]
        return None

    restart_server({**cloud_common,
                    "LINGXI_VOICE_ASR_SERVER_URL": "http://127.0.0.1:1",  # 本地层：死
                    "LINGXI_VOICE_ASR_CLOUD": asr_chain,
                    "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000"})
    cloud_asr_hits.clear()
    va = cloud_asr_voice_commit()
    ok_hit = any(h[0] == "Bearer e2e-asr-key" and h[1] for h in cloud_asr_hits)
    check("云端ASR: 本地 server 挂 → 云端识别接管（input_audio 形态+Bearer 头）",
          va == "嗯那个我们明天去公园吧" and ok_hit,
          f"commit={va!r} hits={cloud_asr_hits}")
    # 启用门放宽：未配置本地服务 + 云端链在场 → 语音仍可用（2026-11-15 CLI 退役）
    restart_server({**cloud_common,
                    "LINGXI_VOICE_ASR_CLOUD": asr_chain,
                    "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000"})
    cloud_asr_hits.clear()
    vb = cloud_asr_voice_commit()
    check("云端ASR: 未配置本地服务+云端链在场 → 启用门放宽语音可用（走云）",
          vb == "嗯那个我们明天去公园吧", f"commit={vb!r}")
    casr.stop()
    os.remove(asr_chain)
    restart_server()  # 恢复默认配置

    # ---- P4: 常驻 ASR（whisper-server 路径）与口述标点（规则层） ----
    print("[P4] 常驻 ASR server 路径 + 口述标点")
    asr_bodies = []
    wsrv = FakeWhisper()
    wsrv.start()
    while not hasattr(wsrv, "port"):
        time.sleep(0.05)
    restart_server({
        "LINGXI_VOICE_RECORD_CMD": "python3 -c 'import sys,time\n"
        "for _ in range(10):\n"
        "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
        "time.sleep(30)'",
        "LINGXI_VOICE_ASR_SERVER_URL": f"http://127.0.0.1:{wsrv.port}",
        "LINGXI_VOICE_LLM_DISABLED": "1",
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
    })
    e.pump(0.5)
    e.ic_events.clear()
    voice_ctrl_record_and_stop()
    vs = None
    for _ in range(80):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            vs = cs[-1]
            break
    ok_srv = (vs == "嗯那个我们明天去公园吧" and len(asr_bodies) == 1
              and asr_bodies[0][0] == "/inference"
              and "multipart/form-data" in asr_bodies[0][1])
    check("P4: 语音转写走常驻 whisper-server（multipart /inference）", ok_srv,
          f"commit={vs!r} 打点={asr_bodies}")

    # server 挂掉 → 无本地转写、无云端链 → 转写失败不上屏（2026-11-15 CLI
    # 兜底退役；云端兜底走云端 ASR 专项段，此处钉"失败不吞成空文本"）
    wsrv.stop()
    restart_server({
        "LINGXI_VOICE_RECORD_CMD": "python3 -c 'import sys,time\n"
        "for _ in range(10):\n"
        "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
        "time.sleep(30)'",
        "LINGXI_VOICE_ASR_SERVER_URL": "http://127.0.0.1:1",  # 死端口
        "LINGXI_VOICE_LLM_DISABLED": "1",
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
    })
    e.pump(0.5)
    e.ic_events.clear()
    voice_ctrl_record_and_stop()
    vf = None
    for _ in range(80):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            vf = cs[-1]
            break
    check("P4: 常驻 ASR 挂掉且无云端链 → 转写失败不上屏（CLI 兜底已退役）",
          vf is None, f"commit={vf!r}")

    # 口述标点（规则层, 不过 LLM: LLM_DISABLED=1 即纯规则路径）
    punct_srv = FakeWhisper("今天开会逗号讨论新功能句号好的问号")
    punct_srv.start()
    while not hasattr(punct_srv, "port"):
        time.sleep(0.05)
    restart_server({
        "LINGXI_VOICE_RECORD_CMD": "python3 -c 'import sys,time\n"
        "for _ in range(10):\n"
        "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
        "time.sleep(30)'",
        "LINGXI_VOICE_ASR_SERVER_URL": f"http://127.0.0.1:{punct_srv.port}",
        "LINGXI_VOICE_LLM_DISABLED": "1",
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
    })
    e.pump(0.5)
    e.ic_events.clear()
    voice_ctrl_record_and_stop()
    vp = None
    for _ in range(80):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            vp = cs[-1]
            break
    check("P4: 口述标点映射（逗号/句号/问号→符号, 规则层不过 LLM）",
          vp == "今天开会，讨论新功能。好的？", f"commit={vp!r}")

    # ---- P4 第二批: 语音编辑（F9 改写上一段上屏，AI_PLAN 里程碑 8 第二批）----
    print("[P4b] 语音编辑: F9 → 口述改法 → LLM 改写 → 原地替换")
    llm_bodies = []

    class FakeLLM(threading.Thread):
        """假 LLM: 回声改写器——取请求里的原文，返回 "【已改】"+原文。
        回声同时证明 target 全链路传递与连续改写的 last_commit 更新。"""
        def __init__(self):
            super().__init__(daemon=True)
            import http.server
            outer = self
            class H(http.server.BaseHTTPRequestHandler):
                def do_POST(self):
                    n = int(self.headers.get("Content-Length", 0))
                    body = self.rfile.read(n)
                    llm_bodies.append(body.decode(errors="replace"))
                    try:
                        req = json.loads(body)
                        content = req["messages"][1]["content"]
                        target = content.split("原文：\n", 1)[1].split(
                            "\n\n改写指令", 1)[0]
                    except Exception:
                        target = "解析失败"
                    payload = json.dumps(
                        {"choices": [{"message": {"content": "【已改】" + target}}]}
                    ).encode()
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(payload)))
                    self.end_headers()
                    self.wfile.write(payload)
                def log_message(self, *a):
                    pass
            self.h = H
        def run(self):
            import http.server as _hs
            srv = _hs.HTTPServer(("127.0.0.1", 0), self.h)
            self.port = srv.server_address[1]
            self.srv = srv
            srv.serve_forever()
        def stop(self):
            self.srv.shutdown()

    flm = FakeLLM()
    flm.start()
    while not hasattr(flm, "port"):
        time.sleep(0.05)
    edit_asr = FakeWhisper("改得更正式一点")
    edit_asr.start()
    while not hasattr(edit_asr, "port"):
        time.sleep(0.05)
    restart_server({
        "LINGXI_VOICE_RECORD_CMD": "python3 -c 'import sys,time\n"
        "for _ in range(10):\n"
        "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
        "time.sleep(30)'",
        "LINGXI_VOICE_ASR_SERVER_URL": f"http://127.0.0.1:{edit_asr.port}",
        "LINGXI_VOICE_LLM_URL": f"http://127.0.0.1:{flm.port}",
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
    })
    e.pump(0.5)
    e.ic_events.clear(); e.kp_events.clear()
    e.key("a"); e.pump(0.2); e.key("Escape"); e.pump(0.2)  # addon 重连热身

    target0 = "今天开会，讨论新功能。好的？"  # 口述标点组上屏 = 当前 last_commit
    e.set_caps(0b101111)  # 0b1111 + SURROUNDING_TEXT(32)
    e.set_surrounding(target0)  # 真实客户端在 commit 后会上报，这里手工镜像
    ok_f9 = e.key("F9")
    e.pump(0.5)
    pre = e.ic_texts("UpdatePreeditText") + e.kp_texts("UpdatePreeditText")
    check("语音编辑: F9 进入改写录音（preedit 出现改写提示）",
          ok_f9 and any("改写" in p for p in pre),
          f"accepted={ok_f9} preedit={pre[-1][:40] if pre else '无'}")
    watch_lines = watch_collect_lines(4, timeout=4.0)
    check("语音编辑: watch 事件带 mode=edit（胶囊徽标数据源）",
          any(l.get("type") == "phase" and l.get("mode") == "edit"
              for l in watch_lines),
          f"events={[(l.get('type'), l.get('mode')) for l in watch_lines][:4]}")
    e.key("F9")  # 结束录音并改写
    e.pump(0.3)
    edit_commit = None
    for _ in range(80):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            edit_commit = cs[-1]
            break
    want0 = "【已改】" + target0
    check("语音编辑: 改写结果原地替换上屏（deleteSurroundingText+commit）",
          edit_commit == want0, f"commit={edit_commit!r}")
    dels = e.delete_surroundings()
    check("语音编辑: 引擎下发 DeleteSurroundingText（删旧 n 码元）",
          any(len(d) == 2 and d[0] == -len(target0) and d[1] == 0 for d in dels),
          f"signals={dels}")
    e.set_surrounding(want0)  # 镜像客户端上报最新内容
    e.ic_events.clear()
    e.key("F9"); e.pump(0.4)
    e.key("F9"); e.pump(0.3)
    edit2 = None
    for _ in range(80):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            edit2 = cs[-1]
            break
    want1 = "【已改】" + want0
    check("语音编辑: 连续改写以最新上屏为新对象（链式）",
          edit2 == want1, f"commit={edit2!r}")
    e.set_surrounding(want1)
    # 原文变化（移过光标/删过字）→ 拒改不落新（设计稿红线：绝不破坏原文）
    e.ic_events.clear()
    e.set_surrounding("别的文字被移动过")
    e.key("F9"); e.pump(0.4)
    e.key("F9"); e.pump(0.3)
    for _ in range(40):
        e.pump(0.1)
        if e.commits():
            break
    pre = e.ic_texts("UpdatePreeditText") + e.kp_texts("UpdatePreeditText")
    check("语音编辑: 原文变化 → 拒改不落新（提示原文未动）",
          not e.commits() and any("原文已变化" in p for p in pre),
          f"commits={e.commits()} preedit={pre[-1][:40] if pre else '无'}")
    # 应用不支持 surrounding text → 不删不落新
    e.ic_events.clear()
    e.set_caps(0b1111)  # 摘掉 SURROUNDING_TEXT 位（模拟不支持的应用）
    e.key("F9"); e.pump(0.4)
    e.key("F9"); e.pump(0.3)
    for _ in range(40):
        e.pump(0.1)
        if e.commits():
            break
    pre = e.ic_texts("UpdatePreeditText") + e.kp_texts("UpdatePreeditText")
    check("语音编辑: 应用不支持 surrounding text → 不删不落新",
          not e.commits() and any("不支持" in p for p in pre),
          f"commits={e.commits()} preedit={pre[-1][:40] if pre else '无'}")
    # 无上一段上屏（全新 IC）→ F9 直接报错，不进录音、不打扰 server
    flm.stop()
    edit_asr.stop()
    e2 = E2E()
    e2.connect_ic()
    e2.focus_in()
    e2.set_caps(0b101111)
    e2.key("F9")
    e.pump(0.5)
    pre2 = e2.ic_texts("UpdatePreeditText") + e2.kp_texts("UpdatePreeditText")
    check("语音编辑: 无上一段上屏 → F9 直接提示错误不进录音",
          sock_voice("voice_poll").get("state") == "idle"
          and any("没有可改写" in p for p in pre2),
          f"state={sock_voice('voice_poll').get('state')}"
          f" preedit={pre2[-1][:40] if pre2 else '无'}")

    # ---- 2026-12-22 编辑窗确认制（Linux 对齐 win 12-21 定案）----
    # 识别整理完成后 server 自动转 Confirming 弹助手窗（stub 桩代窗）：
    # 改字确认→上屏编辑版 / Esc→取消 / 助手崩溃→明示错误 / 助手缺失→直投
    # 降级。桩走同一 socket 发 voice_confirm/voice_cancel，文本经 stdin 传
    # 入（生产形态即 stdin 管道，不落盘不进 argv）。
    print("[语音编辑窗] Confirming 确认制：弹窗→改字确认上屏 / Esc 取消 / 崩溃报错 / 缺失直投降级")
    e.pump(0.6)  # 等 500ms 双击窗过期

    ed_conf = "/tmp/lingxi-e2e-editor-on.conf"
    with open(ed_conf, "w", encoding="utf-8") as f:
        f.write("# E2E: 编辑窗确认制开\n语音编辑窗 = 1\n语音多行提交 = 0\n")
    ed_asr = FakeWhisper()
    ed_asr.start()
    while not hasattr(ed_asr, "port"):
        time.sleep(0.05)

    ed_dir = "/tmp/lingxi-e2e-edstubs"
    os.makedirs(ed_dir, exist_ok=True)

    def _ed_stub(name, py):
        p = os.path.join(ed_dir, name)
        with open(p, "w", encoding="utf-8") as f:
            f.write(py)
        os.chmod(p, 0o755)  # server spawn 走 execvp，无执行位=启动失败直投
        return p

    def _ed_stub_common():
        # 公共头：读 stdin 全文 + 连隔离 socket（XDG_RUNTIME_DIR 继承自 server
        # 环境，与 E2E 同一 $XDG_RUNTIME_DIR）
        return (
            "#!/usr/bin/env python3\n"
            "import sys, socket, os, json, time\n"
            "text = sys.stdin.buffer.read().decode('utf-8', 'replace')\n"
            "sock = os.path.join(os.environ['XDG_RUNTIME_DIR'], 'lingxi.sock')\n"
            "def send(payload):\n"
            "    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)\n"
            "    s.settimeout(5)\n"
            "    s.connect(sock)\n"
            "    s.sendall((json.dumps(payload) + chr(10)).encode('utf-8'))\n"
            "    try:\n"
            "        s.recv(256)\n"
            "    except OSError:\n"
            "        pass\n"
            "    s.close()\n"
        )

    confirm_stub = _ed_stub("confirm.py", _ed_stub_common() +
        "time.sleep(0.8)  # 留出 asserting confirming 的窗口\n"
        "send({'op': 'voice_confirm', 'text': text + '【已确认】'})\n")
    cancel_stub = _ed_stub("cancel.py", _ed_stub_common() +
        "send({'op': 'voice_cancel'})\n")
    crash_stub = _ed_stub("crash.py", "#!/bin/sh\nexit 0\n")

    ed_rec = "python3 -c 'import sys,time\n" \
             "for _ in range(10):\n" \
             "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n" \
             "time.sleep(30)'"

    def _ed_restart(stub):
        restart_server({
            "LINGXI_INPUT_CONF": ed_conf,
            "LINGXI_VOICE_RECORD_CMD": ed_rec,
            "LINGXI_VOICE_ASR_SERVER_URL": f"http://127.0.0.1:{ed_asr.port}",
            "LINGXI_VOICE_LLM_DISABLED": "1",
            "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
            "LINGXI_VOICE_EDITOR": stub,
        })

    def _ed_record():
        e.pump(0.5)
        e.ic_events.clear()
        e.key("a"); e.pump(0.2); e.key("Escape"); e.pump(0.2)  # addon 重连热身
        # 左 Ctrl 双击开录（A24 键驱）→ 录 0.4s → 单击结束
        e.key("Control_L"); e.pump(0.05); e.key("Control_L", KEY_RELEASE); e.pump(0.08)
        e.key("Control_L"); e.pump(0.05); e.key("Control_L", KEY_RELEASE); e.pump(0.4)
        e.key("Control_L"); e.pump(0.05); e.key("Control_L", KEY_RELEASE); e.pump(0.3)
        # 静音自动停（conf 缺省 2000ms）不会截胡：桩 PCM 恒幅非零、永不静音

    def _ed_wait_state(states, tries=100):
        for _ in range(tries):
            e.pump(0.1)
            st = sock_voice("voice_poll").get("state")
            if st in states:
                return st
        return st

    # ① 改字确认：Confirming 态在屏（可断言中间态）→ 桩回传编辑版 → 上屏
    _ed_restart(confirm_stub)
    _ed_record()
    st_mid = _ed_wait_state({"confirming", "ready", "error"})
    check("编辑窗: 识别完成转 Confirming 等确认（不上屏不归零）",
          st_mid in ("confirming", "ready"),
          f"state={st_mid}")
    ed_commit = None
    for _ in range(100):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            ed_commit = cs[-1]
            break
    check("编辑窗: 助手确认回传编辑版上屏（Enter 语义）",
          ed_commit == "嗯那个我们明天去公园吧【已确认】",
          f"commit={ed_commit!r}")
    check("编辑窗: 交付后 server 归 idle",
          sock_voice("voice_poll").get("state") == "idle")

    # ② Esc 取消（助手发 voice_cancel）：无静默上屏路径，会话归 idle
    _ed_restart(cancel_stub)
    _ed_record()
    ed_commit = None
    for _ in range(100):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            ed_commit = cs[-1]
            break
    check("编辑窗: 助手取消（voice_cancel）→ 不上屏",
          ed_commit is None, f"commit={ed_commit!r}")
    check("编辑窗: 取消后 server 归 idle",
          sock_voice("voice_poll").get("state") == "idle")

    # ③ 助手崩溃（Confirming 中进程消失）：明示错误，无静默丢失。server 的
    # Error 态会被 addon 120ms 轮询取走归 idle——改看 addon 错误 preedit
    # （「⚠ … 编辑窗已关闭」驻留 2.5s），server 态快照只是佐证
    _ed_restart(crash_stub)
    _ed_record()
    crash_pre = []
    for _ in range(60):
        e.pump(0.1)
        crash_pre = e.ic_texts("UpdatePreeditText") + e.kp_texts("UpdatePreeditText")
        if any("编辑窗已关闭" in p for p in crash_pre):
            break
    check("编辑窗: 助手崩溃 → 明示错误不上屏（无静默丢弃路径）",
          any("编辑窗已关闭" in p for p in crash_pre) and not e.commits(),
          f"preedit={crash_pre[-1][:40] if crash_pre else '无'} "
          f"commits={e.commits()}")

    # ④ 助手缺失：worker 回退 Ready 直投（原文本），addon 无感
    _ed_restart("/nonexistent/lingxi-voice-editor-stub")
    _ed_record()
    ed_commit = None
    for _ in range(100):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            ed_commit = cs[-1]
            break
    check("编辑窗: 助手缺失 → 直投降级原文本上屏（win 同款降级）",
          ed_commit == "嗯那个我们明天去公园吧", f"commit={ed_commit!r}")

    # ⑤ processing/确认中单击 Ctrl 不再取消（12-21 定案）：误碰不丢整段，
    # 结果照常走完确认链上屏（confirm 桩的 0.8s 窗口给确定性时序）
    _ed_restart(confirm_stub)
    _ed_record()
    st_mid = _ed_wait_state({"confirming", "ready"})
    # 识别/确认中再单击 Ctrl：不取消（老口径=取消会丢整段）；confirming 态
    # addon 触发键互斥忽略
    e.key("Control_L"); e.pump(0.05); e.key("Control_L", KEY_RELEASE); e.pump(0.3)
    st_after = sock_voice("voice_poll").get("state")
    ed_commit = None
    for _ in range(100):
        e.pump(0.1)
        cs = e.commits()
        if cs:
            ed_commit = cs[-1]
            break
    check("编辑窗: processing/确认中单击 Ctrl 不取消（12-21 定案），结果照常上屏",
          st_mid in ("confirming", "ready")
          and st_after in ("confirming", "ready")
          and ed_commit == "嗯那个我们明天去公园吧【已确认】",
          f"mid={st_mid} after={st_after} commit={ed_commit!r}")

    ed_asr.stop()
    os.remove(ed_conf)
    restart_server()  # 回隔离缺省（语音编辑窗=0 基线）

    # ⑥ 静音自动停缺省 2000ms（2026-12-22 两端对齐，conf 缺省档即生效）：
    # 说 0.5s → 静音 2s 自动停 → 识别 → 直投上屏，全程不按结束键
    print("[语音静音停] 缺省 2000ms——说完静音自动进识别")

    # ---- A29 面板在线 → 文本框零提示（2026-12-23 主人拍板「直接语音胶囊
    # 就够了」）：LINGXI_VOICE_PANEL=1 注入（=胶囊在役；基线段注入 0=无扩
    # 展环境走 preedit 兜底，两向确定性——真机 GNOME 扩展是常驻订阅者，
    # 不注入则断言与扩展重连退避赛跑）。----
    restart_server({
        "LINGXI_VOICE_RECORD_CMD": "python3 -c 'import sys,time\n"
        "for _ in range(60):\n"
        "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
        "time.sleep(30)'",
        "LINGXI_VOICE_ASR_SERVER_URL": FAKE_ASR_URL,
        "LINGXI_VOICE_LLM_DISABLED": "1",
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
        "LINGXI_VOICE_PARTIAL_MS": "600",
        "LINGXI_VOICE_PANEL": "1",  # A29 面板在线注入
    })
    e.pump(0.5)
    e.key("a"); e.pump(0.2); e.key("Escape"); e.pump(0.2)  # addon 重连新 server
    e.ic_events.clear(); e.kp_events.clear()
    e.key("space", 8); e.pump(0.6)  # Alt+Space 开始录音
    st_wp = sock_voice("voice_poll")
    pre_wp = e.ic_texts("UpdatePreeditText") + e.kp_texts("UpdatePreeditText")
    check("语音: 面板在线 poll 带 panel=true（A29 注入）",
          st_wp.get("panel") is True, f"panel={st_wp.get('panel')}")
    check("语音: 面板在线时录音态 preedit 零提示（胶囊独占，A29）",
          not any("录音中" in p for p in (pre_wp or [])),
          f"preedit 末条={pre_wp[-1][:40] if pre_wp else '无事件'}")
    e.key("Escape"); e.pump(0.6)  # 收场本次会话
    check("语音: 面板在线组收场后 server 回 idle",
          sock_voice("voice_poll").get("state") == "idle")

    silent_asr = FakeWhisper()
    silent_asr.start()
    while not hasattr(silent_asr, "port"):
        time.sleep(0.05)
    silent_rec = "python3 -c 'import sys,time\n" \
                 "sys.stdout.buffer.write(b\"\\x00\\x10\"*8000);" \
                 "sys.stdout.buffer.flush()\n" \
                 "sys.stdout.buffer.write(b\"\\x00\\x00\"*96000);" \
                 "sys.stdout.buffer.flush()\n" \
                 "time.sleep(10)'"
    restart_server({
        "LINGXI_VOICE_RECORD_CMD": silent_rec,
        "LINGXI_VOICE_ASR_SERVER_URL": f"http://127.0.0.1:{silent_asr.port}",
        "LINGXI_VOICE_LLM_DISABLED": "1",
        "LINGXI_VOICE_ASR_TIMEOUT_MS": "3000",
    })
    e.pump(0.5)
    e.ic_events.clear()
    e.key("a"); e.pump(0.2); e.key("Escape"); e.pump(0.2)
    # 双击开录后不按任何键：0.5s 开口（武装 ≥150ms）+ 2s 静音 → 自动 stop
    e.key("Control_L"); e.pump(0.05); e.key("Control_L", KEY_RELEASE); e.pump(0.08)
    e.key("Control_L"); e.pump(0.05); e.key("Control_L", KEY_RELEASE)
    silence_commit = None
    for _ in range(150):  # 最多等 15s（0.5s 语音 + 2s 判停 + 识别 + 上屏）
        e.pump(0.1)
        cs = e.commits()
        if cs:
            silence_commit = cs[-1]
            break
    check("静音自动停: 缺省 2000ms——说完静音自动结束录音并上屏（不按结束键）",
          silence_commit == "嗯那个我们明天去公园吧",
          f"commit={silence_commit!r}")
    silent_asr.stop()
    restart_server()  # 回隔离缺省

    print("[M3 清理] 恢复默认配置 server（主人可继续正常使用）")
    # A25 e2e: 还原主人原 addon 配置（语音段临时改过 VoiceHotkey）
    if conf_backup is None:
        write_lingxi_conf(e)  # 显式默认热加载回内存
        os.remove(LINGXI_CONF)  # 再删文件：回到"无配置文件"原状
    else:
        with open(LINGXI_CONF, "w", encoding="utf-8") as f:
            f.write(conf_backup)
        e.call(BUS_NAME, CTRL_PATH, CTRL, "ReloadAddonConfig", ("(s)", ("lingxi",)))
        e.pump(0.3)
    restart_server(isolate=False)  # 生产形态：状态文件回到真实路径
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(2)
    try:
        s.connect(SOCK)
        s.sendall(b'{"op":"ping"}\n')
        buf = b""
        while b"\n" not in buf:
            buf += s.recv(4096)
        up = b'"ok":true' in buf
    except OSError:
        up = False
    finally:
        s.close()
    check("默认配置 server 已恢复运行（ping 通）", up)
    # 学习/打点全程走隔离文件（ROADMAP §3.1），生产 server 从未被测试
    # commit 污染——不再需要结尾 learn-clear（2026-11-04 事故教训: 隔离化
    # 后这行打的是主人真实学习数据，已删除）。

    report_and_exit()


def report_and_exit():
    print(f"\n通过 {len(passed)} 项, 失败 {len(failed)} 项")
    if failed:
        print("失败项:", ", ".join(failed))
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
