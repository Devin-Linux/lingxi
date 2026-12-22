#!/usr/bin/env bash
# 灵犀打字数据双机同步（Linux 侧；与 win 侧 scripts/sync-win.ps1 配对）。
#
# 打字学习数据（learned.dict.yaml 学习计数）在
# Linux 与 Windows 各自落盘积累，本脚本经 Samba 中转目录做**幂等合并**
# （次数取两侧较大值，重复同步不翻倍，核心逻辑在
# lingxi-server sync-merge 子命令，见 server/src/sync.rs）。
#
# 中转目录（Samba [SSD] → /mnt/SSD，Windows 视角 \\dw-PC\SSD\lingxi-sync\）:
#   from-win/    Windows 导出（本机同步时并入）
#   to-win/      合并结果导出，供 Windows 并入
#   archive/     已合并的 from-win 快照（防重复输入，留审计痕迹）
#   sync-win.ps1 / sync-win.cmd  Windows 侧入口（首次运行自动拷入中转目录）
#
# 不同步：commits.log（审计）/ cloud-*.conf
# （主人拍板配置不跨机同步）/ overrides.dict.yaml（走 git 两机同源）。
# 历史注记：enhance.cache（可再生缓存）随 2026-11-26 续写撤除消失；
# memory.jsonl（P2 用户记忆）2026-11-28 随 ⇥ 续写撤除出清（A14）。
#
# 停服窗口：合并必须停服（在线时内存学习计数会把合并结果覆盖写回）。
# 本脚本自动 pkill -x lingxi-server（红线：不用 -f），合并完成即退出——
# 下一次按键 fcitx5 addon 自动重拉加载新数据，Windows 侧同理 taskkill。
#
# 用法:
#   scripts/sync-typing-data.sh           # 菜单（zenity 弹窗，桌面双击用）
#   scripts/sync-typing-data.sh merge     # 合并: 停服 → sync-merge → 归档 → 通知
#   scripts/sync-typing-data.sh status    # 两侧数据概况（学习/中转目录）
#   HUB=/mnt/SSD/lingxi-sync 覆盖中转目录（测试用）
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR/.."  # 仓库根：sync-win.ps1 等仓库文件相对于此

SERVER_BIN="${LINGXI_SERVER_BIN:-$HOME/.local/bin/lingxi-server}"
HUB="${HUB:-/mnt/SSD/lingxi-sync}"
FROM="$HUB/from-win"
TO="$HUB/to-win"
ARCHIVE="$HUB/archive"
SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/lingxi.sock"

notify() {
    local title="$1" body="$2"
    if command -v notify-send >/dev/null 2>&1; then
        notify-send -a "灵犀输入法" "$title" "$body" 2>/dev/null || true
    fi
    printf '%s: %s\n' "$title" "$body"
}

# 首次运行建中转目录 + 拷 Windows 侧入口（每次覆盖，hub 上脚本跟仓库同版）
ensure_hub() {
    mkdir -p "$FROM" "$TO" "$ARCHIVE"
    if [ -f "$SCRIPT_DIR/sync-win.ps1" ]; then
        cp -f "$SCRIPT_DIR/sync-win.ps1" "$HUB/sync-win.ps1"
        cp -f "$SCRIPT_DIR/sync-win.cmd" "$HUB/sync-win.cmd"
    fi
}

server_running() {
    pgrep -x lingxi-server >/dev/null 2>&1
}

# 停服（红线 -x；等待进程消失，超时不报错——sync-merge 自身还有在线守卫兜底）。
# LINGXI_SYNC_NO_STOP=1 跳过（脚本自测用：配合 LINGXI_*_PATH 隔离 + HUB 覆盖）。
stop_server() {
    if [ "${LINGXI_SYNC_NO_STOP:-0}" = "1" ]; then
        return 0
    fi
    if server_running; then
        pkill -x lingxi-server || true
        for _ in $(seq 1 30); do
            server_running || return 0
            sleep 0.1
        done
        notify "灵犀数据同步" "停服等待超时，继续尝试合并（若报在线守卫错误请稍后再试）"
    fi
}

do_merge() {
    ensure_hub
    [ -x "$SERVER_BIN" ] || { notify "灵犀数据同步" "lingxi-server 不存在: $SERVER_BIN（先跑 scripts/install.sh）"; exit 1; }

    local has_remote=0
    if [ -e "$FROM/learned.dict.yaml" ]; then
        has_remote=1
    fi

    stop_server

    local out
    if out=$("$SERVER_BIN" sync-merge "$FROM" "$TO" 2>&1); then
        printf '%s\n' "$out"
    else
        notify "灵犀数据同步" "合并失败:\n$out"
        exit 1
    fi

    # 已合并的外来文件归档（防下次重复输入；幂等合并下重复也无害，仅保持中转干净）
    if [ "$has_remote" = 1 ]; then
        local stamp
        stamp="$(date +%Y%m%d-%H%M%S)"
        mkdir -p "$ARCHIVE/$stamp"
        mv "$FROM"/*.yaml "$FROM"/*.jsonl "$ARCHIVE/$stamp/" 2>/dev/null || true
    fi
    notify "灵犀数据同步" "合并完成；Windows 侧请到中转目录 to-win 下载"
}

do_status() {
    echo "=== 本机（Linux）==="
    "$SERVER_BIN" learn-status 2>/dev/null || true
    echo "=== 中转目录 $HUB ==="
    for d in "$FROM" "$TO"; do
        echo "--- $d"
        for f in learned.dict.yaml; do
            if [ -f "$d/$f" ]; then
                printf '  %-18s %6s 行  %s\n' "$f" "$(wc -l <"$d/$f")" "$(date -r "$d/$f" '+%F %T')"
            fi
        done
    done
    local n
    n="$(ls -1 "$ARCHIVE" 2>/dev/null | wc -l)"
    echo "--- $ARCHIVE: $n 次历史归档"
}

# 桌面"双击弹菜单"入口（对齐 start-llama-ab.sh 的 zenity 惯式）
do_menu() {
    exec 9>"/run/user/$(id -u)/lingxi-sync.lock" 2>/dev/null || true
    flock -n 9 || { notify "灵犀数据同步" "上一次同步还在进行中，请稍候"; exit 0; }
    command -v zenity >/dev/null 2>&1 || { notify "灵犀数据同步" "未找到 zenity，无法弹菜单"; exit 1; }

    ensure_hub
    local desc="中转: $HUB\n流程: Windows 上传 → 本机合并 → Windows 下载"
    local sel
    sel=$(zenity --list --radiolist --title="灵犀数据同步" \
        --text="$desc" \
        --column="选" --column="操作" --column="说明" \
        TRUE "合并同步" "停服→合并 from-win→导出 to-win→通知" \
        FALSE "查看状态" "本机学习/记忆与中转目录概况" \
        --width=640 --height=280 2>/dev/null) || return 0

    case "$sel" in
        "合并同步")
            # zenity 子进程下跑合并并把摘要弹回（终端看不到 stdout）
            local out rc=0
            out=$("$SCRIPT_DIR/sync-typing-data.sh" merge 2>&1) || rc=$?
            if [ "$rc" = 0 ]; then
                zenity --info --title="灵犀数据同步" --text="$out" \
                    --width=560 2>/dev/null || true
            else
                notify "灵犀数据同步" "合并失败:\n$out"
            fi
            ;;
        "查看状态") "$SCRIPT_DIR/sync-typing-data.sh" status ;;
    esac
}

case "${1:-menu}" in
    menu | --menu) do_menu ;;
    merge) do_merge ;;
    status) do_status ;;
    *)
        echo "用法: scripts/sync-typing-data.sh [menu|merge|status]"
        exit 2
        ;;
esac
