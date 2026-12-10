#!/usr/bin/env bash
# 灵犀拼音 Windows 前端构建（W2 阶段）。
# 工具链：用户级 MinGW-w64（D:\dev\tools\mingw64，免管理员），
# 可用 MINGW 环境变量覆盖；MSVC 化迁时替换本脚本（AI_PLAN-WIN.md W2-0）。
# 产物静态链接（-static）：TIP 会被任意宿主进程加载，不得依赖非系统运行库。
set -euo pipefail
cd "$(dirname "$0")"

MINGW_BIN="${MINGW:-/d/dev/tools/mingw64/bin}"
CXX="$MINGW_BIN/g++.exe"
FLAGS=(-O2 -std=c++17 -Wall -Wextra -static)

mkdir -p build
# TIP DLL 被宿主进程加载时无法原地重链——先链到 .new 再重命名替换
#（被加载的 DLL 可改名；新起的进程加载新文件）
"$CXX" "${FLAGS[@]}" -shared -o build/lingxi-tip.new.dll tip.cpp lxjson.cpp \
  -lole32 -loleaut32 -luuid -lgdi32
if [ -f build/lingxi-tip.dll ]; then
  rm -f build/lingxi-tip.old.dll
  mv build/lingxi-tip.dll build/lingxi-tip.old.dll || true
fi
mv build/lingxi-tip.new.dll build/lingxi-tip.dll
"$CXX" "${FLAGS[@]}" -o build/regtip.exe regtip.cpp \
  -lole32 -loleaut32 -luuid -lgdi32

echo "build OK:"
ls -la build/ | grep -v '\.old\.dll'
