#!/usr/bin/env bash
# 本地大模型 GPU 门槛：只有识别到 **RTX 4060 Ti** 且它的显存 **≥ 阈值**
# （默认 4096 MiB = 4GiB）才放行；否则一律拦截（不启动本地大模型）。
#
# 背景（2026-11-03）：4060 Ti 是可插拔主卡，本机另有 T400(2GB) 副卡。
# 没插 4060 Ti 就开机时，llama-server 会落到 2GB 副卡/驱动未就绪上——
# 起不来或拖慢 20 倍，所以本地大模型启动必须先过这道门槛。
#
# 用法:
#   scripts/gpu-gate.sh           # 放行时 stdout 输出该卡 UUID（供钉卡用）
#   scripts/gpu-gate.sh 8192      # 自定义显存阈值（MiB）
#   scripts/gpu-gate.sh --why     # 只看判定结果与原因，不输出 UUID（调试）
#
# 退出码:
#   0   放行（stdout=GPU UUID）
#   10  未识别到 4060 Ti（没插卡，或插的是别的卡）
#   11  识别到 4060 Ti 但显存 < 阈值
#   12  nvidia-smi 不可用 / 驱动未就绪（无法确认显存，按拦截处理）
#   2   用法错误
#
# 判定口径：显卡名含 "4060 Ti"（大小写不敏感，兼容 RTX/TRX 前缀写法差异），
# 显存取 nvidia-smi 的 memory.total（MiB）。
set -euo pipefail

WHY=0
if [ "${1:-}" = "--why" ]; then
    WHY=1
    shift
fi

MIN_MB="${1:-4096}"
case "$MIN_MB" in
    ''|*[!0-9]*)
        echo "用法: gpu-gate.sh [最小显存MiB, 默认4096] | gpu-gate.sh --why" >&2
        exit 2
        ;;
esac

fail() { # $1=退出码 $2=原因
    if [ "$WHY" = 1 ]; then
        printf '拦截(%s): %s\n' "$1" "$2" >&2
    else
        printf '%s\n' "$2" >&2
    fi
    exit "$1"
}

command -v nvidia-smi >/dev/null 2>&1 \
    || fail 12 "nvidia-smi 不存在，无法确认 4060 Ti 与显存"

gpus="$(nvidia-smi --query-gpu=index,name --format=csv,noheader,nounits 2>/dev/null)" \
    || fail 12 "nvidia-smi 不可用（驱动未就绪或无 NVIDIA 卡），无法确认显存"
[ -n "$gpus" ] || fail 12 "nvidia-smi 未列出任何 GPU，无法确认显存"

# 找 4060 Ti：名字段大小写不敏感匹配 "4060 Ti"，取第一块的序号。
idx="$(printf '%s\n' "$gpus" \
    | awk -F', *' 'tolower($0) ~ /4060[[:space:]]*ti/ { print $1; exit }')"
[ -n "$idx" ] \
    || fail 10 "未识别到 4060 Ti（当前: $(printf '%s' "$gpus" | tr '\n' ';' )）"

name="$(printf '%s\n' "$gpus" | awk -F', *' -v i="$idx" '$1 == i { print $2; exit }')"

mem="$(nvidia-smi --id="$idx" --query-gpu=memory.total \
        --format=csv,noheader,nounits 2>/dev/null | head -1 | tr -dc '0-9' || true)"
[ -n "$mem" ] || fail 11 "读不到 ${idx} 号 4060 Ti 的显存（按不足 ${MIN_MB}MiB 拦截）"
[ "$mem" -ge "$MIN_MB" ] \
    || fail 11 "${name:-4060 Ti}(${idx} 号)显存 ${mem}MiB < ${MIN_MB}MiB"

uuid="$(nvidia-smi --id="$idx" --query-gpu=uuid \
        --format=csv,noheader,nounits 2>/dev/null | head -1 | tr -d '[:space:]' || true)"
[ -n "$uuid" ] || uuid="$idx"   # 极端情况退回序号（配合 PCI_BUS_ID 仍唯一）

if [ "$WHY" = 1 ]; then
    printf '放行: %s(idx=%s, %sMiB >= %sMiB)\n' "$name" "$idx" "$mem" "$MIN_MB" >&2
fi
printf '%s\n' "$uuid"
