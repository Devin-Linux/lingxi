#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""灵犀输入法设置——界面层（GTK4 + libadwaita，Ubuntu GNOME 原生观感）。

设计口径（2026-12-24 主人定案 + win 配置编辑器八轮定案的对齐）：
- 四页 = 输入（Linux 独有基础页）/ 逐键重排 / 语音 / 模型配置（后三页逐条对位
  win 三页配置编辑器的条目与文案）；
- 改动即存、保存即生效：input.conf 键全部经 server 300ms 热重载；addon 热键写
  conf 后 D-Bus ReloadAddonConfig 即时；两条云端链 server 每次调用现读；
  **不挂「退出时保存」钩子**（win AutoSaveTest 关窗钩子污染事故的教训在案）；
- 逐键重排页：:8080 只读状态行 + 「模型/PID（自动识别）」两只读行（win-main
  551df50 对齐，2026-12-24 主人两令：模型=conf 手填值优先、留空在线时探测
  /v1/models，手填改 local-llm.conf 文件界面无入口、保存路径把 conf 现值原样
  传回不改写该字段；PID=pgrep 本机进程 / ss 端口监听者分辨隧道远端）；启停归
  「模型控制台」，灵犀设置不夺权不跳转；
  本地 whisper 启停/模型选择归 start-whisper-server.sh 与 voice.json——「语音」
  页「语音识别 · 本地模型」组对齐逐键重排页（12-24 主人令「显示状态和本地
  端点，本地端点按逐键重排逻辑设置」+ 单框拍板）：启用开关 + 状态行 + 地址/
  模型（自动识别）/PID（自动识别）/超时（地址=input.conf「语音本地端点」、
  超时=「语音本地超时毫秒」，conf 优先于 env，server 转写臂每轮现读=保存即
  生效；现役模型读进程 -m〔whisper-server 无 /v1/models〕，配置模型手填位=
  voice.json 界面无入口）。两处上组头（12-24 主人令「同行最右侧」）：识别链
  「＋ 增加模型」钮在「语音识别 · 云端模型」标题行右（点弹 ChainAddDialog
  勾选窗，候选=清单里带识别模型未入链的平台，链存引用改名不掉链）；「启用
  本地识别」裸开关在「语音识别 · 本地模型」标题行右（副题语义归状态行动态
  文案）；状态行=ExpanderRow（同日主人令「未运行时默认折叠」：地址/模型/
  PID/超时收子行，运行中默认展开/未运行·未安装默认折叠，状态翻转才置默认
  不压手动开合）。整理链（语音输入整理）仍组内下拉+勾入条（主人令未及，不动）；
  「模型配置」页仅云端清单（2026-12-24 主人拍板瘦身）；
- 颜色交给系统主题（Yaru 深/浅随系统），不写自定义深色卡片——「按此系统 UI 设置」。

用法:
  lingxi-settings.py               # 打开设置窗口
  lingxi-settings.py --dry-run     # 无头自检：打印路径/迁移预演/当前值（key 打码，不写盘）
  lingxi-settings.py --dump        # 构建 UI 并打印部件树（结构自检，不弹窗）
  LINGXI_CONFIG_TAB=1..4           # 直开第 N 页（沿用 win 编辑器钩子名）
"""

from __future__ import annotations

import os
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import gi  # noqa: E402  —— 模块级导入（无需显示；只有 run()/present() 需要显示器）

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gio, GLib, Gdk, Gtk, Pango  # noqa: E402

import lxconf  # noqa: E402

APP_ID = "org.lingxi.Settings"


def _icon_btn(icon: str, tip: str, cb) -> Gtk.Button:
    b = Gtk.Button(icon_name=icon)
    b.add_css_class("flat")
    b.set_tooltip_text(tip)
    b.set_valign(Gtk.Align.CENTER)
    b.connect("clicked", cb)
    return b


class ChainList(Gtk.Box):
    """云端链勾选列表（设置「语音」页①② 共用）：有序列表 + 状态行。列表序
    = 服务链顺序（server 按序兜底）。加平台入口分两种：整理链 = 组内候选池
    下拉 +「＋ 勾入」条；识别链 = 组头「＋ 增加模型」钮弹勾选窗（2026-12-24
    主人令：增加模型按钮放「语音识别 · 云端模型」标题行最右侧）。"""

    def __init__(self, win: "SettingsWindow", role: str):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        self.win = win
        self.role = role  # "llm"（整理）/ "asr"（识别）
        self._syncing = False

        self.listbox = Gtk.ListBox(selection_mode=Gtk.SelectionMode.SINGLE)
        self.listbox.add_css_class("boxed-list")
        self.append(self.listbox)

        if role == "llm":
            bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
            self.pool_model = Gtk.StringList()
            self.pool = Gtk.DropDown(model=self.pool_model)
            self.pool.set_hexpand(True)
            bar.append(self.pool)
            add_btn = Gtk.Button(label="＋ 勾入")
            add_btn.add_css_class("suggested-action")
            add_btn.connect("clicked", self._on_add)
            bar.append(add_btn)
            self.append(bar)

        self.status = Gtk.Label(xalign=0, wrap=True)
        self.status.add_css_class("dim-label")
        self.append(self.status)

    def candidates(self) -> list[dict]:
        """候选池 = 清单里提供本角色模型、未入链的平台（与勾入下拉同源）。"""
        return lxconf.chain_candidates(self.win.store.registry, self.sel, self.role)

    @property
    def sel(self) -> list[dict]:
        """勾选态=平台 dict 引用列表（lxconf.Store 同一份对象；名称只作显示，
        改名不掉链）。"""
        return self.win.store.sel_llm if self.role == "llm" else self.win.store.sel_asr

    def refresh(self):
        self._syncing = True
        for child in list(self.listbox):
            self.listbox.remove(child)
        for p in self.sel:
            name = (p["name"] or "").strip() or "(未命名)"
            row = Adw.ActionRow(title=name)
            if self.role == "llm":
                row.set_subtitle(f"整理 {p['llm_model'] or '?'}"
                                 + (f" · 超时 {p['llm_timeout']}ms" if p["llm_timeout"] else ""))
            else:
                row.set_subtitle(f"识别 {p['asr_model'] or '?'}"
                                 + (f" · 超时 {p['asr_timeout']}ms" if p["asr_timeout"] else ""))
            row.add_suffix(_icon_btn("go-up-symbolic", "上移",
                                     lambda _b, pr=p: self._move(pr, -1)))
            row.add_suffix(_icon_btn("go-down-symbolic", "下移",
                                     lambda _b, pr=p: self._move(pr, +1)))
            row.add_suffix(_icon_btn("user-trash-symbolic", "移出（清单保留）",
                                     lambda _b, pr=p: self._remove(pr)))
            self.listbox.append(row)
        if self.role == "llm":
            self.pool_model.splice(0, self.pool_model.get_n_items(), [])
            for p in self.candidates():
                self.pool_model.append((p["name"] or "").strip())
        self._syncing = False
        self._update_status()

    def _update_status(self):
        names = [(p["name"] or "").strip() or "(未命名)" for p in self.sel]
        if self.role == "llm":
            if not names:
                self.status.set_text("⚠ 未勾选任何整理平台——整理无云端可用（建议至少勾入一个）")
            elif len(names) == 1:
                self.status.set_text(f"首选 = {names[0]}（无兜底；超时各按清单「整理超时」列）")
            else:
                self.status.set_text(f"首选 = {names[0]}；兜底 = " + " → ".join(names[1:])
                                     + "（超时各按清单「整理超时」列）")
        else:
            if not names:
                self.status.set_text("云端识别链为空——转写只靠本地识别（默认开）；本地失败时该段转写失败")
            else:
                self.status.set_text("云端识别链 = " + " → ".join(names)
                                     + "（本地开启且失败或录音>60s 时按序兜底）")

    def _save_and_refresh(self, why: str):
        self.win.save(why)
        self.win.chain_llm.refresh()
        self.win.chain_asr.refresh()

    def _on_add(self, _b):
        if self._syncing:
            return
        item = self.pool.get_selected_item()
        if item is None:
            return
        name = item.get_string()
        p = lxconf.find_platform(self.win.store.registry, name=name)
        if p is None:
            return
        self.sel.append(p)  # 勾入=存引用，改名/调序自动跟随
        zh = "整理" if self.role == "llm" else "识别"
        self._save_and_refresh(f"「{name}」已勾入{zh}链")

    def _remove(self, p: dict):
        name = (p["name"] or "").strip() or "(未命名)"
        self.sel[:] = [x for x in self.sel if x is not p]
        self._save_and_refresh(f"「{name}」已移出链（清单保留）")

    def _move(self, p: dict, delta: int):
        idx = next((i for i, x in enumerate(self.sel) if x is p), -1)
        if idx < 0:
            return
        lxconf.move_sel(self.sel, idx, idx + delta)
        self._save_and_refresh("链顺序已调整")


class PlatformRow(Adw.ExpanderRow):
    """「模型配置」页单个云端平台编辑器（按平台一行，win 三轮定案）。"""

    FIELDS = (
        ("entry_name", "name", "名称"),
        ("entry_url", "url", "地址（完整请求路径，server 不自动拼 /v1/chat/completions）"),
        ("entry_key", "key", "API KEY"),
        ("entry_llm", "llm_model", "整理模型（留空=不参与整理）"),
        ("entry_llm_t", "llm_timeout", "整理超时（毫秒，空白=服务端默认）"),
        ("entry_asr", "asr_model", "识别模型（留空=不参与识别）"),
        ("entry_asr_t", "asr_timeout", "识别超时（毫秒）"),
        ("entry_extra", "extra", "扩展参数 JSON（单行对象，仅整理请求体）"),
    )

    def __init__(self, win: "SettingsWindow", row: dict):
        super().__init__()
        self.win = win
        self.row = row
        self._syncing = True
        for attr, field, title in self.FIELDS:
            cls = Adw.PasswordEntryRow if field == "key" else Adw.EntryRow
            e = cls(title=title)
            e.set_text(row.get(field, ""))
            e.connect("changed", self._on_changed, field)
            setattr(self, attr, e)
            self.add_row(e)
        self._syncing = False
        self.add_suffix(_icon_btn("go-up-symbolic", "上移（清单序）",
                                  lambda _b: self.win.move_platform(self, -1)))
        self.add_suffix(_icon_btn("go-down-symbolic", "下移",
                                  lambda _b: self.win.move_platform(self, +1)))
        test_btn = Gtk.Button(label="连接检测")  # 文字按钮，宽度随文字自适应
        test_btn.add_css_class("flat")
        test_btn.set_valign(Gtk.Align.CENTER)
        test_btn.connect("clicked", lambda _b: self.win.test_platform(self))
        self.add_suffix(test_btn)
        self.add_suffix(_icon_btn("user-trash-symbolic", "删除平台",
                                  lambda _b: self.win.delete_platform(self)))
        self.update_subtitle()

    def update_subtitle(self):
        parts = []
        if self.row.get("llm_model", "").strip():
            parts.append("整理 " + self.row["llm_model"].strip())
        if self.row.get("asr_model", "").strip():
            parts.append("识别 " + self.row["asr_model"].strip())
        self.set_title(self.row.get("name", "").strip() or "(未命名)")
        self.set_subtitle(" · ".join(parts) if parts else "未配置任何角色模型")

    def _on_changed(self, entry, field):
        if self._syncing:
            return
        self.row[field] = entry.get_text().strip()
        self.update_subtitle()
        self.win.debounced_save("清单已更新")


class HotkeyCapture(Adw.Dialog):
    """按键录制小窗：按下组合键 → 回调（Esc = 清除并关闭）。"""

    def __init__(self, callback):
        super().__init__(title="录制触发键")
        self.callback = callback
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12,
                      margin_top=24, margin_bottom=24, margin_start=24, margin_end=24,
                      valign=Gtk.Align.CENTER)
        tip = Gtk.Label(label="按下想要的组合键（如 Ctrl+Alt+V）\nEsc = 清除该键并关闭")
        tip.set_justify(Gtk.Justification.CENTER)
        box.append(tip)
        self.set_child(box)
        self.set_content_width(380)
        self.set_content_height(160)
        ctrl = Gtk.EventControllerKey()
        ctrl.set_propagation_phase(Gtk.PropagationPhase.BUBBLE)
        ctrl.connect("key-pressed", self._on_key)
        box.add_controller(ctrl)

    def _on_key(self, _ctrl, keyval, _code, state):
        g = Gdk
        name = g.keyval_name(keyval) or ""
        if name == "Escape":
            self.callback("")
            self.close()
            return True
        if name in ("Shift_L", "Shift_R", "Control_L", "Control_R",
                    "Alt_L", "Alt_R", "Super_L", "Super_R", "Meta_L", "Meta_R"):
            return True  # 只按了修饰键，等真键
        mods = []
        if state & g.ModifierType.CONTROL_MASK:
            mods.append("Ctrl")
        if state & g.ModifierType.ALT_MASK:
            mods.append("Alt")
        if state & g.ModifierType.SUPER_MASK:
            mods.append("Super")
        if state & g.ModifierType.SHIFT_MASK:
            mods.append("Shift")
        if not name:
            return True
        spec = "+".join(mods + [name.upper() if len(name) == 1 else name])
        self.callback(spec)
        self.close()
        return True


class PresetAddDialog(Adw.Dialog):
    """新增平台对话框（2026-12-24 主人拍板：三平台固定参数模板内置，贴 key
    即用）。选模板=地址/模型/超时/extra 自动就位；「空白平台」=原直加空行
    行为。同名平台已存在=参数吸附回模板固定值、key 留空保留现值、勾选保留。"""

    def __init__(self, win: "SettingsWindow"):
        super().__init__(title="新增平台")
        self.win = win
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12,
                      margin_top=24, margin_bottom=24, margin_start=24, margin_end=24)
        grp = Adw.PreferencesGroup()
        self.tpl = Adw.ComboRow(title="平台模板")
        m = Gtk.StringList()
        for n in (*lxconf.preset_names(), "空白平台"):
            m.append(n)
        self.tpl.set_model(m)
        self.tpl.connect("notify::selected", self._on_tpl)
        grp.add(self.tpl)
        self.key = Adw.PasswordEntryRow(title="API KEY")
        grp.add(self.key)
        self.sw_llm = Adw.SwitchRow(title="勾入整理链")
        grp.add(self.sw_llm)
        self.sw_asr = Adw.SwitchRow(title="勾入识别链")
        grp.add(self.sw_asr)
        box.append(grp)
        hint = Gtk.Label(xalign=0, wrap=True)
        hint.add_css_class("dim-label")
        hint.set_text("已有同名平台 = 参数吸附回模板固定值，key 留空则保留现值、勾选不变。")
        box.append(hint)
        btns = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8,
                       halign=Gtk.Align.END, valign=Gtk.Align.END)
        cancel = Gtk.Button(label="取消")
        cancel.add_css_class("flat")
        cancel.connect("clicked", lambda _b: self.close())
        add = Gtk.Button(label="添加")
        add.add_css_class("suggested-action")
        add.connect("clicked", self._on_add)
        btns.append(cancel)
        btns.append(add)
        box.append(btns)
        self.set_child(box)
        self.set_content_width(560)
        self.set_content_height(340)
        self._on_tpl()

    def _tpl_name(self) -> str:
        item = self.tpl.get_selected_item()
        return item.get_string() if item is not None else "空白平台"

    def _on_tpl(self, *_a):
        name = self._tpl_name()
        tpl = lxconf.PLATFORM_PRESETS.get(name)
        if tpl:
            roles = []
            if tpl.get("llm_model"):
                roles.append("整理 " + tpl["llm_model"])
            if tpl.get("asr_model"):
                roles.append("识别 " + tpl["asr_model"])
            self.tpl.set_subtitle(tpl["url"] + ("　·　" + " / ".join(roles) if roles else ""))
        else:
            self.tpl.set_subtitle("空白平台：参数待手填（原「新增平台」行为）")
        for sw, rk in ((self.sw_llm, "llm_model"), (self.sw_asr, "asr_model")):
            has = bool(tpl and tpl.get(rk))
            sw.set_sensitive(has)
            sw.set_active(has)

    def _on_add(self, _b):
        _created, msg = lxconf.preset_apply(
            self.win.store, self._tpl_name(), self.key.get_text(),
            self.sw_llm.get_active(), self.sw_asr.get_active())
        self.win.save(msg)
        self.win.rebuild_platforms()
        self.win.chain_llm.refresh()
        self.win.chain_asr.refresh()
        self.close()


class ChainAddDialog(Adw.Dialog):
    """「＋ 增加模型」勾选弹窗（语音页云端组头钮）：列「模型配置」清单里带
    识别模型、未入链的平台复选勾入（存引用，改名不掉链）；暂无候选 = 提示
    先去「模型配置」页新增平台并填「识别模型」。链序 = 勾选序追加到链尾，
    入链后用行上↑↓微调（2026-12-24 主人拍板「勾选平台弹窗」）。"""

    def __init__(self, win: "SettingsWindow", chain: ChainList):
        super().__init__(title="增加模型")
        self.win = win
        self.chain = chain
        zh = "整理" if chain.role == "llm" else "识别"
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12,
                      margin_top=24, margin_bottom=24, margin_start=24, margin_end=24)
        cands = chain.candidates()
        tip = Gtk.Label(xalign=0, wrap=True)
        tip.add_css_class("dim-label")
        self.checks: list[tuple[Gtk.CheckButton, dict]] = []
        if cands:
            tip.set_text(f"勾选要加入{zh}链的平台（可多选，按勾选序追加到链尾）：")
            box.append(tip)
            lb = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE)
            lb.add_css_class("boxed-list")
            for p in cands:
                name = (p["name"] or "").strip() or "(未命名)"
                if chain.role == "llm":
                    sub = (f"整理 {p['llm_model'] or '?'}"
                           + (f" · 超时 {p['llm_timeout']}ms" if p["llm_timeout"] else ""))
                else:
                    sub = (f"识别 {p['asr_model'] or '?'}"
                           + (f" · 超时 {p['asr_timeout']}ms" if p["asr_timeout"] else ""))
                row = Adw.ActionRow(title=name, subtitle=sub)
                cb = Gtk.CheckButton()
                cb.connect("toggled", self._on_toggled)
                row.add_suffix(cb)
                row.connect("activated",
                            lambda _r, c=cb: c.set_active(not c.get_active()))
                lb.append(row)
                self.checks.append((cb, p))
            box.append(lb)
        else:
            tip.set_text(f"「模型配置」页暂无其他可勾入{zh}链的平台——先去该页"
                         f"新增平台并填{zh}模型，再来勾入。")
            box.append(tip)
        btns = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8,
                       halign=Gtk.Align.END, valign=Gtk.Align.END)
        cancel = Gtk.Button(label="取消")
        cancel.add_css_class("flat")
        cancel.connect("clicked", lambda _b: self.close())
        self.add_btn = Gtk.Button(label="增加")
        self.add_btn.add_css_class("suggested-action")
        self.add_btn.set_sensitive(False)  # 勾选联动（_on_toggled），未勾不可点
        self.add_btn.connect("clicked", self._on_add)
        btns.append(cancel)
        btns.append(self.add_btn)
        box.append(btns)
        self.set_child(box)
        self.set_content_width(480)
        self.set_content_height(200 + 60 * len(cands))

    def _on_toggled(self, _cb):
        self.add_btn.set_sensitive(any(c.get_active() for c, _ in self.checks))

    def _on_add(self, _b):
        joined = [p for c, p in self.checks if c.get_active()]
        self.close()
        if not joined:
            return
        self.chain.sel.extend(joined)  # 勾入=存引用，改名/调序自动跟随
        names = "、".join((p["name"] or "").strip() or "(未命名)" for p in joined)
        zh = "整理" if self.chain.role == "llm" else "识别"
        self.chain._save_and_refresh(f"「{names}」已勾入{zh}链")


class SettingsWindow(Adw.ApplicationWindow):
    def __init__(self, app, store=None):
        super().__init__(application=app, title="灵犀输入法设置")
        self.paths = lxconf.Paths.from_env()
        self.store = store or lxconf.load_all(self.paths, migrate_write=True)
        self._sync = False
        self._save_src = 0
        self._key_src = 0
        self._llm_src = 0

        self.toast_overlay = Adw.ToastOverlay()
        self.toast_overlay.set_child(self._build_content())
        self.set_content(self.toast_overlay)
        self.set_default_size(920, 780)
        self.set_size_request(720, 540)

        self.sync_all()
        tab = 0
        try:
            tab = int(os.environ.get("LINGXI_CONFIG_TAB", "0"))
        except ValueError:
            pass
        if 1 <= tab <= 4:
            self.viewstack.set_visible_child(self.pages[tab - 1])
        self._status_timer = GLib.timeout_add_seconds(5, self._on_timer)
        self.refresh_status()

    # ---------- UI 构建 ----------
    def _build_content(self) -> Gtk.Widget:
        v = Adw.ToolbarView()
        header = Adw.HeaderBar()
        self.viewstack = Adw.ViewStack()
        switcher = Adw.ViewSwitcher(stack=self.viewstack, policy=Adw.ViewSwitcherPolicy.WIDE)
        header.set_title_widget(switcher)
        v.add_top_bar(header)
        self.pages = [
            self._page_input(), self._page_rerank(), self._page_voice(), self._page_models(),
        ]
        # 页签图标：add_titled 无图标时 libadwaita 页签渲染出占位框（主人实机
        # 「图标怪异」）→ 改四页贴题图标（GNOME 设置同风格）。
        titles = (("输入", "input", "input-keyboard"),
                  ("逐键重排", "rerank", "view-sort-ascending-symbolic"),
                  ("语音", "voice", "audio-input-microphone-symbolic"),
                  ("模型配置", "models", "applications-system"))
        for widget, (title, name, icon) in zip(self.pages, titles):
            scroll = Gtk.ScrolledWindow(vexpand=True)
            scroll.set_child(widget)
            scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
            self.viewstack.add_titled_with_icon(scroll, name, title, icon)
        v.set_content(self.viewstack)
        return v

    @staticmethod
    def _page(*groups) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12,
                      margin_top=12, margin_bottom=24, margin_start=12, margin_end=12)
        for g in groups:
            box.append(g)
        clamp = Adw.Clamp(maximum_size=780, tightening_threshold=680)
        clamp.set_child(box)
        return clamp

    # ---- 页1 输入 ----
    def _page_input(self) -> Gtk.Widget:
        g1 = Adw.PreferencesGroup(title="双拼方案与模糊音")
        self.scheme = Adw.ComboRow(title="双拼方案")
        sm = Gtk.StringList()
        for s in lxconf.SCHEME_VALUES:
            sm.append(s)
        self.scheme.set_model(sm)
        self.scheme.connect("notify::selected", self._on_scheme)
        g1.add(self.scheme)
        self.fuzzy_exp = Adw.ExpanderRow(title="模糊音")
        self.fuzzy_checks: dict[str, Gtk.CheckButton] = {}
        for grp in lxconf.FUZZY_GROUPS:
            cb = Gtk.CheckButton()
            cb.connect("toggled", self._on_fuzzy)
            row = Adw.ActionRow(title=grp)
            row.add_suffix(cb)
            self.fuzzy_checks[grp] = cb
            self.fuzzy_exp.add_row(row)
        btn_all = Gtk.Button(label="全开")
        btn_all.add_css_class("flat")
        btn_all.connect("clicked", self._on_fuzzy_all, True)
        btn_none = Gtk.Button(label="全关")
        btn_none.add_css_class("flat")
        btn_none.connect("clicked", self._on_fuzzy_all, False)
        self.fuzzy_exp.add_suffix(btn_all)
        self.fuzzy_exp.add_suffix(btn_none)
        g1.add(self.fuzzy_exp)

        g2 = Adw.PreferencesGroup(title="语音热键", description="改动即时生效（fcitx5 热重载）")
        self.voice_dbl = Adw.SwitchRow(
            title="双击左 Ctrl 开始录音",
            subtitle="窗内两次干净点按开录（A24；录音中单击左 Ctrl 结束）")
        self.voice_dbl.connect("notify::active", self._on_addon_switch, "VoiceCtrlDouble")
        g2.add(self.voice_dbl)
        hk_row = Adw.ActionRow(title="自定义触发键",
                               subtitle="缺省空 = 不启用；与双击左 Ctrl 可并存")
        self._hk_btn = Gtk.Button(label="录制…")
        self._hk_btn.add_css_class("flat")
        self._hk_btn.connect("clicked", self._on_hotkey_capture)
        self._hk_clear = Gtk.Button(label="清除")
        self._hk_clear.add_css_class("flat")
        self._hk_clear.connect("clicked", self._on_hotkey_clear)
        hk_row.add_suffix(self._hk_btn)
        hk_row.add_suffix(self._hk_clear)
        self._hk_row = hk_row
        g2.add(hk_row)
        self.voice_f9 = Adw.SwitchRow(
            title="F9 语音改写上一段",
            subtitle="按 F9 说出改法 → 整理链改写 → 原地替换（应用需支持 surrounding text）")
        self.voice_f9.connect("notify::active", self._on_addon_switch, "VoiceEditF9")
        g2.add(self.voice_f9)
        self.voice_dbl_ms = Adw.SpinRow.new_with_range(0, 3000, 50)
        self.voice_dbl_ms.set_title("双击窗宽（毫秒）")
        self.voice_dbl_ms.set_subtitle("0 = 禁开录（录音中单击停不受影响）；缺省 500")
        self.voice_dbl_ms.connect("changed", self._on_dbl_ms)
        g2.add(self.voice_dbl_ms)
        return self._page(g1, g2)

    # ---- 页2 逐键重排 ----
    def _page_rerank(self) -> Gtk.Widget:
        g1 = Adw.PreferencesGroup(
            title="状态",
            description="逐键级仅支持本地模型，云端模型有延迟不达标。")
        self.rerank_row = Adw.ActionRow(title="本地模型 :8080", subtitle="探测中…")
        g1.add(self.rerank_row)

        # 本地端点（win-main 69265f3 对齐）：地址/超时可编辑；模型/PID=只读自动
        # 识别展示（随 5s 探测刷新，不能手动改）；组顶说明撤除——模型留空语义由
        # local-llm.conf 头注释交代（lxconf.LOCAL_LLM_HEADER），组底只留超时一句。
        g2 = Adw.PreferencesGroup(title="本地端点")
        self.local_url = Adw.EntryRow(title="地址（含端口）")
        self.local_url.connect("changed", self._on_local_llm)
        g2.add(self.local_url)
        self.local_model = Adw.ActionRow(title="模型（自动识别）")
        self.local_model_val = Gtk.Label(label="探测中…", xalign=0,
                                         ellipsize=Pango.EllipsizeMode.END)
        self.local_model_val.add_css_class("dim-label")
        self.local_model.add_suffix(self.local_model_val)
        g2.add(self.local_model)
        self.local_pid = Adw.ActionRow(title="PID（自动识别）")
        self.local_pid_val = Gtk.Label(label="探测中…", xalign=0,
                                       ellipsize=Pango.EllipsizeMode.END)
        self.local_pid_val.add_css_class("dim-label")
        self.local_pid.add_suffix(self.local_pid_val)
        g2.add(self.local_pid)
        self.local_timeout = Adw.SpinRow.new_with_range(0, 60000, 100)
        self.local_timeout.set_title("超时（毫秒）")
        self.local_timeout.connect("changed", self._on_local_llm)
        g2.add(self.local_timeout)
        note = Gtk.Label(xalign=0, wrap=True)
        note.add_css_class("dim-label")
        note.set_text("超时 0 = 留空（服务端默认 250ms）。")
        g2.add(note)  # 非行部件落组底（Adw 组的行箱之下，ChainList 同款用法）

        return self._page(g1, g2)

    # ---- 页3 语音 ----
    def _page_voice(self) -> Gtk.Widget:
        # 云端/本地两个来源各占一框（2026-12-24 主人拍板「分两框便于区分」，
        # 替代 A34 的 ExpanderRow 子层级定案——两框各带组头，天然分明）。
        g_cloud = Adw.PreferencesGroup(title="语音识别 · 云端模型")
        self.chain_asr = ChainList(self, "asr")
        g_cloud.add(self.chain_asr)
        # 「＋ 增加模型」上组头（2026-12-24 主人令：放「语音识别 · 云端模型」
        # 同行最右侧，模型配置页「＋ 新增平台」同款组头钮）——点击弹勾选窗
        # （ChainAddDialog），候选 = 清单里带识别模型、未入链的平台。
        asr_add = Gtk.Button(label="＋ 增加模型")
        asr_add.add_css_class("flat")
        asr_add.set_valign(Gtk.Align.CENTER)
        asr_add.set_tooltip_text("从「模型配置」清单勾选识别平台加入云端识别链")
        asr_add.connect("clicked",
                        lambda _b: ChainAddDialog(self, self.chain_asr).present(self))
        g_cloud.set_header_suffix(asr_add)

        # 本地模型组（12-24 主人令「参考逐键重排设置，显示状态和本地端点，
        # 本地端点按逐键重排逻辑设置」+ 单框拍板）：状态行（ExpanderRow，未
        # 运行默认折叠）+ 地址/模型（自动识别）/PID（自动识别）/超时四子行，
        # 与逐键重排页「本地端点」组同构。
        # 启停归 start-whisper-server.sh（桌面「灵犀语音LLM」），设置界面不夺
        # 权；现役模型读进程 -m（whisper-server 无 /v1/models），配置模型手填
        # 位 = voice.json（界面无入口，对位逐键重排「手填模型改 conf 文件」红线）。
        g_local = Adw.PreferencesGroup(title="语音识别 · 本地模型")
        # 启用开关上组头（2026-12-24 主人令：放「语音识别 · 本地模型」同行
        # 最右侧）：裸 Gtk.Switch 替代 SwitchRow，同名属性接线与 sync_all 零
        # 改动；原副题「关 = 转写直走云端识别链」由状态行副行动态文案覆盖。
        self.local_asr_switch = Gtk.Switch()
        self.local_asr_switch.set_valign(Gtk.Align.CENTER)
        self.local_asr_switch.set_tooltip_text(
            "启用本地识别（关 = 转写直走云端识别链，不用停本地服务）")
        self.local_asr_switch.connect("notify::active", self._on_input_switch, "语音本地识别")
        g_local.set_header_suffix(self.local_asr_switch)
        # 状态行 = ExpanderRow（12-24 主人令「本地模型未运行时默认折叠」）：
        # 标题行=本地模型 :PORT + 副行状态文案，折叠只露这一行+组头开关；地址/
        # 模型/PID/超时四行收进子行（超时说明改挂 SpinRow 副题，组底注撤）。
        # 默认开合=运行中展开、未运行/未安装折叠，状态翻转才置默认（5s 探测
        # 不压用户手动开合，见 _status_apply）。与 A34 已撤的「云端/本地
        # ExpanderRow 子层级」不同层级——云端/本地仍是两独立组框。
        self.asr_status = Adw.ExpanderRow(title="本地模型 :9081", subtitle="探测中…")
        g_local.add(self.asr_status)
        self.asr_endpoint = Adw.EntryRow(title="地址（含端口）")
        self.asr_endpoint.connect("changed", self._on_local_asr)
        self.asr_status.add_row(self.asr_endpoint)
        self.asr_model = Adw.ActionRow(title="模型（自动识别）")
        self.asr_model_val = Gtk.Label(label="探测中…", xalign=0,
                                       ellipsize=Pango.EllipsizeMode.END)
        self.asr_model_val.add_css_class("dim-label")
        self.asr_model.add_suffix(self.asr_model_val)
        self.asr_status.add_row(self.asr_model)
        self.asr_pid = Adw.ActionRow(title="PID（自动识别）")
        self.asr_pid_val = Gtk.Label(label="探测中…", xalign=0,
                                     ellipsize=Pango.EllipsizeMode.END)
        self.asr_pid_val.add_css_class("dim-label")
        self.asr_pid.add_suffix(self.asr_pid_val)
        self.asr_status.add_row(self.asr_pid)
        self.asr_timeout = Adw.SpinRow.new_with_range(0, 120000, 500)
        self.asr_timeout.set_title("超时（毫秒）")
        self.asr_timeout.set_subtitle("0 = 服务端默认（25000 毫秒）")
        self.asr_timeout.connect("changed", self._on_local_asr)
        self.asr_status.add_row(self.asr_timeout)

        g3 = Adw.PreferencesGroup(title="语音输入整理")
        self.chain_llm = ChainList(self, "llm")
        g3.add(self.chain_llm)

        g4 = Adw.PreferencesGroup(title="上屏方式")
        rb1 = Gtk.CheckButton()
        rb2 = Gtk.CheckButton()
        rb2.set_group(rb1)
        row1 = Adw.ActionRow(title="直接上屏",
                             subtitle="识别整理完成后立即注入当前输入位置（缺省；Linux 直投切窗即取消=防错窗守卫）")
        row1.add_suffix(rb1)
        rb1.connect("toggled", self._on_commit_mode, False)
        row2 = Adw.ActionRow(title="弹出编辑窗，确认后上屏",
                             subtitle="识别整理完成后先弹可编辑窗：可改字，Enter 上屏到目标窗 / Esc 取消")
        row2.add_suffix(rb2)
        rb2.connect("toggled", self._on_commit_mode, True)
        self.rb_direct, self.rb_editor = rb1, rb2
        g4.add(row1)
        g4.add(row2)

        g5 = Adw.PreferencesGroup(title="录音与输出")
        self.silence = Adw.SpinRow.new_with_range(0, 30000, 100)
        self.silence.set_title("静音自动停（毫秒）")
        self.silence.set_subtitle("说话后连续静音达此时长自动结束录音进入识别（0=关，缺省 2000）")
        self.silence.connect("changed", self._on_input_spin, "语音静音停毫秒", int)
        g5.add(self.silence)
        self.depth = Adw.ComboRow(
            title="语音整理深度",
            subtitle="自动=短口语轻整理、长口述深整理（深整失败自动回退轻整理→再败回原文）")
        dm = Gtk.StringList()
        for s in ("自动", "轻", "深"):
            dm.append(s)
        self.depth.set_model(dm)
        self.depth.connect("notify::selected", self._on_depth)
        g5.add(self.depth)
        self.deep_chars = Adw.SpinRow.new_with_range(10, 500, 5)
        self.deep_chars.set_title("深整触发字数")
        self.deep_chars.set_subtitle("自动档转写 ≥ 此字数走深整理（缺省 40）")
        self.deep_chars.connect("changed", self._on_input_spin, "语音深整阈值", int)
        g5.add(self.deep_chars)
        self.multiline = Adw.SwitchRow(
            title="语音多行提交",
            subtitle="上屏保留整理输出的分行（逐段提交）；关 = 压平单行。缺省开")
        self.multiline.connect("notify::active", self._on_input_switch, "语音多行提交")
        g5.add(self.multiline)
        return self._page(g_cloud, g_local, g3, g4, g5)

    # ---- 页4 模型配置 ----
    def _page_models(self) -> Gtk.Widget:
        self.cloud_group = Adw.PreferencesGroup(title="模型配置")
        add_btn = Gtk.Button(label="＋ 新增平台")
        add_btn.add_css_class("flat")
        add_btn.connect("clicked", self._on_add_platform)
        self.cloud_group.set_header_suffix(add_btn)
        self._platform_rows = []
        return self._page(self.cloud_group)

    # ---------- 数据 → UI ----------
    def sync_all(self):
        """磁盘 → UI（初始装载与保存后回填）。_sync 挡住信号回环。"""
        self._sync = True
        ic = lxconf.read_input_conf(self.paths)
        self.scheme.set_selected(lxconf.SCHEME_VALUES.index(ic["scheme"])
                                 if ic["scheme"] in lxconf.SCHEME_VALUES else 0)
        fz_all, fz_set = lxconf.fuzzy_parse(ic["fuzzy"])
        for g, cb in self.fuzzy_checks.items():
            cb.set_active(fz_all or g in fz_set)
        self._update_fuzzy_subtitle(fz_all, fz_set)
        self.silence.set_value(ic["voice_silence_stop_ms"])
        self.depth.set_selected(("自动", "轻", "深").index(ic["voice_organize_depth"]))
        self.deep_chars.set_value(ic["voice_deep_min_chars"])
        self.multiline.set_active(ic["voice_multiline"])
        self.rb_direct.set_active(not ic["voice_editor"])
        self.rb_editor.set_active(ic["voice_editor"])
        self.voice_dbl_ms.set_value(ic["voice_double_tap_ms"])
        ac = lxconf.read_addon_conf(self.paths)
        self.voice_dbl.set_active(bool(ac["VoiceCtrlDouble"]))
        self.voice_f9.set_active(bool(ac["VoiceEditF9"]))
        self._update_hotkey_row(ac["VoiceHotkey"])
        llm = lxconf.read_local_llm(self.paths)
        self.local_url.set_text(llm["url"])
        # 模型/PID 两行=只读自动识别展示位，由 _status_apply（5s 探测）定稿，
        # 此处不碰（win Sync-RerankEndpointUi 同款）
        try:
            t = int(llm["timeout"])
        except ValueError:
            t = 0
        self.local_timeout.set_value(min(60000, max(0, t)))
        self.local_asr_switch.set_active(ic["voice_local_asr"])
        # 地址行 = 现役基址（conf > env > 缺省 :9081，与探测同源一值——conf
        # 未设时显示生效值而非空串）；超时 0 = 服务端默认档。模型/PID/状态行
        # =只读自动识别展示位，由 _status_apply（5s 探测）定稿，此处不碰。
        self.asr_endpoint.set_text(lxconf.asr_base_url(self.paths))
        self.asr_timeout.set_value(ic["voice_local_asr_timeout_ms"])
        self.chain_llm.refresh()
        self.chain_asr.refresh()
        self.rebuild_platforms()
        self._sync = False

    def _update_fuzzy_subtitle(self, all_on, groups):
        if all_on:
            self.fuzzy_exp.set_subtitle("全部组开启")
        elif groups:
            self.fuzzy_exp.set_subtitle("已开：" + "、".join(sorted(groups)))
        else:
            self.fuzzy_exp.set_subtitle("按对方言口音混淆；缺省全关")

    def _update_hotkey_row(self, spec: str):
        spec = (spec or "").strip()
        self._hk_row.set_subtitle(spec if spec else "缺省空 = 不启用；与双击左 Ctrl 可并存")

    def rebuild_platforms(self):
        # 行引用自持清理（2026-12-24 主人实机「新增平台把现有平台全部复制一
        # 遍」根因：Adw 组的 Python 迭代只达内部 GtkBox 而非行，remove(内部
        # 容器)=no-op，旧行从未移除、每次 rebuild 全量追加——新增平台/调序/
        # 删除三处共用本方法均染）。
        for row in self._platform_rows:
            self.cloud_group.remove(row)
        self._platform_rows = [PlatformRow(self, r) for r in self.store.registry]
        for row in self._platform_rows:
            self.cloud_group.add(row)

    # ---------- 保存 ----------
    def save(self, why: str) -> bool:
        ok, warns = lxconf.save_all(self.paths, self.store, why)
        if ok:
            msg = "已保存（保存即生效）：" + why
            if warns:
                msg += "　⚠ " + "；".join(warns)
            self.toast(msg, error=bool(warns))
        else:
            self.toast(warns[0] if warns else "保存失败", error=True)
        return ok

    def debounced_save(self, why: str):
        """EntryRow 逐键触发 → 500ms 去抖落盘（win「改动即存」的 GTK 等价物）。"""
        if self._save_src:
            GLib.source_remove(self._save_src)
        self._save_src = GLib.timeout_add(500, self._do_debounced, why)

    def _do_debounced(self, why):
        self._save_src = 0
        if self._sync:
            return False
        bad = lxconf.extra_error(self.store.registry)
        if bad:
            self.toast(bad + "（暂未保存，改好自动落盘）", error=True)
            return False
        self.save(why)
        self.chain_llm.refresh()
        self.chain_asr.refresh()
        return False

    def toast(self, msg: str, error: bool = False):
        t = Adw.Toast.new(msg)
        t.set_timeout(5)
        self.toast_overlay.add_toast(t)

    # ---------- input.conf 行回调 ----------
    def _on_scheme(self, row, _pspec):
        if self._sync:
            return
        val = lxconf.SCHEME_VALUES[row.get_selected()]
        lxconf.set_input_key(self.paths, "方案", val)
        self.toast("双拼方案 = " + val + "（热重载已生效）")

    def _on_fuzzy(self, _cb):
        if self._sync:
            return
        on = {g for g, cb in self.fuzzy_checks.items() if cb.get_active()}
        all_on = len(on) == len(lxconf.FUZZY_GROUPS)
        self._update_fuzzy_subtitle(all_on, on)
        lxconf.set_input_key(self.paths, "模糊音", lxconf.fuzzy_spec(on, all_on))

    def _on_fuzzy_all(self, _b, on: bool):
        if self._sync:
            return
        for cb in self.fuzzy_checks.values():
            cb.set_active(on)

    def _on_input_switch(self, sw, _pspec, key):
        if self._sync:
            return
        lxconf.set_input_key(self.paths, key, "1" if sw.get_active() else "0")

    def _on_input_spin(self, row, _pspec=None, key="", typ=float):
        if self._sync:
            return
        v = row.get_value()
        out = str(int(v)) if typ is int or float(v).is_integer() else str(v)
        lxconf.set_input_key(self.paths, key, out)

    def _on_depth(self, row, _pspec):
        if self._sync:
            return
        lxconf.set_input_key(self.paths, "语音整理深度", ("自动", "轻", "深")[row.get_selected()])

    def _on_commit_mode(self, rb, editor: bool):
        if self._sync or not rb.get_active():
            return
        lxconf.set_input_key(self.paths, "语音编辑窗", "1" if editor else "0")
        self.toast("上屏方式已改为「" + ("弹出编辑窗" if editor else "直接上屏")
                   + "」——下次语音起生效，无需重启输入法")

    def _on_dbl_ms(self, row, _pspec=None):
        if self._sync:
            return
        # addon 只在启动读一次 → 写完推 ReloadAddonConfig 才热生效
        lxconf.set_input_key(self.paths, "语音双击毫秒", str(int(row.get_value())),
                             reload_addon_after=True)

    # ---------- addon conf 回调 ----------
    def _on_addon_switch(self, sw, _pspec, key):
        if self._sync:
            return
        lxconf.write_addon_keys(self.paths, {key: "True" if sw.get_active() else "False"})
        ok = lxconf.reload_addon_config()
        self.toast("已保存并热生效" if ok else "已写入 conf（fcitx5 重启后生效；热重载未连上）")

    def _on_hotkey_capture(self, _b):
        def done(spec):
            lxconf.write_addon_keys(self.paths, {"VoiceHotkey": spec})
            lxconf.reload_addon_config()
            self._update_hotkey_row(spec)
            self.toast(("自定义触发键 = " + spec + "（热生效）") if spec else "已清除自定义触发键")
        HotkeyCapture(done).present(self)

    def _on_hotkey_clear(self, _b):
        lxconf.write_addon_keys(self.paths, {"VoiceHotkey": ""})
        lxconf.reload_addon_config()
        self._update_hotkey_row("")
        self.toast("已清除自定义触发键")

    # ---------- 逐键重排 local-llm.conf ----------
    def _on_local_llm(self, _e=None):
        if self._sync:
            return
        if self._llm_src:
            GLib.source_remove(self._llm_src)
        self._llm_src = GLib.timeout_add(600, self._write_local_llm)

    def _write_local_llm(self):
        self._llm_src = 0
        if self._sync:
            return False
        t = self.local_timeout.get_value()
        # 模型字段只读（自动识别展示位）：保存路径把 conf 现值原样传回 = 任何
        # 界面保存都不改写 conf 模型字段；手填模型直接改 local-llm.conf 文件
        # （红线，win Save-RerankEndpoint 同款）。
        conf_model = lxconf.read_local_llm(self.paths)["model"]
        lxconf.write_local_llm(self.paths,
                               self.local_url.get_text(),
                               conf_model,
                               str(int(t)) if t > 0 else "")
        self.toast("本地重排端点已保存（server 现读，保存即生效）")
        return False

    def _on_local_asr(self, _e=None):
        """地址/超时逐键去抖落 input.conf（conf 优先于 env；server 转写臂每轮
        现读=保存即生效，不须重启，逐键重排端点同款语义）。"""
        if self._sync:
            return
        if self._key_src:
            GLib.source_remove(self._key_src)
        self._key_src = GLib.timeout_add(500, self._write_local_asr)

    def _write_local_asr(self):
        self._key_src = 0
        if self._sync:
            return False
        lxconf.set_input_key(self.paths, "语音本地端点", self.asr_endpoint.get_text().strip())
        # 超时只在显式改过（与 conf 现值不同）时落键——免得只改地址也冒出一行
        # 超时键；0 = 显式「服务端默认」档（重排页超时同款写法）
        cur = lxconf.read_input_conf(self.paths)["voice_local_asr_timeout_ms"]
        val = int(self.asr_timeout.get_value())
        if val != cur:
            lxconf.set_input_key(self.paths, "语音本地超时毫秒", str(val))
        self.toast("本地识别端点已保存（保存即生效）")
        return False


    # ---------- 云端平台 ----------
    def _on_add_platform(self, _b):
        PresetAddDialog(self).present(self)

    def move_platform(self, prow: PlatformRow, delta: int):
        reg = self.store.registry
        # 按 dict 对象身份定位（normalize_rows_inplace 保证行引用永不失联）；
        # list.index 按值相等会命中同内容重复平台的第一行=移错行。
        idx = next((i for i, r in enumerate(reg) if r is prow.row), -1)
        if idx < 0:
            return
        new = max(0, min(len(reg) - 1, idx + delta))
        if new == idx:
            return
        reg.insert(new, reg.pop(idx))
        self.save("清单顺序已调整")
        self.rebuild_platforms()

    def delete_platform(self, prow: PlatformRow):
        name = prow.row.get("name", "").strip()
        dlg = Adw.AlertDialog(
            title="删除平台",
            body=f"删除「{name or '(未命名)'}」？清单与服务链同步更新（.bak 里还有上一版）。")
        dlg.add_response("cancel", "取消")
        dlg.add_response("delete", "删除")
        dlg.set_response_appearance("delete", Adw.ResponseAppearance.DESTRUCTIVE)

        def on_choose(_src, result):
            if dlg.choose_finish(result) == "delete":
                self._delete_confirmed(prow)
        dlg.choose(self, None, on_choose)

    def _delete_confirmed(self, prow: PlatformRow):
        name = prow.row.get("name", "").strip()
        # 身份定位删除（同 move_platform：值相等会错删同内容首行）
        idx = next((i for i, r in enumerate(self.store.registry) if r is prow.row), -1)
        if idx >= 0:
            del self.store.registry[idx]
        for sel in (self.store.sel_llm, self.store.sel_asr):
            sel[:] = [x for x in sel if x is not prow.row]  # 勾选存引用：按身份清
        self.save(f"已删除平台「{name}」")
        self.rebuild_platforms()
        self.chain_llm.refresh()
        self.chain_asr.refresh()

    def test_platform(self, prow: PlatformRow):
        row = prow.row
        if not row.get("llm_model", "").strip():
            self.toast("该平台未填「整理模型」，测试口不可用", error=True)
            return
        self.toast("测试中…（20s 超时）")

        def worker():
            ok, msg = lxconf.test_llm_endpoint({"url": row.get("url", ""),
                                                "model": row.get("llm_model", ""),
                                                "key": row.get("key", ""),
                                                "extra": row.get("extra", "")})
            GLib.idle_add(self._test_done, row.get("name", ""), ok, msg)
        threading.Thread(target=worker, daemon=True).start()

    def _test_done(self, name, ok, msg):
        dlg = Adw.AlertDialog(title=("✅ 测试通过 · " + name) if ok else ("❌ 测试失败 · " + name),
                              body=msg)
        dlg.add_response("ok", "好")
        dlg.present(self)
        return False

    # ---------- 状态刷新 ----------
    def _on_timer(self):
        threading.Thread(target=self._status_worker, daemon=True).start()
        return True

    def refresh_status(self):
        threading.Thread(target=self._status_worker, daemon=True).start()

    def _status_worker(self):
        try:
            llama = lxconf.llama_status(self.paths)
        except Exception:
            llama = {"running": False, "model": "", "pid": None, "url": "",
                     "listener": ""}
        try:  # 模型行展示优先级要 conf 手填现值（win Update-LocalStatus 同款现读）
            llama["conf_model"] = lxconf.read_local_llm(self.paths)["model"]
        except Exception:
            llama["conf_model"] = ""
        try:  # 语音页本地识别组（12-24 对齐轮）与重排页同一 5s 探测节奏
            whisper = lxconf.whisper_status(self.paths)
        except Exception:
            whisper = {"running": False, "installed": False, "port": 9081,
                       "pid": None, "listener": "", "model": "", "proc_model": ""}
        GLib.idle_add(self._status_apply, llama, whisper)

    @staticmethod
    def _set_auto_val(lbl: Gtk.Label, txt: str, dim: bool):
        """只读自动识别值定稿（win Set-RerankAutoRows 同款：值不变不重写、灰字
        用 dim-label——conf 手填模型=正常前景，其余灰）。"""
        if lbl.get_text() != txt:
            lbl.set_text(txt)
        if dim:
            lbl.add_css_class("dim-label")
        else:
            lbl.remove_css_class("dim-label")

    def _status_apply(self, llama, whisper):
        # 「状态」组单行（模型/PID 已有自己的行，不再重复）
        if llama["running"]:
            self.rerank_row.set_title("本地模型 :8080 · 运行中")
            self.rerank_row.set_subtitle("")
        else:
            self.rerank_row.set_title("本地模型 :8080 · 未运行")
            self.rerank_row.set_subtitle("逐键重排暂不可用（重排静默跳过），云端链不受影响")
        # 模型（自动识别）：conf 手填值优先（正常显示，不被探测覆盖）→ conf 留空
        # 且在线时显示探测 /v1/models 现役名（灰字，探测失败=「模型未知」）→ 离线待识别
        cm = (llama.get("conf_model") or "").strip()
        if cm:
            self._set_auto_val(self.local_model_val, cm, dim=False)
        elif llama["running"]:
            pm = (llama.get("model") or "").strip()
            self._set_auto_val(self.local_model_val, pm or "模型未知", dim=True)
        else:
            self._set_auto_val(self.local_model_val, "未运行 · 待自动识别", dim=True)
        # PID（自动识别）：文案函数与语音页共用（四态：本机进程 / 疑似隧道
        # 远端 / 监听进程未知 / 未运行）
        self._set_auto_val(self.local_pid_val,
                           lxconf.pid_status_text(llama, "llama-server"), dim=True)
        # ---- 语音页「语音识别 · 本地模型」组（12-24 对齐逐键重排轮）----
        port = whisper.get("port") or 9081
        # 折叠默认态（12-24 主人令「未运行时默认折叠」）：仅状态翻转时置默认
        # ——运行中展开、未运行/未安装折叠；用户手动开合不被 5s 探测压回
        # （_set_auto_val「值不变不重写」同口径）。
        run = bool(whisper["running"])
        if run != getattr(self, "_asr_run_prev", None):
            self._asr_run_prev = run
            self.asr_status.set_expanded(run)
        if whisper["running"]:
            self.asr_status.set_title(f"本地模型 :{port} · 运行中")
            if self.local_asr_switch.get_active():
                self.asr_status.set_subtitle("")
            else:
                self.asr_status.set_subtitle("「启用本地识别」已关——转写直走云端识别链")
        elif not whisper.get("installed"):
            self.asr_status.set_title(f"本地模型 :{port} · 未安装")
            self.asr_status.set_subtitle(
                "未安装本地识别运行时（scripts/install-voice.sh --cuda），转写走云端识别链")
        else:
            self.asr_status.set_title(f"本地模型 :{port} · 未运行")
            self.asr_status.set_subtitle("本地识别暂不可用（转写落云端识别链），云端链不受影响")
        # 模型（自动识别）：现役（进程 -m）优先 → 配置模型（voice.json 三级）
        # → 模型未知/待自动识别（whisper_model_text 定文案与灰字）
        mt, mdim = lxconf.whisper_model_text(whisper)
        self._set_auto_val(self.asr_model_val, mt, dim=mdim)
        self._set_auto_val(self.asr_pid_val,
                           lxconf.pid_status_text(whisper, "whisper-server"), dim=True)
        return False


class SettingsApp(Adw.Application):
    def __init__(self, headless: bool = False):
        # NON_UNIQUE：--dump/无头探针不与主人桌面正开着的设置窗抢 GApplication
        # 单例——单例握手会让无头实例 run() 直接返回、activate 不触发=全静默
        # （12-24 实踩）；GUI 模式仍走默认单例。
        super().__init__(application_id=APP_ID,
                         flags=Gio.ApplicationFlags.NON_UNIQUE if headless
                         else Gio.ApplicationFlags.DEFAULT_FLAGS)
        self.headless = headless
        self.win: SettingsWindow | None = None
        self.connect("activate", self.on_activate)

    def on_activate(self, app):
        if self.win is not None:
            return
        try:
            self.win = SettingsWindow(app)
        except Exception:
            import traceback
            traceback.print_exc()
            self.quit()
            return
        if self.headless:
            GLib.timeout_add(200, self._dump_and_quit)
        else:
            self.win.present()

    def _dump_and_quit(self):
        dump_widget(self.win, indent="")
        self.quit()
        return False


def dump_widget(w: Gtk.Widget, indent: str):
    """结构自检：打印部件树（--dump 用；标签类部件附关键属性）。"""
    props = []
    for prop in ("title", "subtitle", "label", "text", "active"):
        try:
            v = w.get_property(prop)
            if v is None or (isinstance(v, str) and not v.strip()):
                continue
            v = str(v).replace("\n", "⏎")
            props.append(f"{prop}={v[:70]}")
        except Exception:
            pass
    line = f"{indent}{type(w).__name__}"
    if props:
        line += "  [" + " ".join(props) + "]"
    print(line)
    try:
        child = w.get_first_child()
        while child is not None:
            dump_widget(child, indent + "  ")
            child = child.get_next_sibling()
    except Exception:
        pass


def main() -> int:
    argv = sys.argv[1:]
    if "--dry-run" in argv:
        print(lxconf.dry_run_report(lxconf.Paths.from_env()))
        return 0
    app = SettingsApp(headless="--dump" in argv)
    return app.run([])


if __name__ == "__main__":
    sys.exit(main())
