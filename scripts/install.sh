#!/usr/bin/env bash
# 灵犀拼音 — 用户级一键构建/安装（不 sudo、不写系统目录）。
#
# 为什么需要这个脚本: addon 与 lingxi-server 是两份独立产物，手工只装 addon
# 会留下旧版 server。2026-11-01 实测踩坑: ~/.local/bin/lingxi-server 停留在
# 词库路径迁移前的构建（指向已删除的 /usr/lib/windinput），启动后只加载到
# 覆盖词库，几乎所有拼音都查不到候选。这里把两者一起装，避免版本错位。
#
# 用法:
#   scripts/install.sh               # 构建 + 安装 + 重启 fcitx5 + 安装后自检
#   scripts/install.sh --no-restart  # 只构建安装+自检，不动运行中的 fcitx5
#   PREFIX=/some/prefix scripts/install.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
PREFIX="${PREFIX:-$HOME/.local}"
export PATH="$HOME/.cargo/bin:$PATH"

restart=1
for arg in "$@"; do
    case "$arg" in
        --no-restart) restart=0 ;;
        -h|--help)
            awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next }
                 NR > 1 { exit }' "${BASH_SOURCE[0]}"
            exit 0
            ;;
        *)
            echo "未知参数: $arg（可用: --no-restart）" >&2
            exit 2
            ;;
    esac
done

dict_dir="$HOME/.local/share/lingxi/cn_dicts"
if [ ! -f "$dict_dir/core.dict.yaml" ]; then
    echo "警告: $dict_dir 下没有 core.dict.yaml；lingxi-server 启动会失败。" >&2
    echo "      先把系统词库安装/复制到该目录（见 core/src/config.rs 的 DICT_DIR）。" >&2
fi

echo "[1/5] 构建 Rust（release）"
cargo build --release

echo "[2/5] 安装 lingxi-server → $PREFIX/bin"
install -Dm755 target/release/lingxi-server "$PREFIX/bin/lingxi-server"
# M1 旧调试 CLI 已整体退役（cli 包 2026-11-07 体检轮从 workspace 移除，git 历史可查）；
# 这里 rm -f 只为清走历史安装的残留。排障/冒烟一律用 `lingxi-server diagnose`（§3.3）
# 与 `lingxi-server --check`（§3.4）。
rm -f "$PREFIX/bin/lingxi"
# 打字数据双机同步入口（脚本随仓库更新；sync-win.ps1/.cmd 首次合并时拷中转目录）
ln -sf "$ROOT/scripts/sync-typing-data.sh" "$PREFIX/bin/lingxi-sync"
# 语音上屏编辑窗助手（2026-12-22 编辑窗确认制；server 按名字 PATH 查找拉起，
# 缺失时自动回退直投。text-input stdin 管道传入，不落盘）
install -Dm755 "$ROOT/scripts/voice-editor.py" "$PREFIX/bin/lingxi-voice-editor"

# 设置界面（2026-12-24「灵犀输入法设置」，GTK4+libadwaita，四页）：
# 逻辑+界面拷贝部署（不用软链——仓库搬家不失效）；启动器进 PATH 供
# fcitx5 配置工具 ExternalOption 与桌面入口拉起。
if [ -d "$ROOT/settings" ]; then
    settings_dir="$PREFIX/lib/lingxi-settings"
    install -d "$settings_dir"
    install -m644 "$ROOT/settings/lxconf.py" "$ROOT/settings/lingxi-settings.py" "$settings_dir/"
    cat > "$PREFIX/bin/lingxi-settings" <<LAUNCHER
#!/usr/bin/env bash
exec python3 "$settings_dir/lingxi-settings.py" "\$@"
LAUNCHER
    chmod +x "$PREFIX/bin/lingxi-settings"
    apps_dir="$HOME/.local/share/applications"
    mkdir -p "$apps_dir"
    sed "s|__PREFIX__|$PREFIX|g" "$ROOT/settings/org.lingxi.Settings.desktop" > "$apps_dir/org.lingxi.Settings.desktop"
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps_dir" 2>/dev/null || true
    # 桌面旧快捷方式「灵犀云端模型配置」（文本编辑器开两链）→ 换成设置界面
    # （两链自 2026-12-24 起为设置按清单生成的服务链，手改会被覆盖，旧入口收敛）。
    # 幂等：已是设置界面入口则不动；原文件留 .bak。
    desktop_dir="$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME/桌面")"
    old_link="$desktop_dir/lingxi-cloud-llm.desktop"
    if [ -f "$old_link" ] && ! grep -q "lingxi-settings" "$old_link"; then
        cp "$old_link" "$old_link.bak"
        sed -i -e "s|^Name=.*|Name=灵犀输入法设置|" \
               -e "s|^GenericName=.*|GenericName=输入法设置|" \
               -e "s|^Comment=.*|Comment=双拼/模糊音/联想/语音热键/逐键重排端点/云端识别整理链/云端模型——改动即存、保存即生效|" \
               -e "s|^Exec=.*|Exec=$PREFIX/bin/lingxi-settings|" \
               -e "s|^Icon=.*|Icon=lingxi|" "$old_link"
        echo "桌面快捷方式已换为设置界面（原文件留 $old_link.bak）"
    fi
fi

echo "[3/5] 构建并安装 fcitx5 addon"
if [ ! -f addon/build/CMakeCache.txt ]; then
    cmake -S addon -B addon/build -G Ninja \
        -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$PREFIX"
fi
cmake --build addon/build
cmake --install addon/build

# Icon=lingxi 图标资产（P2 遗留项：inputmethod conf 引用此名，hicolor 用户级安装，
# fcitx5 切换器/配置工具经主题查找；此前无资产显示缺省图）
install -Dm644 addon/lingxi.svg "$HOME/.local/share/icons/hicolor/scalable/apps/lingxi.svg"
gtk-update-icon-cache -f "$HOME/.local/share/icons/hicolor" 2>/dev/null || true

echo "[4/5] 会话输入法环境与 kimpanel 语音面板"
# GTK/Qt 应用要显式指向 fcitx；只设 QT_IM_MODULE 不够（Chrome/GTK 走
# GTK_IM_MODULE，缺省会退回 Wayland 内置 IM，根本不连 fcitx5）。
python3 - <<'PYEOF'
import os
path = os.path.expanduser("~/.config/environment.d/90-input-method.conf")
os.makedirs(os.path.dirname(path), exist_ok=True)
want = {
    "GTK_IM_MODULE": "fcitx",
    "QT_IM_MODULE": "fcitx",
    "XMODIFIERS": "@im=fcitx",
    "CLUTTER_IM_MODULE": "xim",
    "SDL_IM_MODULE": "fcitx",
}
lines = []
if os.path.exists(path):
    with open(path, encoding="utf-8") as f:
        lines = f.read().splitlines()
seen = set()
out = []
for line in lines:
    key = line.split("=", 1)[0].strip()
    if key in want:
        out.append(f"{key}={want[key]}")
        seen.add(key)
    else:
        out.append(line)
for key, value in want.items():
    if key not in seen:
        out.append(f"{key}={value}")
with open(path, "w", encoding="utf-8") as f:
    f.write("\n".join(out) + "\n")
print(f"environment.d: {path}")
PYEOF
# 云端端点形态检查（2026-11-05 吸收 win 侧端点机制）：https/带 key 的 LLM
# 端点走系统 curl 传输（server/src/https.rs）。缺 curl 仅警告不阻塞——运行时
# 会按既有纪律静默降级（语音回退 ASR 原文/增强回退词库+熔断）。
if grep -qE '^LINGXI_[A-Z_]*URL=https://' "$HOME/.config/environment.d/90-input-method.conf" 2>/dev/null \
    && ! command -v curl >/dev/null 2>&1; then
    echo "警告: 环境配置了 https:// LLM 端点但系统缺少 curl，云端传输不可用（将静默降级）。"
fi
if command -v gsettings >/dev/null 2>&1; then
    gsettings set org.gnome.desktop.interface gtk-im-module 'fcitx' 2>/dev/null || true
fi
if [ -f scripts/apply-kimpanel-patch.sh ]; then
    bash scripts/apply-kimpanel-patch.sh || true
fi

if [ "$restart" = 1 ] && pgrep -x fcitx5 >/dev/null 2>&1; then
    echo "重启 fcitx5（D-Bus Controller1.Restart）"
    # 旧 server 用旧二进制/旧词库常驻，必须让 addon 下次查询重新拉起
    pkill -x lingxi-server 2>/dev/null || true
    gdbus call --session --dest org.fcitx.Fcitx5 \
        --object-path /controller \
        --method org.fcitx.Fcitx.Controller1.Restart >/dev/null 2>&1 || true
    echo "完成。输入法首次查询时会自动拉起新版 lingxi-server。"
    echo "注意: environment.d / 扩展 metadata 的改动需要注销重登一次才生效。"
else
    echo "完成（未重启 fcitx5）。改了 addon 时需要重启 fcitx5 才生效。"
fi

echo "[5/5] 安装后自检（词典 + M1 用例 + 在线探针 + addon 注册）"
# ① 离线硬门：词典加载 + M1 验收用例首选逐一比对（失败即安装失败）
if ! "$PREFIX/bin/lingxi-server" --check; then
    echo "自检失败：词典/M1 用例未过——输入法装了也不能正常出词，请先解决再使用。" >&2
    exit 1
fi
# ⓪ 设置界面无头自检（--dry-run 只读打印路径/迁移预演/当前值，不写盘不弹窗）
if [ -x "$PREFIX/bin/lingxi-settings" ]; then
    if "$PREFIX/bin/lingxi-settings" --dry-run >/dev/null 2>&1; then
        echo "设置界面自检通过（--dry-run）"
    else
        echo "警告: lingxi-settings --dry-run 失败（设置界面可能不可用，不影响输入法本体）。" >&2
    fi
    # GUI 构建自检（--dump 建四页窗体不弹窗）：2026-12-24 事故教训——仅
    # --dry-run 不建 GUI，页面构造期 NameError 漏网致设置窗口打不开。
    if "$PREFIX/bin/lingxi-settings" --dump >/dev/null 2>&1; then
        echo "设置界面自检通过（--dump 四页构建）"
    else
        echo "警告: lingxi-settings --dump 失败（设置窗口将无法打开！）。" >&2
    fi
fi
# ② 直接 socket 探针：临时端点拉起刚装的 server（状态文件全隔离不碰生产），
#    走 health 握手核验版本一致且词条数达标——P0#3"旧二进制残留"在安装期现形。
probe_sock="$(mktemp -u /tmp/lingxi-install-check-XXXXXX).sock"
probe_iso="$(mktemp -d /tmp/lingxi-install-iso-XXXXXX)"
LINGXI_LEARNED_PATH="$probe_iso/learned.dict.yaml" \
LINGXI_LOG_PATH="$probe_iso/commits.log" \
    "$PREFIX/bin/lingxi-server" --socket "$probe_sock" >/dev/null 2>&1 &
probe_pid=$!
probe_up=0
for _ in $(seq 1 50); do
    if [ -S "$probe_sock" ]; then probe_up=1; break; fi
    sleep 0.1
done
if [ "$probe_up" = 1 ] && "$PREFIX/bin/lingxi-server" --check --socket "$probe_sock" >/dev/null 2>&1; then
    echo "在线探针通过（新装 server 握手/词典规模正常）"
else
    echo "警告: 在线探针失败（临时 server 未就绪或 health 异常）。不影响本次安装，" >&2
    echo "      手动复核: $PREFIX/bin/lingxi-server --check --socket <路径>" >&2
fi
kill "$probe_pid" 2>/dev/null || true
wait "$probe_pid" 2>/dev/null || true
rm -rf "$probe_iso"
rm -f "$probe_sock"
# ③ D-Bus: fcitx5 输入法列表里是否已注册 lingxi（addon 未加载 = 只有 server 也没有）
if pgrep -x fcitx5 >/dev/null 2>&1; then
    if gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
        --method org.fcitx.Fcitx.Controller1.AvailableInputMethods 2>/dev/null | grep -q lingxi; then
        echo "D-Bus: fcitx5 已注册 lingxi 输入法"
    else
        echo "警告: fcitx5 输入法列表没有 lingxi（addon 未加载）——重启 fcitx5 或注销重登。" >&2
    fi
fi

if [ ! -x "$HOME/.local/share/lingxi/voice/cuda/bin/whisper-server" ]; then
    echo
    echo "提示: 本地语音识别运行时尚未安装（语音仍可用云端识别链 cloud-asr.conf）。"
    echo "      需要本地识别时运行："
    echo "      bash scripts/install-voice.sh        # 用户级安装 whisper.cpp + 中文模型，不 sudo"
fi
