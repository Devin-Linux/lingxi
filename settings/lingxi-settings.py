#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""灵犀输入法设置——界面层（GTK4 + libadwaita，Ubuntu GNOME 原生观感）。

设计口径（2026-12-24 主人定案 + win 配置编辑器八轮定案的对齐）：
- 四页 = 输入（Linux 独有基础页）/ 逐键重排 / 语音 / 模型配置（后三页逐条对位
  win 三页配置编辑器的条目与文案）；
- 改动即存、保存即生效：input.conf 键全部经 server 300ms 热重载；addon 热键写
  conf 后 D-Bus ReloadAddonConfig 即时；两条云端链 server 每次调用现读；
  **不挂「退出时保存」钩子**（win AutoSaveTest 关窗钩子污染事故的教训在案）；
- llama.cpp :8080 只读状态 +「模型控制台」跳转（多模型互斥切换归模型控制台，
  灵犀设置不夺权）；whisper :9081 开关转发官方脚本 lingxi-whisper-server；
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
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import gi  # noqa: E402  —— 模块级导入（无需显示；只有 run()/present() 需要显示器）

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gio, GLib, Gdk, Gtk  # noqa: E402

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
    """云端链勾选列表（设置「语音」页①② 共用）：有序列表 + 候选池下拉 +
    状态行。列表序 = 服务链顺序（server 按序兜底）。"""

    def __init__(self, win: "SettingsWindow", role: str):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        self.win = win
        self.role = role  # "llm"（整理）/ "asr"（识别）
        self._syncing = False

        self.listbox = Gtk.ListBox(selection_mode=Gtk.SelectionMode.SINGLE)
        self.listbox.add_css_class("boxed-list")
        self.append(self.listbox)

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

    @property
    def sel(self) -> list[str]:
        return self.win.store.sel_llm if self.role == "llm" else self.win.store.sel_asr

    def refresh(self):
        self._syncing = True
        for child in list(self.listbox):
            self.listbox.remove(child)
        zh = "整理" if self.role == "llm" else "识别"
        for name in self.sel:
            p = lxconf.find_platform(self.win.store.registry, name=name)
            if p is None:
                continue
            row = Adw.ActionRow(title=name)
            if self.role == "llm":
                row.set_subtitle(f"整理 {p['llm_model'] or '?'}"
                                 + (f" · 超时 {p['llm_timeout']}ms" if p["llm_timeout"] else ""))
            else:
                row.set_subtitle(f"识别 {p['asr_model'] or '?'}"
                                 + (f" · 超时 {p['asr_timeout']}ms" if p["asr_timeout"] else ""))
            row.add_suffix(_icon_btn("go-up-symbolic", "上移",
                                     lambda _b, n=name: self._move(n, -1)))
            row.add_suffix(_icon_btn("go-down-symbolic", "下移",
                                     lambda _b, n=name: self._move(n, +1)))
            row.add_suffix(_icon_btn("user-trash-symbolic", "移出（清单保留）",
                                     lambda _b, n=name: self._remove(n)))
            self.listbox.append(row)
        sel_set = set(self.sel)
        field = "llm_model" if self.role == "llm" else "asr_model"
        self.pool_model.splice(0, self.pool_model.get_n_items(), [])
        for p in self.win.store.registry:
            if p[field].strip() and p["name"].strip() not in sel_set:
                self.pool_model.append(p["name"].strip())
        self._syncing = False
        self._update_status()

    def _update_status(self):
        if self.role == "llm":
            if not self.sel:
                self.status.set_text("⚠ 未勾选任何整理平台——整理无云端可用（建议至少勾入一个）")
            elif len(self.sel) == 1:
                self.status.set_text(f"首选 = {self.sel[0]}（无兜底；超时各按清单「整理超时」列）")
            else:
                self.status.set_text(f"首选 = {self.sel[0]}；兜底 = " + " → ".join(self.sel[1:])
                                     + "（超时各按清单「整理超时」列）")
        else:
            if not self.sel:
                self.status.set_text("云端识别链为空——转写只靠本地识别（默认开）；本地失败时该段转写失败")
            else:
                self.status.set_text("云端识别链 = " + " → ".join(self.sel)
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
        self.sel.append(name)
        zh = "整理" if self.role == "llm" else "识别"
        self._save_and_refresh(f"「{name}」已勾入{zh}链")

    def _remove(self, name: str):
        if name in self.sel:
            self.sel.remove(name)
        self._save_and_refresh(f"「{name}」已移出链（清单保留）")

    def _move(self, name: str, delta: int):
        if name not in self.sel:
            return
        idx = self.sel.index(name)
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
        self.add_suffix(_icon_btn("dialog-question-symbolic", "测试整理口",
                                  lambda _b: self.win.test_platform(self)))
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


class SettingsWindow(Adw.ApplicationWindow):
    def __init__(self, app, store=None):
        super().__init__(application=app, title="灵犀输入法设置")
        self.paths = lxconf.Paths.from_env()
        self.store = store or lxconf.load_all(self.paths, migrate_write=True)
        self._sync = False
        self._save_src = 0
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
        titles = (("输入", "input"), ("逐键重排", "rerank"), ("语音", "voice"), ("模型配置", "models"))
        for widget, (title, name) in zip(self.pages, titles):
            scroll = Gtk.ScrolledWindow(vexpand=True)
            scroll.set_child(widget)
            scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
            self.viewstack.add_titled(scroll, name, title)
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

        g2 = Adw.PreferencesGroup(title="联想")
        self.assoc_tail = Adw.SwitchRow(
            title="句尾联想",
            subtitle="上屏后候选窗出下一个词（词库成组词+个人搭配；分号/空格续选，字母键清窗；缺省关）")
        self.assoc_tail.connect("notify::active", self._on_input_switch, "句尾联想")
        g2.add(self.assoc_tail)
        adv = Adw.ExpanderRow(title="联想门槛微调",
                              subtitle="降噪（2026-12-07 主人实机拍板口径：缺省只留强搭配、单字不弹）")
        self.assoc_weight = Adw.SpinRow.new_with_range(1000, 1000000, 1000)
        self.assoc_weight.set_title("联想词库门槛")
        self.assoc_weight.set_subtitle("词条权重低于此值不进联想池（缺省 50000）")
        self.assoc_weight.connect("changed", self._on_input_spin, "联想词库门槛", float)
        adv.add_row(self.assoc_weight)
        self.assoc_len = Adw.SpinRow.new_with_range(1, 9, 1)
        self.assoc_len.set_title("联想最短词长")
        self.assoc_len.set_subtitle("上屏词字数低于此值不弹联想窗（缺省 2，1=全弹）")
        self.assoc_len.connect("changed", self._on_input_spin, "联想最短词长", int)
        adv.add_row(self.assoc_len)
        g2.add(adv)

        g3 = Adw.PreferencesGroup(title="语音热键", description="改动即时生效（fcitx5 热重载）")
        self.voice_dbl = Adw.SwitchRow(
            title="双击左 Ctrl 开始录音",
            subtitle="窗内两次干净点按开录（A24；录音中单击左 Ctrl 结束）")
        self.voice_dbl.connect("notify::active", self._on_addon_switch, "VoiceCtrlDouble")
        g3.add(self.voice_dbl)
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
        g3.add(hk_row)
        self.voice_f9 = Adw.SwitchRow(
            title="F9 语音改写上一段",
            subtitle="按 F9 说出改法 → 整理链改写 → 原地替换（应用需支持 surrounding text）")
        self.voice_f9.connect("notify::active", self._on_addon_switch, "VoiceEditF9")
        g3.add(self.voice_f9)
        self.voice_dbl_ms = Adw.SpinRow.new_with_range(0, 3000, 50)
        self.voice_dbl_ms.set_title("双击窗宽（毫秒）")
        self.voice_dbl_ms.set_subtitle("0 = 禁开录（录音中单击停不受影响）；缺省 500")
        self.voice_dbl_ms.connect("changed", self._on_dbl_ms)
        g3.add(self.voice_dbl_ms)
        return self._page(g1, g2, g3)

    # ---- 页2 逐键重排 ----
    def _page_rerank(self) -> Gtk.Widget:
        g1 = Adw.PreferencesGroup(
            title="状态",
            description="逐键级仅支持本地模型，云端模型有延迟不达标（2026-11-22 实测定案）。"
                        ":8080 启停归「模型控制台」——灵犀设置不夺权。")
        self.rerank_row = Adw.ActionRow(title="本地模型 :8080", subtitle="探测中…")
        if self.paths.model_console.exists():
            btn = Gtk.Button(label="模型控制台")
            btn.add_css_class("flat")
            btn.set_valign(Gtk.Align.CENTER)
            btn.connect("clicked", self._on_open_console)
            self.rerank_row.add_suffix(btn)
        g1.add(self.rerank_row)

        g2 = Adw.PreferencesGroup(
            title="本地端点（local-llm.conf 首节；server 每次调用现读）",
            description="模型留空 = 请求体不带 model（本地 llama-server 口径）；超时 0 = 留空（服务端默认 250ms）。")
        self.local_url = Adw.EntryRow(title="地址（含端口）")
        self.local_url.connect("changed", self._on_local_llm)
        g2.add(self.local_url)
        self.local_model = Adw.EntryRow(title="模型")
        self.local_model.connect("changed", self._on_local_llm)
        g2.add(self.local_model)
        self.local_timeout = Adw.SpinRow.new_with_range(0, 60000, 100)
        self.local_timeout.set_title("超时（毫秒）")
        self.local_timeout.connect("changed", self._on_local_llm)
        g2.add(self.local_timeout)

        g3 = Adw.PreferencesGroup(title="联想筛选")
        self.assoc_filter = Adw.SwitchRow(
            title="联想候选 LLM 筛选",
            subtitle="句尾联想开启时：:8080 在线则 LLM 按上文从 8 条候选挑 3 个（只挑不生成，A22；缺省关）")
        self.assoc_filter.connect("notify::active", self._on_input_switch, "联想筛选")
        g3.add(self.assoc_filter)
        return self._page(g1, g2, g3)

    # ---- 页3 语音 ----
    def _page_voice(self) -> Gtk.Widget:
        g1 = Adw.PreferencesGroup(
            title="① 语音识别 · 云端为主，本地 whisper 备用",
            description="平台需在「模型配置」页填「识别模型」；列表序=兜底顺序，本地识别失败或录音>60s 时按序启用。")
        self.chain_asr = ChainList(self, "asr")
        g1.add(self.chain_asr)

        g2 = Adw.PreferencesGroup(title="本地识别模型（voice.json）")
        self.asr_combo = Adw.ComboRow(title="whisper 模型")
        am = Gtk.StringList()
        self.asr_combo.set_model(am)
        browse = Gtk.Button(label="浏览…")
        browse.add_css_class("flat")
        browse.set_valign(Gtk.Align.CENTER)
        browse.connect("clicked", self._on_browse_model)
        self.asr_combo.add_suffix(browse)
        self.asr_combo.connect("notify::selected", self._on_whisper_model)
        g2.add(self.asr_combo)

        g3 = Adw.PreferencesGroup(
            title="② 语音输入整理 · 云端",
            description="平台需在「模型配置」页填「整理模型」；列表序=兜底顺序，未勾入的平台不参与整理。"
                        "全部失败自动上屏语音原文（断网无需整理）。")
        self.chain_llm = ChainList(self, "llm")
        g3.add(self.chain_llm)

        g4 = Adw.PreferencesGroup(title="③ 上屏方式")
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
        return self._page(g1, g2, g3, g4, g5)

    # ---- 页4 模型配置 ----
    def _page_models(self) -> Gtk.Widget:
        g1 = Adw.PreferencesGroup(title="本地模型",
                                  description="状态 5 秒自动刷新；llama.cpp 启停走「模型控制台」")
        self.llama_row = Adw.ActionRow(title="llama.cpp · :8080", subtitle="探测中…")
        if self.paths.model_console.exists():
            btn = Gtk.Button(label="模型控制台")
            btn.add_css_class("flat")
            btn.set_valign(Gtk.Align.CENTER)
            btn.connect("clicked", self._on_open_console)
            self.llama_row.add_suffix(btn)
        g1.add(self.llama_row)
        self.whisper_row = Adw.ActionRow(title="whisper · :9081", subtitle="探测中…")
        self.whisper_toggle = Gtk.Switch()
        self.whisper_toggle.set_valign(Gtk.Align.CENTER)
        self.whisper_toggle.connect("notify::active", self._on_local_asr)
        self.whisper_row.add_suffix(self.whisper_toggle)
        g1.add(self.whisper_row)
        self.whisper_combo2 = Adw.ComboRow(title="语音识别模型")
        wm = Gtk.StringList()
        self.whisper_combo2.set_model(wm)
        browse = Gtk.Button(label="浏览…")
        browse.add_css_class("flat")
        browse.set_valign(Gtk.Align.CENTER)
        browse.connect("clicked", self._on_browse_model)
        self.whisper_combo2.add_suffix(browse)
        self.whisper_combo2.connect("notify::selected", self._on_whisper_model)
        g1.add(self.whisper_combo2)

        self.cloud_group = Adw.PreferencesGroup(
            title="云端模型（按平台一行——同一平台可同时提供整理与识别模型，如 MiMo）",
            description="地址/key/extra 平台共用；整理、识别模型与超时按角色分列（留空=不参与该功能）。"
                        "填了再到「语音」页①② 勾入并排序才实际使用。KEY 明文存于本机清单文件（0600）。")
        add_btn = Gtk.Button(label="＋ 新增平台")
        add_btn.add_css_class("flat")
        add_btn.connect("clicked", self._on_add_platform)
        self.cloud_group.set_header_suffix(add_btn)
        return self._page(g1, self.cloud_group)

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
        self.assoc_tail.set_active(ic["assoc_tail"])
        self.assoc_weight.set_value(ic["assoc_dict_min_weight"])
        self.assoc_len.set_value(ic["assoc_min_popup_len"])
        self.assoc_filter.set_active(ic["assoc_llm_filter"])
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
        self.local_model.set_text(llm["model"])
        try:
            t = int(llm["timeout"])
        except ValueError:
            t = 0
        self.local_timeout.set_value(min(60000, max(0, t)))
        self.chain_llm.refresh()
        self.chain_asr.refresh()
        self._sync_combo(self.asr_combo)
        self._sync_combo(self.whisper_combo2)
        self.rebuild_platforms()
        self._sync = False

    def _sync_combo(self, combo):
        """两个 whisper 模型下拉同源同步（=models 目录 *.bin + 清单外当前模型）。"""
        cur = lxconf.resolve_whisper_model(self.paths)
        items = lxconf.whisper_model_items(self.paths, cur)
        model = combo.get_model()
        model.splice(0, model.get_n_items(), [])
        sel = -1
        for i, it in enumerate(items):
            model.append(it)
            if cur and (it == cur or it == Path(cur).name):
                sel = i
        if sel >= 0:
            combo.set_selected(sel)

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
        for child in list(self.cloud_group):
            self.cloud_group.remove(child)
        for row in self.store.registry:
            self.cloud_group.add(PlatformRow(self, row))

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
        lxconf.write_local_llm(self.paths,
                               self.local_url.get_text(),
                               self.local_model.get_text(),
                               str(int(t)) if t > 0 else "")
        self.toast("本地重排端点已保存（server 现读，保存即生效）")
        return False

    def _on_open_console(self, _b):
        lxconf.spawn_detached([str(self.paths.model_console), "menu"])

    # ---------- whisper ----------
    def _whisper_running(self) -> bool:
        return lxconf.health_ok(f"http://127.0.0.1:{lxconf.whisper_port()}", timeout=1.5)

    def _on_whisper_model(self, combo, _pspec):
        if self._sync:
            return
        item = combo.get_model().get_item(combo.get_selected())
        if item is None:
            return
        self._apply_model(item.get_string())

    def _apply_model(self, item: str):
        path = lxconf.whisper_item_path(self.paths, item)
        if not Path(path).exists():
            self.toast("模型文件不存在：" + path, error=True)
            self._sync_combo(self.asr_combo)
            self._sync_combo(self.whisper_combo2)
            return
        lxconf.set_voice_model(self.paths, path)
        self._sync_combo(self.asr_combo)
        self._sync_combo(self.whisper_combo2)
        if self._whisper_running():
            self.toast("识别模型已切换（服务重启中…）")
            threading.Thread(target=self._whisper_restart_worker, daemon=True).start()
        else:
            self.toast("识别模型已选 " + Path(path).name + "（voice.json 已写；服务未运行，"
                       "本地识别开关开启后生效）")

    def _whisper_restart_worker(self):
        lxconf.stop_whisper(self.paths)
        lxconf.start_whisper(self.paths)
        self._wait_whisper()

    def _whisper_start_worker(self):
        lxconf.start_whisper(self.paths)
        self._wait_whisper()

    def _wait_whisper(self):
        ok = False
        for _ in range(100):
            if lxconf.health_ok(f"http://127.0.0.1:{lxconf.whisper_port()}", timeout=1.0):
                ok = True
                break
            time.sleep(0.5)
        GLib.idle_add(self._whisper_done, ok)

    def _whisper_done(self, ok: bool):
        self.toast("识别服务已就绪" if ok else "已拉起但服务未就绪（看 voice/whisper-server.log）",
                   error=not ok)
        self.refresh_status()
        return False

    def _on_local_asr(self, sw, _pspec):
        if self._sync:
            return
        on = sw.get_active()
        lxconf.set_input_key(self.paths, "语音本地识别", "1" if on else "0")
        if not self.paths.whisper_launcher.exists():
            self.toast("启停脚本缺失（~/.local/bin/lingxi-whisper-server）；已仅写配置", error=True)
            return
        if on and not self._whisper_running():
            self.toast("本地识别已开启（配置写入；whisper-server 拉起中…）")
            threading.Thread(target=self._whisper_start_worker, daemon=True).start()
        elif not on:
            lxconf.stop_whisper(self.paths)
            self.toast("本地识别已关闭（转写走云端识别链；重启/开机不再自启）")
            self.refresh_status()

    def _on_browse_model(self, _b):
        def on_open(dialog, result):
            try:
                f = dialog.open_finish(result)
            except Exception:
                return
            if f is not None:
                self._apply_model(f.get_path())
        dlg = Gtk.FileDialog(title="选择 whisper 模型（ggml *.bin）")
        flt = Gtk.FileFilter()
        flt.set_name("whisper 模型 (*.bin, *.ggml)")
        flt.add_pattern("*.bin")
        flt.add_pattern("*.ggml")
        filters = Gio.ListStore.new(Gtk.FileFilter)
        filters.append(flt)
        dlg.set_filters(filters)
        dlg.open(self, None, on_open)

    # ---------- 云端平台 ----------
    def _on_add_platform(self, _b):
        self.store.registry.append(lxconf.conf_row())
        self.rebuild_platforms()
        self.toast("已新增平台（展开填写，改动即存）")

    def move_platform(self, prow: PlatformRow, delta: int):
        reg = self.store.registry
        idx = reg.index(prow.row)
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
        if prow.row in self.store.registry:
            self.store.registry.remove(prow.row)
        for sel in (self.store.sel_llm, self.store.sel_asr):
            for nm in list(sel):
                if nm == name:
                    sel.remove(nm)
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
            llama = {"running": False, "model": "", "pid": None, "url": ""}
        try:
            running = self._whisper_running()
        except Exception:
            running = False
        local_asr = lxconf.read_input_conf(self.paths)["voice_local_asr"]
        ws_model = lxconf.resolve_whisper_model(self.paths)
        GLib.idle_add(self._status_apply, llama, running, local_asr, ws_model)

    def _status_apply(self, llama, whisper_running, local_asr, ws_model):
        if llama["running"]:
            name = Path(llama["model"]).name if llama["model"] else "模型名未知"
            pid = f" · PID {llama['pid']}" if llama["pid"] else ""
            self.rerank_row.set_title("本地模型 :8080 · 运行中")
            self.rerank_row.set_subtitle(f"{name} · {llama['url']}{pid}")
            self.llama_row.set_title(f"llama.cpp · :8080 · 运行中 · {name}")
            self.llama_row.set_subtitle("逐键重排与语音整理本地节共用此实例（本地整理勾选时）")
        else:
            self.rerank_row.set_title("本地模型 :8080 · 未运行")
            self.rerank_row.set_subtitle("逐键重排暂不可用（重排静默跳过），云端链不受影响；点「模型控制台」拉起")
            self.llama_row.set_title("llama.cpp · :8080 · 未运行")
            self.llama_row.set_subtitle("本地整理节不可达时自动落链上下一平台")
        port = lxconf.whisper_port()
        installed = self.paths.whisper_server_bin.exists()
        pid_w = lxconf._pgrep_first("whisper-server")
        if whisper_running:
            tip = "运行中" + (f" · PID {pid_w}" if pid_w else "")
        elif not installed:
            tip = "未安装（转写走云端识别链；安装：scripts/install-voice.sh --cuda）"
        else:
            tip = "未运行（转写走云端识别链）"
        self.whisper_row.set_title(f"whisper · :{port}")
        self.whisper_row.set_subtitle(tip + (f" · {Path(ws_model).name}" if ws_model else " · 模型未配置"))
        self._sync = True
        self.whisper_toggle.set_active(local_asr)
        self._sync = False
        hint = "" if whisper_running else "当前本地模型未运行；"
        cur = Path(ws_model).name if ws_model else ""
        self.asr_combo.set_subtitle(hint + ("当前 " + cur if cur else "未配置模型"))
        self.whisper_combo2.set_subtitle(hint + "与「语音」页同源（voice.json）；选择即存，服务运行中自动重启生效")
        return False


class SettingsApp(Adw.Application):
    def __init__(self, headless: bool = False):
        super().__init__(application_id=APP_ID)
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
