#!/usr/bin/env bash
# Build PIME 1.3.0-stable PIMETextService.dll (x64) from source with MSVC.
# Requires: VS2022 BuildTools (VCTools workload + Win11 SDK 26100),
#           CMake >= 4.x at /d/dev/tools/cmake-bin (or cmake on PATH).
# Local patches in patches/*.patch are applied:
#   pime-*.patch    -> root repo (PIMETextService/, CMakeLists.txt, ...)
#   libime2-*.patch -> inside the libIME2 submodule
# Currently: pime-1.3.0-lingxi.patch = single consolidated fork patch
# (2026-12-08 合并自旧 5 件套；每 hunk 唯一归属——旧集跨补丁重复 hunk
# 叠 glob 字母序 + git apply 整补丁全有全无 + 失败静默 skip，全新 clone
# 会静默丢掉管道改名/DPI 修复整块): launcher-less CMake (_WIN32_WINNT=0x0A00),
# Lingxi pipe rename + 3s bounded retry, caretRect attach, DPI-aware icon/UI
# (PMv2 + YaHei/CLEARTYPE)。libIME2 PMv2 窗口/缩放补丁独立留单件。
set -euo pipefail
SRC="${PIME_SRC:-D:/dev/lingxi/win/pime-src}"
CM="/d/dev/tools/cmake-bin/cmake-4.4.5-windows-x86_64/bin"

[ -d "$SRC" ] || git clone --depth 1 --branch v1.3.0-stable \
  https://github.com/EasyIME/PIME "$SRC"
cd "$SRC"
git submodule update --init --depth 1 libIME2 jsoncpp

# 三态套用纪律（2026-12-08 复核轮定案）：可套→套；逆向可套=已应用→放行
# （重跑幂等）；两头都不行=树态未知（半套/上游漂移/EOL 污染）→硬退。
# 旧写法 `|| echo skip` 把总体失败静默放行——全新 clone 会无声产出连不上
# 后端的 DLL（管道名留在 Launcher），8a66491 病灶清单里该项只治了一半。
apply_patch() {
  local p="$1" name
  name="$(basename "$p")"
  if git apply --check "$p" 2>/dev/null; then
    git apply "$p" && echo "patch applied: $name"
  elif git apply --check -R "$p" 2>/dev/null; then
    echo "patch already applied: $name"
  else
    echo "FATAL: $name neither applies nor is applied; tree state unknown" >&2
    exit 1
  fi
}

for p in "$SRC/../pime/patches/"*.patch; do
  [ -e "$p" ] || continue
  if [[ "$(basename "$p")" == libime2-* ]]; then
    (cd "$SRC/libIME2" && apply_patch "$p")
  else
    apply_patch "$p"
  fi
done

export PATH="$CM:$PATH"
cmake -S . -B build64 -G "Visual Studio 17 2022" -A x64 \
  -DCMAKE_POLICY_VERSION_MINIMUM=3.5
cmake --build build64 --config Release --target PIMETextService

echo "DLL: $SRC/build64/PIMETextService/Release/PIMETextService.dll"

# x86 DLL for 32-bit apps (registered via SysWOW64 regsvr32); PIMELauncher is
# retired -- python pipe_server.py serves the IME pipe directly, the C++
# launcher/libuv targets are removed from the forked root CMakeLists.
cmake -S . -B build32 -G "Visual Studio 17 2022" -A Win32 -DCMAKE_POLICY_VERSION_MINIMUM=3.5
cmake --build build32 --config Release --target PIMETextService
echo "DLL x86: $SRC/build32/PIMETextService/Release/PIMETextService.dll"
# 免提权部署：拷到 C:\Users\Public\lingxi\PIMETextService.dll 并保证
# HKCU\Software\Classes\CLSID\{35F67E9D-...}\InprocServer32 指向它
# （HKCU 影子优先于 HKLM，AppContainer 进程可读 Public）
