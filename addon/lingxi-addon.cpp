// 灵犀拼音 fcitx5 输入法引擎 (SPEC-M2/M3 + P3 批次 A)
//
// 组合态维护在 addon 侧（每键全量 query，协议无状态）；
// 候选窗由 fcitx5 UserInterfaceManager 分发给当前 UI（本机 = kimpanel），
// 光标定位由框架经 InputContext 光标矩形处理，addon 不自建任何窗口。
//
// A9 重排（2026-11-22）：query 响应带 rerank 状态（off/pending/ready）。
// pending 时空闲定时器 350ms 首查、此后 250ms 步进追查直到落定（C3 修正:
// 原注释写 500ms 与实值 250ms 不符），任何改变组合态的按键即取消重排
//（空闲判定从末键重新计时）。历史注记：P0b 续写槽（⇥/⇥⇥，Tab/Shift+Tab
// 专用键接受）已于 2026-11-28 整链撤除（主人实机判定鸡肋，FEATURES §4 A14）。
//
// P3-A2 候选分页: server 一次给 50 条；每页 10 个词库候选
// （数字键 1-9 + 0 共 10 个全部可选中）+ 第 11 行可点击翻页提示，
// 由 CommonCandidateList 原生分页（hasPrev/hasNext 正确、编号逐页 1 重排、
// 翻页零 IPC、preedit 不动）。
// P3-A3 标点多候选面板: 候选 ≥3 的标点键（[ { < 等）先上屏组合，再弹
// 数字键选择面板；<3 候选（含配对引号）走原 pushPunctuationV2 配对路径。
// 2026-11 语音输入: Alt+Space / Ctrl+Alt+V 开关（A25 2026-12-10 撤除硬编码备用键，
// 改 VoiceHotkey 自定义触发键缺省空）；server 异步录音+whisper ASR+LLM
// 整理，addon 120ms 轮询，ready 后直接 commit；录音/识别中吞普通键、Esc 取消。
// P4 第二批 语音编辑: F9 = 语音改写上一段上屏（voice_start mode=edit 带
// target 下发 → server LLM 按口述指令改写 → addon deleteSurroundingText
// 删旧 + commitString 落新；应用不支持 surrounding text 时不动原文）。
// 组合内光标编辑: ←/→/Home/End 移动、Delete 向后删、字母在光标处插入、
// 退格删光标前字符（旧实现方向键会把原始拼音直接顶上屏）。
// 小键盘补齐: KP_0..KP_9 与主键盘数字同义（选词/选标点）、KP_Enter 同
// Return；组合满 64 字符后字母吞键不外漏（漏给应用会插进游离拉丁字母）。

#include <fcitx-config/configuration.h>
#include <fcitx-config/iniparser.h>
#include <fcitx-config/option.h>
#include <fcitx-config/rawconfig.h>
#include <fcitx-utils/capabilityflags.h>
#include <fcitx-utils/event.h>
#include <fcitx-utils/key.h>
#include <fcitx-utils/keysym.h>
#include <fcitx-utils/standardpaths.h>
#include <fcitx/action.h>
#include <fcitx/addonfactory.h>
#include <fcitx/addonmanager.h>
#include <fcitx/candidatelist.h>
#include <fcitx/event.h>
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputcontextproperty.h>
#include <fcitx/inputmethodengine.h>
#include <fcitx/inputpanel.h>
#include <fcitx/instance.h>
#include <fcitx/statusarea.h>
#include <fcitx/text.h>
#include <fcitx/userinterface.h>

#include <algorithm>
#include <cctype>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <fstream>
#include <memory>
#include <string>
#include <sys/stat.h>
#include <unistd.h>
#include <utility>
#include <vector>

#include "ipc_client.h"

/// steady_clock 毫秒（A24 Ctrl 双击窗 500ms 计时用）。
static long steadyMs(void) {
    return std::chrono::duration_cast<std::chrono::milliseconds>(
               std::chrono::steady_clock::now().time_since_epoch())
        .count();
}

/// 语音链路取证面包屑（2026-12-23 实机断链排查引入，常驻）：追加写
/// $XDG_STATE_HOME/lingxi/voice-addon.log（缺省 ~/.local/state），与 server
/// 侧 voice-editor.log 同目录；>256KiB 打开时截断。调用点只记状态迁移，
/// 稳态轮询靠去重不刷屏。取证不反噬主线程：打开失败静默，单次 write。
static void voiceTrace(const std::string &what) {
    const char *xdg = getenv("XDG_STATE_HOME");
    std::string dir =
        (xdg && *xdg) ? xdg
                      : std::string(getenv("HOME") ? getenv("HOME") : "") +
                            "/.local/state";
    if (dir.empty()) return;
    const std::string path = dir + "/lingxi/voice-addon.log";
    struct stat st {};
    if (::stat(path.c_str(), &st) == 0 && st.st_size > 256 * 1024)
        ::unlink(path.c_str());
    FILE *f = fopen(path.c_str(), "a");
    if (!f) return;
    struct timespec ts {};
    clock_gettime(CLOCK_REALTIME, &ts);
    fprintf(f, "[%ld.%03ld] %s\n", static_cast<long>(ts.tv_sec),
            static_cast<long>(ts.tv_nsec / 1000000), what.c_str());
    fclose(f);
}

// fcitx5 标点模块 API（fcitx5-chinese-addons/modules/punctuation/punctuation_public.h）。
// 该头文件未随 libfcitx5core-dev 安装，这里按其公开 API 原样声明以走
// FCITX_ADDON_DECLARE_FUNCTION 的 findCall 机制（pinyin 同款用法）。
// 模块负责: zh_CN 映射表、配对引号状态机、全半角开关（Ctrl+.）、
// 半角句逗跟英文数字的规则——引擎只管调用与上屏。
FCITX_ADDON_DECLARE_FUNCTION(Punctuation, pushPunctuationV2,
                             std::pair<std::string, std::string>(
                                 const std::string &language,
                                 fcitx::InputContext *ic, uint32_t unicode));
FCITX_ADDON_DECLARE_FUNCTION(
    Punctuation, getPunctuationCandidates,
    std::vector<std::string>(const std::string &language, uint32_t unicode));

namespace fcitx {

// 定义在文件后部（utf8_char_count，语音 preedit 段）；preedit 需要先用
// （逐字确认的已选段是 CJK，光标位置按字符数算）。
static size_t utf8_char_count(const std::string &s);

// P3-C1: addon 官方配置（fcitx5 Configuration 机制: ~/.config/fcitx5/conf/lingxi.conf）。
// 默认值 = 空串 = 构造时的默认解析（socket=$XDG_RUNTIME_DIR/lingxi.sock、
// command=~/.local/bin/lingxi-server），不配置时行为与硬编码时代逐字节一致。

/// 设置界面启动器路径（$HOME/.local/bin/lingxi-settings；install.sh 装入）。
/// HOME 缺失返回空串（ExternalOption 空命令 = configtool 点击无效果，不炸）。
static std::string settingsLauncherPath() {
    const char *home = std::getenv("HOME");
    if (!home || !*home) return std::string();
    return std::string(home) + "/.local/bin/lingxi-settings";
}

FCITX_CONFIGURATION(
    LingxiConfig,
    Option<std::string> socketPath{this, "SocketPath", "Socket Path",
                                   std::string("")};
    Option<std::string> serverCommand{this, "ServerCommand", "Server Command",
                                      std::string("")};
    // 2026-11-02 右 Alt 点按触发语音（Typeless 风格单键热键）：
    // Word/Wine 及部分编辑器吃掉 Alt+Space（窗口菜单惯例），Ctrl+Alt+V 又
    // 撞"选择性粘贴"；裸右 Alt 无应用占用。AltGr 布局用户可关。
    // 2026-12-08 主人拍板改双击（A24）再改键 左 Ctrl（win 同款）：Alt 系
    // 误触/高冲突面大，Ctrl 双击无应用单键语义。
    Option<bool> voiceCtrlDouble{this, "VoiceCtrlDouble", "Double-tap Ctrl Voice Hotkey",
                                 true};
    // A25（2026-12-10 主人拍板）: 自定义语音触发键，缺省空 = 不启用。
    // 硬编码备用键 Alt+Space / Ctrl+Alt+V 已撤除——撞窗口菜单/选择性粘贴
    // 等高频应用语义（撤除记录见 FEATURES §2.3）；有需要的用户自行配置，
    // 格式宽松：'+' 分段、大小写不敏感（"Alt+Space" / "Ctrl+Alt+V" /
    // 旧式 "CTRL_ALT_V" 均可），解析失败按禁用处理。
    Option<std::string> voiceHotkey{this, "VoiceHotkey", "Custom Voice Hotkey",
                                    std::string("")};
    // P4 第二批 语音编辑: F9 = 用语音改写上一段上屏（说改法 → LLM 改写 →
    // 原地替换）。F9 曾是 V1 语音键（V1.3 起 Alt+Space/右 Alt 接管后闲置），
    // 语义同族；次要功能放远键可接受。
    // 2026-12-24 主人拍板缺省关（改写链依赖应用 surrounding text，覆盖面
    // 不稳；需要时设置页/配置文件显式开）。实机 conf 已显式 False。
    Option<bool> voiceEditF9{this, "VoiceEditF9", "F9 Voice Edit Hotkey", false};
    // 2026-12-24 设置界面入口：fcitx5 配置工具「灵犀」附加组件页出现启动按钮
    // （ExternalOption → configtool 抽取命令拉起，对位 win 任务栏右键→「配置」）。
    // 路径按 $HOME 运行时拼（不硬编码机器路径）；安装器未就位时点击无效果，
    // 应用网格入口 org.lingxi.Settings.desktop 恒可用。
    ExternalOption openSettings{this, "OpenSettings", "打开灵犀设置",
                                settingsLauncherPath()};);

// A25 自定义语音触发键解析。fcitx 自带 Key 串解析是大小写敏感旧口径
//（"Control+Alt+V" / "CTRL_ALT_V" 可，"Ctrl+Alt+V" / "Alt+Space" 不可），
// 先走原生解析，失败再宽松重试：'+' 分段、修饰键与键名大小写不敏感
//（键名回退小写查表）。解析失败返回无效 Key = 禁用。
static Key parseVoiceHotkey(const std::string &spec) {
    Key native(spec);
    if (native.isValid())
        return native;
    KeyStates states;
    std::string keyName;
    size_t start = 0;
    while (start <= spec.size()) {
        size_t plus = spec.find('+', start);
        std::string tok =
            spec.substr(start, plus == std::string::npos ? std::string::npos
                                                        : plus - start);
        while (!tok.empty() &&
               std::isspace(static_cast<unsigned char>(tok.front())))
            tok.erase(tok.begin());
        while (!tok.empty() &&
               std::isspace(static_cast<unsigned char>(tok.back())))
            tok.pop_back();
        std::string lower = tok;
        for (char &c : lower)
            c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
        if (lower == "ctrl" || lower == "control") {
            states |= KeyState::Ctrl;
        } else if (lower == "alt") {
            states |= KeyState::Alt;
        } else if (lower == "shift") {
            states |= KeyState::Shift;
        } else if (lower == "super") {
            states |= KeyState::Super;
        } else if (lower == "hyper") {
            states |= KeyState::Mod3;
        } else if (!tok.empty()) {
            keyName = tok;
        }
        if (plus == std::string::npos)
            break;
        start = plus + 1;
    }
    if (keyName.empty())
        return Key();
    KeySym sym = Key::keySymFromString(keyName);
    if (sym == FcitxKey_None) {
        std::string lower = keyName;
        for (char &c : lower)
            c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
        sym = Key::keySymFromString(lower);
    }
    if (sym == FcitxKey_None)
        return Key();
    return Key(sym, states);
}

// A25 会话内结束提示：按当前配置拼可用的「结束」键，全部禁用时只剩 Esc。
static std::string voiceStopHint(const LingxiConfig &config) {
    std::vector<std::string> ways;
    if (config.voiceCtrlDouble.value())
        ways.push_back("单击左 Ctrl");
    if (parseVoiceHotkey(config.voiceHotkey.value()).isValid())
        ways.push_back(config.voiceHotkey.value());
    if (config.voiceEditF9.value())
        ways.push_back("F9");
    std::string joined;
    for (const std::string &w : ways) {
        if (!joined.empty())
            joined += "/";
        joined += w;
    }
    return joined.empty() ? "（Esc 取消）" : "（" + joined + " 结束，Esc 取消）";
}

/// 2026-12-22 两端对齐：读 input.conf「语音双击毫秒」（win 前端
/// _load_voice_dbl_ms 同键同义）——双击窗宽，缺省 500，0=禁开录（录音中
/// 单击停不受影响）。原为启动读一次、fcitx5 重启生效；2026-12-24 起设置
/// 界面可改——reloadConfig/setConfig 时一并重读（ReloadAddonConfig 热生效）。
static int loadVoiceDoubleMs() {
    const char *xdg = std::getenv("XDG_CONFIG_HOME");
    std::string base;
    if (xdg && *xdg) {
        base = xdg;
    } else if (const char *home = std::getenv("HOME")) {
        base = std::string(home) + "/.config";
    }
    if (base.empty())
        return 500;
    std::ifstream f(base + "/lingxi/input.conf");
    if (!f)
        return 500;
    std::string line;
    while (std::getline(f, line)) {
        size_t start = line.find_first_not_of(" \t");
        if (start == std::string::npos || line[start] == '#')
            continue;
        size_t eq = line.find('=');
        if (eq == std::string::npos)
            continue;
        std::string key = line.substr(start, eq - start);
        size_t ke = key.find_last_not_of(" \t");
        if (ke == std::string::npos)
            continue;
        key = key.substr(0, ke + 1);
        std::string lower;
        for (char &c : key)
            c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
        if (lower != "语音双击毫秒" && lower != "voice_double_tap_ms")
            continue;
        std::string val = line.substr(eq + 1);
        size_t ve = val.find_last_not_of(" \t\r");
        if (ve == std::string::npos)
            continue;
        val = val.substr(0, ve + 1);
        try {
            return std::max(0, std::stoi(val));
        } catch (...) {
            return 500; // 坏值按缺省（解析告警是 server input.conf 的事）
        }
    }
    return 500;
}

/// 每个 InputContext 的组合态（拼音缓冲、中英态、重排状态）。
class LingxiState : public InputContextProperty {
public:
    std::string buffer;
    /// 组合内光标（buffer 的字节偏移；buffer 只含小写 ASCII，字节==字符）。
    /// 字母在光标处插入、退格删光标前字符、Delete 删光标后字符；
    /// ←/→/Home/End 移动。旧实现方向键落到兜底分支会把原始拼音直接顶上屏。
    size_t buf_pos = 0;
    bool english = false;
    bool shiftArmed = false; // shift 点按检测
    bool ctrlArmed = false;  // Ctrl 点按检测（语音热键）
    /// A24（2026-12-08）: Ctrl 最近一次干净点按时刻（steady_clock 毫秒；
    /// 0=无待配对）。双击窗 500ms 内第二次干净点按才开录——主人拍板：
    /// 点按触发易误触，改双击（win 侧同款同窗）。
    long ctrl_last_tap_ms = 0;
    /// P0a（AI_PLAN §4）: 本会话最近已上屏文本（UTF-8 尾部 50 字符）。
    /// 作为 query 的 context 发给 server，供 A9 重排衔接/消歧（个性化）；
    /// 空 = 无上文。历史注记：原第一消费方「续写衔接」已随 2026-11-28
    /// ⇥ 续写撤除出清（FEATURES §4 A14），context 由重排继承。
    std::string context;
    // A9: 上次 query 的本地逐键级重排状态: off|pending|ready（旧服务器/断链
    // 为空串按 off）。pending 时续查；ready 时候选表第 2 位已是 AI 选中词。
    std::string rerank;
    // 键位契约: 数字键 1-9/0 只选词库候选（AI 槽位契约随续写撤除消亡）。
    // 完整候选缓存。分页由 CommonCandidateList 原生维护（翻页零 IPC、preedit 不动）。
    std::vector<lingxi::Candidate> all_cands;
    // P3-A3 标点多候选面板: 独立于组合态（buffer 恒空），数字键选择。
    bool punc_panel = false;
    std::vector<lingxi::Candidate> punc_cands;
    // A19 句尾联想面板（2026-12-06）：组合上屏后出现（buffer 恒空），数字
    // 1-3/分号续选（搜狗「词语联想」同款），字母键清窗进正常组合。数据=
    // 词库成组词+个人邻接对（server assoc_next）；assoc_on 缓存 query 响应
    // 的 assoc_tail 开关（每次查询刷新，input.conf 热重载即生效）。
    bool assoc_panel = false;
    std::vector<lingxi::Candidate> assoc_cands;
    std::vector<std::string> assoc_pys; // 与 assoc_cands 一一对应（上屏打点）
    bool assoc_on = false;
    // 打开本窗的「上一词」(拼音, 文本)：删个人联想对（Shift+数字）与
    // LLM 筛选续查（assoc_pending）都以此为准。
    std::string assoc_prev_input;
    std::string assoc_prev_text;
    bool assoc_pending = false; // true = server 还在跑 LLM 筛选（两阶段续查）
    // 2026-11 语音输入: 触发键开关（A25 起双击左 Ctrl / VoiceHotkey 自定义）。voice=true 表示录音/识别中（吞普通键）；
    // voice_phase: recording|processing|error|done；voice_error 仅 error 时显示。
    bool voice = false;
    std::string voice_phase;
    std::string voice_error;
    // 录音期间最新的流式转写文本（server voice_poll 的 partial；preedit 显示截断版）。
    std::string voice_partial;
    // 最长录音时长 ms + 已讲 ms + 上次已刷新的已讲秒数（preedit 每秒刷一次 0:12/1:00）。
    long voice_max_ms = 0;
    long voice_elapsed_ms = 0;
    long voice_last_s = -1;
    // P4 第二批 语音编辑: 本会话是"改写上一段"模式（F9 触发）——ready 后走
    // deleteSurroundingText+commitString 替换路径，而非普通 commit。
    bool voice_edit = false;
    // 2026-12-22 编辑窗确认制开关（input.conf「语音编辑窗」，随 poll 下发）：
    // reset 失焦存活判定用——开=processing/confirming 切窗存活（ready 转
    // confirming 弹编辑窗），关=直投路径切窗即取消（防错窗上屏）。
    bool voice_editor = false;
    // 上一次"组合/语音"上屏全文（语音编辑的改写对象；单独标点不算）。
    // 语音编辑成功后更新为改写结果，支持连续改写。
    std::string last_commit;

    // ---- A12 逐字/分词确认（2026-11-26，与 win ime_lingxi.py 同口径）----
    // 打生僻词/人名（zhuyuanzhang → 朱元璋）时逐个选前缀候选：已选文本固定、
    // 剩余拼音继续查询；最后一次选整串候选才上屏，commit 带**完整原始拼音**，
    // 学习器学到的是整词（朱元璋 ↔ zhuyuanzhang），下次直接可达。
    // picks: (已选文本, 消耗的原始键串)——退格撤销按原样拼回；
    // fixed: 已选段文本（preedit/上屏前缀）；src_done: 已选段消耗的原始拼音
    // （最终 commit 的 input 前半）。三者只在组合态内有意义，组合结束即清。
    std::vector<std::pair<std::string, std::string>> picks;
    std::string fixed;
    std::string src_done;
};

/// P0a: 会话上文维护。组合态结束后调用（组合上屏/语音上屏/失焦顶屏都算
/// "用户已打出"）。取 UTF-8 尾部 50 字符（含中文），不截断多字节序列：
/// 从 50 字符的目标字节位向前扫到 UTF-8 序列起点再切。空文本不记录
/// （顶屏拼音串对"上文语义"无贡献，也避免误触发带哈希缓存键）。
void pushContext(LingxiState *state, const std::string &text) {
    if (text.empty()) return;
    std::string s = state->context.empty() ? text : state->context + text;
    // 目标：尾部 50 个 Unicode 字符
    constexpr size_t kMaxChars = 50;
    size_t chars = 0, cut = s.size();
    for (size_t i = s.size(); i > 0;) {
        // UTF-8 起始字节: 0xxxxxxx 或 11xxxxxx；续字节 10xxxxxx
        size_t start = i - 1;
        while (start > 0 && (static_cast<unsigned char>(s[start]) & 0xC0) == 0x80) {
            --start;
        }
        ++chars;
        if (chars == kMaxChars) { cut = start; break; }
        i = start;
    }
    // cut 只在计满 50 字符时被指到起点；不足 50 时等于 size()（不动）
    if (cut < s.size()) s.erase(0, cut);
    state->context = std::move(s);
}

class LingxiEngine;

/// 候选词：被选中时提交对应文本。
/// 历史注记: 曾把 server 的 comment="AI↑" 设进 fcitx5 候选 comment（kimpanel
/// 模块拼进文本显示）；2026-11-29 展现与 win 对齐后不再设 comment——AI 提升
/// 静默生效，server 协议字段保留备将来恢复。
class LingxiCandidateWord : public CandidateWord {
public:
    LingxiCandidateWord(LingxiEngine *engine, std::string word,
                        bool silent = false, size_t partial = 0)
        : CandidateWord(Text(word)), engine_(engine), word_(std::move(word)),
          silent_(silent), partial_(partial) {}

    void select(InputContext *inputContext) const override;

    /// A12: 0 = 整串候选（选中结束组合）；>0 = 前缀候选（选中不结束组合）。
    size_t partial() const { return partial_; }
    const std::string &word() const { return word_; }
    bool silent() const { return silent_; }

private:
    LingxiEngine *engine_;
    std::string word_;
    bool silent_;   // 标点面板候选: 直接上屏，不进打点/学习管线（与直打标点一致）
    size_t partial_; // A12 前缀候选消耗的原始键数（0 = 整串）
};

// §3.4 健康探测阈值：真实词库 65 万+，只加载覆盖词库（P0#3 形态）约 20 条；
// server 侧 --check 用同一阈值（server/src/main.rs MIN_DICT_ENTRIES）。
// 常量须在 LingxiEngine 之前（checkServerHealth 内联方法引用）。
static constexpr long kMinDictEntries = 10000;
// 候选连续为空多少次后再探一次健康（首查已探过；运行中词典异常/换血兜底）
static constexpr int kHealthEmptyStreak = 10;

class LingxiEngine final : public InputMethodEngineV2 {
public:
    explicit LingxiEngine(Instance *instance)
        : instance_(instance),
          client_("", "~/.local/bin/lingxi-server"),
          voice_dbl_ms_(loadVoiceDoubleMs()) {
        instance_->inputContextManager().registerProperty("lingxi-state", &factory_);
        // 语音轮询要打到发起语音的那个 IC（mostRecent 可能被别的窗口抢走）；
        // IC 销毁时清引用，防止悬垂指针。
        icWatch_ = instance_->watchEvent(
            EventType::InputContextDestroyed, EventWatcherPhase::Default,
            [this](Event &ev) {
                auto &icev = static_cast<InputContextEvent &>(ev);
                if (voiceIc_ == icev.inputContext()) voiceIc_ = nullptr;
                if (commit_ic_ == icev.inputContext()) commit_ic_ = nullptr;
            });
        loadConfigFromDisk(); // P3-C1: 启动期应用官方 conf（见下）

        // 顶栏「中」左键直触的中英切换（2026-12-24 主人拍板「左键=中英切换」）：
        // kimpanel 属性流会把 StatusGroup::InputMethod 组的 action 一并发进
        // 面板（菜单多出可点的「中/英切换」项），TriggerProperty("/Fcitx/<名>")
        // 即 lookupAction 触发——见 fcitx5 kimpanel 模块同名处理路径。翻转
        // 逻辑与 Shift 点按共用 toggleCnEn。
        toggleCnEnAction_.setShortText("中/英切换");
        toggleCnEnAction_.setLongText("切换中文/英文输入模式");
        toggleCnEnAction_.connect<SimpleAction::Activated>(
            [this](InputContext *ic) { toggleCnEn(ic); });
        toggleCnEnAction_.registerAction("lingxi-toggle-cn-en",
                                         &instance_->userInterfaceManager());
    }

    ~LingxiEngine() override = default;

    void keyEvent(const InputMethodEntry &entry, KeyEvent &event) override;
    void reset(const InputMethodEntry &entry, InputContextEvent &event) override;
    std::string subModeLabelImpl(const InputMethodEntry &entry,
                                 InputContext &inputContext) override;

    // StatusGroup::InputMethod 组专属于引擎（框架在 activate 前自动清空）：
    // 每个 IC 激活时挂载一次，kimpanel 属性流才会带上「中/英切换」。
    void activate(const InputMethodEntry &entry,
                  InputContextEvent &event) override {
        event.inputContext()->statusArea().addAction(StatusGroup::InputMethod,
                                                     &toggleCnEnAction_);
        InputMethodEngineV2::activate(entry, event);
    }

    /// 中英翻转（Shift 点按与顶栏 action 两路共用）：中→英先把当前组合按
    /// 默认候选上屏（否则切英文后字母直接放行，组合态/preedit 悬挂）、收
    /// 标点/联想悬挂面板；voice 态不动（顶栏显示「语」时不抢）。
    void toggleCnEn(InputContext *ic) {
        if (!ic) return;
        auto *state = ic->propertyFor(&factory_);
        if (state->voice) return;
        if (!state->english && !state->buffer.empty()) {
            commitComposition(ic);
        }
        state->english = !state->english;
        if (state->english && state->punc_panel) {
            closePuncPanel(ic);  // 切英文态收起标点面板，不留悬挂面板
        }
        if (state->english && state->assoc_panel) {
            closeAssocPanel(ic);  // 切英文态收起联想窗，同上
        }
        ic->updateUserInterface(UserInterfaceComponent::StatusArea);
    }

    // P3-C1: 启动期自读官方配置文件——punctuation 模块同款范式。
    // 实测（P3-PROGRESS 调试纪要）: fcitx5 5.1.19 不在 addon 加载期推送 setConfig
    // （含 OnDemand=True/False 两种形态均不触发；configtool 运行时保存才走 setConfig）；
    // punctuation 等模块均自行 readFromIni 读 ~/.config/fcitx5/conf/<name>.conf。
    // 本实现读同一官方文件（configtool 读写的就是它），格式即 Configuration 序列化。
    void loadConfigFromDisk() {
        // PkgConfig = ~/.config/fcitx5，conf 文件在其 conf/ 子目录（实测探针定案）
        auto path = StandardPaths::global().locate(StandardPathsType::PkgConfig,
                                                   "conf/lingxi.conf");
        RawConfig raw;
        if (!path.empty()) {
            FILE *f = fopen(path.c_str(), "r");
            if (f) {
                readFromIni(raw, f);
                fclose(f);
            }
        }
        // A25: partial=true 语义 = 缺键/缺文件全量回落默认值（文件即真值），
        // 否则热重载后被删掉的键会残留旧值。
        config_.load(raw, true);
        client_.reconfigure(config_.socketPath.value(), config_.serverCommand.value());
        voice_dbl_ms_ = loadVoiceDoubleMs();
    }

    // P3-C1: 官方配置机制（configtool 运行时保存走 setConfig 推送）
    const Configuration *getConfig() const override { return &config_; }
    void setConfig(const RawConfig &raw) override {
        config_.load(raw, true);
        client_.reconfigure(config_.socketPath.value(), config_.serverCommand.value());
        voice_dbl_ms_ = loadVoiceDoubleMs();
    }
    // A25: ReloadAddonConfig（fcitx5 dbus）→ 重读官方 conf，改配置免重启 fcitx5。
    void reloadConfig() override { loadConfigFromDisk(); }

private:
    void updatePanel(InputContext *ic);
    /// 把组合拼音写入 preedit（带组合内光标；客户端不支持内联时走候选窗上方）。
    /// 光标移动不改候选，零 IPC，只重设 preedit。
    void applyBufferPreedit(InputContext *ic);
    /// 按 all_cands/punc_cands 重建候选表（一次构建全部页，翻页交给
    /// CommonCandidateList 原生分页，零 IPC、preedit 不动）。
    /// 每页 10 个词库候选（1-9、0）+ 一行可点击的翻页提示。
    void rebuildCandidates(InputContext *ic);
    /// 翻到指定的 0 起页号（翻页行用；越界钳制）。
    void gotoPage(InputContext *ic, int page);
    /// 相对翻页：delta=+1 下一页 / -1 上一页；到头即停（不循环）。
    void stepPage(InputContext *ic, int delta);
    /// 关闭标点面板并收起候选窗。
    void closePuncPanel(InputContext *ic);
    /// 标点面板选词: 直接上屏（不记日志/不学习），并收起面板。
    void commitSilent(InputContext *ic, const std::string &text);
    // ---- A19 句尾联想（2026-12-06）----
    /// 关闭联想窗（收候选窗，不清输入流——调用方决定后续按键走向）。
    void closeAssocPanel(InputContext *ic);
    /// 上屏联想词（打点+学习同普通 commit 口径，input=联想词拼音），链式
    /// 续查下一轮联想。
    void commitAssocWord(InputContext *ic, size_t idx);
    void assocRequery(InputContext *ic); // A22 联想筛选两阶段续查
    /// 更新面板并管理空闲定时器（A9）：先取消现有时序，再按需安排下一次空闲重查。
    /// nextPhase: 1=首查(350ms 后)，2=续查(250ms 步进，仅 rerank 仍 pending 时排)，
    /// 0=不再重查。pending 落定（ready/off）即自然停。
    void refresh(InputContext *ic, int nextPhase);
    void cancelIdleTimer();
    void armIdleTimer(int phase);
    void commit(InputContext *ic, const std::string &text);
    /// 上屏当前组合：有候选则上屏默认候选（与 fcitx5-pinyin 一致），无候选原样上屏拼音
    void commitComposition(InputContext *ic);

    // ---- A12 逐字/分词确认（2026-11-26）----
    /// 选中前缀候选：已选段固定、剩余拼音继续查询，组合**不**结束。
    void choosePartial(InputContext *ic, const std::string &text, size_t n);
    /// 撤销最后一个已选段（退格在剩余拼音头部 / 剩余拼音删空时）。
    void undoPick(InputContext *ic);
    /// 原样上屏组合（Enter / 无候选兜底 / 放行键）：逐字确认中途 =
    /// 已选字 + 剩余拼音，**不带 input**（「朱yuanzhang」不是词，学了是垃圾）。
    void commitRawComposition(InputContext *ic);
    /// 一次结束组合的动作（标点 / Shift 切英文 / 无候选兜底）所认的**整串**
    /// 候选文本：页内第 idx 个是整串候选就用它；落在前缀块上（或根本不是
    /// 候选词，如翻页行）则退回整串首选——这类动作不能只上半个输入、
    /// 丢掉剩余拼音。找不到整串候选返回空串（调用方走原样上屏）。
    std::string leadText(InputContext *ic, int idx);
    /// 组合态里第一个前缀候选的全表下标（-1 = 本轮无前缀块）。
    static int blockStart(const std::vector<lingxi::Candidate> &cands);
    /// 清逐字确认状态（组合结束 / Esc / 失焦）。
    static void clearPicks(LingxiState *state);

    // ---- 2026-11 语音输入 ----
    /// 语音触发键（双击左 Ctrl / VoiceHotkey 自定义）：空闲→开始录音；
    /// 录音中→停止；识别中→取消。
    void toggleVoice(InputContext *ic);
    void startVoice(InputContext *ic);
    void stopVoice(InputContext *ic);
    void cancelVoice(InputContext *ic);
    /// P4 第二批: F9 语音编辑——把 last_commit 作为 target 随 voice_start(edit)
    /// 下发；ready 后 applyVoiceEdit 原地替换。
    void startEditVoice(InputContext *ic);
    void applyVoiceEdit(InputContext *ic, const std::string &text, bool multiline);
    void armCommitSpread(int ms);
    void commitMultilineSpread(InputContext *ic, const std::string &text);
    /// 轮询 server 语音状态；ready 时上屏、error 时短暂显示原因。
    void pollVoice(InputContext *ic);
    /// 断链强制收场（keyEvent 看门狗用）：server 会话取消 + 本地全清 +
    /// StatusArea 刷新；调用方随后按普通键处理当前按键（不吞）。
    void recoverVoice(InputContext *ic, LingxiState *state);
    /// 录音/识别/错误状态显示在 preedit（客户端不支持内联时走候选窗上方）。
    /// A29（2026-12-23）：面板在线时会话态提示全让给胶囊（文本框零提示，
    /// win「胶囊缺席才回退浮标」同款）；force=true 直显——addon 本地拒绝类
    /// 一次性提示不经 server 广播、胶囊看不到，不走门控。
    void updateVoicePanel(InputContext *ic, bool force = false);
    /// 编辑窗确认中清空 preedit（2026-12-22 确认制：状态归助手窗，win 同款）。
    void clearVoicePreedit(InputContext *ic);
    /// 安排一次语音轮询（毫秒）；复用常驻定时器，回调不持旧 IC 指针。
    void armVoicePoll(int ms);
    void cancelVoicePoll();

    /// 2026-12-22 两端对齐：双击左 Ctrl 的判定窗宽（input.conf「语音双击
    /// 毫秒」，缺省 500，0=禁开录）。启动读一次，fcitx5 重启生效。
    int voice_dbl_ms_;
    /// 编辑窗确认中随 poll 捎给 server 的焦点程序名（页脚目标显示）。
    std::string confirm_target_;
    /// 确认中每拍记下的上屏目标 IC（= mostRecent 非编辑窗）。ready 时的
    /// 首选候选：编辑窗自己是 GTK 客户端，退场前会占住 mostRecent，直接
    /// 取 mostRecent 会把文本 commit 进已隐藏的编辑窗（实机首测踩坑）。
    InputContext *confirm_ic_ = nullptr;
    /// 最近一次语音 poll 完成（收到应答，ok 与否都算）的 steadyMs。
    /// keyEvent 断链看门狗用它识别轮询链死亡（见 recoverVoice）。
    uint64_t voice_last_poll_ms_ = 0;
    /// 面板在线标志（A29，2026-12-23）：最近一拍 voice_poll 的 panel 字段
    /// （voice_watch 订阅者非空）。真=胶囊独占状态显示（updateVoicePanel
    /// 门控清 preedit），假=preedit 兜底。pollVoice 每拍刷新，翻转即重绘。
    bool voice_panel_ = false;
    /// 取证面包屑去重（连续相同行不重复写，见 voiceTrace）。
    std::string voice_trace_last_;
    /// 顶栏「中」左键直触的中英切换 action（kimpanel 属性/TriggerProperty
    /// 远程触发；右键菜单也会出现可点的「中/英切换」项）。见构造函数。
    SimpleAction toggleCnEnAction_;

    // ---- §3.4 部署健壮性: server 握手/词典健康探测 ----
    /// 首次查询后（first=true）与候选连续 kHealthEmptyStreak 次为空时
    /// （first=false）各探测一次：旧二进制（health 应答无 version 字段）/
    /// 词典残缺（total < kMinDictEntries，P0#3 事故形态=重启后只加载覆盖
    /// 词典、候选 0–1 个）→ 桌面通知一次，恢复正常候选后复位。
    /// 连接失败不报警（spawn 失败通知已覆盖）；探测不触发拉起。
    void checkServerHealth(bool first) {
        auto h = client_.health();
        if (!h.reachable) return;
        bool stale = h.version.empty();                        // 旧版 server
        bool thin = h.total >= 0 && h.total < kMinDictEntries; // 词典残缺
        if (!stale && !thin) {
            if (first) healthDone_ = true;
            return;
        }
        if (first || emptyStreak_ >= kHealthEmptyStreak) {
            if (!healthNotified_) {
                std::string detail = stale ? "版本过旧（疑似旧二进制残留）"
                                           : "词典加载不全（词条 " + std::to_string(h.total) + "）";
                client_.notify(
                    "灵犀引擎异常",
                    "lingxi-server " + detail +
                        "，候选可能不完整。请重跑 scripts/install.sh 并重启 fcitx5。");
                healthNotified_ = true;
                emptyStreak_ = 0;
            }
        }
        if (first) healthDone_ = true;
    }

    Instance *instance_;
    lingxi::IpcClient client_;
    LingxiConfig config_;
    SimpleInputContextPropertyFactory<LingxiState> factory_;
    // M3 空闲重查定时器：常驻复用（实验验证 setTime+setEnabled 可安全自续排，
    // 见 M3-PROGRESS 决策点 2），回调里从不销毁事件源。
    std::unique_ptr<EventSourceTime> idleTimer_;
    int idlePhase_ = 0; // 0 未排程 / 1 首查 / 2 次查
    // 语音轮询定时器（与空闲重排定时器分开：语音不受 buffer 影响）
    std::unique_ptr<EventSourceTime> voiceTimer_;
    // 发起语音会话的 IC：轮询期间 mostRecentInputContext 可能被其他窗口抢占，
    // 录音/整理阶段必须持续打到本 IC 才能拿到 partial（V1.2 修复）。
    InputContext *voiceIc_ = nullptr;
    // 多行提交摊开队列（2026-11-22 实测：同一事件里多次 commitString 只有
    // 最后一笔落到应用——真实前端链路同帧折叠，分段提交也丢；按 40ms/段
    // 摊开，各段独立成帧）。commit_ic_ 是发起会话的 IC（随 IC 销毁清空）。
    std::vector<std::string> commit_queue_;
    InputContext *commit_ic_ = nullptr;
    std::unique_ptr<EventSourceTime> commit_timer_;
    std::unique_ptr<HandlerTableEntry<EventHandler>> icWatch_;
    // §3.4 健康探测状态（进程级，非每 IC）：首查必探一次；此后只在候选
    // 连续为空时再探。通知一轮一次，候选恢复后复位。
    bool healthDone_ = false;
    bool healthNotified_ = false;
    int emptyStreak_ = 0;

    friend class LingxiCandidateWord;
    friend class LingxiPageCandidate;
};

// P3-A2 分页 / 本轮修复: server 一次查询 50 条，addon 每页 10 个词库候选
// （1-9、0 十个键位全部可选中）+ 第 11 行翻页提示（clickable，PgDn/=/↓ 同效）。
// 旧的每页 10 条实现只用 1-9 编号，第 10 条既没有键也不可点，实际只有 9 个
// 可用候选，且手工切片让 hasPrev/hasNext 恒为 false，UI 侧完全看不到还有下一页。
static constexpr int kQueryLimit = 50;
static constexpr int kPageCands = 10;  // 每页词库候选数（0 键选第 10 个）
static constexpr int kPageSize = 11;   // 10 候选 + 1 翻页行
// P3-A3: 候选数达到该值的标点才弹面板（≥3），否则走 pushPunctuationV2 直上。
// 配对引号（2 候选）必须走 V2 配对状态机，不进面板。
static constexpr size_t kPuncPanelMin = 3;

// R9: input.conf「方案 =」行缓存读取（微软双拼 ing 在分号键——组合态放行
// 判定）。首次调用读文件缓存进程级（改配置重启 fcitx5 生效，与 win 侧
// ime_lingxi.py 同口径；解码全在 server，前端只管放行）。落点与
// server/src/paths.rs 同族：$XDG_CONFIG_HOME/lingxi/input.conf（缺省
// $HOME/.config/lingxi/input.conf）。
static bool sp_semicolon_enabled() {
    static const bool enabled = [] {
        const char *xdg = getenv("XDG_CONFIG_HOME");
        std::string base;
        if (xdg && *xdg) {
            base = xdg;
        } else {
            const char *home = getenv("HOME");
            if (!home || !*home) return false;
            base = std::string(home) + "/.config";
        }
        std::ifstream f(base + "/lingxi/input.conf");
        if (!f) return false;
        auto trim = [](std::string s) {
            while (!s.empty() &&
                   (s.front() == ' ' || s.front() == '\t'))
                s.erase(s.begin());
            while (!s.empty() && (s.back() == ' ' || s.back() == '\t' ||
                                  s.back() == '\r'))
                s.pop_back();
            return s;
        };
        std::string line;
        while (std::getline(f, line)) {
            if (line.empty() || line[0] == '#') continue;
            auto eq = line.find('=');
            if (eq == std::string::npos) continue;
            auto k = trim(line.substr(0, eq));
            auto v = trim(line.substr(eq + 1));
            if (k == "方案" || k == "scheme" || k == "双拼") {
                return v == "mspy" || v == "微软" || v == "ms";
            }
        }
        return false;
    }();
    return enabled;
}

/// 候选表最后一行的翻页提示（无数字键、可鼠标点选）:
/// 满 10 条的非末页 → 下一页（末页不插，用 PgUp/↑/- 回退）。
class LingxiPageCandidate : public CandidateWord {
public:
    LingxiPageCandidate(LingxiEngine *engine, std::string text, int targetPage)
        : CandidateWord(Text(std::move(text))), engine_(engine),
          targetPage_(targetPage) {}

    void select(InputContext *inputContext) const override {
        engine_->gotoPage(inputContext, targetPage_);
    }

private:
    LingxiEngine *engine_;
    int targetPage_;
};

void LingxiCandidateWord::select(InputContext *inputContext) const {
    if (silent_) {
        engine_->commitSilent(inputContext, word_);
    } else if (partial_ > 0) {
        // A12 数字键/空格/鼠标点选前缀候选 = 逐字确认：不结束组合
        engine_->choosePartial(inputContext, word_, partial_);
    } else {
        engine_->commit(inputContext, word_);
    }
}

void LingxiEngine::clearPicks(LingxiState *state) {
    state->picks.clear();
    state->fixed.clear();
    state->src_done.clear();
}

void LingxiEngine::commit(InputContext *ic, const std::string &text) {
    auto *state = ic->propertyFor(&factory_);
    // A12: 逐字确认中途 = 已选段 + 本次整串候选；平时 fixed/src_done 为空，
    // 与旧行为逐字节一致。
    std::string full = state->fixed.empty() ? text : state->fixed + text;
    state->last_commit = full; // P4 第二批: 语音编辑的改写对象
    ic->commitString(full);
    // P0a: 组合上屏 → 记入会话上文（UTF-8 尾部 50 字；A9 重排个性化用）。
    pushContext(state, full);
    // M4 学习信号: (全量组合拼音, 上屏文本) 配对——选词时刻的 buffer 正是
    // 用户为这个词敲的全部键（决策点4取全量；候选表每键刷新，被选候选
    // 必然覆盖当前 buffer，配对天然一致）。A12: 已选段消耗的键（src_done）
    // 补在前面，学到的才是整词（朱元璋 ↔ zhuyuanzhang）而不是半截。
    std::string input = state->src_done + state->buffer;
    clearPicks(state);
    state->buffer.clear();
    state->buf_pos = 0;
    client_.sendCommit(full, input); // M2 打点；M4 学习
    refresh(ic, 0); // 组合已上屏：清面板并取消空闲重查
    // A19 句尾联想（2026-12-06）：组合上屏后查下一词候选。开关由每次
    // query 响应的 assoc_tail 缓存（input.conf「句尾联想 =」缺省关）；
    // full 含 CJK 才查（原样拼音上屏/Enter 裸顶不联想——不是词）。候选
    // 全部来自词库成组词+个人邻接对（确定性数据）——11-22 LLM 生成版
    // 实机判鸡肋撤除的教训就是无数据支撑（011ac1c），本版按搜狗
    // 「词语联想」数据驱动模式重做。
    if (state->assoc_on && !full.empty()) {
        unsigned char c0 = static_cast<unsigned char>(full[0]);
        bool has_cjk = c0 >= 0xE4 && c0 <= 0xE9; // UTF-8 CJK 统一汉字三字节首
        if (has_cjk) {
            state->assoc_pending = false; // 旧窗遗留作废（链式重开同理）
            auto res = client_.assocNext(input, full, state->context);
            if (!res.items.empty()) {
                state->assoc_panel = true;
                state->assoc_prev_input = input;
                state->assoc_prev_text = full;
                // 旧窗遗留的 cands/pys 一并作废再入新——只清 pending 不清
                // cands 时 push_back 会接在旧条目后面（面板残留旧词，
                // 与上方「旧窗遗留作废」注释语义不符，2026-12-09 复核 P2）
                state->assoc_cands.clear();
                state->assoc_pys.clear();
                for (auto &it : res.items) {
                    state->assoc_cands.push_back(lingxi::Candidate{it.text});
                    state->assoc_pys.push_back(it.py);
                }
                rebuildCandidates(ic);
                // A22 两阶段：LLM 筛选在途 → 空闲续查替换（350ms 首查，
                // refresh(ic,0) 已在上方取消旧定时器，此处后置arming安全）
                state->assoc_pending = res.filter == "pending";
                if (state->assoc_pending) armIdleTimer(1);
            }
        }
    }
}

// ---- A19 句尾联想（2026-12-06）----

void LingxiEngine::closeAssocPanel(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    state->assoc_panel = false;
    state->assoc_pending = false; // 在途筛选作废（A22）
    state->assoc_cands.clear();
    state->assoc_pys.clear();
    // A19 五轮（2026-12-06）：此处不能走 rebuildCandidates——assoc 标志已
    // 清，它会落到 all_cands 分支把**上一组合的候选**原样画回候选框
    // （主人实机「已经输入了，词还在候选框中」）。显式收窗 + 清残渲染。
    state->all_cands.clear();
    auto &panel = ic->inputPanel();
    panel.setCandidateList(nullptr);
    ic->updateUserInterface(UserInterfaceComponent::InputPanel, true);
}

void LingxiEngine::commitAssocWord(InputContext *ic, size_t idx) {
    auto *state = ic->propertyFor(&factory_);
    if (idx >= state->assoc_cands.size()) return;
    std::string text = state->assoc_cands[idx].text;
    std::string py = state->assoc_pys[idx];
    state->assoc_panel = false;
    state->assoc_cands.clear();
    state->assoc_pys.clear();
    state->last_commit = text; // 语音编辑改写对象语义对齐（上一段上屏全文）
    ic->commitString(text);
    pushContext(state, text); // P0a 会话上文同普通 commit
    // 打点+学习同普通 commit 口径（input=联想词拼音——学习自然发生；
    // commits.log 本行成为邻接挖掘的下一跳节点，链式记忆由此积累）
    client_.sendCommit(text, py);
    // 收窗（A19 五轮）：不能走 rebuildCandidates——assoc 标志已清，会把
    // 上一组合的 all_cands 残渲染回候选框（链式空时窗「关了又开旧的」）。
    state->all_cands.clear();
    {
        auto &panel = ic->inputPanel();
        panel.setCandidateList(nullptr);
        ic->updateUserInterface(UserInterfaceComponent::InputPanel, true);
    }
    // 链式续选：再查一轮联想（毫秒级 IPC；空 = 无词，窗保持收起）
    if (state->assoc_on) {
        state->assoc_pending = false;
        auto res = client_.assocNext(text, py, state->context);
        if (!res.items.empty()) {
            state->assoc_panel = true;
            state->assoc_prev_input = py;
            state->assoc_prev_text = text;
            for (auto &it : res.items) {
                state->assoc_cands.push_back(lingxi::Candidate{it.text});
                state->assoc_pys.push_back(it.py);
            }
            rebuildCandidates(ic);
            state->assoc_pending = res.filter == "pending";
            if (state->assoc_pending) armIdleTimer(1);
        }
    }
}

// A22 联想筛选两阶段（2026-12-06）：pending → 空闲续查（350/250ms 步进，
// A9 重排同口径）；ready → 原窗替换为筛选序（任何按键已先关窗，窗开=
// 未交互，替换不打扰）；off/判负 → 停。查的是「上一词」——两阶段之间
// 上一词不变（变了窗就关了）。
void LingxiEngine::assocRequery(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    auto res = client_.assocNext(state->assoc_prev_input, state->assoc_prev_text,
                                 state->context);
    if (!state->assoc_panel) return; // 窗已被交互关掉：结果作废
    if (res.filter == "ready" && !res.items.empty()) {
        state->assoc_pending = false;
        state->assoc_cands.clear();
        state->assoc_pys.clear();
        for (auto &it : res.items) {
            state->assoc_cands.push_back(lingxi::Candidate{it.text});
            state->assoc_pys.push_back(it.py);
        }
        rebuildCandidates(ic);
        return;
    }
    if (res.filter == "pending") {
        armIdleTimer(2); // 继续追查
        return;
    }
    state->assoc_pending = false;
}

void LingxiEngine::commitRawComposition(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    if (state->picks.empty()) {
        // 无逐字确认：沿用旧口径（input = buffer，三列审计行）
        commit(ic, state->buffer);
        return;
    }
    std::string full = state->fixed + state->buffer;
    state->last_commit = full;
    ic->commitString(full);
    pushContext(state, full);
    clearPicks(state);
    state->buffer.clear();
    state->buf_pos = 0;
    // 不带 input：「朱yuanzhang」不是词，学进去是垃圾（win _stash_raw 同口径）
    client_.sendCommit(full, "");
    refresh(ic, 0);
}

int LingxiEngine::blockStart(const std::vector<lingxi::Candidate> &cands) {
    for (size_t i = 0; i < cands.size(); i++) {
        if (cands[i].partial > 0) return static_cast<int>(i);
    }
    return -1;
}

std::string LingxiEngine::leadText(InputContext *ic, int idx) {
    auto *state = ic->propertyFor(&factory_);
    if (auto list = ic->inputPanel().candidateList()) {
        // size()>0 才取词：候选表为空时 CommonCandidateList::candidate(0) 越界
        if (list->size() > 0) {
            if (idx < 0 || idx >= list->size()) idx = 0;
            if (auto *cw = dynamic_cast<const LingxiCandidateWord *>(
                    &list->candidate(idx))) {
                if (!cw->silent() && cw->partial() == 0) return cw->word();
            }
        }
        // 页首选落在前缀块上 / 是翻页行 → 退回整串首选（全局第一条整串候选）
    }
    for (const auto &c : state->all_cands) {
        if (c.partial == 0) return c.text;
    }
    return {};
}

void LingxiEngine::choosePartial(InputContext *ic, const std::string &text,
                                 size_t n) {
    auto *state = ic->propertyFor(&factory_);
    // 防御：n 必须真能把组合切成"前半 / 剩余"（server 保证 0<n<len，脏值
    // 或退化场景按整串候选处理，不能只上一半就丢掉剩余拼音）
    if (state->buffer.empty() || n == 0 || n >= state->buffer.size()) {
        commit(ic, text);
        return;
    }
    std::string raw = state->buffer.substr(0, n);
    state->picks.emplace_back(text, raw);
    state->fixed += text;
    state->src_done += raw;
    state->buffer.erase(0, n);
    state->buf_pos = state->buffer.size(); // 光标落到剩余段尾（win 同口径）
    refresh(ic, 1); // 新列表直接停在单字区那一页（rebuildCandidates 锁页）
}

void LingxiEngine::undoPick(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    if (state->picks.empty()) return;
    const std::string text = state->picks.back().first;
    const std::string raw = state->picks.back().second;
    state->picks.pop_back();
    if (state->fixed.size() >= text.size()) {
        state->fixed.resize(state->fixed.size() - text.size());
    }
    if (state->src_done.size() >= raw.size()) {
        state->src_done.resize(state->src_done.size() - raw.size());
    }
    state->buffer = raw + state->buffer;
    state->buf_pos = raw.size(); // 光标落在被撤销段之后（剩余拼音头部）
    refresh(ic, 1);
}

void LingxiEngine::commitComposition(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    if (state->buffer.empty() && state->fixed.empty()) {
        return;
    }
    if (state->buffer.empty()) {
        // 理论上不成立（剩余拼音删空会先撤销已选段）；兜底只上已选段、不学习
        commitRawComposition(ic);
        return;
    }
    // A12: 只认整串候选（页首选落在单字区时退回整串首选）——标点/Shift
    // 这类一次结束组合的动作不能只上半个输入、丢掉剩余拼音。
    int idx = 0;
    if (auto list = ic->inputPanel().candidateList()) {
        idx = list->cursorIndex();
        if (idx < 0) idx = 0;
    }
    std::string lead = leadText(ic, idx);
    if (!lead.empty()) {
        commit(ic, lead);
    } else {
        commitRawComposition(ic); // 没有整串候选（候选表空/全前缀）：原样上屏
    }
}

void LingxiEngine::commitSilent(InputContext *ic, const std::string &text) {
    auto *state = ic->propertyFor(&factory_);
    state->punc_panel = false;
    state->punc_cands.clear();
    ic->commitString(text);
    rebuildCandidates(ic); // 候选集已空 → 收起候选窗
}

void LingxiEngine::closePuncPanel(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    state->punc_panel = false;
    state->punc_cands.clear();
    rebuildCandidates(ic);
}

void LingxiEngine::rebuildCandidates(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    auto &panel = ic->inputPanel();
    const bool punc = state->punc_panel;
    const bool assoc = state->assoc_panel;
    const auto &cands = punc ? state->punc_cands
                             : (assoc ? state->assoc_cands : state->all_cands);
    if (cands.empty()) {
        panel.setCandidateList(nullptr);
        ic->updateUserInterface(UserInterfaceComponent::InputPanel, true);
        return;
    }

    auto list = std::make_unique<CommonCandidateList>();
    list->setCursorPositionAfterPaging(CursorPositionAfterPaging::ResetToFirst);
    // 追加必须用 totalSize()：CommonCandidateList::size() 返回的是「当前页」
    // 条数（设了 pageSize 后会停在 pageSize），用它当插入下标会在第二页起
    // 往页中间插、顺序错乱（实机踩过：PageDown 直接跳到末组且倒序）。

    if (punc || assoc) {
        // 标点面板: 单页，数字键 1-9（标点候选实测最多 6 个）。
        // labels 按候选总数生成，超出 9 个的补空标签——CommonCandidateList
        // 的 label(i) 对 labels 越界会抛异常，宁可不可点也不能越界。
        std::vector<std::string> labels;
        labels.reserve(cands.size());
        for (size_t i = 0; i < cands.size(); i++) {
            labels.push_back(i < 9 ? std::to_string(i + 1) + ". " : std::string());
        }
        list->setLabels(labels);
        list->setPageSize(std::max<int>(1, static_cast<int>(cands.size())));
        for (const auto &c : cands) {
            list->insert(list->totalSize(),
                         std::make_unique<LingxiCandidateWord>(this, c.text, true));
        }
    } else {
        // 普通模式: 每页 10 个词库候选（1-9、0 共 10 个键全部可选中）+
        // 第 11 行翻页提示。原生分页让 hasPrev/hasNext 正确、编号逐页从 1 重排。
        // 翻页行只在「满 10 条的非末页」插入，保证它永远落在第 11 个位置，
        // 标签恒为 "▸ "（短末页不插，避免被位置标签错标成数字键）。
        const int n = static_cast<int>(cands.size());
        const int pages = (n + kPageCands - 1) / kPageCands;
        // A12: 前缀块（逐字确认的单字区）首下标——块紧随词库区末
        // （词库区满页时即首页之后一页），翻页行据此打「·单字」路标。
        const int bs = blockStart(cands);
        std::vector<std::string> labels;
        labels.reserve(kPageSize);
        for (int i = 1; i <= 9; i++) labels.push_back(std::to_string(i) + ". ");
        labels.emplace_back("0. ");
        labels.emplace_back("▸ "); // 翻页行: 无数字键，但标签非空 → kimpanel 可点
        list->setLabels(labels);
        list->setPageSize(kPageSize);
        for (int p = 0; p < pages; p++) {
            for (int k = 0; k < kPageCands; k++) {
                const int idx = p * kPageCands + k;
                if (idx >= n) break;
                list->insert(list->totalSize(),
                             std::make_unique<LingxiCandidateWord>(
                                 this, cands[idx].text, false, cands[idx].partial));
            }
            if (p + 1 < pages) {
                // 下一页起首正是前缀块（单字区）时打「·单字」路标——单字区
                // 自己翻页不再重复（win「下一页·单字」同款）
                const bool at_block = (p + 1) * kPageCands == bs;
                const std::string hint = std::string("下一页") +
                                         (at_block ? "·单字" : "") + "（" +
                                         std::to_string(p + 2) + "/" +
                                         std::to_string(pages) + "）";
                list->insert(list->totalSize(),
                             std::make_unique<LingxiPageCandidate>(this, hint, p + 1));
            }
        }
    }

    list->setGlobalCursorIndex(0);
    panel.setCandidateList(std::move(list));
    // A12: 逐字确认进行中，候选表停在单字区那一页——继续输入/退格每次重建
    // 都落回这页（逐字连选不用每步翻页）；PgUp 仍可回首页，下一键再锁回。
    if (!punc && !state->picks.empty()) {
        const int bs = blockStart(state->all_cands);
        if (bs >= 0) gotoPage(ic, bs / kPageCands);
    }
    ic->updateUserInterface(UserInterfaceComponent::InputPanel, true);
}


void LingxiEngine::gotoPage(InputContext *ic, int page) {
    auto list = ic->inputPanel().candidateList();
    if (!list) return;
    auto *pageable = list->toPageable();
    if (!pageable) return;
    const int pages = pageable->totalPages();
    if (pages <= 1) return;
    page = std::clamp(page, 0, pages - 1);
    if (page == pageable->currentPage()) return;
    pageable->setPage(page);
    ic->updateUserInterface(UserInterfaceComponent::InputPanel, true);
}

void LingxiEngine::stepPage(InputContext *ic, int delta) {
    auto list = ic->inputPanel().candidateList();
    if (!list) return;
    auto *pageable = list->toPageable();
    if (!pageable) return;
    const int pages = pageable->totalPages();
    if (pages <= 1) return;
    int target = pageable->currentPage() + delta;
    target = std::clamp(target, 0, pages - 1);
    if (target == pageable->currentPage()) return;
    pageable->setPage(target);
    ic->updateUserInterface(UserInterfaceComponent::InputPanel, true);
}

void LingxiEngine::applyBufferPreedit(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    auto &panel = ic->inputPanel();
    Text preedit;
    // A12 逐字确认：已选段（固定文本，不加下划线）+ 剩余拼音（下划线），
    // 光标落在剩余段内（fixed 是 CJK，光标按字符数算）。
    if (!state->fixed.empty()) {
        preedit.append(state->fixed);
    }
    if (!state->buffer.empty()) {
        preedit.append(state->buffer, TextFormatFlag::Underline);
    }
    if (!state->fixed.empty() || !state->buffer.empty()) {
        preedit.setCursor(static_cast<int>(utf8_char_count(state->fixed) +
                                          state->buf_pos));
    }
    // 客户端支持内联 preedit 时拼音显示在文本区（标准行为，参照 fcitx5 自带拼音）；
    // 不支持的应用（如部分桌面程序）改由候选窗上部显示，保证拼音始终可见。
    panel.setClientPreedit(preedit);
    if (!ic->capabilityFlags().test(CapabilityFlag::Preedit)) {
        panel.setPreedit(preedit);
    }
    ic->updatePreedit();
}

void LingxiEngine::updatePanel(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    auto &panel = ic->inputPanel();
    panel.setClientPreedit(Text());
    panel.setPreedit(Text());
    state->rerank.clear();
    state->punc_panel = false; // 新查询覆盖标点面板
    state->punc_cands.clear();

    if (!state->buffer.empty()) {
        applyBufferPreedit(ic);

        // A21 V 模式路由：buffer 以 v 开头（拼音无 v 声母，零冲突）→ 纯
        // 规则候选（数字/日期/计算），不走 engine beam、不探健康。
        if (state->buffer[0] == 'v') {
            auto items = client_.vmodeQuery(state->buffer);
            state->rerank = "off";
            state->assoc_on = false;
            state->all_cands.clear();
            for (auto &t : items) {
                state->all_cands.push_back(lingxi::Candidate{t});
            }
            rebuildCandidates(ic);
        } else {
        // P0a: 携带会话上文（空则字段缺省，请求与旧版一致；A9 重排个性化用）
        auto result = client_.query(state->buffer, kQueryLimit, state->context);
        state->rerank = std::move(result.rerank);
        state->assoc_on = result.assoc_tail; // A19 开关缓存（每次查询刷新）
        state->all_cands = std::move(result.cands);
        // §3.4: 首查必探一次健康（旧二进制/词典残缺当场通知）；此后只在
        // 候选连续为空时再探。恢复候选即复位，不重复打扰。
        if (state->all_cands.empty()) {
            emptyStreak_++;
        } else {
            emptyStreak_ = 0;
            healthNotified_ = false;
        }
        if (!healthDone_ || (state->all_cands.empty() && emptyStreak_ == kHealthEmptyStreak)) {
            checkServerHealth(!healthDone_);
        }
        rebuildCandidates(ic);
        }
    } else {
        state->all_cands.clear();
        panel.setCandidateList(nullptr);
        ic->updateUserInterface(UserInterfaceComponent::InputPanel, true);
    }
    // 关键：通知客户端 clientPreedit 已变化——缺这一步拼音既不内联也无兜底
    ic->updatePreedit();
}

void LingxiEngine::cancelIdleTimer() {
    idlePhase_ = 0;
    if (idleTimer_) idleTimer_->setEnabled(false);
}

void LingxiEngine::armIdleTimer(int phase) {
    if (!idleTimer_) {
        // 常驻一次性定时器：每次触发先停用，需要时 setTime+setEnabled 续排。
        // 回调内不销毁事件源（fcitx5 实验验证 setTime/setEnabled 复活可行）。
        idleTimer_ = instance_->eventLoop().addTimeEvent(
            CLOCK_MONOTONIC, 0, 50 * 1000,
            [this](EventSourceTime *src, uint64_t) {
                idlePhase_ = 0;
                src->setEnabled(false);
                // 目标 IC 取当前最近输入上下文（不持旧指针，杜绝悬挂）
                if (InputContext *ic = instance_->mostRecentInputContext()) {
                    auto *state = ic->propertyFor(&factory_);
                    if (!state->buffer.empty()) {
                        // 仍 pending 就继续追查（phase=2 会再排）；非 pending 自然停
                        refresh(ic, 2);
                    } else if (state->assoc_panel && state->assoc_pending) {
                        // A22 联想筛选续查（联想窗态 buffer 恒空，与逐键
                        // 重排互斥——两态不同时在场）
                        assocRequery(ic);
                    }
                }
                return true;
            });
    }
    idlePhase_ = phase;
    // 首查 350ms（真停顿判定）；此后 250ms 步进追查直到就绪/判负——
    // 三句生成实测 HTTP 800-850ms（server 侧另有 200ms 任务去抖、1200ms 超时），
    // 定次查询仅 ~1ms，有界（pending 上限 ≈ 去抖 + LLM 超时）。
    idleTimer_->setTime(fcitx::now(CLOCK_MONOTONIC) +
                       (phase == 1 ? 350 * 1000 : 250 * 1000));
    idleTimer_->setEnabled(true);
}

void LingxiEngine::refresh(InputContext *ic, int nextPhase) {
    cancelIdleTimer(); // 按键即取消：空闲判定从本次更新重新计时
    updatePanel(ic);
    auto *state = ic->propertyFor(&factory_);
    if (nextPhase > 0 && !state->buffer.empty()
        && state->rerank == "pending") {
        armIdleTimer(nextPhase);
    }
}

void LingxiEngine::toggleVoice(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    if (!state->voice) {
        startVoice(ic);
    } else if (state->voice_phase == "recording") {
        stopVoice(ic);
    }
    // processing/confirming 单击**不取消**（2026-12-21 win 定案，Linux 本轮
    // 对齐）：静音自动停后 processing 是说话间隙常态，误碰会整段丢弃刚说
    // 的话；取消走 Esc。confirming 的取消归编辑窗（Esc/Enter）。此处 no-op。
}

void LingxiEngine::startVoice(InputContext *ic) {
    voiceIc_ = ic;
    auto *state = ic->propertyFor(&factory_);
    if (state->voice) return;
    // 有组合先按默认候选上屏，避免语音结束后拼音悬挂。
    if (!state->buffer.empty()) commitComposition(ic);
    auto r = client_.voiceStart();
    if (!r.ok) {
        // 不进入语音模式：只短暂显示错误，下一次按键/超时自动清掉。
        cancelVoicePoll();
        state->voice = false;
        state->voice_phase = "error";
        state->voice_error = r.error.empty() ? "语音输入未启用" : r.error;
        updateVoicePanel(ic, true); // 本地拒绝：胶囊看不到，force 直显
        ic->updateUserInterface(UserInterfaceComponent::StatusArea);
        voiceTrace("start refused: " + state->voice_error);
        armVoicePoll(2500);
        return;
    }
    voice_last_poll_ms_ = static_cast<uint64_t>(steadyMs());
    voiceTrace("start ic=" + ic->program());
    // 面板标志随 start 响应先行刷新（A29）：第一帧渲染前即拿到——面板在线
    // 时文本框从第一帧就零提示，不等首拍 poll（无空窗闪现）。
    voice_panel_ = r.panel;
    state->voice = true;
    state->voice_edit = false; // 普通听写会话（F9 编辑会话在 startEditVoice 里置位）
    state->voice_phase = "recording";
    state->voice_error.clear();
    state->voice_partial.clear();
    state->voice_max_ms = 0;   // 时长徽标清零，等首个 poll 从 server 取回
    state->voice_elapsed_ms = 0;
    state->voice_last_s = -1;
    confirm_target_.clear(); // 编辑窗页脚目标（新会话清零）
    confirm_ic_ = nullptr;
    updateVoicePanel(ic);
    ic->updateUserInterface(UserInterfaceComponent::StatusArea);
    // V1.2: 录音期间即开始轮询——拿流式转写 partial 刷新 preedit/悬浮面板。
    armVoicePoll(120);
}

void LingxiEngine::stopVoice(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    if (!state->voice || state->voice_phase != "recording") return;
    auto r = client_.voiceStop();
    if (!r.ok) {
        cancelVoicePoll();
        client_.voiceCancel(); // 结束失败时让 server 侧也停下，避免后台继续录
        state->voice = false;
        state->voice_phase = "error";
        state->voice_error = r.error.empty() ? "结束录音失败" : r.error;
        updateVoicePanel(ic, true); // stop 失败不经广播，胶囊看不到
        ic->updateUserInterface(UserInterfaceComponent::StatusArea);
        voiceTrace("stop fail: " + state->voice_error);
        armVoicePoll(2500);
        return;
    }
    voiceTrace("stop ok");
    voice_panel_ = r.panel; // 面板标志随 stop 响应先行刷新（A29，同 startVoice）
    state->voice_phase = "processing";
    updateVoicePanel(ic);
    armVoicePoll(120);
}

void LingxiEngine::cancelVoice(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    voiceIc_ = nullptr;
    confirm_target_.clear();
    confirm_ic_ = nullptr;
    cancelVoicePoll();
    if (state->voice) client_.voiceCancel();
    voiceTrace("cancel ic=" + ic->program());
    state->voice = false;
    state->voice_edit = false;
    state->voice_phase.clear();
    state->voice_error.clear();
    refresh(ic, 0); // 清 preedit/候选并取消空闲重查
    ic->updateUserInterface(UserInterfaceComponent::StatusArea);
}

/// UTF-8 串的字符数（Unicode 码点数；不完整序列按 1 计）。
static size_t utf8_char_count(const std::string &s) {
    size_t n = 0;
    for (size_t i = 0; i < s.size();) {
        unsigned char c = static_cast<unsigned char>(s[i]);
        size_t seq = c < 0x80 ? 1 : c < 0xE0 ? 2 : c < 0xF0 ? 3 : 4;
        if (i + seq > s.size()) break;
        i += seq;
        n++;
    }
    return n;
}

/// UTF-16 码元数——deleteSurroundingText 的契约单位（ibus 协议文本下标即
/// UTF-16；BMP 中文码元数 == 字符数，emoji 等 astral 字符按代理对计 2）。
static size_t utf16_len(const std::string &s) {
    size_t n = 0;
    for (size_t i = 0; i < s.size();) {
        unsigned char c = static_cast<unsigned char>(s[i]);
        size_t seq = c < 0x80 ? 1 : c < 0xE0 ? 2 : c < 0xF0 ? 3 : 4;
        if (i + seq > s.size()) break;
        i += seq;
        n += seq >= 4 ? 2 : 1;
    }
    return n;
}

/// 取 UTF-8 串前 nchars 个字符（surrounding text 光标切片用）。
static std::string utf8_take_chars(const std::string &s, size_t nchars) {
    std::string out;
    size_t chars = 0;
    for (size_t i = 0; i < s.size() && chars < nchars;) {
        unsigned char c = static_cast<unsigned char>(s[i]);
        size_t seq = c < 0x80 ? 1 : c < 0xE0 ? 2 : c < 0xF0 ? 3 : 4;
        if (i + seq > s.size()) break;
        out.append(s, i, seq);
        i += seq;
        chars++;
    }
    return out;
}

/// AI 生成文本上屏前压平换行（2026-11-22）：多行 commitString 会被部分应用
/// （Electron/Chromium 系编辑器实测）整段丢行——只落最后一行和前面各行的行尾
/// 字符（语音列表口述现场抓包定位：server 交付全文、addon 原样提交、应用吃行）。
/// 语音/语音改写一律单行上屏；列表结构靠行首编号与行尾标点保留，
/// 换行压成空格与录音面板 partial 的展示口径一致。普通拼音上屏不含换行，不经过此函数。
static std::string flatten_for_commit(std::string s) {
    for (char &ch : s)
        if (ch == '\n' || ch == '\r' || ch == '\t') ch = ' ';
    return s;
}

/// 多行提交切段：按 \n 拆成 [行, "\n", 行, ...] 片段序列（空行产生相邻
/// 两个 "\n" 段；首尾空行剥掉）。行内容里的 \r/\t 压成空格与展示口径一致。
static std::vector<std::string> split_commit_pieces(const std::string &text) {
    std::string s;
    for (char ch : text)
        s.push_back(ch == '\r' || ch == '\t' ? ' ' : ch);
    std::vector<std::string> pieces;
    size_t start = 0;
    while (true) {
        size_t end = s.find('\n', start);
        std::string line = s.substr(
            start, end == std::string::npos ? std::string::npos : end - start);
        if (!pieces.empty() || !line.empty())
            pieces.push_back(std::move(line));
        if (end == std::string::npos) break;
        pieces.push_back("\n");
        start = end + 1;
    }
    // 尾部 "\n" 段剥掉（行尾换行落进文件是噪音）
    while (!pieces.empty() && pieces.back() == "\n") pieces.pop_back();
    return pieces;
}

/// 多行模式提交（input.conf「语音多行提交 = 1」）：分段后**摊开提交**——
/// 首段立即上屏，其余每 40ms 一段经事件定时器单独提交。2026-11-22 实测：
/// 同一事件里的多次 commitString 只有一笔落到应用（真实前端链路同帧折叠，
/// 分段同步提交也只剩最后一笔），摊开让各段独立成帧。单独提交的 "\n" 走
/// 普通字符插入（聊天框不触发发送——发送需要真实回车键，这里不发键）。
/// 应用若连 "\n" 提交也丢弃，退化为行拼接，内容仍完整（失败模式良性）。
void LingxiEngine::armCommitSpread(int ms) {
    if (!commit_timer_) {
        commit_timer_ = instance_->eventLoop().addTimeEvent(
            CLOCK_MONOTONIC, 0, 50 * 1000,
            [this](EventSourceTime *src, uint64_t) {
                src->setEnabled(false);
                if (commit_queue_.empty() || !commit_ic_) return true;
                commit_ic_->commitString(commit_queue_.front());
                commit_queue_.erase(commit_queue_.begin());
                if (!commit_queue_.empty()) armCommitSpread(40);
                return true;
            });
    }
    commit_timer_->setTime(fcitx::now(CLOCK_MONOTONIC) +
                           static_cast<uint64_t>(ms) * 1000);
    commit_timer_->setEnabled(true);
}

void LingxiEngine::commitMultilineSpread(InputContext *ic, const std::string &text) {
    commit_queue_ = split_commit_pieces(text);
    commit_ic_ = ic;
    if (!commit_queue_.empty()) {
        ic->commitString(commit_queue_.front()); // 首段立即上屏
        commit_queue_.erase(commit_queue_.begin());
    }
    if (!commit_queue_.empty()) armCommitSpread(40);
    // 单行文本（切段后只剩一段）自然落回普通单笔提交
}

// P4 第二批 语音编辑: F9 → 录"改写指令" → LLM 按指令改写 last_commit →
// 原地替换。addon 侧预检是快路径，server 侧 start_edit 有同款权威校验。
void LingxiEngine::startEditVoice(InputContext *ic) {
    voiceIc_ = ic;
    auto *state = ic->propertyFor(&factory_);
    if (state->voice) return;
    std::string err;
    if (state->last_commit.empty()) {
        err = "没有可改写的上一段文本";
    } else if (utf8_char_count(state->last_commit) > 1000) {
        // 与 server MAX_EDIT_TARGET_CHARS 一致（4B ctx 4K 的安全边界）
        err = "上一段太长（>1000 字），暂不支持改写";
    }
    if (!err.empty()) {
        // 不进入语音模式：只短暂显示错误，下一次按键/超时自动清掉。
        cancelVoicePoll();
        state->voice = false;
        state->voice_phase = "error";
        state->voice_error = err;
        updateVoicePanel(ic, true); // 本地拒绝：胶囊看不到，force 直显
        armVoicePoll(2500);
        return;
    }
    // 有组合先按默认候选上屏，避免语音结束后拼音悬挂（同 startVoice）。
    if (!state->buffer.empty()) commitComposition(ic);
    auto r = client_.voiceStart("edit", state->last_commit);
    if (!r.ok) {
        cancelVoicePoll();
        state->voice = false;
        state->voice_phase = "error";
        state->voice_error = r.error.empty() ? "语音编辑未启用" : r.error;
        updateVoicePanel(ic, true); // start 拒绝不广播，胶囊看不到
        armVoicePoll(2500);
        return;
    }
    state->voice = true;
    state->voice_edit = true;
    voice_panel_ = r.panel; // 面板标志随 start 响应先行刷新（A29，同 startVoice）
    state->voice_phase = "recording";
    state->voice_error.clear();
    state->voice_partial.clear();
    state->voice_max_ms = 0;   // 时长徽标清零，等首个 poll 从 server 取回
    state->voice_elapsed_ms = 0;
    state->voice_last_s = -1;
    confirm_target_.clear(); // 编辑窗页脚目标（新会话清零）
    confirm_ic_ = nullptr;
    updateVoicePanel(ic);
    ic->updateUserInterface(UserInterfaceComponent::StatusArea);
    armVoicePoll(120);
}

// 改写结果就绪 → 原地替换。安全红线（设计稿 §2）：
// 1. 应用不支持 surrounding text（读不到也删不了）→ 不删不落 + 桌面通知；
// 2. 能读但光标前文本与 target 不符（移过光标/删过字）→ 拒改 + 桌面通知。
// 任何失败都不 commit 新文本——绝不破坏原文。
void LingxiEngine::applyVoiceEdit(InputContext *ic, const std::string &text, bool multiline) {
    auto *state = ic->propertyFor(&factory_);
    const std::string &target = state->last_commit;
    const auto fail = [this, ic, state](const std::string &msg) {
        client_.notify("灵犀语音改写", msg);
        state->voice_phase = "error";
        state->voice_error = msg;
        updateVoicePanel(ic, true); // 拒改红线：桌面通知 + transient 直显
        armVoicePoll(2500);
    };
    if (!ic->capabilityFlags().test(CapabilityFlag::SurroundingText)) {
        fail("当前应用不支持原地改写，原文保留");
        return;
    }
    const auto &st = ic->surroundingText();
    // isValid 为假 = 读不到光标前文本（应用声明支持但未上报/缓存已失效）——
    // 无法校验就删等于盲删，与「绝不破坏原文」红线冲突，一律拒改
    // （2026-12-09 复核 P1，ROADMAP #26；旧代码 invalid 时跳过校验直接删）。
    if (!st.isValid()) {
        fail("读不到原文，取消改写");
        return;
    }
    // 光标前的文本应以改写对象收尾；客户端未刷新 surrounding text 时
    // 该缓存可能是旧值——不匹配一律拒改（宁可少改，不可错删）。
    std::string pre = utf8_take_chars(st.text(), st.cursor());
    if (pre.size() < target.size() ||
        pre.compare(pre.size() - target.size(), target.size(), target) != 0) {
        fail("原文已变化，取消改写");
        return;
    }
    ic->deleteSurroundingText(-static_cast<int>(utf16_len(target)), 0);
    state->last_commit = text; // 连续改写以最新文本为新对象
    if (multiline)
        commitMultilineSpread(ic, text); // 多行摊开提交：保留改写输出的分行
    else
        ic->commitString(text); // 压平后的单行文本
    // P0a: 改写结果同样是"已打出"内容，入会话上文（A9 重排要衔接它）。
    pushContext(state, text);
    // 语音文本不落盘（2026-11-05 主人定案）：server 侧对 voice/voice-edit
    // 跳过审计日志，这里照发报告维持协议兼容——
    // 改写文本是 AI 产物，学它等于让模型学自己。
    client_.sendCommit(text, "", "voice-edit");
    refresh(ic, 0);
    ic->updateUserInterface(UserInterfaceComponent::StatusArea);
    // 成功短暂提示；"done" 相位复用错误提示的超时清理链路（1.6s 后自动清）。
    state->voice_phase = "done";
    state->voice_error.clear();
    state->voice_partial.clear();
    updateVoicePanel(ic);
    armVoicePoll(1600);
}

/// UTF-8 安全截断：最多 max_chars 个字符（多字节序列不切断）。
static std::string truncate_utf8(const std::string &s, size_t max_chars) {
    std::string out;
    size_t chars = 0;
    for (size_t i = 0; i < s.size() && chars < max_chars;) {
        unsigned char c = static_cast<unsigned char>(s[i]);
        size_t seq = c < 0x80 ? 1 : c < 0xE0 ? 2 : c < 0xF0 ? 3 : 4;
        if (i + seq > s.size()) break;
        out.append(s, i, seq);
        i += seq;
        chars++;
    }
    return out;
}

// m:ss（voice 时长徽标用）。
static std::string fmt_voice_mmss(long ms) {
    long s = ms / 1000;
    char buf[16];
    snprintf(buf, sizeof buf, "%ld:%02ld", s / 60, s % 60);
    return buf;
}

// 录音时长徽标「0:12/1:00」（已讲/上限）。
static std::string voice_time_chip(long elapsed_ms, long max_ms) {
    return fmt_voice_mmss(elapsed_ms) + "/" + fmt_voice_mmss(max_ms);
}

void LingxiEngine::updateVoicePanel(InputContext *ic, bool force) {
    auto *state = ic->propertyFor(&factory_);
    // A29（2026-12-23 主人拍板「直接语音胶囊就够了」）：胶囊面板在线 →
    // 会话态提示全让给胶囊，文本框零提示（win「胶囊缺席才回退候选窗浮标」
    // 同款）；server 侧错误也已广播 error 事件（胶囊红卡展示）。面板缺席
    // 才回落 preedit 兜底（无扩展/classicui 环境语音不盲飞）。addon 本地
    // 拒绝类一次性提示（语音输入未启用等，不经 server 广播、胶囊看不到）
    // force 直显不门控。
    if (voice_panel_ && !force) {
        clearVoicePreedit(ic);
        return;
    }
    std::string label;
    if (!state->voice_error.empty()) {
        label = "⚠ 语音输入失败：" + state->voice_error;
    } else if (state->voice_phase == "recording") {
        // 时长徽标插在提示括号前，形如「● 录音中… 0:12/1:00（…）」。
        // 2026-12-22 流式转写显示对齐 win：录音态只留状态（话筒/波形/计时
        // 的胶囊同款），preedit 不再拼实时转写文字（partial 仍随 poll 拉取，
        // 供 processing 展示与胶囊打字机）。
        std::string sep = " " + voice_time_chip(state->voice_elapsed_ms, state->voice_max_ms);
        const std::string hint = voiceStopHint(config_);
        if (state->voice_edit) {
            // P4 第二批: 语音编辑会话（F9）——录的是"改写指令"。
            label = "✎ 改写：说出怎么改…" + sep + hint;
        } else {
            label = "● 录音中…" + sep + hint;
        }
    } else if (state->voice_phase == "processing") {
        label = state->voice_edit ? "◌ 正在改写…（Esc 取消）" : "◌ 正在识别并整理…（Esc 取消）";
    } else if (state->voice_phase == "done") {
        label = "✓ 已按语音改写";
    } else {
        label = "语音输入";
    }
    auto &panel = ic->inputPanel();
    panel.setCandidateList(nullptr);
    Text preedit;
    preedit.append(label, TextFormatFlag::Underline);
    panel.setClientPreedit(preedit);
    if (!ic->capabilityFlags().test(CapabilityFlag::Preedit)) {
        panel.setPreedit(preedit);
    }
    ic->updatePreedit();
    ic->updateUserInterface(UserInterfaceComponent::InputPanel, true);
}

/// 编辑窗确认中：状态归助手窗（win 同款「弹编辑窗即收状态窗」），本端
/// preedit 清空不占位。
void LingxiEngine::clearVoicePreedit(InputContext *ic) {
    auto &panel = ic->inputPanel();
    panel.setCandidateList(nullptr);
    panel.setClientPreedit(Text());
    if (!ic->capabilityFlags().test(CapabilityFlag::Preedit)) {
        panel.setPreedit(Text());
    }
    ic->updatePreedit();
    ic->updateUserInterface(UserInterfaceComponent::InputPanel, true);
}

void LingxiEngine::cancelVoicePoll() {
    if (voiceTimer_) voiceTimer_->setEnabled(false);
}

void LingxiEngine::armVoicePoll(int ms) {
    if (!voiceTimer_) {
        voiceTimer_ = instance_->eventLoop().addTimeEvent(
            CLOCK_MONOTONIC, 0, 50 * 1000,
            [this](EventSourceTime *src, uint64_t) {
                src->setEnabled(false);
                // 语音会话期间优先用发起 IC：mostRecent 可能被其他窗口抢占，
                // 一旦轮询断链（旧实现 return 后不再 rearm）录音中就拿不到
                // partial、preedit 停留在“录音中”（V1.2 修复）。
                InputContext *ic =
                    voiceIc_ ? voiceIc_ : instance_->mostRecentInputContext();
                if (!ic) {
                    armVoicePoll(200); // 保活等待 IC（不吞死轮询链）
                    return true;
                }
                auto *state = ic->propertyFor(&factory_);
                if (!state->voice) {
                    // 错误提示超时：清掉 transient preedit；若用户已开始打字则不动组合。
                    if (!state->voice_phase.empty()) {
                        state->voice_phase.clear();
                        state->voice_error.clear();
                        if (state->buffer.empty() && !state->punc_panel) updatePanel(ic);
                    }
                    return true;
                }
                pollVoice(ic);
                return true;
            });
    }
    voiceTimer_->setTime(fcitx::now(CLOCK_MONOTONIC) +
                         static_cast<uint64_t>(ms) * 1000);
    voiceTimer_->setEnabled(true);
}

void LingxiEngine::pollVoice(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    if (!state->voice) return;
    // 编辑窗确认中随 poll 捎带焦点程序名（server 更新页脚目标，2026-12-22）。
    const std::string focus =
        state->voice_phase == "confirming" ? confirm_target_ : std::string();
    auto r = client_.voicePoll(focus);
    voice_last_poll_ms_ = static_cast<uint64_t>(steadyMs());
    if (!state->voice) return; // 请求期间被 Esc 取消
    // 面板在线标志随拍刷新（A29）；翻转本身触发一次重绘——消掉会话起始
    // ~0.5s 的标志空窗（首个 poll 前 voice_panel_ 还是旧值）。
    if (voice_panel_ != r.panel) {
        voice_panel_ = r.panel;
        updateVoicePanel(ic);
    }
    // 编辑窗开关随 poll 刷新（input.conf 热读，300ms 节流；reset 存活判定用）
    state->voice_editor = r.editor_commit;
    {
        // 取证面包屑：状态变化才落一行（稳态 120ms 轮询不刷屏）
        const std::string line =
            "poll ok=" + std::string(r.ok ? "1" : "0") + " r=" + r.state +
            " phase=" + state->voice_phase + " voice=" +
            (state->voice ? "1" : "0") + " ic=" + ic->program();
        if (line != voice_trace_last_) {
            voice_trace_last_ = line;
            voiceTrace(line);
        }
    }
    if (!r.ok) {
        cancelVoicePoll();
        state->voice = false;
        state->voice_phase = "error";
        state->voice_error = r.error.empty() ? "引擎未连接" : r.error;
        updateVoicePanel(ic, true); // 传输失败不广播，胶囊看不到
        ic->updateUserInterface(UserInterfaceComponent::StatusArea);
        armVoicePoll(2500);
        return;
    }
    if (r.state == "ready") {
        // 编辑窗确认制：ready 可能来自助手 confirm——上屏目标是**确认时刻**
        // 的前台窗口，不是发起语音的旧 IC。mostRecent 不堪直用：编辑窗本身
        // 是 GTK 客户端（fcitx5 IC 随其窗口存在），隐窗/退场前后 mostRecent
        // 恰是它自己（实机首测：confirm 已到 server，文本却 commit 进已隐藏
        // 的编辑窗 IC，全无痕迹）。三级选取：焦点 IC（排除编辑窗）→ 确认
        // 期间每拍记下的目标 IC（foreach 身份核对=存活校验）→ 最近非编辑窗。
        const bool from_confirm = state->voice_phase == "confirming";
        if (from_confirm) {
            auto is_editor = [](InputContext *cand) {
                return cand->program().find("lingxi-voice-editor") !=
                       std::string::npos;
            };
            InputContext *fic = nullptr;
            instance_->inputContextManager().foreachFocused(
                [&](InputContext *cand) {
                    if (!is_editor(cand)) {
                        fic = cand;
                        return true;
                    }
                    return false;
                });
            if (!fic && confirm_ic_) {
                // 焦点未还（Wayland 还焦有延迟）→ 用上一拍记下的目标窗。
                instance_->inputContextManager().foreach(
                    [&](InputContext *cand) {
                        if (cand == confirm_ic_ && !is_editor(cand)) {
                            fic = cand;
                            return true;
                        }
                        return false;
                    });
            }
            if (!fic) fic = instance_->mostRecentInputContext();
            if (fic && !is_editor(fic)) ic = fic;
            confirm_target_.clear();
            confirm_ic_ = nullptr;
        }
        voiceIc_ = nullptr; // 会话结束，轮询不再需要绑定 IC
        voiceTrace(std::string("deliver ") + (from_confirm ? "confirm" : "direct") +
                   " -> ic=" + ic->program());
        if (r.text.empty()) {
            cancelVoicePoll();
            state->voice = false;
            state->voice_phase = "error";
            state->voice_error = "没有识别到语音";
            updateVoicePanel(ic, true); // 本地判空，胶囊未必有对应错误卡
            ic->updateUserInterface(UserInterfaceComponent::StatusArea);
            armVoicePoll(2500);
            return;
        }
        cancelVoicePoll();
        // 多行开关（input.conf「语音多行提交」，随 poll 下发）：开且结果确有
        // 换行 → 摊开提交保留分行；缺省压成单行（应用安全口径）。
        const bool multiline = r.multiline_commit;
        const std::string text = multiline ? r.text : flatten_for_commit(r.text);
        state->voice = false;
        state->voice_phase.clear();
        state->voice_error.clear();
        if (state->voice_edit) {
            state->voice_edit = false;
            applyVoiceEdit(ic, text, multiline); // P4 第二批: 改写成功 → 原地替换
            return;
        }
        // voice 来源标记（server 侧不落盘，只维持协议兼容）
        state->last_commit = text; // 语音上屏的全文是下一次语音编辑的对象
        if (multiline)
            commitMultilineSpread(ic, text); // 多行摊开提交：40ms/段独立成帧，保分行
        else
            ic->commitString(text); // 压平后的单行文本（缺省）
        // P0a: 语音上屏同样记入会话上文（说话内容也是"已打出"）。
        pushContext(state, text);
        // 语音文本不落盘（2026-11-05 主人定案）：没有拼音配对本就不进个人
        // 学习；server 侧对 source=voice 也跳过审计日志，这里照发
        // 报告维持协议兼容（音频即用即删，文字只过内存）。
        client_.sendCommit(text, "", "voice");
        refresh(ic, 0);
        ic->updateUserInterface(UserInterfaceComponent::StatusArea);
        return;
    }
    if (r.state == "error") {
        voiceIc_ = nullptr;
        confirm_target_.clear();
        confirm_ic_ = nullptr;
        cancelVoicePoll();
        state->voice = false;
        state->voice_phase = "error";
        state->voice_error = r.error.empty() ? "识别失败" : r.error;
        updateVoicePanel(ic);
        ic->updateUserInterface(UserInterfaceComponent::StatusArea);
        voiceTrace("poll error: " + state->voice_error);
        armVoicePoll(2500);
        return;
    }
    if (r.state == "idle") {
        voiceIc_ = nullptr;
        confirm_target_.clear();
        confirm_ic_ = nullptr;
        cancelVoicePoll();
        state->voice = false;
        state->voice_phase.clear();
        updatePanel(ic);
        ic->updateUserInterface(UserInterfaceComponent::StatusArea);
        return;
    }
    if (r.state == "confirming") {
        // 编辑窗确认制（2026-12-22，server 弹出助手窗后确认前）：状态归
        // 助手窗——发起 IC 的 preedit 清空不占位（win 同款「弹编辑窗即收
        // 状态窗」）；焦点程序名随下一拍 poll 捎给 server（页脚目标实时
        // 更新；助手窗自身 IC 的 program 不算目标）。
        state->voice_phase = "confirming";
        state->voice_partial.clear();
        state->voice_error.clear();
        if (auto *fic = instance_->mostRecentInputContext()) {
            const std::string &p = fic->program();
            if (!p.empty() && p.find("lingxi-voice-editor") == std::string::npos) {
                confirm_target_ = p;
                confirm_ic_ = fic; // ready 时的上屏目标候选（存活校验后用）
            }
        }
        if (voiceIc_) clearVoicePreedit(voiceIc_);
        armVoicePoll(120);
        return;
    }
    // recording/processing：更新阶段/实时转写文案，继续轮询；已讲整秒变化也刷
    // （时长徽标每秒走一格；120ms 轮询靠 last_s 抑制成 1 次/秒，避免刷屏）。
    long now_s = r.elapsed_ms / 1000;
    if (state->voice_phase != r.state || state->voice_partial != r.partial ||
        now_s != state->voice_last_s) {
        state->voice_phase = r.state;
        state->voice_partial = r.partial;
        state->voice_elapsed_ms = r.elapsed_ms;
        if (r.max_ms > 0) state->voice_max_ms = r.max_ms;
        updateVoicePanel(ic);
    }
    state->voice_last_s = now_s;
    armVoicePoll(120);
}

/// 断链强制收场（keyEvent 看门狗用，2026-12-23）：server 会话取消 + 本地
/// 全清 + 状态区刷新。调用方随后按普通键处理当前按键（不吞）。
void LingxiEngine::recoverVoice(InputContext *ic, LingxiState *state) {
    voiceTrace("watchdog: poll 链断 5s，强制收场 ic=" + ic->program());
    client_.voiceCancel();
    cancelVoicePoll();
    voiceIc_ = nullptr;
    confirm_target_.clear();
    confirm_ic_ = nullptr;
    voice_last_poll_ms_ = 0;
    state->voice = false;
    state->voice_edit = false;
    state->voice_phase.clear();
    state->voice_error.clear();
    state->voice_partial.clear();
    updateVoicePanel(ic);
    ic->updateUserInterface(UserInterfaceComponent::StatusArea);
}

void LingxiEngine::keyEvent(const InputMethodEntry &, KeyEvent &event) {
    auto *ic = event.inputContext();
    auto *state = ic->propertyFor(&factory_);
    const Key &key = event.key();
    KeySym sym = key.sym();

    // Shift 点按切换中英（两次事件间无其他按键才算点按）
    if (sym == FcitxKey_Shift_L || sym == FcitxKey_Shift_R) {
        // Shift 介入同样打断左 Ctrl 干净点按与双击连击（防 Ctrl+Shift 或
        // Ctrl→Shift→Ctrl 误判成双击开录）。
        state->ctrlArmed = false;
        state->ctrl_last_tap_ms = 0;
        if (event.isRelease()) {
            if (state->shiftArmed) {
                state->shiftArmed = false;
                toggleCnEn(ic);  // 与顶栏「中/英」action 同一实现
            }
        } else if (!(key.states() & KeyState::Repeat)) {
            state->shiftArmed = true;
        }
        return; // 修饰键始终放行
    }
    state->shiftArmed = false;

    // A24（2026-12-08 主人拍板）Ctrl **双击**触发语音——原 2026-11-02
    // 右 Alt 点按版实机易误触，2026-12-08 先改右 Alt 双击、同日主人再拍板
    // 改键 左 Ctrl（win 侧同款同窗；Alt 系在 win/Linux 高冲突，Ctrl 双击
    // 无单键应用语义）。判定三层：干净按下记账（期间其他按键作废，Ctrl
    // 组合用户不受影响）→ 单独抬起=一次干净点按 → 窗宽内第二次干净点按
    // 才开录（窗宽=input.conf「语音双击毫秒」，2026-12-22 两端对齐，缺省
    // 500，0=禁开录）。录音中单击走 toggleVoice（停；识别/确认中不取消，
    // 2026-12-21 定案）。仅在真正触发语音（第二击开录 / 录音中单击停）时
    // 吞掉抬起事件，防应用响应裸 Ctrl 双击；首击记账则放行抬起，保证单按
    // 左 Ctrl 成对不卡键。
    if (sym == FcitxKey_Control_L && config_.voiceCtrlDouble.value()) {
        if (event.isRelease()) {
            const bool tap = state->ctrlArmed;
            state->ctrlArmed = false;
            if (tap) {
                const long now = steadyMs();
                if (state->voice) {
                    toggleVoice(ic);
                    state->ctrl_last_tap_ms = 0;
                    event.filterAndAccept();
                } else if (voice_dbl_ms_ > 0 && state->ctrl_last_tap_ms &&
                           now - state->ctrl_last_tap_ms <= voice_dbl_ms_) {
                    state->ctrl_last_tap_ms = 0;
                    toggleVoice(ic);
                    event.filterAndAccept();
                } else {
                    state->ctrl_last_tap_ms = now; // 首击记账，放行抬起等第二击
                }
                return;
            }
        } else if (!(key.states() & KeyState::Repeat) &&
                   !key.states().testAny(KeyStates(KeyState::Alt) |
                                         KeyState::Super | KeyState::Shift)) {
            state->ctrlArmed = true;
        } else {
            state->ctrlArmed = false;
            state->ctrl_last_tap_ms = 0; // 组合/长按打断连击
        }
        return; // 修饰键始终放行
    }
    state->ctrlArmed = false;
    state->ctrl_last_tap_ms = 0; // 其他键介入打断连击（tap-其他键-tap 不成对）

    // A25（2026-12-10 主人拍板）: 自定义语音触发键 VoiceHotkey（缺省空=不启用）。
    // 硬编码备用键 Alt+Space / Ctrl+Alt+V 已撤除（撞窗口菜单/选择性粘贴等
    // 高频应用语义，撤除记录见 FEATURES §2.3）。normalize 后 check = 大小写
    // 不敏感、修饰键精确匹配（配 Alt+Space 时 Ctrl+Alt+Space 不触发）。
    // 防 Repeat：长按自动重复不能反复开关。
    if (!event.isRelease() && !key.states().test(KeyState::Repeat)) {
        const Key customVoiceKey = parseVoiceHotkey(config_.voiceHotkey.value());
        if (customVoiceKey.isValid() &&
            key.normalize().check(customVoiceKey.normalize())) {
            toggleVoice(ic);
            event.filterAndAccept();
            return;
        }
    }

    // P4 第二批 语音编辑: F9 用语音改写上一段上屏（F9 曾是 V1 语音键，
    // V1.3 起 Alt+Space/右 Alt 接管后闲置，语义同族）。语音会话中 F9 与
    // 语音触发键同效（录音中→结束；识别/确认中→忽略，12-21 定案不取消）。
    if (sym == FcitxKey_F9 && config_.voiceEditF9.value() && !event.isRelease() &&
        !key.states().test(KeyState::Repeat)) {
        if (state->voice) {
            if (state->voice_phase == "recording") toggleVoice(ic);
            // processing/confirming：忽略（同触发键，取消走 Esc/编辑窗）
        } else {
            startEditVoice(ic);
        }
        event.filterAndAccept();
        return;
    }

    // 语音会话键位（2026-12-22 对齐 win 12-21 定案）：
    // - recording：Esc 取消；其余普通键吞掉（防误输入）；Ctrl/Alt/Super
    //   组合键放行给应用（不抢系统/浏览器快捷键）；
    // - processing：Esc 取消；其余普通键**放行**（静音自动停后 processing
    //   是说话间隙常态，吞键=下句输入整段消失）；
    // - confirming：全部放行（取消/确认归编辑窗，Esc 是编辑窗的键）。
    if (state->voice) {
        // 断链看门狗（2026-12-23 实机楔死回归网）：会话里 poll 每 120ms
        // 必达；5s 内一次 poll 都没完成 = 轮询链已死（跨 IC reset 杀链类
        // 事故）。按键能进到这里恰好证明主线程活着——就地强制收场并让本键
        // 落回正常组合处理，用户无需重启 fcitx5 即可脱困。
        if (voice_last_poll_ms_ &&
            static_cast<uint64_t>(steadyMs()) - voice_last_poll_ms_ > 5000) {
            recoverVoice(ic, state);
        }
        if (!state->voice) {
            // 已被看门狗收场：落到下方正常组合逻辑（本键不吞）
        } else if (state->voice_phase == "confirming") {
            return;
        } else if (!event.isRelease() && sym == FcitxKey_Escape) {
            cancelVoice(ic);
            event.filterAndAccept();
            return;
        } else if (state->voice_phase != "recording") {
            return; // processing 放行
        } else if (key.states().testAny(
                       KeyStates(KeyState::Ctrl) | KeyState::Alt |
                       KeyState::Super)) {
            return;
        } else if (event.isRelease()) {
            return;
        } else {
            event.filterAndAccept();
            return;
        }
    }

    // 普通按键出现即清掉上一轮的语音错误提示（不打断新的组合）
    if (!state->voice && !state->voice_phase.empty()) {
        state->voice_phase.clear();
        state->voice_error.clear();
    }

    // 英文态直接放行
    if (state->english) return;

    // A21 V 模式态（2026-12-06，buffer 以 v 开头——拼音无 v 声母，与正常
    // 打字零冲突）：数字/字母/算术符号全部入 buffer 组算式或快接词（数字键
    // **不选候选**——算式连续性优先），Space 上屏首位候选（silent：日期/
    // 计算结果不进学习不打点），标点/Enter/翻页/Esc/退格落回下方既有分支
    // （Enter=原样上屏 buffer、标点=先上屏结果再走标点转换、Esc 清组合）。
    // 修饰组合键（Ctrl/Alt+X）放行给应用——vmode 无删词/置顶语义。
    // 本分支必须先于 A18 删词/置顶与数字选词分支（v 开头时 Shift+9=( 等
    // 符号是算式字符不是键位）。**不排 Repeat**：长按数字的自动重复若漏过
    // 本块会直通下方数字选词分支（它不排 V）——候选被长按选中上屏，违背
    // 「数字键不选候选」；普通组合态字母分支同样不排 Repeat，长按连续
    // 入 buffer 才是两态一致口径（2026-12-09 复核 P2，ROADMAP #27）。
    if (!state->buffer.empty() && state->buffer[0] == 'v' && !event.isRelease()) {
        // 无修饰键（Shift 算式符号 ( * + 除外）才入 buffer：Ctrl/Alt/Super
        // 组合键放行给应用
        const bool bare = !key.states().testAny(
            KeyStates(KeyState::Ctrl) | KeyState::Alt | KeyState::Super);
        // 算式字符直插（win 同款，2026-12-07 ROADMAP #24 终验定案）：XKB 送
        // 的已是移位后 keysym（Shift+8=asterisk），直接插符号本体——首版把
        // 符号 keysym 映射回数字（asterisk→8）令下方乘号/括号分支恒不可达，
        // 主人实机 v3*4*2 出 38482（=Shift+8 被当 '8'，乘号死支）。小键盘
        // KP 算式键同口径补齐（KP_Multiply/Divide 首版亦未接线）。
        char insert = 0;
        if (sym >= FcitxKey_a && sym <= FcitxKey_z && bare) {
            insert = static_cast<char>('a' + (sym - FcitxKey_a));
        } else if (sym >= FcitxKey_0 && sym <= FcitxKey_9 && bare) {
            insert = static_cast<char>('0' + (sym - FcitxKey_0));
        } else if (sym >= FcitxKey_KP_0 && sym <= FcitxKey_KP_9 && bare) {
            insert = static_cast<char>('0' + (sym - FcitxKey_KP_0));
        } else if (bare && (sym == FcitxKey_plus || sym == FcitxKey_equal ||
                            sym == FcitxKey_KP_Add)) {
            // = 与 + 同作加号（= 主位免 Shift；v3=4 即 v3+4）
            insert = '+';
        } else if (bare && (sym == FcitxKey_minus || sym == FcitxKey_KP_Subtract)) {
            insert = '-';
        } else if (bare && (sym == FcitxKey_asterisk || sym == FcitxKey_KP_Multiply)) {
            insert = '*';   // Shift+8 / 小键盘乘号
        } else if (bare && (sym == FcitxKey_slash || sym == FcitxKey_KP_Divide)) {
            insert = '/';
        } else if (bare && (sym == FcitxKey_period || sym == FcitxKey_KP_Decimal)) {
            insert = '.';
        } else if (bare && sym == FcitxKey_parenleft) {
            insert = '(';   // Shift+9
        } else if (bare && sym == FcitxKey_parenright) {
            insert = ')';   // Shift+0
        }
        if (insert) {
            event.filterAndAccept();
            if (state->buffer.size() < 32) {
                state->buffer.insert(state->buf_pos, 1, insert);
                state->buf_pos++;
                refresh(ic, 1);
            }
            return;
        }
        if (sym == FcitxKey_space && bare) {
            // 上屏首位候选（silent：不进学习/不打点——日期计算结果不是词）；
            // 无候选（非法 V 串/溢出数字/IPC 失败）→ 原样上屏 buffer 兜底，
            // 不再只 return 把空格直通给应用、V 组合还悬着（win 同款：
            // cands 空则 comp 落地，2026-12-09 复核 P2，ROADMAP #27）
            event.filterAndAccept();
            std::string text;
            if (auto list = ic->inputPanel().candidateList()) {
                int idx = list->cursorIndex();
                if (idx < 0) idx = 0;
                if (idx >= list->size()) idx = 0;
                if (idx < list->size()) text = list->candidate(idx).text().toString();
            }
            if (text.empty()) text = state->buffer;
            state->last_commit = text;
            ic->commitString(text);
            pushContext(state, text);
            state->buffer.clear();
            state->buf_pos = 0;
            refresh(ic, 0);
            return;
        }
        // Esc/BackSpace/Enter/翻页/方向键/标点：落回下方既有分支
        // （Esc 清组合、Enter 原样上屏、标点先上屏结果再转换——全部自然工作）
    }

    // 历史注记：AI 行带点选与 Tab/Shift+Tab 专用键已随 2026-11-28 续写撤除
    // 消亡；Alt+1..N 键位更早（2026-11-06 撤键、2026-11-26 撤整句）——
    // Alt+数字组合键在下方修饰键放行分支原样还给应用。

    // 带 Ctrl/Alt/Super 的组合键放行
    const KeyStates modifierCombo = KeyStates(KeyState::Ctrl) | KeyState::Alt | KeyState::Super;
    // A18 候选窗删词/置顶（2026-12-06，组合态限定，在修饰键放行之前判定）：
    //   Shift+数字 = 删该候选（学习条目热删；词库词 core 只读 → 桌面通知提示）
    //   Ctrl+数字  = 置顶该候选（learned 满次数热生效 + overrides 持久层，
    //                server 重启后恒定接管）
    // 非组合态一律原样放行——Ctrl+数字是应用高频快捷键，组合态外绝不拦截；
    // V 模式态（buffer v 开头）也放行（vmode 无删词/置顶语义，注释见上方
    // A21 分支）；多修饰（Ctrl+Alt 等）不拦（让给应用）。数字对齐选词分支
    // 口径：1-9 同位、0=第 10 个；Shift 数字经符号键位映射回序号。
    if (!state->buffer.empty() && state->buffer[0] != 'v' && !event.isRelease() &&
        !(key.states() & KeyState::Repeat)) {
        const bool ctrlOnly = key.states().test(KeyState::Ctrl) &&
                              !key.states().testAny(KeyStates(KeyState::Alt) | KeyState::Super);
        // 2026-12-16 实机修（主人 fangqi 删「房棋」报告）：fcitx5 Key::normalize()
        // 会把带 unicode 映射键（数字/符号）的 Shift 位剥掉（key.cpp 原注释
        // 「alt shift 1 should be alt + !」——Shift 已隐含在移位后 keysym 里），
        // 真实键盘 Shift+数字 到达 addon 是「移位后符号 keysym + 无 Shift 位」，
        // 原版按 shiftOnly 状态位判定恒不中 → 漏到标点兜底（先上屏首选再上
        // 符号，实机复现 fangqi+Shift+3 → 「放弃#」）。修法：US 布局这批符号
        // 没有裸键，keysym 命中符号表即等价 Shift 和弦（symbolShift）；另兼容
        // 「未移位 keysym + Shift 位」形态（event.origKey() 留有原始位）。
        // Ctrl 不移位 keysym、其位不被剥——置顶口径不受影响。
        const Key &rawKey = event.origKey();
        const bool rawShift = rawKey.states().test(KeyState::Shift) &&
                              !rawKey.states().testAny(KeyStates(KeyState::Ctrl) | KeyState::Alt | KeyState::Super);
        const bool noCmd = !key.states().testAny(KeyStates(KeyState::Ctrl) | KeyState::Alt | KeyState::Super);
        // 符号键位（Shift+1..9、Shift+0=parenright）与主键区/小键盘数字
        // 统一映射到 1..9、0（0=第 10 个；parenright 旧版漏映射——
        // 与上方注释「0=第 10 个」口径不符，2026-12-09 复核 P2）
        KeySym dsym = sym;
        switch (sym) {
        case FcitxKey_exclam: dsym = FcitxKey_1; break;
        case FcitxKey_at: dsym = FcitxKey_2; break;
        case FcitxKey_numbersign: dsym = FcitxKey_3; break;
        case FcitxKey_dollar: dsym = FcitxKey_4; break;
        case FcitxKey_percent: dsym = FcitxKey_5; break;
        case FcitxKey_asciicircum: dsym = FcitxKey_6; break;
        case FcitxKey_ampersand: dsym = FcitxKey_7; break;
        case FcitxKey_asterisk: dsym = FcitxKey_8; break;
        case FcitxKey_parenleft: dsym = FcitxKey_9; break;
        case FcitxKey_parenright: dsym = FcitxKey_0; break;
        default: break;
        }
        // symbolShift 只认符号表命中（KP 归一化在下方，裸小键盘数字
        // dsym 也 ≠ sym，不能算 Shift 和弦——否则抢掉小键盘选词）
        const bool symbolShift = (dsym != sym) && noCmd;
        if (dsym >= FcitxKey_KP_0 && dsym <= FcitxKey_KP_9) {
            dsym = static_cast<KeySym>(FcitxKey_0 + static_cast<int>(dsym - FcitxKey_KP_0));
        }
        if ((ctrlOnly || rawShift || symbolShift) &&
            ((dsym >= FcitxKey_1 && dsym <= FcitxKey_9) || dsym == FcitxKey_0)) {
            if (auto list = ic->inputPanel().candidateList()) {
                int idx = (dsym == FcitxKey_0) ? 9 : static_cast<int>(dsym - FcitxKey_1);
                if (idx < list->size()) {
                    event.filterAndAccept();
                    const std::string text = list->candidate(idx).text().toString();
                    if (ctrlOnly) {
                        client_.overrideBoost(state->buffer, text);
                    } else if (!client_.learnRemove(state->buffer, text)) {
                        // 词库词（core 只读）无学习条目可删——桌面通知
                        // （语音编辑同款通道，瞬时组合态弹窗会打断输入）
                        client_.notify(
                            "灵犀删词",
                            "「" + text + "」是词库词（只读），只有学习过的词可删");
                    }
                    refresh(ic, 1); // 重查刷新：删词回退排序 / 置顶上首位
                    return;
                }
            }
        }
    }
    // A19 四轮（2026-12-06）联想窗删个人联想对（Shift+数字，A18 同款手感）：
    // 删「上一词→该联想词」的个人邻接边（server 移内存边 + tombstone 落盘，
    // 重启 seed 不再挖回）；词库成组词条目不在个人表 → 桌面通知提示。
    // 放行口径同 A18：只在联想窗在场时拦截 Shift+1..3，其余场景原样给应用。
    if (state->assoc_panel && !state->assoc_cands.empty() && !event.isRelease() &&
        !(key.states() & KeyState::Repeat)) {
        // Shift 判定同 A18 实机修（2026-12-16）：Key::normalize() 剥掉符号键
        // 的 Shift 位，认移位后符号 keysym + origKey 原始位，不认状态位。
        const Key &rawKey = event.origKey();
        const bool rawShift = rawKey.states().test(KeyState::Shift) &&
                              !rawKey.states().testAny(KeyStates(KeyState::Ctrl) | KeyState::Alt | KeyState::Super);
        const bool noCmd = !key.states().testAny(KeyStates(KeyState::Ctrl) | KeyState::Alt | KeyState::Super);
        // 联想窗最多 3 项：Shift+1..3 的符号键位映射回序号
        KeySym dsym = sym;
        switch (sym) {
        case FcitxKey_exclam: dsym = FcitxKey_1; break;
        case FcitxKey_at: dsym = FcitxKey_2; break;
        case FcitxKey_numbersign: dsym = FcitxKey_3; break;
        default: break;
        }
        const bool symbolShift = (dsym != sym) && noCmd;
        if ((rawShift || symbolShift) && dsym >= FcitxKey_1 && dsym <= FcitxKey_3) {
            int idx = static_cast<int>(dsym - FcitxKey_1);
            if (idx < static_cast<int>(state->assoc_cands.size())) {
                event.filterAndAccept();
                const std::string text = state->assoc_cands[idx].text;
                if (client_.assocRemove(state->assoc_prev_input,
                                        state->assoc_prev_text, text)) {
                    state->assoc_cands.erase(state->assoc_cands.begin() + idx);
                    state->assoc_pys.erase(state->assoc_pys.begin() + idx);
                    rebuildCandidates(ic); // 空了自然收窗
                } else {
                    client_.notify(
                        "灵犀删词",
                        "「" + text + "」来自词库搭配，不是个人联想记录，无法删除");
                }
                return;
            }
        }
    }
    if (key.states().testAny(modifierCombo)) return;
    if (event.isRelease()) return;

    // P3-A3 标点面板键位（buffer 恒空）: 数字 1-9 选、空格上首位、Esc/退格关闭。
    // 字母/回车/其他标点 → 关闭面板后继续走各自的正常分支。
    if (state->punc_panel && !state->punc_cands.empty()) {
        // 数字选标点（1–9），小键盘数字同义；超出候选数的数字键吞掉。
        KeySym psym = sym;
        if (sym >= FcitxKey_KP_0 && sym <= FcitxKey_KP_9) {
            psym = static_cast<KeySym>(FcitxKey_0 + static_cast<int>(sym - FcitxKey_KP_0));
        }
        if (psym >= FcitxKey_1 && psym <= FcitxKey_9) {
            int idx = static_cast<int>(psym - FcitxKey_1);
            if (idx < static_cast<int>(state->punc_cands.size())) {
                commitSilent(ic, state->punc_cands[idx].text);
                event.filterAndAccept();
            }
            return;
        }
        if (sym == FcitxKey_space) {
            commitSilent(ic, state->punc_cands.front().text);
            event.filterAndAccept();
            return;
        }
        closePuncPanel(ic);
        if (sym == FcitxKey_Escape || sym == FcitxKey_BackSpace) {
            event.filterAndAccept();
            return;
        }
        if (sym == FcitxKey_Return) return; // 放行回车
        // 字母/标点等：落到下方正常分支
    }

    // A19 句尾联想面板键位（buffer 恒空，组合上屏后出现）：数字 1-3 选词、
    // 分号/空格选第一个并链式（空格对齐通用输入法「空格=选首位」肌肉记忆，
    // 六轮 2026-12-06 主人拍板；真打词间空格先 Esc 收窗）；Esc 清窗吞键；
    // 字母/标点/回车 = 清窗后继续走各自正常分支（字母进组合）。
    // 超界数字吞键（同标点面板口径）。
    if (state->assoc_panel && !state->assoc_cands.empty() && !event.isRelease()) {
        KeySym asym = sym;
        if (sym >= FcitxKey_KP_0 && sym <= FcitxKey_KP_9) {
            asym = static_cast<KeySym>(FcitxKey_0 + static_cast<int>(sym - FcitxKey_KP_0));
        }
        if (asym >= FcitxKey_1 && asym <= FcitxKey_9) {
            int idx = static_cast<int>(asym - FcitxKey_1);
            if (idx < static_cast<int>(state->assoc_cands.size())) {
                commitAssocWord(ic, static_cast<size_t>(idx));
            } else {
                closeAssocPanel(ic); // 超界数字 = 放弃联想
            }
            event.filterAndAccept();
            return;
        }
        if (sym == FcitxKey_semicolon || sym == FcitxKey_space) {
            commitAssocWord(ic, 0);
            event.filterAndAccept();
            return;
        }
        if (sym == FcitxKey_Escape) {
            closeAssocPanel(ic);
            event.filterAndAccept();
            return;
        }
        // 空格/字母/标点等：清窗后落到下方正常分支
        closeAssocPanel(ic);
    }

    switch (sym) {
    case FcitxKey_BackSpace:
        // 删组合内光标前一个字符（光标在串首时吞键：不能把退格漏给应用
        // 误删应用文本，也不能误触发兜底顶屏）。A12 逐字确认：光标在剩余
        // 拼音头部且已有已选段 → 撤销最后一个已选段；剩余拼音删空同理
        // （退回最后一个已选段，绝不清组合）。
        if (state->buffer.empty() && state->picks.empty()) return;
        event.filterAndAccept();
        if (state->buf_pos > 0) {
            state->buffer.erase(state->buf_pos - 1, 1);
            state->buf_pos--;
            if (state->buffer.empty() && !state->picks.empty()) {
                undoPick(ic);
                return;
            }
            refresh(ic, 1);
            return;
        }
        if (!state->picks.empty()) undoPick(ic); // 光标在头：撤销上一个已选段
        return;

    case FcitxKey_Escape:
        if (!state->buffer.empty() || !state->picks.empty()) {
            clearPicks(state); // A12: 整体取消（已选段一并作废）
            state->buffer.clear();
            state->buf_pos = 0;
            refresh(ic, 1);
            event.filterAndAccept();
        }
        return;

    case FcitxKey_Left:
    case FcitxKey_KP_Left:
    case FcitxKey_Right:
    case FcitxKey_KP_Right:
    case FcitxKey_Home:
    case FcitxKey_KP_Home:
    case FcitxKey_End:
    case FcitxKey_KP_End:
    case FcitxKey_Delete:
    case FcitxKey_KP_Delete: {
        // 组合内光标编辑（fcitx5-pinyin 同款）：←/→ 移动、Home/End 到首尾、
        // Delete 删光标后字符。移动零 IPC（只重设 preedit）；删除触发重查。
        // 无组合态放行给应用——旧实现方向键落到兜底分支会把原始拼音顶上屏。
        if (state->buffer.empty()) return;
        event.filterAndAccept();
        const size_t len = state->buffer.size();
        bool edited = false;
        if (sym == FcitxKey_Left || sym == FcitxKey_KP_Left) {
            if (state->buf_pos > 0) state->buf_pos--;
        } else if (sym == FcitxKey_Right || sym == FcitxKey_KP_Right) {
            if (state->buf_pos < len) state->buf_pos++;
        } else if (sym == FcitxKey_Home || sym == FcitxKey_KP_Home) {
            state->buf_pos = 0;
        } else if (sym == FcitxKey_End || sym == FcitxKey_KP_End) {
            state->buf_pos = len;
        } else { // Delete: 删光标后字符；在串尾时无操作
            if (state->buf_pos < len) {
                state->buffer.erase(state->buf_pos, 1);
                edited = true;
            }
        }
        if (edited && state->buffer.empty() && !state->picks.empty()) {
            undoPick(ic); // A12: 剩余拼音删空 → 退回最后一个已选段
            return;
        }
        if (edited) {
            refresh(ic, 1);
        } else {
            applyBufferPreedit(ic);
            ic->updateUserInterface(UserInterfaceComponent::InputPanel, true);
        }
        return;
    }

    case FcitxKey_Return:
    case FcitxKey_KP_Enter: // 小键盘 Enter 同 Return（否则漏到兜底会把组合顶屏再放行回车）
        if (!state->buffer.empty()) {
            // A12: 逐字确认中途原样上屏「已选字 + 剩余拼音」且不带 input
            // （「朱yuanzhang」不是词，学了是垃圾）；平时沿用旧口径带 input。
            commitRawComposition(ic);
            event.filterAndAccept();
        }
        return;

    case FcitxKey_space:
        if (state->buffer.empty()) return; // 词间空格放行
        if (auto list = ic->inputPanel().candidateList()) {
            int idx = list->cursorIndex();
            if (idx < 0) idx = 0;
            if (idx >= list->size()) idx = 0; // 游标越界防御: 回页首，不越界取词
            if (idx < list->size()) {
                list->candidate(idx).select(ic); // 前缀候选 = 逐字（不结束组合）
            }
        } else {
            commitRawComposition(ic); // 引擎不可用：原样上屏
        }
        event.filterAndAccept();
        return;

    case FcitxKey_Page_Up:
    case FcitxKey_Page_Down:
    case FcitxKey_Up:
    case FcitxKey_Down:
    case FcitxKey_minus:
    case FcitxKey_equal:
    case FcitxKey_KP_Subtract:
    case FcitxKey_KP_Add: {
        // 组合态翻页（零 IPC、preedit 不动、不误上屏）:
        // PgUp/PgDn、↑/↓、-/=（fcitx5-pinyin 同款默认键位）。
        // 无组合态放行给应用；单页/标点面板时只吞不放，避免组合态下光标乱跑。
        if (state->buffer.empty()) return;
        event.filterAndAccept();
        const bool forward = (sym == FcitxKey_Page_Down || sym == FcitxKey_Down ||
                              sym == FcitxKey_equal || sym == FcitxKey_KP_Add);
        stepPage(ic, forward ? 1 : -1);
        return;
    }
    default:
        break;
    }

    // 数字 1-9、0 选词（0 = 第 10 个候选；纯词库）。
    // 小键盘数字（KP_0..KP_9）归一化为主键盘数字后同义处理（2026-11 补齐，
    // 此前漏到兜底分支会把组合顶屏）。
    // 历史注记：续写槽（⇥/⇥⇥）不占数字键的拦截防御随 2026-11-28 续写撤除
    // 一并出清（Tab/Shift+Tab 专用键同撤，FEATURES §4 A14）。
    KeySym sel = sym;
    if (sym >= FcitxKey_KP_0 && sym <= FcitxKey_KP_9) {
        sel = static_cast<KeySym>(FcitxKey_0 + static_cast<int>(sym - FcitxKey_KP_0));
    }
    if (((sel >= FcitxKey_1 && sel <= FcitxKey_9) || sel == FcitxKey_0) &&
        !state->buffer.empty()) {
        if (auto list = ic->inputPanel().candidateList()) {
            int idx = (sel == FcitxKey_0) ? 9 : static_cast<int>(sel - FcitxKey_1);
            if (idx < list->size()) {
                list->candidate(idx).select(ic);
                event.filterAndAccept();
            }
        }
        return;
    }

    // 小写字母进入组合态（在组合内光标处插入）。组合已达 64 字符上限时吞键
    // 不插入：把字母漏给应用会在文档里插进游离的拉丁字母，比按键无响应更糟。
    if (sym >= FcitxKey_a && sym <= FcitxKey_z) {
        event.filterAndAccept();
        if (state->buffer.size() < 64) {
            state->buffer.insert(state->buf_pos, 1, static_cast<char>('a' + (sym - FcitxKey_a)));
            state->buf_pos++;
            refresh(ic, 1);
        }
        return;
    }

    // A19 二轮（2026-12-06）：组合态分号 = 上屏游标候选并进联想窗（搜狗
    // 「分号」全程联想键语义：shengri+; → 生日上屏+联想窗出下一词，; 再按
    // 链式续选）。首版只做了联想窗出现后的半段——组合态分号走标点路径
    // 上屏「生日；」，主人实机测试撞上（12-06 反馈）。微软双拼分号承担
    // ing（方案=微软）不入此分支；V 模式（v 词头）分号维持标点语义；
    // 非组合态落到下方标点路径（全角；不变）。
    if (sym == FcitxKey_semicolon && !sp_semicolon_enabled() &&
        !state->buffer.empty() && state->buffer[0] != 'v') {
        event.filterAndAccept();
        if (auto list = ic->inputPanel().candidateList()) {
            int idx = list->cursorIndex();
            if (idx < 0) idx = 0;
            if (idx >= list->size()) idx = 0; // 游标越界防御: 回页首（同空格）
            if (idx < list->size()) {
                list->candidate(idx).select(ic); // 空格同路径 → commit() 触发联想窗
            }
        } else {
            commitRawComposition(ic); // 引擎不可用：原样上屏（同空格）
        }
        return;
    }
    // R9 撇号分音节（xi'an）：组合态 `'` 入 buffer 作切分墙（server 侧落
    // 音节墙、词可跨墙），非组合态走下方标点配对路径不变。微软双拼的 ing
    // 在分号键（方案=微软时放行入组合，与 win ime_lingxi.py 同口径）。
    if (sym == FcitxKey_apostrophe ||
        (sym == FcitxKey_semicolon && sp_semicolon_enabled())) {
        if (!state->buffer.empty()) {
            event.filterAndAccept();
            if (state->buffer.size() < 64) {
                state->buffer.insert(state->buf_pos, 1,
                                     sym == FcitxKey_apostrophe ? '\''
                                                                : ';');
                state->buf_pos++;
                refresh(ic, 1);
            }
            return;
        }
        // 非组合态：落到下方标点路径（弯引号/分号配对不变）
    }

    // 标点/符号（无修饰的可打印字符）：
    // P3-A3: 候选 ≥3 的标点（[ { < 等）→ 先上屏组合，再弹数字键选择面板
    // （面板候选 silent：上屏不记日志/不学习，与直打标点一致）；
    // 候选 <3（含配对引号——2 候选，必须走 pushPunctuationV2 配对状态机）
    // 保持 M2 行为: 先上屏组合，再上屏转换结果。"ni"+"," → "你"+"，"。
    uint32_t c = Key::keySymToUnicode(sym);
    if (c && !key.isKeyPad() && !key.hasModifier()) {
        std::vector<std::string> puncCands;
        if (auto *punct = instance_->addonManager().addon("punctuation", true)) {
            puncCands = punct->call<IPunctuation::getPunctuationCandidates>("zh_CN", c);
        }
        if (puncCands.size() >= kPuncPanelMin) {
            commitComposition(ic); // 组合先上屏（默认候选，与 pinyin 一致）
            state->punc_panel = true;
            state->punc_cands.clear();
            for (auto &s : puncCands) {
                state->punc_cands.push_back(lingxi::Candidate{s});
            }
            rebuildCandidates(ic);
            event.filterAndAccept();
            return;
        }
        std::string punc;
        if (auto *punct = instance_->addonManager().addon("punctuation", true)) {
            // 模块返回配对感知的结果: 首次引号给开引号、再次给闭引号；
            // second 非空表示"配对一起打"模式（打出成对的两半）
            auto result =
                punct->call<IPunctuation::pushPunctuationV2>("zh_CN", ic, c);
            punc = result.first;
            punc += result.second;
        }
        // 组合先上屏（默认候选，与 pinyin 一致；无候选则原样上屏拼音）
        commitComposition(ic);
        if (!punc.empty()) {
            ic->commitString(punc);
            event.filterAndAccept();
            return;
        }
        // 无标点映射（如 @、大写字母）：组合已上屏，原键放行给应用
        return;
    }

    // 其余按键：先把未上屏的拼音原串顶上去，再放行原键。
    // A12: 逐字确认中途原样上屏「已选字 + 剩余拼音」、不带 input（放行类
    // 动作与 Enter 同口径，绝不只上半个输入）。
    if (!state->buffer.empty()) commitRawComposition(ic);
}

void LingxiEngine::reset(const InputMethodEntry &, InputContextEvent &event) {
    auto *state = event.inputContext()->propertyFor(&factory_);
    // 失焦/切走（2026-12-22 编辑窗确认制改版，对齐 win 12-21 定案）：
    // - recording：取消会话（原口径——结果不落错窗）；
    // - processing + 编辑窗关：取消（直投路径无确认环节，防错窗上屏）；
    // - processing + 编辑窗开 / confirming：会话存活——静音自动停后切窗是
    //   说话间隙常态，ready 转 confirming 弹编辑窗，确认时刻的前台才是
    //   归宿（正是确认制要解决的丢字场景；编辑窗弹窗夺焦本身也走这里）。
    //   只作废本地组合，不动语音状态与轮询链（voiceIc_ 绑定发起 IC 继续
    //   打到 server）。
    // 2026-12-23 实机楔死根因（上屏落空 + 吞键 + 图标卡「语」三症状同源）：
    // reset 在**任何**输入上下文的焦点事件上都会触发——本 IC 无会话时
    // （voice=false）keep_voice 恒 false，旧代码照样 cancelVoicePoll()，把
    // **别的 IC 上存活会话**的常驻轮询定时器杀掉：发起 IC 卡死 recording
    // （吞键 = 打不了字、状态区卡「语」），server 侧无人取件独走 ready。
    // 全局链操作（voiceCancel/杀轮询定时器）一律以「本 IC 是否会话发起方」
    // 门控；非会话 IC 的 reset 只清本 IC 瞬态文案。
    const bool session_ic = state->voice;
    const bool keep_voice =
        session_ic && state->voice_phase != "recording" &&
        (state->voice_phase == "confirming" || state->voice_editor);
    if (session_ic && !keep_voice) {
        client_.voiceCancel();
        cancelVoicePoll();
        state->voice = false;
        state->voice_edit = false;
        state->voice_phase.clear();
        state->voice_error.clear();
        // 会话被 reset 收掉也要刷状态区（否则图标停留在「语」）
        event.inputContext()->updateUserInterface(
            UserInterfaceComponent::StatusArea);
        voiceTrace("reset cancel ic=" + event.inputContext()->program());
    } else if (!session_ic) {
        state->voice_phase.clear();
        state->voice_error.clear();
        voiceTrace("reset pass ic=" + event.inputContext()->program());
    } else {
        voiceTrace("reset keep ic=" + event.inputContext()->program() +
                   " phase=" + state->voice_phase);
    }
    clearPicks(state); // A12: 失焦/重置连已选段一并作废
    state->buffer.clear();
    state->buf_pos = 0;
    state->shiftArmed = false;
    state->ctrlArmed = false;
    state->ctrl_last_tap_ms = 0;
    state->punc_panel = false; // P3-A3: 失焦收起标点面板
    state->punc_cands.clear();
    state->assoc_panel = false; // A19: 失焦收起联想窗
    state->assoc_cands.clear();
    state->assoc_pys.clear();
    state->all_cands.clear();
    refresh(event.inputContext(), 0); // 失焦/重置：取消空闲重查
}

std::string LingxiEngine::subModeLabelImpl(const InputMethodEntry &,
                                           InputContext &inputContext) {
    auto *state = inputContext.propertyFor(&factory_);
    if (state->voice) return "语";
    return state->english ? "英" : "中";
}

class LingxiEngineFactory : public AddonFactory {
    AddonInstance *create(AddonManager *manager) override {
        return new LingxiEngine(manager->instance());
    }
};

FCITX_ADDON_FACTORY(LingxiEngineFactory)

} // namespace fcitx
