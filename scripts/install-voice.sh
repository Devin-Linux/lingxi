#!/usr/bin/env bash
# 灵犀语音输入 — 用户级 ASR 运行时安装（CUDA 专用；不 sudo、不写系统目录）。
#
# 2026-11-22 主人拍板：CPU whisper 能力整体移除（性价比差）——无 GPU/本地
# 运行时不可用时，语音转写由 server 自动落云端识别链（cloud-asr.conf），
# 无需本地运行时。历史 CPU .deb 解包路径（voice/pkg）与 CPU 包装已随之退役。
#
# 做的事:
#   1. 下载 whisper.cpp 源码（GitHub 官方 release 包，1.9.x 起不能用 dfsg
#      包——ggml 内联源码被 Debian 重打包剥离），用本机 nvcc 编译 CUDA 版到
#      ~/.local/share/lingxi/voice/cuda（不改 llama.cpp、不装系统包）；
#   2. 从 hf-mirror 下载中文模型（large-v3-turbo-q5_0）；
#   3. 生成 bin/whisper-cli-cuda 包装脚本（自检/手工排障用）；
#      常驻服务由 scripts/start-whisper-server.sh 启动（:9081）。
#
# 用法:
#   bash scripts/install-voice.sh --cuda          # 编译/安装（--cuda 为显式写法，等价默认）
#   bash scripts/install-voice.sh --cuda --model large-v3-turbo-q5_0
#   bash scripts/install-voice.sh --check         # 只检查现有安装
#   bash scripts/install-voice.sh --force         # 重编/重下模型
#   bash scripts/install-voice.sh --dir /path     # 自定义语音数据目录
#
# 环境变量:
#   HF_ENDPOINT             默认 https://hf-mirror.com
#   LINGXI_VOICE_DIR        等价于 --dir
#   LINGXI_CUDA_ARCH        默认从 nvidia-smi 读 compute_cap（4060 Ti=89）
#   LINGXI_CUDA_HOME        默认 /usr/local/cuda
#
# 注意: 本脚本只准备本机文件；是否启用由 lingxi-server 启动时检测。
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATA_DIR="${LINGXI_VOICE_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/lingxi/voice}"
MODEL=""
MODEL_SET=0
CHECK_ONLY=0
FORCE=0

while [ $# -gt 0 ]; do
    case "$1" in
        --model)   MODEL="${2:?--model 需要参数}"; MODEL_SET=1; shift 2 ;;
        --model=*) MODEL="${1#*=}"; MODEL_SET=1; shift ;;
        --dir)     DATA_DIR="${2:?--dir 需要参数}"; shift 2 ;;
        --dir=*)   DATA_DIR="${1#*=}"; shift ;;
        --cuda)    shift ;;   # CUDA 为唯一本地形态，保留参数兼容既有习惯/文档
        --check)   CHECK_ONLY=1; shift ;;
        --force)   FORCE=1; shift ;;
        -h|--help)
            awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next }
                 NR > 1 { exit }' "${BASH_SOURCE[0]}"
            exit 0
            ;;
        *) echo "未知参数: $1" >&2; exit 2 ;;
    esac
done

case "$DATA_DIR" in
    /*) ;;
    *) DATA_DIR="$PWD/$DATA_DIR" ;;
esac

BIN_DIR="$DATA_DIR/bin"
MODEL_DIR="$DATA_DIR/models"
# whisper.cpp 版本（GitHub 官方 release 源码包；升级改这一行，SRC/URL/清单随之联动）
WHISPER_VER="1.9.5"
CUDA_DIR="$DATA_DIR/cuda"
CUDA_BIN="$CUDA_DIR/bin/whisper-cli"
CUDA_LIB="$CUDA_DIR/lib"
SRC_DIR="$DATA_DIR/src/whisper.cpp-$WHISPER_VER"
SRC_TAR="$DATA_DIR/src/whisper.cpp-${WHISPER_VER}.tar.gz"
BUILD_DIR="$SRC_DIR/build-cuda"
CUDA_LOG="$DATA_DIR/cuda-build.log"
CUDA_WRAPPER="$BIN_DIR/whisper-cli-cuda"
MANIFEST="$DATA_DIR/voice.json"
DEFAULT_MODEL="large-v3-turbo-q5_0"

log() { printf '\033[1m[voice]\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m[voice] 错误:\033[0m %s\n' "$*" >&2; exit 1; }
command -v python3 >/dev/null 2>&1 || die "需要 python3"

manifest_field() {
    [ -f "$MANIFEST" ] || return 0
    python3 - "$MANIFEST" "$1" <<'PY' 2>/dev/null || true
import json, sys
try:
    print(json.load(open(sys.argv[1])).get(sys.argv[2], ""))
except Exception:
    sys.stderr.write("")
PY
}

write_cuda_wrapper() {
    local cuda_home="$1"
    mkdir -p "$BIN_DIR"
    cat >"$CUDA_WRAPPER" <<EOF
#!/bin/sh
# 由 lingxi scripts/install-voice.sh 生成（CUDA 版）；不要手改。
BASE="\$(CDPATH= cd -- "\$(dirname -- "\$0")/.." && pwd)"
CUDA_HOME="\${LINGXI_CUDA_HOME:-$cuda_home}"
export CUDA_VISIBLE_DEVICES="\${LINGXI_VOICE_CUDA_VISIBLE_DEVICES:-0}"
export LD_LIBRARY_PATH="\$BASE/cuda/lib:\$CUDA_HOME/lib64\${LD_LIBRARY_PATH:+:\$LD_LIBRARY_PATH}"
exec "\$BASE/cuda/bin/whisper-cli" "\$@"
EOF
    chmod 755 "$CUDA_WRAPPER"
}

detect_nvcc() {
    local candidates=()
    [ -n "${CUDACXX:-}" ] && candidates+=("$CUDACXX")
    candidates+=("$(command -v nvcc 2>/dev/null || true)")
    candidates+=("/usr/local/cuda/bin/nvcc" "/usr/local/cuda-13.1/bin/nvcc" "/usr/local/cuda-13/bin/nvcc")
    local c
    for c in "${candidates[@]}"; do
        [ -n "$c" ] && [ -x "$c" ] && { printf '%s\n' "$c"; return 0; }
    done
    return 1
}

detect_cuda_arch() {
    if [ -n "${LINGXI_CUDA_ARCH:-}" ]; then
        echo "$LINGXI_CUDA_ARCH"
        return
    fi
    local cap
    cap="$(nvidia-smi --query-gpu=compute_cap --format=csv,noheader 2>/dev/null | head -1 | tr -d '. ' || true)"
    if [[ "$cap" =~ ^[0-9]+$ ]]; then
        echo "$cap"
    else
        echo 89
    fi
}

install_cuda_runtime() {
    local nvcc cuda_home arch
    nvcc="$(detect_nvcc)" || die "未找到 nvcc；请安装 CUDA toolkit（无 GPU 场景无需本脚本，语音走云端识别链）"
    cuda_home="$(cd "$(dirname "$nvcc")/.." && pwd)"
    arch="$(detect_cuda_arch)"
    log "CUDA: nvcc=$nvcc, home=$cuda_home, arch=$arch"

    if [ "$FORCE" != 1 ] && [ -x "$CUDA_BIN" ] && [ -f "$CUDA_LIB/libggml-cuda.so" ]; then
        log "CUDA 运行时已存在，跳过编译（--force 可重编）"
        return
    fi

    command -v cmake >/dev/null 2>&1 || die "编译 CUDA 版需要 cmake"
    mkdir -p "$DATA_DIR/src"

    if [ ! -d "$SRC_DIR" ]; then
        # 注意：1.9.x 起不能用 Ubuntu dfsg 源码包——Debian 重打包按政策删除了
        # 内联 vendor 的 ggml 源码，add_subdirectory(ggml) 必失败；GitHub 官方
        # 源码包内联齐全（ggml 跟随 whisper.cpp 版本，无需对版本）。
        if [ ! -s "$SRC_TAR" ]; then
            local url="https://github.com/ggml-org/whisper.cpp/archive/refs/tags/v${WHISPER_VER}.tar.gz"
            log "下载 whisper.cpp 源码 ← $url"
            curl -fL --retry 3 --retry-delay 2 -o "$SRC_TAR" "$url" || die "源码下载失败"
        fi
        tar -xf "$SRC_TAR" -C "$DATA_DIR/src" || die "源码解包失败"
    fi
    # 兜底（无害）：JS 绑定模板缺失时 configure_file 会报错；官方包自带。
    mkdir -p "$SRC_DIR/bindings/javascript"
    [ -f "$SRC_DIR/bindings/javascript/package-tmpl.json" ] || printf '{}\n' >"$SRC_DIR/bindings/javascript/package-tmpl.json"

    if [ "$FORCE" = 1 ]; then
        rm -rf -- "$BUILD_DIR" "$CUDA_DIR"
    fi
    mkdir -p "$CUDA_DIR/bin" "$CUDA_DIR/lib"

    log "配置 CUDA 构建（首次约 3–8 分钟）"
    CUDACXX="$nvcc" cmake -S "$SRC_DIR" -B "$BUILD_DIR" -G Ninja \
        -DCMAKE_BUILD_TYPE=Release \
        -DGGML_CUDA=ON \
        -DCMAKE_CUDA_COMPILER="$nvcc" \
        -DCMAKE_CUDA_ARCHITECTURES="$arch" \
        -DCUDAToolkit_ROOT="$cuda_home" \
        -DWHISPER_BUILD_TESTS=OFF \
        -DWHISPER_BUILD_EXAMPLES=ON >"$CUDA_LOG" 2>&1 \
        || { tail -30 "$CUDA_LOG" >&2; die "CUDA CMake 配置失败（日志 $CUDA_LOG）"; }

    log "编译 whisper-cli（日志 $CUDA_LOG）"
    cmake --build "$BUILD_DIR" --target whisper-cli -j "$(nproc)" >>"$CUDA_LOG" 2>&1 \
        || { tail -40 "$CUDA_LOG" >&2; die "CUDA 编译失败（日志 $CUDA_LOG）"; }

    # P4 常驻 ASR（里程碑 8）: 一并构建 whisper-server（scripts/start-whisper-server.sh 用）
    log "编译 whisper-server"
    cmake --build "$BUILD_DIR" --target whisper-server -j "$(nproc)" >>"$CUDA_LOG" 2>&1 \
        || log "警告: whisper-server 构建失败（常驻 ASR 不可用，CLI 自检不受影响）"

    cp -f "$BUILD_DIR/bin/whisper-cli" "$CUDA_DIR/bin/"
    [ -f "$BUILD_DIR/bin/whisper-server" ] && cp -f "$BUILD_DIR/bin/whisper-server" "$CUDA_DIR/bin/"
    # 1.9.x 起库产物统一落在 build-cuda/bin/（1.8.x 分散在 src/ 与 ggml/src/）
    cp -a "$BUILD_DIR/bin/libwhisper.so"* "$CUDA_LIB/"
    cp -a "$BUILD_DIR/bin/libggml.so"* "$CUDA_LIB/"
    cp -a "$BUILD_DIR/bin/libggml-base.so"* "$CUDA_LIB/"
    cp -a "$BUILD_DIR/bin/libggml-cpu.so"* "$CUDA_LIB/"
    cp -a "$BUILD_DIR/bin/libggml-cuda.so"* "$CUDA_LIB/"
    printf 'source=whisper.cpp %s (GitHub release)\ncuda_home=%s\narch=%s\nbuilt=%s\n' \
        "$WHISPER_VER" \
        "$cuda_home" "$arch" "$(date -Iseconds)" >"$CUDA_DIR/version"
    log "CUDA 运行时安装到 $CUDA_DIR"
}

check_install() {
    local missing=0
    [ -x "$CUDA_BIN" ] || { echo "缺少 $CUDA_BIN"; missing=1; }
    [ -f "$MODEL_PATH" ] || { echo "缺少模型 $MODEL_PATH"; missing=1; }
    command -v nvidia-smi >/dev/null 2>&1 || { echo "缺少 nvidia-smi"; missing=1; }
    [ "$missing" = 0 ] || die "语音运行时未安装完整；去掉 --check 重新运行本脚本"
    log "运行时: $CUDA_DIR（CUDA）"
    log "模型:   $MODEL_PATH"
    local wav
    wav="$(mktemp /tmp/lingxi-voice-check-XXXXXX.wav)"
    python3 - "$wav" <<'PY'
import sys, wave
with wave.open(sys.argv[1], "wb") as w:
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000)
    w.writeframes(b"\x00\x00" * 16000)
PY
    if "$CUDA_WRAPPER" -m "$MODEL_PATH" -f "$wav" -l zh -nt -np -t 4 >/tmp/lingxi-voice-check.out 2>/tmp/lingxi-voice-check.err; then
        log "自检通过（CUDA 后端可加载模型并完成一次推理）"
    else
        echo "--- stderr ---"; tail -20 /tmp/lingxi-voice-check.err >&2
        rm -f "$wav" /tmp/lingxi-voice-check.out /tmp/lingxi-voice-check.err
        die "CUDA 自检失败（查 nvidia-smi/驱动；无可用 GPU 时语音走云端识别链，无需本地运行时）"
    fi
    rm -f "$wav" /tmp/lingxi-voice-check.out /tmp/lingxi-voice-check.err
    if command -v parec >/dev/null 2>&1; then
        log "录音后端: parec（PipeWire/Pulse）"
    elif command -v arecord >/dev/null 2>&1; then
        log "录音后端: arecord（ALSA）"
    else
        log "警告: 未找到 parec/arecord，无法录音"
    fi
}

# ---------- --check: 只检查，不改变现有安装 ----------
if [ "$CHECK_ONLY" = 1 ]; then
    if [ "$MODEL_SET" = 1 ]; then
        MODEL="${MODEL#ggml-}"; MODEL="${MODEL%.bin}"
        MODEL_PATH="$MODEL_DIR/ggml-$MODEL.bin"
    else
        MODEL_PATH="$(manifest_field model)"
        if [ -z "$MODEL_PATH" ]; then
            MODEL_PATH="$MODEL_DIR/ggml-$DEFAULT_MODEL.bin"
        fi
    fi
    check_install
    exit 0
fi

# ---------- 默认模型 ----------
if [ "$MODEL_SET" = 0 ]; then
    MODEL="$DEFAULT_MODEL"
fi
MODEL="${MODEL#ggml-}"
MODEL="${MODEL%.bin}"
MODEL_PATH="$MODEL_DIR/ggml-$MODEL.bin"

mkdir -p "$DATA_DIR" "$BIN_DIR" "$MODEL_DIR"

# ---------- 1. CUDA 运行时 ----------
CUDA_HOME_DETECTED="/usr/local/cuda"
install_cuda_runtime
nvcc="$(detect_nvcc || true)"
[ -n "$nvcc" ] && CUDA_HOME_DETECTED="$(cd "$(dirname "$nvcc")/.." && pwd)"
write_cuda_wrapper "$CUDA_HOME_DETECTED"
log "包装脚本: $CUDA_WRAPPER（CUDA 后端）"

# ---------- 2. 中文模型 ----------
need_model=1
if [ "$FORCE" != 1 ] && [ -s "$MODEL_PATH" ]; then
    size=$(stat -c %s "$MODEL_PATH")
    if [ "$size" -gt 20000000 ]; then
        need_model=0
        log "模型已存在: $MODEL_PATH（$((size / 1024 / 1024))MB）"
    fi
fi
if [ "$need_model" = 1 ]; then
    base="${HF_ENDPOINT:-https://hf-mirror.com}"
    url="$base/ggerganov/whisper.cpp/resolve/main/ggml-$MODEL.bin"
    part="$MODEL_PATH.part"
    rm -f -- "$part"
    log "下载模型 ggml-$MODEL.bin ← $url"
    if ! curl -fL --retry 3 --retry-delay 2 -C - --progress-bar -o "$part" "$url"; then
        log "断点续传失败，重试一次（从头下载）"
        rm -f -- "$part"
        curl -fL --retry 3 --retry-delay 2 --progress-bar -o "$part" "$url" \
            || die "模型下载失败"
    fi
    [ -s "$part" ] || die "模型文件为空"
    mv -f -- "$part" "$MODEL_PATH"
    log "模型就绪: $MODEL_PATH"
fi

# ---------- 3. 清单（只记现役消费字段：start-whisper-server.sh 读 model 选模型） ----------
python3 - "$MANIFEST" "$MODEL_PATH" <<'PY'
import json, sys
path, model = sys.argv[1:3]
with open(path, "w", encoding="utf-8") as f:
    json.dump({"model": model}, f, ensure_ascii=False, indent=2)
    f.write("\n")
PY

# ---------- 4. 自检 ----------
check_install
log "完成。重启 lingxi-server 后生效（addon 下次查询会自动拉起）。"
log "热键: 左Ctrl 双击（或 Alt+Space / Ctrl+Alt+V）开始录音，录音中单击左Ctrl 结束，Esc 取消；"
log "      F9 = 语音改写上一段。识别结果会经大模型（本地或云端）整理后上屏。"
