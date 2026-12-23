# 开发指南

> 目标：改一个功能时知道**改哪、怎么验、别踩什么坑**。架构细节见
> [ARCHITECTURE.md](ARCHITECTURE.md)，安装/部署见 [INSTALL.md](INSTALL.md)。

## 1. 环境与命令

```bash
cd ~/lingxi
export PATH="$HOME/.cargo/bin:$PATH"

# Rust
cargo build --release
cargo test

# addon（已配置过 addon/build；新克隆先 cmake -S addon -B addon/build -G Ninja）
cmake --build addon/build
(cd addon/build && ctest --output-on-failure)

# CLI 冒烟（ROADMAP §3.3 诊断/§3.4 自检；旧 lingxi CLI 已退役——冻结产物与生产引擎脱节）
./target/release/lingxi-server diagnose shijian 10
./target/release/lingxi-server --check
./target/release/lingxi-server --version

# 一键构建/安装（用户级 ~/.local；会改环境/扩展并重启 fcitx5）
bash scripts/install.sh
bash scripts/install.sh --no-restart

# 语音运行时（可选，用户级；不 sudo）
bash scripts/install-voice.sh --cuda   # 首次编译 whisper.cpp CUDA（3–8 分钟）
bash scripts/install-voice.sh --check
```

依赖：Rust toolchain、`cmake`、`ninja-build`、`libfcitx5core-dev`、`fcitx5-extra-utils`。
**安装系统包需要 sudo，由主人手动执行；agent 不跑 sudo。**

## 2. 部署模型（先理解再改）

- 二进制：`target/release/lingxi-server` → `~/.local/bin/`（旧调试 CLI `lingxi`
  已退役，cli 包 2026-11-07 从 workspace 移除；排障用 server 的 diagnose/--check）。
- 一个共享库：`addon/build/liblingxi.so` → `~/.local/lib/fcitx5/`。
- 两个 conf：`addon/lingxi-addon.conf.in`（addon 注册，`OnDemand=False`）、
  `addon/lingxi.conf`（输入法条目，`Configurable=True`）→ `~/.local/share/fcitx5/`。
- **只装 addon 不装 server 会留下旧二进制**。2026-11-01 实测旧 server 指向已删除的
  `/usr/lib/windinput`，重启后只剩 1–2 个候选。用 `scripts/install.sh` 一起装。
- 改 addon 后必须重启 fcitx5；改 server 后 kill 旧进程让 addon 重新拉起；
  改 kimpanel 扩展后需注销重登（GNOME 50 缓存 ES 模块与 metadata）。
- 语音运行时/模型在 `~/.local/share/lingxi/voice/`（`cuda/` 是 CUDA 编译产物
  ——唯一本地形态，2026-11-22 起移除 CPU 能力；`bin/whisper-cli-cuda` 是自检/
  排障包装（2026-11-15 server 侧 CLI 兜底退役后不再被 server 调用），
  `voice.json` 只记模型路径，由 `start-whisper-server.sh` 读取）。
  换模型重跑 `install-voice.sh --cuda`；不要手改包装脚本。
- 语音识别常驻：`scripts/start-whisper-server.sh`（桌面
  「灵犀语音LLM」双击弹菜单启停）；CLI 兜底层已退役，server 挂掉语音走云端识别链。
- 本地大模型：4B @ :8080，
  `scripts/start-llama-ab.sh`（gpu-gate）；
  桌面「灵犀输入法 LLM」快捷方式双击弹菜单（`menu` 子命令）。
  35B 回滚走 Qwen3.6 桌面开关 `~/models/Qwen3.6-35B-A3B.sh`（同 :8080，
  已运行 8080 时不重复启动；原 `scripts/start-llama-input.sh` 已于 2026-11-22 精简轮删除）。
- 改 `addon/lingxi-addon.conf.in` 后要 `cmake --install addon/build` 才会更新
  `~/.local/share/fcitx5/addon/lingxi.conf`。
- 设置界面（2026-12-24，`settings/`）：`lxconf.py`（逻辑层，纯标准库）+
  `lingxi-settings.py`（GTK4+libadwaita）拷贝部署到 `~/.local/lib/lingxi-settings/`，
  启动器 `~/.local/bin/lingxi-settings`（fcitx5 配置工具 ExternalOption 与桌面
  入口都拉它）；desktop 落 `~/.local/share/applications/org.lingxi.Settings.desktop`。
  无头自检 `lingxi-settings --dry-run`（只读，key 打码，install.sh 第 5 步会跑）。

## 3. 加一个新功能：推荐顺序

1. **写清行为与不变量**：用户看到什么、键位、失败降级、是否影响按键延迟。
   参考 [ARCHITECTURE.md](ARCHITECTURE.md) §11。
2. **判断改哪一层**：
   - 词典/切分/排序/学习 → `core/`（先加单测）；
   - 新 IPC 字段/op、AI、学习落盘 → `server/`（协议保持向后兼容）；
   - 键位/候选表/分页/面板/preedit → `addon/`；
   - 语音面板/指示器/样式 → `patches/` + `scripts/apply-kimpanel-patch.sh`；
   - 部署/环境 → `scripts/install.sh` + `INSTALL.md`。
3. **协议**：新字段可选、未知键跳过纪律兜旧响应；无 `input` 的 commit 按语音
   处理（不打点不学习，2026-11-05 语音文本不落盘定案；不做旧版 addon 兼容）。
4. **测试**：
   - Rust 单测覆盖纯逻辑（排序/过滤/计数/解析）；
   - ctest 覆盖 JSON/IPC；
   - E2E 覆盖真实链路（按键→候选表→commit→server 打点）；
   - 手工/D-Bus 探针覆盖 fcitx5/扩展层（尤其 UI 行为）。
5. **部署并实机验证**：`scripts/install.sh` → fcitx5 重启 → 实机打字；
   扩展/环境改动注销重登。
6. **文档**：架构/行为变更改 `ARCHITECTURE.md` 或 `USAGE.md`；待办/技术债更新
   `ROADMAP.md`；**过程与验收证据写进提交信息**（CHANGELOG 已于 2026-11-29
   退役为 git log 指针；`history/` 归档机制 2026-11-22 已废）。
   **撤除/改基线轮**须全库扫旧数字与旧措辞，固定三落点必查：README 正文、
   INSTALL（含 §6/§8）、docs/README.md 快照——A13/A14 撤除轮均在此三处漏网
   （FEATURES/ROADMAP 反而更新了），2026-11-29 复核轮补扫定例。

### 各层改动清单（速查）

| 改动 | 必改 | 必测 |
|---|---|---|
| 新键位/候选行为 | `addon/lingxi-addon.cpp`；win 前端 `win/pime/lingxi-module/ime_lingxi.py` | 实机 + E2E 相关段；不与 Ctrl/Alt/Super 冲突 |
| 新协议字段/op | `server/src/protocol.rs`、`addon/lxjson.*`、`ipc_client.*` | Rust 单测 + ctest + E2E 兼容段 |
| 新环境变量 | `server/src/*` 的 `Config::from_env` | 单测 + E2E 用独立 env/缓存文件 |
| 词典/排序 | `core/src/engine.rs`/`dict.rs` | `cargo test` + `lingxi-server --check`（M1 用例）+ 回归 E2E |
| 学习规则 | `server/src/learn.rs` + `core` 学习层 | 单测（封顶/衰减/过滤）+ E2E 学习段 |
| AI | `server/src/local_llm.rs` + `protocol.rs`（A9 重排；enhance.rs 已随 2026-11-28 A14 撤除） | Rust 单测（重排落位/熔断/缓存）+ E2E A9 段（:8080 在线口径） |
| 语音 | `server/src/voice.rs` + `protocol.rs`、`addon/lingxi-addon.cpp`、`ipc_client`/`lxjson`、`scripts/install-voice.sh` | Rust 单测（假录音/ASR/LLM）+ ctest + E2E 语音段 + `install-voice.sh --check`（GPU） |
| 语音面板/扩展 | `patches/`、`scripts/apply-kimpanel-patch.sh`、已装 `panel.js` | 注销重登后人工看；`node --check`/`gjs` 语法 |
| 设置界面 | `settings/lxconf.py`（逻辑；conf 读写语义对齐 server/win）+ `settings/lingxi-settings.py`（GTK4 UI） | `python3 settings/test_lxconf.py`（33 项）+ `--dry-run` 对真实配置预演 + 实机目检；改链/清单语义时两端对照（win `edit-llm-config.ps1` 同函数） |
| 部署/环境 | `scripts/install.sh`、`INSTALL.md` | 新会话重登验证（默认 IM/指示器/Chrome） |

## 4. 测试矩阵

| 层 | 命令/方式 | 覆盖 |
|---|---|---|
| 引擎单测 | `cargo test` | 音节、beam、排序、学习覆盖、缩写、空串、候选质量过滤（ROADMAP §3.3：双单字惩罚/阈值/池级豁免/边剪枝保护）、撇号分音节（R9：强制切分/尾部撇号不断流/学习键规范化〔2026-12-09 拍板保撇号
独立键，ROADMAP #9〕，M1 16 条含 xi'an→西安）、模糊音（R9：s/sh 命中/默认关零漂移/精确恒压模糊/zhongg 双态/学习条目模糊可达）、候选不修剪（2026-12-04：词库层全收排前/弱词在学习首位下存活/单音节全量/溢出含学习提权·字频 0 排除/块取 beam 幸存者不被生僻字挤变形/墙·模糊音·双拼 raw_len/质量关旧序） |
| 协议/学习/AI/语音单测 | `cargo test` | 请求解析、A9 重排落位、计数/衰减/原子写、语音状态机/清洗/整理回退/编辑改写校验、诊断只读播种（续写/记忆用例已随 2026-11-28 A14 撤除退役） |
| addon 单测 | `cd addon/build && ctest` | lxjson（含 `\uXXXX`/代理对、health 握手解析）、IPC 全链路/断线 |
| 端到端 | `python3 scripts/e2e_ibus_test.py --respawn` | 真实 fcitx5+kimpanel+D-Bus；:8080 在线全量口径（离线时段数动态减少；续写/P0a/P2/N1/N4 段已随 A14 摘除——现含语音/A9 重排/长音频分流 + R9 撇号 xi'an→西安 + A12 逐字确认 + A17–A24/#24 V 态键驱与左 Ctrl 双击语音适配；状态文件全隔离，跑前无需备份；当前基线见 README/AGENT-DOC-RULES） |
| 配置专项 | `python3 scripts/e2e_c1_config_test.py` | addon SocketPath/ServerCommand 生效/删除恢复（2026-12-24 起先备份主人 conf、收尾恢复——conf 是「主人会改的文件」） |
| 设置界面单测 | `python3 settings/test_lxconf.py` | 清单/使用分离：迁移重建（节名合并、本地兜底占位）、双链生成、外部守卫、extra 校验、input.conf 读写回路（CRLF/BOM/别名/同键多行）、voice.json/addon conf/local-llm.conf 保其余行、0600 权限 |
| 候选诊断 | `lingxi-server diagnose <拼音> [N]` | 层（词库/组合，2026-12-04）/beam 路径分数/词·单字边构成/逐边权重（真实词库+学习状态，只读） |
| 手工 | `lingxi-server diagnose <拼音>`、实机打字、D-Bus 探针 | UI/键位/扩展/真实应用 |
| 语音 GPU | `install-voice.sh --check`、`nvidia-smi`、真实 WAV | CUDA 后端/显存/延迟（E2E 用假 ASR，不覆盖 GPU） |

**E2E 的代价**：它会短暂 kill/重启 server、用假 LLM 替换。学习/打点
两个状态文件全程走 `/tmp` 隔离文件（`LINGXI_LEARNED_PATH`/`LINGXI_LOG_PATH`，
ROADMAP §3.1；原记忆/增强缓存两项已随 2026-11-28 A14 撤除出清），
**不碰主人真实数据，跑前无需备份**。

### 测试数据安全

- 隔离由 `restart_server(isolate=True)`（默认）自动注入；脚本另把隔离变量写进
  自身 `os.environ`，`lingxi-server learn-status` 等 CLI 离线子命令同享。
- 两处原“pkill → addon 自动拉起”段改为显式 `restart_server()`——addon 拉起的
  server 继承 fcitx5 真实环境，隔离路径无法注入（fork/exec 不带参数/env 改写），
  E2E 不再覆盖“自动拉起”本身，覆盖“死亡 → 重连 → 恢复打字”。
- 结尾 `restart_server(isolate=False)` 恢复生产形态（状态文件回到真实路径）。
- 验收口径：跑完整 E2E 前后 `~/.local/state/lingxi/learned.dict.yaml`、
  `~/.local/state/lingxi/commits.log`
  `sha256sum` 逐一对比，字节不变。

## 5. 排障手册

### 5.1 先确认“哪一层坏了”

| 症状 | 先查 | 常见原因 |
|---|---|---|
| 完全没候选/字母直接上屏 | `CurrentInputMethod`、`DebugInfo`、addon 是否加载 | 输入法组没切到 lingxi；IM 条目/加 addon 未加载；应用没连 fcitx5 |
| 只有 0–1 个候选 | `lingxi-server` 二进制路径、启动日志、`strings` 词库路径 | 旧 server 指向已删词典；`OnDemand/词库` 配置错 |
| 默认不是灵犀 | fcitx5 输入法组顺序 + `profile` | keyboard-us 排第一；改 `DefaultIM` 不够，把 lingxi 排第一 |
| 顶栏无指示器/候选窗变 classicui | `CurrentUI`、`gnome-extensions info` | kimpanel metadata 缺 `user`；扩展未激活 |
| 有 preedit 但候选不显示 | `CurrentUI`、`SetLookupTable` 监控 | kimpanel 未持有；候选表构建异常 |
| AI 重排没生效（第 2 位没换词） | query 响应 `rerank` 状态、local-llm.conf、`llama-server :8080` | LINGXI_LOCAL_AI=0；llama-server 未启动；候选数/音节数不达门槛（原「⇥ 续写」排障行已随 2026-11-28 A14 撤除）。注：面板自 2026-11-29 起**不再显示 AI↑ 标记**（展现与 win 一致），重排生效与否看第 2 位是否换词/server `rerank` 状态 |
| 左 Ctrl 双击没反应/语音失败 | `install-voice.sh --check`、server 日志、`pactl list short sources` | ASR 未装/模型缺失；默认麦克风静音；server 旧二进制；addon 配置 `VoiceCtrlDouble=false` 或 `VoiceHotkey` 未配/格式错 |
| 学过的词不生效 | `learn-status`、`learned.dict.yaml` | 输入不可切分被过滤；E2E 清过；缓存旧 |
| Chrome 不弹候选 | 会话 `GTK_IM_MODULE` / `gtk-im-module` | GTK 应用缺 IM 环境；需重开应用 |

### 5.2 常用命令

```bash
# fcitx5 进程 / 日志
pgrep -a -x fcitx5
journalctl --user -b --no-pager | grep -iE 'fcitx|lingxi' | tail -50

# 当前 IM / UI / 输入上下文 / 组
python3 - <<'EOF'
import gi; gi.require_version("Gio","2.0")
from gi.repository import Gio
b=Gio.bus_get_sync(Gio.BusType.SESSION,None)
for m in ("CurrentInputMethod","CurrentUI","State","DebugInfo","AvailableInputMethods"):
    print(m, b.call_sync("org.fcitx.Fcitx5","/controller","org.fcitx.Fcitx.Controller1",m,None,None,Gio.DBusCallFlags.NONE,3000,None).unpack())
EOF

# fcitx5 重启（授权路径；不要动 fcitx5-live）
# 普通代码/配置重载用 Restart 即可；改 DefaultIM/profile 必须走 INSTALL §5
# 三步（Exit → 改 profile → CurrentUI 拉起）——Restart 退出时把内存态写回 profile
gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
  --method org.fcitx.Fcitx.Controller1.Restart

# 直接查 server（绕过 addon）
python3 - <<'EOF'
import socket, json
s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM); s.settimeout(3)
s.connect("/run/user/1000/lingxi.sock")
s.sendall(b'{"op":"query","input":"lingxi","limit":50}\n')
b=b""
while not b.endswith(b"\n"): b+=s.recv(65536)
print(json.loads(b))
EOF

# 抓 kimpanel 候选表（v2 是方法调用，不是信号）
dbus-monitor --session "type='method_call',interface='org.kde.impanel2'"

# 扩展状态 / session-modes
gnome-extensions info kimpanel@kde.org
gdbus call --session --dest org.gnome.Shell.Extensions \
  --object-path /org/gnome/Shell/Extensions \
  --method org.gnome.Shell.Extensions.GetExtensionInfo kimpanel@kde.org

# 学习状态/清空（会清个人学习）
~/.local/bin/lingxi-server learn-status
~/.local/bin/lingxi-server learn-clear
```

### 5.3 D-Bus 探针模板

测“新输入框默认什么 IM、按键是否进组合态”：

```python
import time, gi
gi.require_version("Gio","2.0")
from gi.repository import Gio, GLib
b=Gio.bus_get_sync(Gio.BusType.SESSION,None)
def call(d,p,i,m,params=None):
    return b.call_sync(d,p,i,m,GLib.Variant(*params) if params else None,None,
                       Gio.DBusCallFlags.NONE,5000,None).unpack()
IBUS="org.freedesktop.IBus"; IC="org.freedesktop.IBus.InputContext"
ic=call(IBUS,"/org/freedesktop/IBus",IBUS,"CreateInputContext",("(s)",("probe",)))[0]
call(IBUS,ic,IC,"SetCapabilities",("(u)",(0b1111,))); call(IBUS,ic,IC,"FocusIn")
call(IBUS,ic,IC,"SetCursorLocation",("(iiii)",(100,100,10,20)))
time.sleep(.4)
print(call("org.fcitx.Fcitx5","/controller","org.fcitx.Fcitx.Controller1","CurrentInputMethod"))
for ch in "nihao":
    print(ch, call(IBUS,ic,IC,"ProcessKeyEvent",("(uuu)",(ord(ch),0,0))))
```

注意：创建 IC 后若当前 IM 是 keyboard-us，用 `Controller1.SetCurrentIM` 切一下
（IBus 假 IC 在创建时不一定绑定当前 IM）；真实应用里新 IC 应继承组默认。

## 6. 常见坑（按踩坑频率）

1. **GNOME 50 会话内换不掉扩展 JS/metadata**：`gnome-extensions disable/enable`
   不重读 ES 模块与 session-modes；必须注销重登。改 `panel.js`/metadata 后不要
   以为重启 fcitx5 就生效。
2. **扩展 JS 的运行时 API 只会在注销后暴露**（2026-11-01 事故）：`node --check`
   只查语法，查不出枚举/命名空间错误——`Clutter.EllipsizeMode` 不存在（属
   `Pango.EllipsizeMode`，`WrapMode` 同理），构造函数里抛 TypeError 会让整个
   kimpanel 扩展 ERROR、fcitx5 掉回 classicui。预防：新用的 gi 枚举先用
   `gjs -c "print(imports.gi.Pango.EllipsizeMode.NONE)"` 验证存在（Clutter
   typelib 独立 gjs 里没有，只能查 Pango 等纯库），并对照 panel.js 现有用法；
   出错后 `journalctl --user -b _COMM=gnome-shell | grep "JS ERROR"` 拿堆栈。
3. **session-modes 必须同时有 `user` 和 `unlock-dialog`**：只写 unlock-dialog 会让
   扩展在普通会话状态 `INITIALIZED`、不导出 `org.kde.impanel`，fcitx5 掉回 classicui。
4. **默认 IM 由组内第一项决定**：profile 的 `DefaultIM=lingxi` 不够；组里
   `keyboard-us` 在前时新 IC 默认仍是键盘。把 lingxi 排第一并重启。
   退出时还会把激活的 IM 写回 `DefaultIM`（见 INSTALL.md §5 修复三步）。
5. **旧 server 二进制**：`~/.local/bin/lingxi-server` 可能指向已删词典；用
   `strings ... | grep cn_dicts` 看路径，用 `scripts/install.sh` 一起装。
6. **GTK_IM_MODULE**：只设 QT/XMODIFIERS 不够；GTK/Chrome 需要
   `GTK_IM_MODULE=fcitx`（或 `gtk-im-module=fcitx`），且要重开应用/重登。
7. **E2E 学习数据**：已隔离（ROADMAP §3.1）——学习/打点两文件走 `/tmp`
   隔离文件（原记忆/增强缓存已随 2026-11-28 A14 撤除），跑前无需备份；learn-clear 只清隔离文件。
8. **组里可能有 windinput 等同源引擎**：行为像灵犀，会骗过“打点/候选”判据；
   切完必须断言 `CurrentInputMethod == "lingxi"`。
9. **`pkill -f lingxi-server` 会自杀**：用 `pkill -x`。
10. **cp 部署可能 ETXTBSY**：实机打字会立刻拉起 server，`cp` 覆盖二进制报“文本文件忙”；
   重试/先 pkill。
11. **E2E 段间残留组合态**：每段收尾 Escape，否则下一段输入会拼接、学习脏数据。
12. **kimpanel 把 comment 拼进 text**：server 裸响应里 comment 是独立字段，历史上经
    kimpanel 模块拼进 UI 渲染串（AI↑ 显示形态；2026-11-29 起 addon 不再下发
    comment、渲染串已无注记，E2E 渲染断言=texts 不含 AI↑）——sock 层与渲染层
    分开断言，探测器别混用。
13. **扩展状态 INACTIVE 先查锁屏**：锁屏会卸载扩展（unlock-dialog 修复前），
    E2E 大面积假失败。
14. **XIM 登录竞态**：fcitx5 可能早于 Xwayland，XIM 首次打开失败；GTK/Qt 的 IM 模块
    通常不受影响；需要 X11 输入时可重启 fcitx5。
15. **假 LLM/缓存串台**：不同候选数场景要各自缓存文件或先删缓存；负缓存/熔断态不落盘。
16. **改 conf 后被 fcitx5 内存态覆盖**：改 `~/.config/fcitx5/conf/*` 后直接重启可能被
    读回；用 `Controller1.ReloadAddonConfig` 或改完确认再重启。
17. **语音录音只 kill 直接子进程不够**：`parec` 外面套了 shell 时，孙进程会继续持有
    stdout，reader `join` 卡死；必须 `setsid` 独立进程组并整组结束（`voice.rs` 已做）。
18. **语音测试不要依赖真实麦克风**：单测/E2E 用 `LINGXI_VOICE_RECORD_CMD` 注入
    16k/mono/s16le raw；真实回环用 PipeWire null-sink monitor（见 [VOICE.md](VOICE.md) §6）。
19. **whisper.cpp CUDA 编译**：`nvcc` 不在 PATH 时要显式传
    `-DCMAKE_CUDA_COMPILER`。**源码必须用 GitHub 官方 release 包**——Ubuntu
    dfsg 重打包 1.9.x 起剥离了内联 vendor 的 ggml，`add_subdirectory(ggml)`
    必失败（"缺 JS 模板"是 1.8.3 时代的旧形态，官方包自带该文件）。
    1.9.x 库产物统一在 `build-cuda/bin/`（1.8.x 分散在 src/ 与 ggml/src/，
    install-voice.sh 拷贝段已随版本适配）。CUDA 13.1 + whisper.cpp 1.9.5
    （内联 ggml 0.26.0）已验证（2026-11-22）；换 CUDA 大版本要重测。

## 7. 代码风格与提交

- 注释写“为什么”，尤其是实测反直觉的决策；不要只写“做什么”。
- 协议向后兼容是活契约，保留（未知键跳过/缺省字段成本≈0）；升级期 shim 则过期
  即拆——不为历史版本留运行时兼容分支，数据格式变更写一次性迁移器（A6 定案，2026-11-06）。
- 新增行为尽量用配置/环境变量，默认值维持旧行为。
- 一个改动一个主题；提交信息用中文、写清验证（轨迹用 `git log` 查）。
- 改完同步文档；验收证据直接写进对应设计文档或提交信息（`history/` 归档机制已废，2026-11-22）。

## 8. 相关历史记录

> 原 `docs/history/` 目录已于 2026-11-22 移除；下列文件在 git 历史中可查
> （`git show <commit>:docs/history/<文件>`）。

- M1 打分/性能：`history/PROGRESS.md`、`history/HANDOVER.md`
- M2 addon/IPC/标点/调试：`history/M2-PROGRESS.md`
- M3/M3.5 LLM/行带/时序：`history/M3-PROGRESS.md`
- M4 学习：`history/M4-PROGRESS.md`
- P3 分页/标点面板/缩写/衰减/配置：`history/P3-PROGRESS.md`
- 2026-11-01 修复/重启回归：`history/REPORT.md`
