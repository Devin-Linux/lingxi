#!/usr/bin/env bash
# 安装 kimpanel 扩展的灵犀语音悬浮面板 + **退役 AI 行带补丁**。
#
# 历史沿革: 本脚本曾负责给 kimpanel 打「AI 行带」补丁（整句/续写候选渲染到
# 词库下方的独立行带）。2026-11-26 整句撤除、2026-11-28 ⇥ 续写撤除
#（主人实机判定鸡肋，FEATURES §4 A14）后 AI 行带再无候选可渲染——补丁
# 只服务 AI 行，整包退役。安装语义从「打行带补丁」改为「剥行带补丁」：
# 历史安装过的机器在此**外科摘除**行带代码/样式（见 retire_ai_band 注记），
# 语音悬浮面板照常安装。
# patches/kimpanel-ai-band.patch 保留入库仅作历史档案（不再参与剥除）。
#
# 语音悬浮面板（V1.2）: voicePanel.js 订阅 lingxi-server voice_watch 事件流，
# 录音时屏幕底部中央显示球体+涟漪+双侧波形+实时转写面板；extension.js
# 挂载为幂等迁移，stylesheet.css 标记段整体重写（保证样式更新可部署）。
#
# 设置直开/中英切换（2026-12-24 主人两轮拍板）: indicator.js 点击接管——
# 停用原 Clutter.ClickGesture（任何点击都开关菜单），改为**左键单击顶栏
# 「中」= 中英文模式切换**（经 kimpanel TriggerProperty('/Fcitx/lingxi-
# toggle-cn-en') 触发 addon 注册的「中/英切换」action，与 Shift 点按同一
# 翻转，addon 侧见 lingxi-addon.cpp toggleCnEn），其余按键开菜单；菜单原
# 「Settings」（DBus Configure → fcitx5-configtool）改组为「灵犀输入法设置」+
# 「fcitx5 设置」双项，fcitx5 原配置工具保留保底出口。设置界面的入口走右键
# 菜单与桌面/应用网格（一代补丁曾把左键=拉起设置，主人旋即改拍板，v2 迁移
# 剥旧装新）。卸载按锚点外科还原。
#
# 用法:
#   scripts/apply-kimpanel-patch.sh          # 退役行带 + 装语音面板 + 指示器 v2（幂等）
#   scripts/apply-kimpanel-patch.sh --uninstall  # 三者全卸并重载
#
# 注意: kimpanel 扩展若通过 GNOME Extensions 更新，改动会被覆盖，
# 重跑本脚本即可。
set -euo pipefail

TARGET="${HOME}/.local/share/gnome-shell/extensions/kimpanel@kde.org"
PATCH="$(dirname "$0")/../patches/kimpanel-ai-band.patch"
VOICE_PANEL_SRC="$(dirname "$0")/../patches/voicePanel.js"

[ -d "$TARGET" ] || { echo "未找到 kimpanel 扩展: $TARGET"; exit 1; }

APPLIED=0
grep -q "kimpanel-ai-band" "$TARGET/panel.js" 2>/dev/null && APPLIED=1

# P3-A1: metadata.json 的 session-modes 必须同时含 "user" 和 "unlock-dialog"——
# user 保证普通会话激活，unlock-dialog 保证锁屏不卸载（上游 kimpanel 同款做法）。
# 只加 unlock-dialog 会顶掉隐式 user，重启后扩展不激活、fcitx5 掉回 classicui。
# 幂等: 两个模式都在则跳过。纯元数据改动，不改 JS。
ensure_unlock_dialog() {
    python3 - "$TARGET/metadata.json" <<'PYEOF'
import json, sys
p = sys.argv[1]
with open(p, encoding="utf-8") as f:
    meta = json.load(f)
# 关键: "user" 不能丢。GNOME 45+ 的 session-modes 缺 "user" 时，扩展
# 只在锁屏/解锁会话生效，普通用户会话里状态是 INITIALIZED、enable() 不跑，
# fcitx5 就会掉回 classicui（2026-11-01 重启后实测踩坑）。原实现只 append
# unlock-dialog，metadata 原本没有 session-modes 时等于把隐式 user 顶掉了。
modes = meta.setdefault("session-modes", [])
changed = False
if "user" not in modes:
    modes.insert(0, "user")
    changed = True
if "unlock-dialog" not in modes:
    modes.append("unlock-dialog")
    changed = True
if changed:
    with open(p, "w", encoding="utf-8") as f:
        json.dump(meta, f, ensure_ascii=False, indent=2)
        f.write("\n")
    print(f"metadata.json: session-modes = {modes}")
else:
    print("metadata.json: user + unlock-dialog 已在场（幂等跳过）")
PYEOF
}

# AI 行带退役（2026-11-28 ⇥ 续写撤除后行带无候选可渲染）: **外科摘除**。
# 2026-11-29 教训: 历史机器的 panel.js/stylesheet.css 经多代迁移 + 语音面板
# 样式段重写，与底版补丁文本已有代差——patch -R 双向对不上，set -e 中止又被
# install.sh 的 || true 吞掉，留下「调用未定义 _bandConfig」的坏中间态；重登
# 加载后行带分支一触发即 TypeError、候选窗不渲染。故废弃 strip+patch -R 链
# （strip_ai_band_decorations / revert_ai_label_detection / patch -R 整体移除），
# 改为按锚点外科删码：先全量核锚点再写盘，剥不净就报错退出，不留坏中间态。
# 两代行带形态（A-标签识别代 / 尾缀识别代）都认。未装过补丁 = 幂等空操作。
retire_ai_band() {
    if [ "$APPLIED" = 0 ]; then
        echo "AI 行带补丁未安装（退役空操作）"
        return
    fi
    python3 - "$TARGET/panel.js" "$TARGET/stylesheet.css" <<'PYEOF'
import re
import sys

panel_path, css_path = sys.argv[1], sys.argv[2]
with open(panel_path, encoding="utf-8") as f:
    src = f.read()

panel_new = src
# ① 构造区: aiTableLayout 建立（注释一行或两行都认）
panel_new = re.sub(
    r"        // 灵犀 AI 整句行带（kimpanel-ai-band）[^\n]*\n"
    r"(        // [^\n]*\n)?"
    r"        this\.aiTableLayout = new St\.BoxLayout\(\{vertical : true\}\);\n"
    r"        this\.aiTableLayout\.add_style_class_name\('kimpanel-ai-band'\);\n",
    "", panel_new, count=1)
# ② destroy 置空行
panel_new = panel_new.replace("        this.aiTableLayout = null;\n", "")
# ③ 识别方法块: _isAiText（尾缀代，带段头注释）/ _isAiCandidate（A-标签代）
panel_new = re.sub(
    r"    // ==== 灵犀 AI 整句行带（kimpanel-ai-band）====\n"
    r"(    // [^\n]*\n)*?"
    r"    _isAiText\(text\) \{\n[^{}]*?\n    \}\n\n",
    "", panel_new, count=1)
panel_new = re.sub(
    r"    _isAiCandidate\(label, text\) \{.*?\n    \}\n\n",
    "", panel_new, count=1, flags=re.S)
# ④ setLookupTable 分组渲染体: 「按尾缀分组/按 A-N 标签分组」行起、
#    ai 循环收尾「        }\n    }\n」止——统一还原为主路径直渲染
m = re.search(
    r"        // (?:按尾缀分组|按 A-N 标签分组): main = 词库候选[^\n]*\n"
    r".*?"
    r"(?=(    setLookupTableCursor))",
    panel_new, flags=re.S)
if m:
    panel_new = panel_new[:m.start()] + (
        "        // 容器按需挂载（沿用原逻辑: 无子项则从面板移除）\n"
        "        let mainLen = this.lookupTableLayout.get_children().length;\n"
        "        if (mainLen > 0 && len == 0)\n"
        "            this.layout.remove_child(this.lookupTableLayout);\n"
        "        else if (mainLen == 0 && len > 0)\n"
        "            this.layout.add_child(this.lookupTableLayout);\n"
        "\n"
        "        this._syncPool(this.lookupTableLayout, len);\n"
        "\n"
        "        let mainItems = this.lookupTableLayout.get_children();\n"
        "        for (let k = 0; k < len; k++) {\n"
        "            mainItems[k].ignore_focus = label[k].length == 0;\n"
        "            mainItems[k].candidate_index = k;\n"
        "            mainItems[k].text = label[k] + table[k];\n"
        "        }\n"
        "    }\n") + panel_new[m.end():]
# ⑤ setLookupTableCursor: concat(aiTableLayout…) 还原单表
panel_new = panel_new.replace(
    "        let items = this.lookupTableLayout.get_children().concat(\n"
    "            this.aiTableLayout.get_children());\n",
    "        let items = this.lookupTableLayout.get_children();\n")

with open(css_path, encoding="utf-8") as f:
    css = f.read()
css_new = re.sub(
    r"/\* ==== 灵犀 AI 整句行带（kimpanel-ai-band）====\n"
    r"(   [^\n]*\n)?"
    r"\.kimpanel-ai-band \{.*?\n\}\n\n"
    r"\.kimpanel-ai-band \.kimpanel-candidate-item \{.*?\n\}\n\n"
    r"\.kimpanel-ai-band \.kimpanel-candidate-item:hover \{.*?\n\}\n\n",
    "", css, count=1, flags=re.S)

# 先核后写: 任一文件仍有行带痕迹即报错退出（宁可不剥也不留坏中间态）
leftover = []
if any(k in panel_new for k in
       ("aiTableLayout", "_bandConfig", "kimpanel-ai", "_isAi")):
    leftover.append("panel.js")
if "kimpanel-ai" in css_new:
    leftover.append("stylesheet.css")
if leftover:
    print("面板行带代码摘除未净（形态超出已知两代?）: " + ", ".join(leftover),
          file=sys.stderr)
    sys.exit(1)

if panel_new != src:
    with open(panel_path, "w", encoding="utf-8") as f:
        f.write(panel_new)
    print("panel.js: 行带代码已摘除（构造/destroy/分组渲染/cursor 拼接）")
else:
    print("panel.js: 无行带痕迹（幂等跳过）")
if css_new != css:
    with open(css_path, "w", encoding="utf-8") as f:
        f.write(css_new)
    print("stylesheet.css: .kimpanel-ai-band 样式段已摘除")
else:
    print("stylesheet.css: 无行带样式（幂等跳过）")
PYEOF
    echo "AI 行带补丁已退役（行带代码/样式摘除，语音面板不动；重登后生效）"
}

# 2026-11 语音悬浮面板: 1) 拷贝 voicePanel.js 2) extension.js 幂等挂载
# 3) stylesheet.css 追加样式段（带 begin/end 标记，便于回滚）。
ensure_voice_panel() {
    [ -f "$VOICE_PANEL_SRC" ] || { echo "未找到语音面板源: $VOICE_PANEL_SRC"; exit 1; }
    cp -f "$VOICE_PANEL_SRC" "$TARGET/voicePanel.js"
    python3 - "$TARGET/extension.js" <<'PYEOF'
import sys

path = sys.argv[1]
with open(path, encoding="utf-8") as f:
    src = f.read()
if "LingxiVoicePanel" in src:
    print("extension.js: 语音面板已挂载（幂等跳过）")
    raise SystemExit(0)

anchors = [
    ("import {KimMenu} from './menu.js';",
     "import {LingxiVoicePanel} from './voicePanel.js';\n" +
     "import {KimMenu} from './menu.js';"),
    ("        this.menu =\n" +
     "            new KimMenu({sourceActor : this.indicator, kimpanel : this});\n",
     "        this.menu =\n" +
     "            new KimMenu({sourceActor : this.indicator, kimpanel : this});\n" +
     "        this.voicePanel = new LingxiVoicePanel();\n"),
    ("        Main.panel.addToStatusArea('kimpanel', this.indicator);\n    }\n",
     "        Main.panel.addToStatusArea('kimpanel', this.indicator);\n" +
     "        this.voicePanel.addToShell();\n    }\n"),
    ("        this.inputpanel.destroy();\n        this.inputpanel = null;\n    }\n",
     "        this.inputpanel.destroy();\n        this.inputpanel = null;\n" +
     "        this.voicePanel.destroy();\n        this.voicePanel = null;\n    }\n"),
]
out = src
for old, new in anchors:
    if old not in out:
        print(f"extension.js: 未找到挂载点（上游结构变了？）: {old[:40]!r}",
              file=sys.stderr)
        raise SystemExit(1)
    out = out.replace(old, new, 1)
with open(path, "w", encoding="utf-8") as f:
    f.write(out)
print("extension.js: 已挂载语音悬浮面板（LingxiVoicePanel）")
PYEOF
    # 样式段带 begin/end 标记：先删旧段再写新段，保证重复执行总能更新到最新。
    python3 - "$TARGET/stylesheet.css" <<'PYEOF'
import sys

path = sys.argv[1]
block = """
/* ===== lingxi voice panel begin (apply-kimpanel-patch.sh) ===== */
/* A29（2026-12-23）：胶囊形态对齐 win _VoiceCapsule（12-21 收敛版）——
   近黑平涂底 #1C1C1E、主文本 #E7E5E5、副文本 #98989E、波形条 #D8D8DC、
   话筒钮 #48484A、错误红 #FF6B6B（唯一功能色）；录音=果冻形全圆端
   （999px），整理/错误=12px 圆角文字卡；完成即收无 ✓（done 态已撤）。
   A29 修复轮（12-23 主人对比图「后面空了很多、不协调」）：撤估宽改自然
   宽后，字号/间距/波形区按 win 比例上调（正在听 11.5pt、波形区 109px、
   行距 10px），录音胶囊收口贴内容不留尾随空白。
   修复轮 2：宽度终案=布局常量拼装（自然宽测宽本环境不可用）。
   修复轮 3（12-22 截图）：正在听撤加粗（主人「没必要」）；行内小字
   label 垂直居中修正在 JS 侧 y_align（FILL 拉伸致计时/Esc 偏高 ~4px）。 */
.lingxi-capsule {
    spacing: 10px;
    background-color: rgba(28, 28, 30, 0.97);
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 999px;
    padding: 0 16px;
    box-shadow: 0 8px 28px rgba(0, 0, 0, 0.45);
    color: #e7e5e5;
}
.lingxi-capsule-card {
    border-radius: 12px;
    padding: 10px 14px;
}
.lingxi-capsule-mic {
    background-color: #48484a;
    border-radius: 999px;
}
.lingxi-capsule-micicon {
    color: #f2f2f7;
}
.lingxi-capsule-listen {
    color: #e7e5e5;
    font-size: 11.5pt;
}
.lingxi-capsule-recrow {
    spacing: 10px;
}
.lingxi-capsule-bars {
    spacing: 3px;
}
.lingxi-capsule-bar {
    width: 4px;
    border-radius: 2px;
    background-color: rgba(216, 216, 220, 0.95);
}
.lingxi-capsule-timer {
    color: #d0d0d5;
    font-size: 10pt;
    font-family: monospace;
}
.lingxi-capsule-hint {
    color: rgba(152, 152, 158, 0.8);
    font-size: 9.5pt;
}
.lingxi-capsule-label {
    color: #98989e;
    font-size: 10pt;
}
.lingxi-capsule-text {
    color: #e7e5e5;
    font-size: 11pt;
}
.lingxi-capsule-errtext {
    color: #ff6b6b;
}
/* ===== lingxi voice panel end ===== */
"""
BEGIN = "\n/* ===== lingxi voice panel begin"
END = "/* ===== lingxi voice panel end ===== */"
with open(path, encoding="utf-8") as f:
    css = f.read()
b = css.find(BEGIN)
if b >= 0:
    e = css.find(END, b)
    if e >= 0:
        css = css[:b] + css[e + len(END):]
if not css.endswith("\n"):
    css += "\n"
css += block.strip("\n") + "\n"
with open(path, "w", encoding="utf-8") as f:
    f.write(css)
print("stylesheet.css: 语音胶囊样式段已写入（状态胶囊+波形+打字机）")
PYEOF
}

# 卸载语音面板：反迁移 extension.js、删样式段、删 voicePanel.js。
remove_voice_panel() {
    python3 - "$TARGET/extension.js" <<'PYEOF'
import sys

path = sys.argv[1]
with open(path, encoding="utf-8") as f:
    src = f.read()
if "LingxiVoicePanel" not in src:
    raise SystemExit(0)
removals = [
    "import {LingxiVoicePanel} from './voicePanel.js';\n",
    "        this.voicePanel = new LingxiVoicePanel();\n",
    "        this.voicePanel.addToShell();\n",
    "        this.voicePanel.destroy();\n        this.voicePanel = null;\n",
]
out = src
for chunk in removals:
    out = out.replace(chunk, "", 1)
with open(path, "w", encoding="utf-8") as f:
    f.write(out)
print("extension.js: 已移除语音面板挂载")
PYEOF
    python3 - "$TARGET/stylesheet.css" <<'PYEOF'
import sys

path = sys.argv[1]
with open(path, encoding="utf-8") as f:
    css = f.read()
begin = css.find("\n/* ===== lingxi voice panel begin")
if begin < 0:
    raise SystemExit(0)
end = css.find("/* ===== lingxi voice panel end ===== */", begin)
if end < 0:
    raise SystemExit(0)
tail = end + len("/* ===== lingxi voice panel end ===== */")
css = css[:begin] + css[tail:]
if not css.endswith("\n"):
    css += "\n"
with open(path, "w", encoding="utf-8") as f:
    f.write(css)
print("stylesheet.css: 已移除语音面板样式")
PYEOF
    rm -f "$TARGET/voicePanel.js"
    echo "voicePanel.js: 已移除"
}

# 指示器定制（lingxi-indicator-v2）: indicator.js 点击接管 + 菜单改组。
# GNOME 50 的 PanelMenu.Button 用 Clutter.ClickGesture 把一切点击都变成
# menu.toggle()（panelMenu.js _init 里 add_action），要重定义左键必须先
# set_enabled(false) 再自己接 button-press-event。按锚点先核后写，任一锚点
# 不在即报错退出，不留坏中间态。未打过 = 幂等空操作（标记
# lingxi-indicator-v2）；一代（lingxi-settings-launch，同日短命版，左键曾
# =拉起设置，主人旋即改拍板「左键=中英切换」）在场时先剥回上游原状再装。
ensure_settings_launch() {
    python3 - "$TARGET/indicator.js" <<'PYEOF'
import sys

path = sys.argv[1]
with open(path, encoding="utf-8") as f:
    src = f.read()
if "lingxi-indicator-v2" in src:
    print("indicator.js: 指示器补丁 v2 已在场（幂等跳过）")
    raise SystemExit(0)

# ---- 一代迁移: 剥 v1 回上游原状（与 remove_settings_launch 的 v1 分支同源）----
V1_REVERSALS = [
    ("import GLib from 'gi://GLib';\n"
     "import * as Util from 'resource:///org/gnome/shell/misc/util.js';\n",
     ""),
    ("        // ==== 灵犀设置直开（lingxi-settings-launch, apply-kimpanel-patch.sh）====\n"
     "        // 原 Clutter.ClickGesture 把一切点击都变成开菜单，先停用，改为:\n"
     "        // 左键单击「中」直接拉起 ~/.local/bin/lingxi-settings；\n"
     "        // 其余按键开菜单（输入法切换/灵犀设置/fcitx5 设置/重载配置）。\n"
     "        this._clickGesture.set_enabled(false);\n"
     "        this._lingxiClickId = this.connect('button-press-event',\n"
     "            (actor, event) => {\n"
     "                const button = event.get_button();\n"
     "                if (button === Clutter.BUTTON_PRIMARY) {\n"
     "                    this._launchLingxiSettings();\n"
     "                    return Clutter.EVENT_STOP;\n"
     "                }\n"
     "                this.menu.toggle();\n"
     "                return Clutter.EVENT_STOP;\n"
     "            });\n"
     "\n"
     "        let lingxiMenu = new PopupMenu.PopupMenuItem('灵犀输入法设置');\n"
     "        lingxiMenu.connect('activate', () => this._launchLingxiSettings());\n"
     "        let settingMenu = new PopupMenu.PopupMenuItem('fcitx5 设置');\n",
     "        let settingMenu = new PopupMenu.PopupMenuItem(_(\"Settings\"));\n"),
    ("        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());\n"
     "        this.menu.addMenuItem(lingxiMenu);\n"
     "        this.menu.addMenuItem(settingMenu);\n"
     "        this.menu.addMenuItem(reloadMenu);\n",
     "        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());\n"
     "        this.menu.addMenuItem(reloadMenu);\n"
     "        this.menu.addMenuItem(settingMenu);\n"),
    ("                              this.menu.numMenuItems - 4);\n",
     "                              this.menu.numMenuItems - 3);\n"),
    ("    // ==== 灵犀设置直开（lingxi-settings-launch, apply-kimpanel-patch.sh）====\n"
     "    // 拉起 ~/.local/bin/lingxi-settings；未装设置界面或拉起失败退回\n"
     "    // 原行为（DBus Configure → fcitx5-configtool）。\n"
     "    _launchLingxiSettings() {\n"
     "        const path = GLib.build_filenamev([\n"
     "            GLib.get_home_dir(), '.local', 'bin', 'lingxi-settings'\n"
     "        ]);\n"
     "        if (GLib.file_test(path, GLib.FileTest.IS_EXECUTABLE)) {\n"
     "            try {\n"
     "                Util.spawn([path]);\n"
     "                return;\n"
     "            } catch (e) {\n"
     "                logError(e, 'kimpanel: 拉起灵犀设置失败');\n"
     "            }\n"
     "        }\n"
     "        if (this.kimpanel)\n"
     "            this.kimpanel.emit('Configure');\n"
     "    }\n"
     "\n"
     "    destroy() {\n"
     "        if (this._lingxiClickId) {\n"
     "            this.disconnect(this._lingxiClickId);\n"
     "            this._lingxiClickId = 0;\n"
     "        }\n"
     "        this.kimpanel = null;\n",
     "    destroy() {\n"
     "        this.kimpanel = null;\n"),
]
if "lingxi-settings-launch" in src:
    out = src
    for old, new in V1_REVERSALS:
        if old not in out:
            print(f"indicator.js: 一代迁移锚点缺失: {old[:40]!r}",
                  file=sys.stderr)
            raise SystemExit(1)
        out = out.replace(old, new, 1)
    src = out
    print("indicator.js: 一代补丁已剥除，改装 v2")

anchors = [
    # ① 导入 GLib（路径拼接/存在性）与 Util（带错误通知的拉起）
    ("import * as Params from 'resource:///org/gnome/shell/misc/params.js';\n",
     "import * as Params from 'resource:///org/gnome/shell/misc/params.js';\n"
     "import GLib from 'gi://GLib';\n"
     "import * as Util from 'resource:///org/gnome/shell/misc/util.js';\n"),
    # ② 点击接管 + 菜单项改组（原「Settings」拆双项）
    ("        this.kimpanel = params.kimpanel;\n"
     "\n"
     "        let settingMenu = new PopupMenu.PopupMenuItem(_(\"Settings\"));\n"
     "        settingMenu.connect('activate',\n"
     "                            () => this.kimpanel.emit('Configure'));\n",
     "        this.kimpanel = params.kimpanel;\n"
     "\n"
     "        // ==== 灵犀指示器定制（lingxi-indicator-v2, apply-kimpanel-patch.sh）====\n"
     "        // 原 Clutter.ClickGesture 把一切点击都变成开菜单，先停用，改为:\n"
     "        // 左键单击「中」= 中英文模式切换（主人 12-24 拍板）——经 kimpanel\n"
     "        // TriggerProperty('/Fcitx/lingxi-toggle-cn-en') 触发 addon 注册的\n"
     "        // 「中/英切换」action（fcitx5 kimpanel 模块 lookupAction →\n"
     "        // activate，与 Shift 点按共用同一翻转）；其余按键开菜单\n"
     "        // （中英切换属性项/灵犀设置/fcitx5 设置/重载配置）。\n"
     "        this._clickGesture.set_enabled(false);\n"
     "        this._lingxiClickId = this.connect('button-press-event',\n"
     "            (actor, event) => {\n"
     "                const button = event.get_button();\n"
     "                if (button === Clutter.BUTTON_PRIMARY) {\n"
     "                    if (this.kimpanel)\n"
     "                        this.kimpanel.triggerProperty(\n"
     "                            '/Fcitx/lingxi-toggle-cn-en');\n"
     "                    return Clutter.EVENT_STOP;\n"
     "                }\n"
     "                this.menu.toggle();\n"
     "                return Clutter.EVENT_STOP;\n"
     "            });\n"
     "\n"
     "        let lingxiMenu = new PopupMenu.PopupMenuItem('灵犀输入法设置');\n"
     "        lingxiMenu.connect('activate', () => this._launchLingxiSettings());\n"
     "        let settingMenu = new PopupMenu.PopupMenuItem('fcitx5 设置');\n"
     "        settingMenu.connect('activate',\n"
     "                            () => this.kimpanel.emit('Configure'));\n"),
    # ③ 菜单顺序: 灵犀设置在前，fcitx5 设置其次，重载配置殿后
    ("        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());\n"
     "        this.menu.addMenuItem(reloadMenu);\n"
     "        this.menu.addMenuItem(settingMenu);\n",
     "        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());\n"
     "        this.menu.addMenuItem(lingxiMenu);\n"
     "        this.menu.addMenuItem(settingMenu);\n"
     "        this.menu.addMenuItem(reloadMenu);\n"),
    # ④ 动态属性项（输入法切换）插到分隔符前——尾部菜单项 3→4，偏移同步改
    ("                              this.menu.numMenuItems - 3);\n",
     "                              this.menu.numMenuItems - 4);\n"),
    # ⑤ 拉起方法 + destroy 清理点击连接
    ("    destroy() {\n"
     "        this.kimpanel = null;\n",
     "    // ==== 灵犀指示器定制（lingxi-indicator-v2, apply-kimpanel-patch.sh）====\n"
     "    // 拉起 ~/.local/bin/lingxi-settings（右键菜单「灵犀输入法设置」项）；\n"
     "    // 未装设置界面或拉起失败退回原行为（DBus Configure → fcitx5-configtool）。\n"
     "    _launchLingxiSettings() {\n"
     "        const path = GLib.build_filenamev([\n"
     "            GLib.get_home_dir(), '.local', 'bin', 'lingxi-settings'\n"
     "        ]);\n"
     "        if (GLib.file_test(path, GLib.FileTest.IS_EXECUTABLE)) {\n"
     "            try {\n"
     "                Util.spawn([path]);\n"
     "                return;\n"
     "            } catch (e) {\n"
     "                logError(e, 'kimpanel: 拉起灵犀设置失败');\n"
     "            }\n"
     "        }\n"
     "        if (this.kimpanel)\n"
     "            this.kimpanel.emit('Configure');\n"
     "    }\n"
     "\n"
     "    destroy() {\n"
     "        if (this._lingxiClickId) {\n"
     "            this.disconnect(this._lingxiClickId);\n"
     "            this._lingxiClickId = 0;\n"
     "        }\n"
     "        this.kimpanel = null;\n"),
]
out = src
for old, new in anchors:
    if old not in out:
        print(f"indicator.js: 未找到锚点（上游结构变了？）: {old[:40]!r}",
              file=sys.stderr)
        raise SystemExit(1)
    out = out.replace(old, new, 1)

# 先核后写: 标记与关键件齐备才落盘
required = ("lingxi-indicator-v2", "_launchLingxiSettings",
            "'/Fcitx/lingxi-toggle-cn-en'", "lingxiMenu",
            "灵犀输入法设置", "'fcitx5 设置'")
missing = [k for k in required if k not in out]
if missing:
    print(f"indicator.js: 补丁核验失败（缺 {missing}），不落盘", file=sys.stderr)
    raise SystemExit(1)
with open(path, "w", encoding="utf-8") as f:
    f.write(out)
print("indicator.js: 左键=中英切换 + 菜单改组完成（v2）")
PYEOF
}

# 卸载指示器定制: 按安装锚点逐段外科还原为上游原状（v2/v1 双代都认）；
# 未打过 = 空操作。
remove_settings_launch() {
    python3 - "$TARGET/indicator.js" <<'PYEOF'
import sys

path = sys.argv[1]
with open(path, encoding="utf-8") as f:
    src = f.read()

COMMON_TAIL = (
    "    _launchLingxiSettings() {\n"
    "        const path = GLib.build_filenamev([\n"
    "            GLib.get_home_dir(), '.local', 'bin', 'lingxi-settings'\n"
    "        ]);\n"
    "        if (GLib.file_test(path, GLib.FileTest.IS_EXECUTABLE)) {\n"
    "            try {\n"
    "                Util.spawn([path]);\n"
    "                return;\n"
    "            } catch (e) {\n"
    "                logError(e, 'kimpanel: 拉起灵犀设置失败');\n"
    "            }\n"
    "        }\n"
    "        if (this.kimpanel)\n"
    "            this.kimpanel.emit('Configure');\n"
    "    }\n"
    "\n"
    "    destroy() {\n"
    "        if (this._lingxiClickId) {\n"
    "            this.disconnect(this._lingxiClickId);\n"
    "            this._lingxiClickId = 0;\n"
    "        }\n"
    "        this.kimpanel = null;\n")
V2_MENU_TAIL = (
    "        let lingxiMenu = new PopupMenu.PopupMenuItem('灵犀输入法设置');\n"
    "        lingxiMenu.connect('activate', () => this._launchLingxiSettings());\n"
    "        let settingMenu = new PopupMenu.PopupMenuItem('fcitx5 设置');\n")
V1_REVERSALS = [
    ("import GLib from 'gi://GLib';\n"
     "import * as Util from 'resource:///org/gnome/shell/misc/util.js';\n",
     ""),
    ("        // ==== 灵犀设置直开（lingxi-settings-launch, apply-kimpanel-patch.sh）====\n"
     "        // 原 Clutter.ClickGesture 把一切点击都变成开菜单，先停用，改为:\n"
     "        // 左键单击「中」直接拉起 ~/.local/bin/lingxi-settings；\n"
     "        // 其余按键开菜单（输入法切换/灵犀设置/fcitx5 设置/重载配置）。\n"
     "        this._clickGesture.set_enabled(false);\n"
     "        this._lingxiClickId = this.connect('button-press-event',\n"
     "            (actor, event) => {\n"
     "                const button = event.get_button();\n"
     "                if (button === Clutter.BUTTON_PRIMARY) {\n"
     "                    this._launchLingxiSettings();\n"
     "                    return Clutter.EVENT_STOP;\n"
     "                }\n"
     "                this.menu.toggle();\n"
     "                return Clutter.EVENT_STOP;\n"
     "            });\n"
     "\n" + V2_MENU_TAIL,
     "        let settingMenu = new PopupMenu.PopupMenuItem(_(\"Settings\"));\n"),
    ("        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());\n"
     "        this.menu.addMenuItem(lingxiMenu);\n"
     "        this.menu.addMenuItem(settingMenu);\n"
     "        this.menu.addMenuItem(reloadMenu);\n",
     "        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());\n"
     "        this.menu.addMenuItem(reloadMenu);\n"
     "        this.menu.addMenuItem(settingMenu);\n"),
    ("                              this.menu.numMenuItems - 4);\n",
     "                              this.menu.numMenuItems - 3);\n"),
    ("    // ==== 灵犀设置直开（lingxi-settings-launch, apply-kimpanel-patch.sh）====\n"
     "    // 拉起 ~/.local/bin/lingxi-settings；未装设置界面或拉起失败退回\n"
     "    // 原行为（DBus Configure → fcitx5-configtool）。\n" + COMMON_TAIL,
     "    destroy() {\n"
     "        this.kimpanel = null;\n"),
]
V2_REVERSALS = [
    V1_REVERSALS[0],
    ("        // ==== 灵犀指示器定制（lingxi-indicator-v2, apply-kimpanel-patch.sh）====\n"
     "        // 原 Clutter.ClickGesture 把一切点击都变成开菜单，先停用，改为:\n"
     "        // 左键单击「中」= 中英文模式切换（主人 12-24 拍板）——经 kimpanel\n"
     "        // TriggerProperty('/Fcitx/lingxi-toggle-cn-en') 触发 addon 注册的\n"
     "        // 「中/英切换」action（fcitx5 kimpanel 模块 lookupAction →\n"
     "        // activate，与 Shift 点按共用同一翻转）；其余按键开菜单\n"
     "        // （中英切换属性项/灵犀设置/fcitx5 设置/重载配置）。\n"
     "        this._clickGesture.set_enabled(false);\n"
     "        this._lingxiClickId = this.connect('button-press-event',\n"
     "            (actor, event) => {\n"
     "                const button = event.get_button();\n"
     "                if (button === Clutter.BUTTON_PRIMARY) {\n"
     "                    if (this.kimpanel)\n"
     "                        this.kimpanel.triggerProperty(\n"
     "                            '/Fcitx/lingxi-toggle-cn-en');\n"
     "                    return Clutter.EVENT_STOP;\n"
     "                }\n"
     "                this.menu.toggle();\n"
     "                return Clutter.EVENT_STOP;\n"
     "            });\n"
     "\n" + V2_MENU_TAIL,
     "        let settingMenu = new PopupMenu.PopupMenuItem(_(\"Settings\"));\n"),
    V1_REVERSALS[2],
    V1_REVERSALS[3],
    ("    // ==== 灵犀指示器定制（lingxi-indicator-v2, apply-kimpanel-patch.sh）====\n"
     "    // 拉起 ~/.local/bin/lingxi-settings（右键菜单「灵犀输入法设置」项）；\n"
     "    // 未装设置界面或拉起失败退回原行为（DBus Configure → fcitx5-configtool）。\n"
     + COMMON_TAIL,
     "    destroy() {\n"
     "        this.kimpanel = null;\n"),
]
if "lingxi-indicator-v2" in src:
    reversals = V2_REVERSALS
    marker = "lingxi-indicator-v2"
elif "lingxi-settings-launch" in src:
    reversals = V1_REVERSALS
    marker = "lingxi-settings-launch"
else:
    print("indicator.js: 指示器补丁不在场（卸载空操作）")
    raise SystemExit(0)
out = src
for old, new in reversals:
    if old not in out:
        print(f"indicator.js: 还原锚点缺失（文件被外部改过？）: {old[:40]!r}",
              file=sys.stderr)
        raise SystemExit(1)
    out = out.replace(old, new, 1)

leftover = [k for k in (marker, "_launchLingxiSettings",
                        "lingxiMenu", "_lingxiClickId") if k in out]
if leftover:
    print(f"indicator.js: 还原未净（残留 {leftover}），不落盘", file=sys.stderr)
    raise SystemExit(1)
with open(path, "w", encoding="utf-8") as f:
    f.write(out)
print("indicator.js: 指示器补丁已还原为上游原状")
PYEOF
}

if [ "${1:-}" = "--uninstall" ]; then
    retire_ai_band
    remove_voice_panel
    remove_settings_launch
    echo "已卸载"
else
    retire_ai_band
    ensure_voice_panel
    ensure_settings_launch
    echo "已安装（AI 行带退役 + 语音面板 + 设置直开）"
fi

# session-modes 与上述改动相互独立，两条路径（装/卸）之后都确保到位
ensure_unlock_dialog

# 重载扩展（仅触发生效开关；注意: GNOME 50 会话内无法真正换掉扩展 JS 代码——
# disable/enable 换不掉 ES 模块缓存、ReloadExtension 是未实现桩、
# 新目录不会被会话内扫描。代码变更必须注销重登才 100% 生效。
# 实测记录见 docs/history/M3-PROGRESS.md（git 历史）追加节。）
if command -v gnome-extensions >/dev/null 2>&1; then
    gnome-extensions disable kimpanel@kde.org 2>/dev/null || true
    sleep 1
    gnome-extensions enable kimpanel@kde.org 2>/dev/null || true
    echo "已触发扩展开关；若改动未见生效，请注销重登一次（GNOME 50 限制）"
else
    echo "gnome-extensions 不可用，请注销重登使扩展生效"
fi
