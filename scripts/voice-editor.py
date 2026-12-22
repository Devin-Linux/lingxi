#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""灵犀语音上屏编辑窗（2026-12-22 Linux 对齐 win 12-21「编辑窗确认制」）。

lingxi-server 在识别整理完成后（普通听写 + input.conf「语音编辑窗」开）拉起
本进程：文本经 **stdin 管道**传入（不落盘、不进 argv——语音文本只过内存），
本窗可改字，Enter=上屏到**当时**前台（先隐窗还焦点，120ms 后发 voice_confirm
——server 转 Ready，addon 轮询取走 commitString 到焦点 IC），Esc=取消
（voice_cancel）。空文本 Enter=取消（win 同款：空注入是假成功）。

页脚目标显示：订阅 server 的 voice_watch 事件流，Confirming 事件的 target
字段（addon 随 poll 捎带的焦点程序名）实时刷「Enter 上屏 → …」。Wayland
拿不到窗口标题，用程序名近似。

退出码：0=confirm/cancel 正常路径；3=server 不可达（confirm 发送失败）。
server 侧助手退出看门狗按「Confirming 中进程消失=异常」明示错误——
confirm/cancel 之后退出不触发（态已变）。

窗口位置：Wayland 客户端不能自定位，由合成器摆（GNOME 默认居中）；
取焦依赖合成器（present_with_time 尽力，受阻时点一下窗再 Enter）。
"""

import json
import os
import socket
import sys
import threading

import gi
# 版本钉序必须在任何 gi.repository import 之前：裸 import Gdk 会被解析成
# 系统里的 Gdk-4.0（gir1.2-gtk-4.0 在场时），Gtk 3.0 再依赖 Gdk-3.0 即冲突
# 退场（首版实机踩坑：助手秒退→看门狗报「编辑窗已关闭」）。
gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import GLib, Gdk, Gtk  # noqa: E402

SOCK = os.path.join(os.environ.get("XDG_RUNTIME_DIR", "/run/user/%d" % os.getuid()),
                    "lingxi.sock")
CONFIRM_DELAY_MS = 120  # 隐窗→还焦点→发 confirm 的中间停顿（win 同款 dance）

BG = "#1c1c1e"
FG = "#e7e5e5"
SUB = "#9e9898"


def server_op(payload, timeout=5.0):
    """短连接发一个 op，读一行应答返回（bytes 或 None）。"""
    try:
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.settimeout(timeout)
        s.connect(SOCK)
        s.sendall((json.dumps(payload) + "\n").encode("utf-8"))
        buf = b""
        while b"\n" not in buf:
            chunk = s.recv(4096)
            if not chunk:
                break
            buf += chunk
        s.close()
        return buf.strip()
    except OSError:
        return None


class VoiceEditor:
    def __init__(self, text):
        self.text = text
        self.done = False  # confirm/cancel 二选一，防双触发
        self.target = ""

        self.win = Gtk.Window(title="灵犀语音编辑")
        self.win.set_default_size(560, 260)
        self.win.set_decorated(False)
        self.win.set_keep_above(True)
        self.win.set_skip_taskbar_hint(True)
        self.win.set_skip_pager_hint(True)
        self.win.connect("delete-event", self.on_cancel)
        self.win.connect("key-press-event", self.on_key)
        self.win.connect("show", self.on_first_show)

        css = Gtk.CssProvider()
        css.load_from_data((
            ".lxed { background-color: %s; color: %s; border-radius: 12px; }"
            ".lxed text { background-color: #252526; color: %s; font-size: 15px; }"
            ".lxed footer { color: %s; font-size: 11px; padding: 6px 10px; }"
            % (BG, FG, FG, SUB)
        ).encode("utf-8"))
        Gtk.StyleContext.add_provider_for_screen(
            Gdk.Screen.get_default(), css,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)

        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        root.get_style_context().add_class("lxed")
        self.win.add(root)

        # 文本区（滚动 + TextView，系统 IME 可改字；lingxi 是系统输入法时
        # 打中文走正常组合——本窗 IC 与语音会话 IC 无关，互不干扰）
        sc = Gtk.ScrolledWindow()
        sc.set_vexpand(True)
        self.buf = Gtk.TextBuffer()
        self.buf.set_text(text)
        tv = Gtk.TextView(buffer=self.buf)
        tv.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        tv.set_left_margin(10)
        tv.set_right_margin(10)
        tv.set_top_margin(6)
        tv.set_bottom_margin(6)
        sc.add(tv)
        root.pack_start(sc, True, True, 0)

        # 页脚：目标窗 + 键位提示
        self.footer = Gtk.Label(label="Enter 上屏 → 当前焦点窗口    Shift+Enter 换行    Esc 取消")
        self.footer.set_halign(Gtk.Align.START)
        self.footer.get_style_context().add_class("footer")
        root.pack_start(self.footer, False, False, 0)

        # voice_watch 订阅（后台线程；Confirming 事件 target → 页脚刷新）
        threading.Thread(target=self._watch, daemon=True).start()

    # ---- UI ----
    def on_first_show(self, *_):
        # 后台进程拉起的窗尽力抢焦（Wayland 受合成器管控；受阻时需点一下）。
        # 文本已在构造时 set_text（光标缺省在起点）。
        self.win.present_with_time(GLib.get_monotonic_time() // 1000 - 1)
        try:
            sys.stderr.write("editor: shown\n")  # 落 voice-editor.log 的面包屑
            sys.stderr.flush()
        except OSError:
            pass

    def on_key(self, _win, ev):
        shift = bool(ev.state & Gdk.ModifierType.SHIFT_MASK)
        if ev.keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter) and not shift:
            self.on_confirm()
            return True  # 吞掉，防默认行为补一个换行
        if ev.keyval == Gdk.KEY_Escape:
            self.on_cancel()
            return True
        return False  # 其余（含 Shift+Enter 换行）自然传播

    def on_confirm(self, *_):
        if self.done:
            return
        start, end = self.buf.get_bounds()
        text = self.buf.get_text(start, end, False)
        text = text.replace("\r\n", "\n").replace("\r", "\n").rstrip("\n")
        if not text.strip():
            self.on_cancel()  # 空文本确认=取消（win 同款：空注入是假成功）
            return
        self.done = True
        self.win.hide()  # 先隐窗还焦点，再发 confirm（120ms 中间停顿）
        payload = text
        GLib.timeout_add(CONFIRM_DELAY_MS, self._send_confirm, payload)

    def on_cancel(self, *_):
        if self.done:
            return False
        self.done = True
        self.win.hide()
        server_op({"op": "voice_cancel"})
        try:
            sys.stderr.write("editor: cancel sent\n")
            sys.stderr.flush()
        except OSError:
            pass
        Gtk.main_quit()
        return False  # delete-event 允许销毁

    def _send_confirm(self, text):
        resp = server_op({"op": "voice_confirm", "text": text})
        if resp is None or b'"ok":true' not in resp:
            # server 已死/拒收：无静默丢弃路径——错误打 stderr（journald 可
            # 查）后退出，server 看门狗也会按「编辑窗已关闭」报错
            sys.stderr.write("lingxi-voice-editor: confirm 发送失败 %r\n" % resp)
            Gtk.main_quit()
            return 3
        GLib.idle_add(Gtk.main_quit)
        return False

    def _watch(self):
        """voice_watch 事件流（一行一个 JSON，30s 心跳）：Confirming 态的
        target 字段实时刷页脚；断流静默（页脚保持当前文案）。"""
        try:
            s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            s.settimeout(35)
            s.connect(SOCK)
            s.sendall(b'{"op":"voice_watch"}\n')
            f = s.makefile("rb")
            for line in f:
                try:
                    ev = json.loads(line.decode("utf-8", "replace"))
                except ValueError:
                    continue
                if (ev.get("type") == "phase" and ev.get("phase") == "confirming"):
                    t = (ev.get("target") or "").strip()
                    if t and t != self.target:
                        self.target = t
                        GLib.idle_add(self._set_footer, t)
        except OSError:
            pass

    def _set_footer(self, t):
        self.footer.set_text(
            "Enter 上屏 → %s    Shift+Enter 换行    Esc 取消" % t)
        return False


def main():
    text = sys.stdin.buffer.read().decode("utf-8", "replace")
    try:
        win = VoiceEditor(text)
    except Exception as e:  # noqa: BLE001 —— UI 起不来时让 server 侧按崩溃报错
        sys.stderr.write("lingxi-voice-editor: init fail %r\n" % e)
        return 3
    win.win.show_all()
    Gtk.main()
    return 0


if __name__ == "__main__":
    sys.exit(main())
