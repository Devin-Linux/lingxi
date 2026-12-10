#!/usr/bin/env bash
# 灵犀 LLM 常驻实例启动器（AI_PLAN §3.3 定案；桌面快捷方式调用；autostart 条目 2026-11-15 起停用）。
#
# 在 :8080 起一个 Qwen3.5-4B-UD-Q4_K_XL（+MTP），**同时服务逐键重排
# 与语音整理**（server 侧 voice 未设 LINGXI_VOICE_LLM_URL 时自动回落到
# LINGXI_LLM_URL，零代码改动）。原"2B+4B 双实例"已被里程碑 0 基准否决
# （2B 格式有效率 84%）；35B+2B+4B 也会超 16.4GiB 显存。
#
# 端口（2026-11-22 起改定）：**:8080**，与 ~/models/Qwen3.6-35B-A3B.sh 的
# Qwen3.6 开关同端口——主人确认两实例从不并存，8080 上是谁灵犀就用谁，
# 客户端配置（environment.d / cloud-llm.conf 本地兜底）不再随切换改端口。
# 此前 4B 曾在 :8081（2026-11-02~11-21），历史文档按当时端口记载。
#
# 启停方向（2026-11-22 起与 Qwen3.6 开关对齐，两个开关行为完全一致）：
#   启动 = 先清空 :8080（停 qwen-llama/strata systemd 单元 + 补杀残余模型
#          进程）再加载 4B——跨开关直接抢占切换；
#   关闭 = 清空 :8080，不管在线的是 4B 还是别的模型。
# 红线：只对 :8080 上的模型进程动手（本脚本 PID 文件 + llama-server/
# strata 引擎特征匹配），绝不碰其他端口与其他进程。
# 双卡坑：必须钉死 4060 Ti（现按 GPU 门槛挑出的 UUID 钉，配套
# CUDA_DEVICE_ORDER=PCI_BUS_ID；本机有 T400 副卡，不钉会拆双卡，实测 20 倍
# 降速，见 AI_PLAN §3.6）。
#
# 显存账（2026-11-02 35B 退役后）：4B(3.1GiB) + CUDA whisper 峰值(1.0GiB)
# ≈ 4.1GiB，4060 Ti 16GB 余量充足；回滚 35B 用 ~/models/Qwen3.6-35B-A3B.sh 开关。
#
# GPU 门槛（2026-11-03 起）：启动前先过 scripts/gpu-gate.sh——只有插入
# **RTX 4060 Ti** 且其显存 ≥4GiB 才放行；没插卡/显存不足/驱动未就绪一律
# 不启动本地大模型（桌面通知说明原因，退出 0 不算失败）。绕过门槛临时启动：
# LINGXI_AB_GPU_GATE=0 scripts/start-llama-ab.sh（不建议，会落 2GB T400 副卡）。
# 放行时按门槛返回的 **UUID** 钉卡（替代原硬编码 CUDA_VISIBLE_DEVICES=0）。
#
# 用法:
#   scripts/start-llama-ab.sh            # 起 :8080 并等待就绪（先过 GPU 门槛；有其他模型在线先清掉）
#   scripts/start-llama-ab.sh menu       # 桌面快捷方式专用：双击弹菜单（Zenity 按状态给 启动/切换/停止）
#   scripts/start-llama-ab.sh --stop     # 关闭 :8080 上在线的模型（不限本脚本启动的）
#   LINGXI_AB_MODEL=... LINGXI_AB_PORT=9099 覆盖模型/端口
#   LINGXI_AB_GPU_GATE=0 ...             # 绕过 GPU 门槛（手工调试用）
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR/.."  # 仓库根：后续路径（scripts/gpu-gate.sh 等）相对于此

LLAMA_BIN="${LINGXI_LLAMA_BIN:-$HOME/llama.cpp/build/bin/llama-server}"
MODEL="${LINGXI_AB_MODEL:-$HOME/models/Qwen3.5/Qwen3.5-4B-MTP/Qwen3.5-4B-UD-Q4_K_XL.gguf}"
PORT="${LINGXI_AB_PORT:-8080}"
CTX="${LINGXI_AB_CTX:-2048}"
NGL="${LINGXI_AB_NGL:-99}"
STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/lingxi"
PID_FILE="$STATE_DIR/llama-ab.pid"
LOG="$STATE_DIR/llama-ab.log"

notify() {
    local title="$1" body="$2"
    if command -v notify-send >/dev/null 2>&1; then
        notify-send -a "灵犀输入法" -i "audio-input-microphone" "$title" "$body" 2>/dev/null || true
    fi
    printf '%s: %s\n' "$title" "$body"
}

healthy() { curl -fsS -m 2 "http://127.0.0.1:$1/health" 2>/dev/null | grep -q '"status":"ok"'; }

# :8080 上的模型进程特征（与 Qwen3.6 开关 stop_all 同口径）：llama.cpp 与
# strata 引擎；本脚本 PID 文件记录的实例（setsid 组长）也在处置范围内。
is_model_pid() { grep -qaE "llama-server|serve/server\.py|engine/strata" "/proc/$1/cmdline" 2>/dev/null; }

port_listeners() { ss -tlnp 2>/dev/null | grep ":$PORT " | grep -oE "pid=[0-9]+" | cut -d= -f2 | sort -u; }

port_busy() { ss -tln 2>/dev/null | grep -q ":$PORT "; }

# 清空 :8080（启动接管与 --stop 共用）。顺序很关键：
# ① 先 systemctl 停已知单元——qwen-llama 是 Restart=on-failure，只杀子进程
#   会在 10s 后被拉回占住端口；② 再杀 PID 文件记录过的本脚本实例（setsid
# 组长）；③ 端口仍占则补杀带模型特征的漏网进程。返回 0=端口已空闲，
# 1=仍有占用（多半是非模型进程，不该硬闯）。
stop_8080() {
    systemctl --user stop strata.service strata-q4.service strata-q6.service \
        qwen-llama.service 2>/dev/null || true
    local pid
    if [ -f "$PID_FILE" ]; then
        while read -r pid _p; do
            [ -n "$pid" ] || continue
            if kill -0 "$pid" 2>/dev/null; then
                kill -- -"$pid" 2>/dev/null || kill "$pid" 2>/dev/null || true
            fi
        done <"$PID_FILE"
        rm -f "$PID_FILE"
    fi
    local _i
    for _i in 1 2 3 4 5; do
        port_busy || return 0
        sleep 1
    done
    for pid in $(port_listeners); do
        is_model_pid "$pid" && kill "$pid" 2>/dev/null || true
    done
    for _i in 1 2 3 4 5; do
        port_busy || return 0
        sleep 1
    done
    return 1
}

# 桌面"双击弹菜单"入口（交互对齐 ~/models/Qwen3.6-35B-A3B.sh 开关）：Zenity
# 单选框按当前状态给 启动/停止 选项。无参数=直接启动仍留给 autostart 条目（2026-11-15 起停用），互不影响。
do_menu() {
    # 防手快双击：上一次操作没跑完时，新的一次直接退出
    exec 9>"/run/user/$(id -u)/lingxi-llama-ab.lock" 2>/dev/null || true
    flock -n 9 || { notify "灵犀输入法 LLM" "上一次操作还在进行中，请稍候"; exit 0; }
    command -v zenity >/dev/null 2>&1 || { notify "灵犀输入法 LLM" "未找到 zenity，无法弹菜单"; exit 1; }

    local desc rows=() pid_now
    if pid_now="$(awk -v p="$PORT" '$2==p{print $1}' "$PID_FILE" 2>/dev/null | tail -1)" \
        && [ -n "$pid_now" ] && kill -0 "$pid_now" 2>/dev/null; then
        # 本脚本记录过且还活着：健康与否都给"停止"（加载中也能中止）
        if healthy "$PORT"; then
            desc="当前运行：4B-Q4 @ :$PORT（pid $pid_now）"
        else
            desc="正在加载：4B-Q4 @ :$PORT（pid $pid_now）"
        fi
        rows=(TRUE "停止 LLM" "清空 :$PORT（与 Qwen3.6 开关的关闭同语义）")
    elif port_busy; then
        # 别的模型在线（Qwen3.6 开关拉起的实例或 strata）：给 切换/停止 两项，
        # 方向与 Qwen3.6 开关一致——它的"启动"同样先停当前模型再加载。
        desc="当前运行：其他模型 @ :$PORT（Qwen3.6/Strata 系）"
        rows+=(FALSE "启动 4B（切换）" "先停掉当前模型，再加载 4B-Q4 @ :$PORT（约 3 秒就绪）")
        rows+=(FALSE "停止当前模型" "清空 :$PORT，不启动新模型")
    else
        desc="当前未运行（:$PORT 空闲）\n启动约 3 秒就绪，完成后弹通知"
        rows=(TRUE "启动 4B 实例" "先过 GPU 门槛，再加载 4B-Q4 @ :$PORT")
    fi

    local sel
    sel=$(zenity --list --radiolist --title="灵犀输入法 LLM" \
        --text="$desc" \
        --column="选" --column="操作" --column="说明" \
        "${rows[@]}" \
        --width=680 --height=300 2>/dev/null) || return 0

    case "$sel" in
        "启动 4B 实例"|"启动 4B（切换）") exec "$SCRIPT_DIR/start-llama-ab.sh" ;;
        "停止 LLM"|"停止当前模型") exec "$SCRIPT_DIR/start-llama-ab.sh" --stop ;;
    esac
}

if [ "${1:-}" = "--stop" ]; then
    if stop_8080; then
        notify "灵犀输入法 LLM" "已关闭 :$PORT 上的模型（显存已释放）"
    else
        notify "灵犀输入法 LLM" ":$PORT 仍有进程占用，未能完全关闭（可能非模型进程）"
    fi
    exit 0
fi

if [ "${1:-}" = "menu" ] || [ "${1:-}" = "--menu" ]; then
    do_menu
    exit 0
fi

[ -f "$MODEL" ] || { notify "灵犀输入法 LLM" "模型不存在：$MODEL"; exit 1; }
[ -x "$LLAMA_BIN" ] || { notify "灵犀输入法 LLM" "llama-server 不存在：$LLAMA_BIN"; exit 1; }
mkdir -p "$STATE_DIR"

# 本脚本自己的实例已在（加载中或就绪）：不重复启动（对齐 Qwen3.6 开关的
# "已在运行中"分支）。其他模型在线 → 接管：过 GPU 门槛后清空 8080 再加载。
# （awk 对不存在的 PID 文件返回非零，set -e+pipefail 会静默退场——必须兜住）
pid_now="$(awk -v p="$PORT" '$2==p{print $1}' "$PID_FILE" 2>/dev/null | tail -1 || true)"
if [ -n "$pid_now" ] && kill -0 "$pid_now" 2>/dev/null; then
    notify "灵犀输入法 LLM" "4B 已在 :$PORT 运行/加载中（pid $pid_now），跳过重复启动"
    exit 0
fi

# GPU 门槛：没插 4060 Ti / 显存 <4GiB / 驱动未就绪 → 不启动本地大模型。
# （查的是 memory.total，其他模型在线不挡门槛；门槛不过就不动 8080。）
# 拦截走 exit 0（被拦即退不算失败），原因经桌面通知 + stdout 留痕。
gpu_uuid=""
if [ "${LINGXI_AB_GPU_GATE:-1}" != "0" ]; then
    gate_err="$STATE_DIR/gpu-gate.err"
    rc=0
    gpu_uuid="$("$SCRIPT_DIR/gpu-gate.sh" 2>"$gate_err")" || rc=$?
    if [ "$rc" != 0 ]; then
        reason="$(tr '\n' ' ' <"$gate_err" 2>/dev/null || echo "gpu-gate 退出 $rc")"
        printf '%s 灵犀输入法 LLM: GPU 门槛未通过，不启动本地大模型：%s\n' \
            "$(date '+%F %T')" "$reason" >>"$STATE_DIR/gpu-gate.log"
        notify "灵犀输入法 LLM" "GPU 门槛未通过，不启动本地大模型：$reason"
        exit 0
    fi
fi

if port_busy; then
    notify "灵犀输入法 LLM" ":$PORT 有其他模型在线，先关闭再加载 4B…"
    if ! stop_8080; then
        notify "灵犀输入法 LLM" "端口 $PORT 被非模型进程占用且无法释放，放弃启动"
        exit 1
    fi
fi

: >"$LOG"
# MTP 投机解码:2026-11-02 退役 35B 后启用(35B 常驻时显存不足起不来)。
# LINGXI_AB_MTP=0 可关闭(若该 GGUF 的 MTP 权重异常或投机不划算)。
mtp_args=()
if [ "${LINGXI_AB_MTP:-1}" = "1" ]; then
    mtp_args=(--spec-type draft-mtp)
fi
# 钉卡：gpu_uuid 是门槛挑出的 4060 Ti UUID（门槛被绕过时退回 0 号卡）。
setsid env CUDA_VISIBLE_DEVICES="${gpu_uuid:-0}" CUDA_DEVICE_ORDER=PCI_BUS_ID \
    LD_LIBRARY_PATH="$(dirname "$LLAMA_BIN")${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
    "$LLAMA_BIN" \
    -m "$MODEL" \
    -c "$CTX" \
    -ngl "$NGL" \
    --flash-attn on \
    --parallel 1 \
    --host 127.0.0.1 \
    --port "$PORT" \
    --reasoning off \
    ${mtp_args[@]+"${mtp_args[@]}"} \
    >>"$LOG" 2>&1 </dev/null &
pid=$!
echo "$pid $PORT" >>"$PID_FILE"
notify "灵犀输入法 LLM" "正在加载 4B-Q4 @ :$PORT…"
ok=0
for _ in $(seq 1 120); do
    healthy "$PORT" && { ok=1; break; }
    kill -0 "$pid" 2>/dev/null || break
    sleep 1
done
if [ "$ok" != 1 ]; then
    tail -5 "$LOG" >/tmp/lingxi-ab-tail.log 2>/dev/null || true
    notify "灵犀输入法 LLM" "启动失败（日志 $LOG）"
    exit 1
fi

notify "灵犀输入法 LLM" "就绪：4B-Q4 @ 127.0.0.1:$PORT（重排+语音整理共用）"
notify "灵犀输入法 LLM" "灵犀侧: LINGXI_LLM_URL=http://127.0.0.1:$PORT（voice 同址回落）；停实例: scripts/start-llama-ab.sh --stop"
