#!/usr/bin/env bash
# 常驻 whisper-server（AI_PLAN 里程碑 8 / ROADMAP §3.5）
#
# 背景：语音输入每次转写都起进程并加载模型（约 0.3-0.4s 加载）；常驻后语音
# 端到端再省一段。CUDA 钉主卡（双卡拆层坑，见 scripts/start-llama-ab.sh
# 同款红线）。4B(≈3.1GiB) + whisper(≈1.0GiB) 峰值 ≈4.5GiB < 16GiB，无挤占。
#
# 2026-11-15 起 whisper-cli 兜底层退役（主人拍板）：本 server 是唯一本地
# 转写层；停掉后语音直接走云端识别兜底链（cloud-asr.conf，MiMo ASR）。
#
# 用法:
#   scripts/start-whisper-server.sh           # 启动（已健康运行则跳过）
#   scripts/start-whisper-server.sh menu      # 桌面快捷方式专用：双击弹菜单
#   scripts/start-whisper-server.sh --stop    # 停止
#   scripts/start-whisper-server.sh --status  # 健康检查
#
# 服务端点: http://127.0.0.1:9081（POST /inference, multipart file=<wav>）
# server 接入: 环境变量 LINGXI_VOICE_ASR_SERVER_URL=http://127.0.0.1:9081
# （lingxi-server 侧服务失败自动落云端识别链；无云端链时转写报错不上屏）
set -euo pipefail

PORT="${LINGXI_WHISPER_PORT:-9081}"
BASE="${LINGXI_VOICE_DIR:-$HOME/.local/share/lingxi/voice}"
BIN="$BASE/cuda/bin/whisper-server"
# 模型优先级：环境变量 > voice.json（install-voice.sh --model 写入）> 默认
# large-v3-turbo。换模型不用改本脚本（voice.json 语义与旧 CLI 层一致）。
manifest_model() {
    python3 -c "import json,sys;print(json.load(open(sys.argv[1])).get('model',''))" \
        "$BASE/voice.json" 2>/dev/null || true
}
MODEL="${LINGXI_VOICE_ASR_MODEL:-}"
[ -n "$MODEL" ] || MODEL="$(manifest_model)"
[ -n "$MODEL" ] || MODEL="$BASE/models/ggml-large-v3-turbo-q5_0.bin"

LOG="$BASE/whisper-server.log"
PIDFILE="$BASE/whisper-server.pid"

notify() {
    if command -v notify-send >/dev/null 2>&1; then
        notify-send -a "灵犀输入法" -i "audio-input-microphone" "$1" "$2" 2>/dev/null || true
    fi
    printf '%s: %s\n' "$1" "$2"
}

health() {
    curl -s -o /dev/null -m 2 "http://127.0.0.1:$PORT/health" 2>/dev/null || return 1
}

# 桌面"双击弹菜单"入口（交互对齐 start-llama-ab.sh / Qwen 开关）：Zenity
# 单选框按当前状态给 启动/停止 选项。无参数=直接启动仍留给 autostart 条目（2026-11-15 起停用）。
do_menu() {
    # 防手快双击：上一次操作没跑完时，新的一次直接退出
    exec 9>"/run/user/$(id -u)/lingxi-whisper-ab.lock" 2>/dev/null || true
    flock -n 9 || { notify "灵犀语音LLM" "上一次操作还在进行中，请稍候"; exit 0; }
    command -v zenity >/dev/null 2>&1 || { notify "灵犀语音LLM" "未找到 zenity，无法弹菜单"; exit 1; }

    local desc rows=()
    if health; then
        desc="当前运行：语音识别 @ :$PORT（whisper large-turbo）"
        rows=(TRUE "停止语音识别" "停掉常驻 server；语音转写落云端识别链")
    elif [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE" 2>/dev/null)" 2>/dev/null; then
        desc="正在加载：语音识别 @ :$PORT"
        rows=(TRUE "停止语音识别" "中止加载中的 whisper-server")
    elif command -v ss >/dev/null 2>&1 && ss -ltn "sport = :$PORT" 2>/dev/null | grep -q LISTEN; then
        zenity --info --title="灵犀语音LLM" \
            --text="端口 :$PORT 被非 whisper 进程占用，无法启停" \
            --width=440 2>/dev/null || true
        return 0
    else
        desc="当前未运行（:$PORT 空闲）\n启动约 2 秒就绪；停用期间语音转写走云端识别链"
        rows=(TRUE "启动语音识别" "加载 whisper large-turbo 到显存（约 1.0GiB）")
    fi

    local sel
    sel=$(zenity --list --radiolist --title="灵犀语音LLM" \
        --text="$desc" \
        --column="选" --column="操作" --column="说明" \
        "${rows[@]}" \
        --width=680 --height=300 2>/dev/null) || return 0

    case "$sel" in
        "启动语音识别") exec "$0" ;;
        "停止语音识别") "$0" --stop ;;
    esac
}

if [ "${1:-}" = "menu" ] || [ "${1:-}" = "--menu" ]; then
    do_menu
    exit 0
fi

if [ "${1:-}" = "--status" ]; then
    if health; then
        echo "whisper-server 运行中（http://127.0.0.1:$PORT 健康）"
    else
        echo "whisper-server 未运行（语音转写将走云端识别链）"
    fi
    exit 0
fi

if [ "${1:-}" = "--stop" ]; then
    if [ -f "$PIDFILE" ]; then
        pid=$(cat "$PIDFILE")
        kill "$pid" 2>/dev/null && echo "已停止 whisper-server (pid $pid)" || echo "进程已不在（清理 pidfile）"
        rm -f "$PIDFILE"
    else
        pkill -f "whisper-server.*--port $PORT" 2>/dev/null && echo "已停止（按命令行匹配）" || echo "未在运行"
    fi
    exit 0
fi

if health; then
    echo "whisper-server 已在运行（http://127.0.0.1:$PORT 健康）"
    exit 0
fi

[ -x "$BIN" ] || { echo "缺少 $BIN（bash scripts/install-voice.sh --cuda 安装后重试）" >&2; exit 1; }
[ -f "$MODEL" ] || { echo "缺少模型 $MODEL" >&2; exit 1; }

rm -f "$PIDFILE"
CUDA_VISIBLE_DEVICES=0 CUDA_DEVICE_ORDER=PCI_BUS_ID \
    nohup "$BIN" -m "$MODEL" --host 127.0.0.1 --port "$PORT" \
        -l zh -t "${LINGXI_VOICE_ASR_THREADS:-8}" >>"$LOG" 2>&1 &
echo $! > "$PIDFILE"

for _ in $(seq 1 100); do   # 等模型加载完成（large-turbo 约 1-2s）
    health && break
    sleep 0.2
done

if health; then
    echo "whisper-server 已启动（pid $(cat "$PIDFILE")，http://127.0.0.1:$PORT）"
    echo "接入: 在 ~/.config/environment.d/90-input-method.conf 加"
    echo "  LINGXI_VOICE_ASR_SERVER_URL=http://127.0.0.1:$PORT"
else
    echo "启动失败，日志尾部：" >&2
    tail -20 "$LOG" >&2
    exit 1
fi
