// lingxi-server 的 socket 客户端：持久连接、断线重连、按需拉起 server。
// fcitx5 主线程单线程调用，无需加锁。
#pragma once

#include <chrono>
#include <string>
#include <utility>
#include <vector>

#include "lxjson.h"

namespace lingxi {

struct Candidate {
    std::string text;
    /// A12 逐字/分词确认: 0 = 整串候选（选中即结束组合）；>0 = 前缀候选
    /// （单字/分词），值 = 选中它要从组合里切掉的原始键数，选中不结束组合。
    size_t partial = 0;
};

/// query 结果：候选 + 重排状态。
struct QueryResult {
    std::vector<Candidate> cands;
    // A9 本地逐键级重排；连接失败/旧服务器为空串（按 off 处理）。
    // ready 时候选第 2 位已由 server 放好 AI 选中词（server 响应带
    // comment="AI↑"，addon 不渲染——2026-11-29 展现与 win 对齐）
    std::string rerank;
    // A19 句尾联想开关（2026-12-06）：server 每 query 下发 input.conf
    // 「句尾联想 =」实时值；连接失败/旧服务器=false（缺省关）。
    bool assoc_tail = false;
};

/// 语音输入 IPC 结果（2026-11）。state:
/// idle | recording | processing | ready | error；ready 时 text 为最终上屏文本；
/// partial 为录音/识别期间的最新流式转写（悬浮面板/preedit 实时显示用）。
struct VoiceStatus {
    bool ok = false;
    std::string state;
    std::string text;
    std::string raw;
    std::string partial;
    std::string error;
    long elapsed_ms = 0;
    /// 最长录音时长 ms（LINGXI_VOICE_MAX_MS）——preedit 据此
    /// 显示「已讲/上限」。由 parse_voice 填充。
    long max_ms = 0;
    /// 语音多行提交开关（input.conf「语音多行提交」，经 voice_poll 下发）——
    /// pollVoice/applyVoiceEdit 据此选择分行提交或压平。缺字段 = 旧 server = 关。
    bool multiline_commit = false;
    /// 编辑窗确认制开关（input.conf「语音编辑窗」，经 voice_poll 下发）——
    /// reset 失焦存活判定用（开=processing/confirming 切窗存活）。缺字段 = 关。
    bool editor_commit = false;
    /// 面板在线标志（A29，2026-12-23，经 voice_poll 下发）：voice_watch 有
    /// 订阅者（GNOME 胶囊扩展）= true。addon 据此把会话态 preedit 全让给
    /// 胶囊（文本框零提示，win「胶囊缺席才回退浮标」同款）。缺字段 = 旧
    /// server = 面板缺席（preedit 兜底照旧）。
    bool panel = false;
};

/// §3.4 握手结果：server 健康状态（版本/词典规模）。
/// reachable=false = 连接失败/应答不可解析（连接问题由 spawn 失败通知覆盖，
/// 健康检查不重复报警）；ok=false 或 version/total 缺失 = 旧版 server。
struct HealthStatus {
    bool reachable = false;
    bool ok = false;
    std::string version;
    long total = -1;
};

class IpcClient {
public:
    /// socketPath 为空则用 $XDG_RUNTIME_DIR/lingxi.sock；
    /// serverCommand 支持 "~/" 前缀（按 $HOME 展开），为空则用默认安装位置。
    IpcClient(std::string socketPath, std::string serverCommand);
    ~IpcClient();

    /// P3-C1: 按配置重设 socket 路径与拉起命令（空值 = 默认，与构造一致）。
    /// 断开现有连接，下次 query 按新值重连。
    void reconfigure(std::string socketPath, std::string serverCommand);

    IpcClient(const IpcClient &) = delete;
    IpcClient &operator=(const IpcClient &) = delete;

    /// 查询候选。失败返回空候选 + rerank=off（不抛异常）。
    /// context = P0a 会话上文（现役消费方 = A9 重排个性化）。
    QueryResult query(const std::string &input, int limit,
                      const std::string &context = "");

    /// 上屏打点（M4 学习数据源）。input = 上屏时刻的组合态拼音（学习配对信号）。
    /// source = "voice" 上屏来源标记（server 侧不落盘）。失败静默。
    /// 历史注记：context 参数（P2 记忆）与 source="ghost"（续写）随
    /// 2026-11-28 续写撤除删除（FEATURES §4 A14）。
    void sendCommit(const std::string &text, const std::string &input,
                    const std::string &source = "");

    /// A18（2026-12-06）候选窗删词：删除学习条目（input+text 键口径同 commit）。
    /// 返回 false = 词库词（core 只读，无学习条目）或请求失败——调用方提示。
    bool learnRemove(const std::string &input, const std::string &text);

    /// A18 候选窗置顶：learned 满次数热生效 + overrides 持久层写盘
    /// （server 重启后由词库加载接管）。失败返回 false。
    bool overrideBoost(const std::string &input, const std::string &text);

    /// A19 句尾联想：已上屏词的下一个词（词库成组词+个人邻接对，server
    /// 合并）。失败返回空 items（联想窗静默不出现——数据驱动，无词不出）。
    /// A22: filter=off|pending|ready（LLM 筛选三态），context=会话上文。
    lxjson::AssocNextResult assocNext(const std::string &input,
                                      const std::string &text,
                                      const std::string &context = "");

    /// A19 四轮（2026-12-06）候选窗删个人联想对（Shift+数字）。返回 false =
    /// 词库成组词条目（不在个人表）或请求失败——调用方提示。
    bool assocRemove(const std::string &input, const std::string &prev,
                     const std::string &next);

    /// A21 V 模式：v 开头的数字/日期/计算查询（纯规则，server vmode::resolve）。
    /// 失败返回空列表（前端原样上屏兜底）。
    std::vector<std::string> vmodeQuery(const std::string &input);

    /// 语音输入（2026-11）: 开始/结束/轮询/取消。失败时返回 ok=false + error。
    /// 这些请求都是毫秒级（录音/识别在 server 侧异步），不会卡住按键路径。
    /// P4 第二批: voiceStart 可带 mode="edit" + target（上一段上屏全文）走
    /// 语音编辑；mode/target 为空即普通听写。
    VoiceStatus voiceStart(const std::string &mode = "", const std::string &target = "");
    VoiceStatus voiceStop();
    /// 2026-12-22 编辑窗确认制：Confirming 态随 poll 捎带焦点程序名（页脚
    /// 目标）；空串 = 旧版请求体（{"op":"voice_poll"}）。
    VoiceStatus voicePoll(const std::string &focusTarget = "");
    VoiceStatus voiceCancel();

    /// §3.4 握手探测：只探测**已建立**的连接，不触发拉起/重连——健康检查
    /// 不得抢在正常按键路径前面拉响 spawn 流程。未连接返回 reachable=false。
    HealthStatus health();

    /// 桌面通知（org.freedesktop.Notifications）。用于 addon 侧重要事件
    /// （语音编辑应用不支持/原文变化等 preedit 瞬时提示覆盖不到的场景）。
    void notify(const std::string &title, const std::string &body);

private:
    VoiceStatus voiceRequest(const std::string &action);
    bool connected() const { return fd_ >= 0; }
    bool connectOnce();
    /// 确保连接可用；连不上时（节流地）拉起 server 并重试。
    bool ensureConnected();
    bool request(const std::string &line, std::string &resp);
    void closeFd();
    void spawnServer();
    void notifySpawnFailure(); // 走桌面通知，不静默

    std::string socketPath_;
    std::string serverCommand_;
    int fd_ = -1;
    std::chrono::steady_clock::time_point lastSpawn_{};
    bool spawnFailed_ = false; // 拉起已失败（二进制缺失/fork 失败），重试窗口可提前放弃
    bool notified_ = false;    // 通知节流：一轮失败只通知一次，连接恢复后复位
};

} // namespace lingxi
