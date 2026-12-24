# 安装与部署

> 目标机器：Ubuntu 26.04 / GNOME 50 / Wayland / fcitx5 5.1.19。
> 用户级安装到 `~/.local`，不写系统目录、不 sudo。**系统依赖的安装由主人手动做。**

## 1. 前置依赖

```bash
sudo apt install -y cmake ninja-build libfcitx5core-dev fcitx5-extra-utils
# Rust：已有 ~/.cargo/bin 时跳过；否则按 rustup 官方方式安装
```

可选：本机 `llama-server`（代码默认 `127.0.0.1:8080`）用于逐键重排（A9）与语音整理
（LLM 续写已于 2026-11-28 撤除，见 FEATURES §4 A14）；
现役部署为 4B 实例 @ **:8080**（见 §3.2）。没有也能用纯词库。
可选：语音输入另需 whisper.cpp 运行时 + 中文模型；用 `scripts/install-voice.sh`
用户级安装（不 sudo，见 §3.1），录音需要 `parec`（PipeWire/Pulse）或 `arecord`。
设置界面（2026-12-24「灵犀输入法设置」）依赖 `python3-gi` + `gir1.2-gtk-4.0` +
`gir1.2-adw-1`——Ubuntu 桌面版预装，无额外步骤。

## 2. 词典

当前系统词典目录默认 `~/.local/share/lingxi/cn_dicts/`（`core/src/config.rs` 定义；
可用环境变量 `LINGXI_DICT_DIR` 覆盖）。**词库实体在 `/mnt/SSD/lingxi-dicts/`**
（与源码真身 `/mnt/SSD/lingxi` 平级，方便两机复制；2026-12-06 起，
原路径是指向它的符号链接——与 Windows 端 junction → `D:\dev\lingxi-dicts`
同构，见 [WINDOWS.md](WINDOWS.md) §9）。**现役为词库 v3 两文件**
（2026-12-04 清洗后 1,898,783 条；v2 两文件换装/回滚见 §2.1，v3 清洗/重放见 §2.2）：

```text
~/.local/share/lingxi/cn_dicts/
  core.dict.yaml  community.dict.yaml
```

加载顺序（高→低，同 (词,音节) 先加载者优先）：`data/overrides.dict.yaml`
（编译期仓库路径） → core（含 learned/overrides 固化层，优先级高于 community） →
community。文件缺失会跳过，但**一个系统词典都不在时 `load_engine` 会直接报错**
（2026-11-01 加的守卫，避免“只加载覆盖词典却静默半残”）。个人层
learned（`~/.local/state/lingxi/learned.dict.yaml`）运行时继续叠加。

换机/换路径时设 `LINGXI_DICT_DIR` 指向新词典目录（放 environment.d 登录生效），
无需改代码重编；`OVERRIDE_DICT` 用 `CARGO_MANIFEST_DIR` 相对定位，
仓库移动会自动跟随。

### 2.1 词库 v2 换装/回滚（2026-11-22，原 DICT-V2-DEPLOY.md 并入；win 侧已上线）

包内容：core.dict.yaml + community.dict.yaml（8 文件合并去重 + 坏音节剔除
+ learned/overrides 固化快照；2,272,769 条；搜狗协议限个人自用勿外传）。

1. 停服务：`pkill -x lingxi-server`（ibus/addon 会自动重拉）
2. 备份：`cp -a ~/.local/share/lingxi/cn_dicts ~/.local/share/lingxi/cn_dicts.pre-v2.bak`
3. 换装：
   `tar xzf lingxi-dicts-v2.tar.gz -C ~/.local/share/lingxi/cn_dicts/`
   `cd ~/.local/share/lingxi/cn_dicts && rm -f 8105.dict.yaml base.dict.yaml ext.dict.yaml tencent.dict.yaml others.dict.yaml corrections.dict.yaml 41448.dict.yaml sogou_extra.dict.yaml`
4. 源码：merge win-main 取 core/src/config.rs（SYSTEM_DICTS 已收敛 2 文件；
   按 2026-11-20 定案 core 取 win 版）→ `cargo build --release` → 部署 server
5. 验证：`lingxi-server --check`（期望 2,272,769 条 + M1 16/16）；冒烟
   shijian→时间 / rencaiyitihua→人才一体化 / wangzherongyao→王者荣耀
6. 回滚：还原 cn_dicts.pre-v2.bak + 旧 exe（恰一代）。**注：本机 v1 备份
   已于 2026-11-22 经主人定案删除**（v2 部署验证后保险解除）——如需回退
   8 文件 v1 布局，用 `scripts/dict_tools/` 三脚本重新生成

### 2.2 词库 v3 清洗（2026-12-04，两机已重放）

以 v2 在役词库为基准跑 `scripts/dict_tools/clean_dicts.py --apply`（确定性规则，
两机各跑一次即一字不差；默认 dry-run 只出报告）。内容：community 搜狗层整层
撤除（34.9 万独有词 = 小说标题/机构全称/店名/4 字截断碎片/人名，权重是伪频率
——候选池排序错乱根因；术语/地名/菜名 base/ext 已覆盖）；core 删人名/破句/
书影名/标题/歌词/机构全称/长句 24,407 条（规则边界 2026-12-04 分层抽样复核，
人名口径 = 主人「人名也删」定案；学习词 weight>=100000 恒保留）。v2 2,272,769
→ **v3 1,898,783 条**。

1. 停服务 → 备份 `cp -a cn_dicts cn_dicts.pre-v3-1204.bak`
2. `python3 scripts/dict_tools/clean_dicts.py --apply`
3. 验证：`lingxi-server --check`（期望 1,898,783 条 + M1 16/16；`--check` 含
   overrides 计数显示 1,898,784）；冒烟
   shijie→世界（v2 被小说名 十姐/弑戒 挤占）、zhongdian→重点（中典 出池）
4. 回滚：还原 cn_dicts.pre-v3-1204.bak。删除清单 `cn_dicts/clean_removed_v3.tsv`
   （分类目全量，可复核）。

## 3. 一键安装（推荐）

```bash
cd ~/lingxi
bash scripts/install.sh
```

它会：

1. `cargo build --release`，安装 `lingxi-server` 到 `~/.local/bin/`（旧调试
   CLI `lingxi` 已退役，装时会顺带清走历史残留）；
2. 配置/构建 addon（首次用 cmake+ninja），安装到
   `~/.local/lib/fcitx5/` + `~/.local/share/fcitx5/{addon,inputmethod}/`；
3. 写 `~/.config/environment.d/90-input-method.conf`（GTK/Qt/XMODIFIERS 等）；
4. 设 `gsettings org.gnome.desktop.interface gtk-im-module fcitx`；
5. 跑 `scripts/apply-kimpanel-patch.sh`（装语音面板+剥行带补丁+顶栏「中」左键
   直开灵犀设置+session-modes，见 §6）；
6. `pkill -x lingxi-server` + D-Bus `Controller1.Restart` 重启 fcitx5
   （仅当要改 `DefaultIM`/profile 时不用 Restart，改走 §5 修复三步——
   Restart 退出时会把内存态写回 profile）。

`--no-restart` 只安装、不动运行中的 fcitx5。

**重要：environment.d 和 GNOME 扩展 metadata 在登录时读取，装完必须注销重登一次**
（不是重启系统）。只重启 fcitx5 只能让 addon/server 代码生效，不能修复
“默认不是灵犀/没有指示器/GTK 应用不连输入法”这类登录期配置。

### 3.1 语音输入运行时（可选，用户级）

```bash
cd ~/lingxi
bash scripts/install-voice.sh --cuda   # 编译 CUDA whisper（本机 CUDA 13.1；唯一本地形态）
bash scripts/install-voice.sh --check  # 自检运行时/模型/录音后端
```

- 只写 `~/.local/share/lingxi/voice/`，不安装系统包、不写 `/usr`；
- CUDA 版会下载 whisper.cpp 源码并用本机 `nvcc` 编译（首次约 3–8 分钟），
  产物在 `voice/cuda/`；不修改 llama.cpp；
- 录音后端优先 `parec`（PipeWire/Pulse），回退 `arecord`；
- CUDA 默认 `ggml-large-v3-turbo-q5_0`（≈547MB）；
- 装完不需要注销重登；`pkill -x lingxi-server` 让新版 server 带语音配置启动。
- 默认输入设备静音时语音会明确报错；用 `LINGXI_VOICE_RECORD_DEVICE` 指定设备。
- 细节（配置/显存/模型/排障）见 [VOICE.md](VOICE.md)。

### 3.2 本机大模型（4B @ :8080）

现役部署：**Qwen3.5-4B-UD-Q4_K_XL + MTP @ :8080**，同时服务逐键重排（A9）与
语音整理（LLM 续写已随 2026-11-28 A14 撤除）。**接口为准：:8080 在线=重排
生效、语音链的本地节在场；不在线=重排该键无重排（打字不受影响）、语音整理/
转写自动走云端兜底链（见 USAGE §4 与 VOICE.md）；启停方式机外随时调整
（桌面开关/系统服务以实物为准，细节不入文档）**。重装后拉起：桌面快捷方式「灵犀输入法 LLM」双击弹菜单，
或 `scripts/start-llama-ab.sh menu`（给 启动/切换/停止 选项，约 3 秒就绪；
gpu-gate 门槛只认 4060 Ti 且显存 ≥4GiB）。

回滚旧 35B（仅排查用）：

```bash
~/models/Qwen3.6-35B-A3B.sh           # Qwen3.6 开关，启动 35B @ :8080
```

- 35B 形态：8K 上下文、q8_0 KV、MTP、`--n-cpu-moe 12`，显存约 **12.4GiB**，
  加载约 14 秒；与 CUDA whisper 同跑峰值约 13.4GiB（4B 形态整卡 ~3.5GiB）；
- 不杀别的 llama 模型：端口已有健康实例时只提示、不重复启动。

## 4. 手动安装（脚本不可用时）

```bash
cd ~/lingxi
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release
install -Dm755 target/release/lingxi-server ~/.local/bin/lingxi-server

# addon（首次）
cmake -S addon -B addon/build -G Ninja \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$HOME/.local"
cmake --build addon/build
cmake --install addon/build
```

然后按 §5–§7 配 fcitx5/扩展/环境，最后：

```bash
pkill -x lingxi-server 2>/dev/null || true
gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
  --method org.fcitx.Fcitx.Controller1.Restart
```

## 5. fcitx5 输入法组

`~/.config/fcitx5/profile` 里需要包含 lingxi，并**把 lingxi 放在组内第一项**：

```ini
[Groups/0]
Name=默认
Default Layout=us
# Default Input Method
DefaultIM=lingxi

[Groups/0/Items/0]
Name=lingxi
Layout=

[Groups/0/Items/1]
Name=keyboard-us
Layout=

[Groups/0/Items/2]
Name=pinyin
Layout=
```

> 实测：`DefaultIM=lingxi` 单独存在不够；新 InputContext 会按**组内第一项**初始化。
> 如果第一项是 `keyboard-us`，重启后默认就是键盘，打拼音不进组合态。
> 用 `fcitx5-configtool` 把「灵犀」拖到第一位，或直接改 profile 后重启 fcitx5。

> **重启后“默认输入法变成拼音”**（2026-11-01 实测）：fcitx5 退出时会把
> **当时内存里激活的 IM 写回 `DefaultIM=`**——重启前最后一次激活的是拼音，
> profile 就变成 `DefaultIM=pinyin`，下次登录 Ctrl+Space 激活的就是拼音
> （组内第一项是 lingxi 也拦不住）。修复顺序很关键（顺序错了会被写回覆盖）：
>
> ```bash
> gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
>   --method org.fcitx.Fcitx.Controller1.Exit        # 1. 先退出（此刻写回旧的）
> # 等 fcitx5 进程消失后：
> sed -i 's/^DefaultIM=pinyin$/DefaultIM=lingxi/' ~/.config/fcitx5/profile   # 2. 改文件
> gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
>   --method org.fcitx.Fcitx.Controller1.CurrentUI   # 3. 触发 D-Bus 激活拉起
> ```
>
> `ReloadConfig` 与 `Restart` 都不行：Restart 退出时又把内存态写回，覆盖修改。
> 预防：不要在激活着其他输入法（拼音/键盘）的状态下关机重启。
> 另外建议**把 fcitx5 自带 `pinyin` 移出输入法组**（组里只留 lingxi + keyboard-us）：
> 切换键在组内轮转，留着 pinyin 很容易切到拼音还以为灵犀失效；用 D-Bus
> `SetInputMethodGroupInfo` 移除后它会把 DefaultIM 重置成 keyboard-us，
> 再按上面三步把 DefaultIM 改回 lingxi 即可。灵犀不受 GNOME
> 「设置→键盘→输入源」管理（那里只有 xkb/ibus 项），配置入口是顶栏
> kimpanel 图标右键菜单：「灵犀输入法设置」「fcitx5 设置」（=
> `fcitx5-configtool`）「中/英切换」「重载配置」；左键单击图标=中英文
> 模式切换。

addon 注册（`~/.local/share/fcitx5/addon/lingxi.conf`）：

```ini
[Addon]
Name=Lingxi
Name[zh_CN]=灵犀拼音
Category=InputMethod
Version=0.2.0
Library=/home/<user>/.local/lib/fcitx5/liblingxi
Type=SharedLibrary
Configurable=True
OnDemand=False
```

`OnDemand=False` 让它在启动时加载，避免输入法组初始化时 lingxi 尚未注册。
输入法条目（`inputmethod/lingxi.conf`）的 `Configurable=True` 不能少，否则
配置接线不完整。

addon 配置：`~/.config/fcitx5/conf/lingxi.conf`

```ini
# 空 = 默认 $XDG_RUNTIME_DIR/lingxi.sock
SocketPath=
# 空 = 默认 ~/.local/bin/lingxi-server
ServerCommand=
```

## 6. kimpanel 扩展（语音面板/指示器/设置直开）

```bash
bash scripts/apply-kimpanel-patch.sh
```

它做四件事：

1. 装灵犀语音悬浮面板（`voicePanel.js` + 样式段 + `extension.js` 幂等挂载，
   `--uninstall` 全卸）；
2. 修 `metadata.json` 的 `session-modes`，必须是：

   ```json
   "session-modes": ["user", "unlock-dialog"]
   ```

   缺 `user` → 普通会话状态 `INITIALIZED`、扩展不激活、fcitx5 掉回 `classicui`；
   缺 `unlock-dialog` → 锁屏会卸载扩展。
3. **剥 AI 行带补丁**（2026-11-26 整句撤除、2026-11-28 续写撤除后行带无候选
   可渲染，补丁整包退役）：历史安装过的机器按锚点**外科摘除**行带代码/样式
   （两代行带形态——A-标签识别代/尾缀识别代——都认），未装过=幂等空操作；
   `patches/kimpanel-ai-band.patch` 保留入库仅作历史档案，不再参与剥除。
4. **指示器定制 v2**（2026-12-24，主人两轮拍板：一代曾把左键=拉起设置，
   旋即改「左键=中英切换，弹设置窗不合适」）：`indicator.js` 停用
   PanelMenu.Button 的 `Clutter.ClickGesture`（原机制任何点击都开关菜单），
   改接 `button-press-event`——**左键单击顶栏「中」=中英文模式切换**（经
   kimpanel `TriggerProperty('/Fcitx/lingxi-toggle-cn-en')` 触发 addon 注册
   的「中/英切换」action，与 Shift 点按同一翻转），其余按键开菜单；菜单原
   「Settings」拆双项「灵犀输入法设置」（拉起 `lingxi-settings`，未装或
   失败退回原 `Configure`）+「fcitx5 设置」（fcitx5-configtool 保底出口），
   动态输入法切换项插入偏移同步 3→4。按锚点先核后写、任一锚点缺失即报错
   不落盘；`--uninstall` 外科还原（v2/v1 双代都认）。改动 JS 需**注销重登**
   生效（见下）；配套 addon action 见 `addon/lingxi-addon.cpp`（仅 fcitx5
   重启，install.sh [3/5] 安装）。

GNOME 50 **不能在会话内替换扩展 JS/metadata**；脚本会 disable/enable 触发一下，
但真正生效要**注销重登**。重登后顶栏出现灵犀指示器（AI 行带已随 2026-11-28
A14 撤除退役，行带现役只剩语音胶囊承载）。

## 7. 会话环境（GTK/Chrome）

`~/.config/environment.d/90-input-method.conf`：

```ini
GTK_IM_MODULE=fcitx
QT_IM_MODULE=fcitx
XMODIFIERS=@im=fcitx
CLUTTER_IM_MODULE=xim
SDL_IM_MODULE=fcitx
```

再设（当前用户，持久到 dconf）：

```bash
gsettings set org.gnome.desktop.interface gtk-im-module 'fcitx'
```

只设 `QT_IM_MODULE` 不够：GTK/Chrome 会退回 Wayland 内置 IM，根本不连 fcitx5。
environment.d 在登录时读取；**改完注销重登**。当前已运行的 Chrome 需要重开窗口
（或重登）才会读到。

## 8. 安装后验证

```bash
# 1. 二进制/词典/M1 用例一键自检（ROADMAP §3.4；install.sh 收尾会自动跑）
~/.local/bin/lingxi-server --version
~/.local/bin/lingxi-server --check

# 2. 候选冒烟（ROADMAP §3.3 诊断命令；含个人学习状态，只读）
~/.local/bin/lingxi-server diagnose lingxi 5
~/.local/bin/lingxi-server diagnose shijian 3

# 3. fcitx5 可见性（D-Bus）
gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
  --method org.fcitx.Fcitx.Controller1.AvailableInputMethods | grep -o lingxi | head

# 4. 组内默认/当前 IM
#    CurrentInputMethod 在无焦点时可能是空串，点进输入框后应为 lingxi
# 5. 实机：打 lingxi → 候选 1 灵犀；PgDn/=/↓ 翻页；0 选第 10 个
# 6. A9 重排（:8080 在线时）：打词后偏好词提升到候选第 2 位（静默无标记，
#    看第 2 位是否换词；面板自 2026-11-29 起不再显示 AI↑ 标记）
# 7. 学习：选词后 lingxi-server learn-status 条目 +1；重启 server 仍生效
# 8. 语音（已安装）：左 Ctrl 双击 → 说话 →（静音 2s 自动停或单击左 Ctrl 结束）
#    → 直接上屏到当前输入位置（缺省）；「语音编辑窗 = 1」= 弹编辑窗改字，
#    Enter 上屏 / Esc 取消
bash scripts/install-voice.sh --check   # 应显示“设备: cuda / 自检通过”
nvidia-smi --query-gpu=memory.used,memory.free --format=csv,noheader   # 现役 4B+whisper 整卡约 3.5GiB（35B 回滚形态约 12.4–13.4GiB）
```

扩展/环境改动后：注销重登，再检查 `CurrentUI=kimpanel`、顶栏指示器。

## 9. 升级

```bash
bash scripts/install.sh        # 构建 + 安装 + 环境/扩展 + 重启
# 扩展/环境有改动 → 注销重登
```

只改 Rust/server 时也可 `scripts/install.sh --no-restart` 后手动重启 fcitx5。
**不要只 `cmake --install` 而漏掉 server 二进制**——2026-11-01 的“只有 1 个候选”
就是旧 server 指向已删词典导致的。

## 10. 卸载

```bash
# 1. 清学习（可选；保留个人数据则跳过）
~/.local/bin/lingxi-server learn-clear

# 2. 回退 kimpanel 补丁
bash scripts/apply-kimpanel-patch.sh --uninstall

# 3. 删二进制/addon/配置/设置界面
rm -f ~/.local/bin/lingxi ~/.local/bin/lingxi-server ~/.local/bin/lingxi-settings
rm -f ~/.local/lib/fcitx5/liblingxi.so
rm -rf ~/.local/lib/lingxi-settings
rm -f ~/.local/share/fcitx5/addon/lingxi.conf
rm -f ~/.local/share/fcitx5/inputmethod/lingxi.conf
rm -f ~/.config/fcitx5/conf/lingxi.conf
rm -f ~/.local/share/applications/org.lingxi.Settings.desktop
# 从 fcitx5 profile 的组里移除 lingxi，重启 fcitx5

# 4. 语音运行时（可选；不删也不影响纯拼音）
rm -rf ~/.local/share/lingxi/voice
rm -f ~/.local/bin/lingxi-llama-input
rm -f ~/.local/share/applications/lingxi-llama-input.desktop
rm -f "$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME/桌面")/灵犀输入法 LLM.desktop"
# 桌面开关/自启项（灵犀语音LLM 等）属机外安排、随时会调整：按实物为准，卸载时按需手删

# 5. 云端模型配置（含 API key，属个人敏感数据；不用云端才删）
rm -f "$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME/桌面")"/lingxi-cloud-llm.desktop{,.bak}
rm -f ~/.config/lingxi/cloud-llm.conf ~/.config/lingxi/cloud-asr.conf ~/.config/lingxi/cloud-models.conf
```

词典目录 `~/.local/share/lingxi/cn_dicts` 与 `data/` 按需保留/删除
（`cn_dicts` 是指向 `/mnt/SSD/lingxi-dicts` 的符号链接，rm 只删链接不删实体）；
`~/.local/state/lingxi/`（学习/记忆/审计/缓存，2026-11-05 起 XDG；仓库
`data/` 只留 `overrides.dict.yaml` 个人覆盖词）是个人数据，卸载不会自动删。

## 11. 重启/重登后快速检查表

| 现象 | 原因 | 处理 |
|---|---|---|
| 默认是键盘/英文 | 组内 keyboard-us 排第一 | 把 lingxi 拖到第一，重启 fcitx5 |
| 顶栏没有灵犀/候选窗变 classicui | kimpanel metadata 缺 `user` | 改 `["user","unlock-dialog"]`，注销重登 |
| Chrome/GTK 应用打不出中文 | 会话缺 `GTK_IM_MODULE` | 补 environment.d + gsettings，重开应用/重登 |
| 拼音有 preedit 但没候选 | server 旧二进制/词典路径错 | `strings ~/.local/bin/lingxi-server \| grep cn_dicts`，重装 |
| `shijian` 只有 0–1 个候选 | 只加载了覆盖词典 | 同上，检查 `DICT_DIR` |
| 改了 addon 没生效 | 没重启 fcitx5 | D-Bus `Controller1.Restart` |
| 改了扩展没生效 | GNOME 50 缓存 | 注销重登（不是重启 fcitx5） |
| 左 Ctrl 双击没反应 | 语音运行时未装/当前不是灵犀/addon 配置关了 `VoiceCtrlDouble`（自定义键另查 `VoiceHotkey`） | `bash scripts/install-voice.sh --check` |
| 语音提示没有采集到声音 | 默认输入设备静音/选错 | `pactl list short sources`，设 `LINGXI_VOICE_RECORD_DEVICE` |

更多排障命令见 [DEVELOPMENT.md](DEVELOPMENT.md) §5。
