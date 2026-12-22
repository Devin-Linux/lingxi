#include "ipc_client.h"

#include <fcntl.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

#include <cerrno>
#include <cstdio>
#include <cstring>

#include "lxjson.h"

namespace lingxi {

using Clock = std::chrono::steady_clock;

static constexpr auto kSpawnCooldown = std::chrono::seconds(5);
static constexpr int kConnectRetries = 60; // 拉起后最多等 ~2s（server 加载词库 ~150ms）
static constexpr useconds_t kConnectRetryUs = 30 * 1000;
static constexpr long kIoTimeoutMs = 300; // 读写超时；正常应答 ~2ms

IpcClient::IpcClient(std::string socketPath, std::string serverCommand) {
    reconfigure(std::move(socketPath), std::move(serverCommand));
}

void IpcClient::reconfigure(std::string socketPath, std::string serverCommand) {
    closeFd();
    lastSpawn_ = {};
    socketPath_ = std::move(socketPath);
    serverCommand_ = std::move(serverCommand);
    if (socketPath_.empty()) {
        const char *xdg = getenv("XDG_RUNTIME_DIR");
        socketPath_ = (xdg ? std::string(xdg) : std::string("/run/user/1000")) + "/lingxi.sock";
    }
    if (serverCommand_.empty()) serverCommand_ = "~/.local/bin/lingxi-server";
}

IpcClient::~IpcClient() { closeFd(); }

void IpcClient::closeFd() {
    if (fd_ >= 0) {
        ::close(fd_);
        fd_ = -1;
    }
}

static std::string expandHome(const std::string &s) {
    if (s.rfind("~/", 0) != 0) return s;
    const char *home = getenv("HOME");
    if (!home) return s;
    return std::string(home) + s.substr(1);
}

bool IpcClient::connectOnce() {
    closeFd();
    fd_ = ::socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd_ < 0) return false;
    struct timeval tv;
    tv.tv_sec = 0;
    tv.tv_usec = kIoTimeoutMs * 1000;
    setsockopt(fd_, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    setsockopt(fd_, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
    sockaddr_un addr{};
    addr.sun_family = AF_UNIX;
    if (socketPath_.size() >= sizeof(addr.sun_path)) return false;
    strncpy(addr.sun_path, socketPath_.c_str(), sizeof(addr.sun_path) - 1);
    if (::connect(fd_, reinterpret_cast<struct sockaddr *>(&addr), sizeof(addr)) != 0) {
        closeFd();
        return false;
    }
    return true;
}

/// fork+exec 脱离进程树运行 cmd；返回是否成功 fork 出 daemon。
/// 双 fork：中间进程立即退出，父进程 waitpid 回收，daemon 由 init 接管。
static bool fork_daemon(const std::string &cmd) {
    pid_t pid = ::fork();
    if (pid < 0) return false;
    if (pid == 0) {
        pid_t pid2 = ::fork();
        if (pid2 == 0) {
            ::setsid();
            int devnull = ::open("/dev/null", O_RDWR);
            if (devnull >= 0) {
                dup2(devnull, STDIN_FILENO);
                dup2(devnull, STDOUT_FILENO);
                dup2(devnull, STDERR_FILENO);
                if (devnull > STDERR_FILENO) ::close(devnull);
            }
            ::execl(cmd.c_str(), cmd.c_str(), static_cast<char *>(nullptr));
            _exit(127); // exec 失败
        }
        _exit(pid2 < 0 ? 126 : 0);
    }
    int status = 0;
    ::waitpid(pid, &status, 0);
    return WIFEXITED(status) && WEXITSTATUS(status) == 0;
}

void IpcClient::spawnServer() {
    std::string cmd = expandHome(serverCommand_);
    if (access(cmd.c_str(), X_OK) != 0) {
        spawnFailed_ = true; // 二进制不存在，直接走通知
        return;
    }
    if (!fork_daemon(cmd)) spawnFailed_ = true;
}

void IpcClient::notify(const std::string &title, const std::string &body) {
    std::string shcmd =
        "gdbus call --session --dest org.freedesktop.Notifications --object-path "
        "/org/freedesktop/Notifications --method org.freedesktop.Notifications.Notify "
        "'灵犀拼音' 0 '' '" + title + "' '" + body + "'";
    pid_t pid = ::fork();
    if (pid == 0) {
        ::setsid();
        int devnull = ::open("/dev/null", O_RDWR);
        if (devnull >= 0) {
            dup2(devnull, STDIN_FILENO);
            dup2(devnull, STDOUT_FILENO);
            dup2(devnull, STDERR_FILENO);
            if (devnull > STDERR_FILENO) ::close(devnull);
        }
        ::execl("/bin/sh", "sh", "-c", shcmd.c_str(), static_cast<char *>(nullptr));
        _exit(127);
    }
    if (pid > 0) ::waitpid(pid, nullptr, 0);
}

void IpcClient::notifySpawnFailure() {
    std::string cmd = expandHome(serverCommand_);
    std::string quoted;
    for (char c : cmd) {
        if (c == '\'') quoted += "'\\''";
        else quoted += c;
    }
    notify("灵犀引擎启动失败",
           "无法启动 lingxi-server（" + quoted + "），请检查 ~/.local/bin 安装。");
}

bool IpcClient::ensureConnected() {
    if (connected()) return true;
    if (!connectOnce()) {
        auto now = Clock::now();
        if (now - lastSpawn_ < kSpawnCooldown) {
            fprintf(stderr, "lingxi-addon: spawn 冷却中，本次不拉起\n");
            return false;
        }
        lastSpawn_ = now;
        fprintf(stderr, "lingxi-addon: 连接失败，尝试拉起 server (%s)\n",
                expandHome(serverCommand_).c_str());
        spawnServer();
        for (int i = 0; i < kConnectRetries && !connected(); i++) {
            // 二进制缺失/fork 已失败：socket 永远不会出现，提前放弃，
            // 不再白等整个重试窗口（旧实现首键要卡满 ~1.8s 才降级）。
            if (spawnFailed_) break;
            connectOnce();
            if (!connected()) usleep(kConnectRetryUs);
        }
        if (!connected()) {
            fprintf(stderr, "lingxi-addon: 拉起后仍连不上（spawnFailed=%d）\n",
                    spawnFailed_ ? 1 : 0);
            // 桌面通知只发一次（含二进制缺失的情形——旧实现对缺失反而不
            // 通知，与 spawnServer 的注释语义相反）；5s 冷却内的后续按键静默降级。
            if (!notified_) {
                notifySpawnFailure();
                notified_ = true;
            }
            spawnFailed_ = true;
            return false;
        }
        fprintf(stderr, "lingxi-addon: server 已拉起并连上\n");
    }
    spawnFailed_ = false; // 连接恢复，下次失败重新拉起/通知
    notified_ = false;
    return true;
}

bool IpcClient::request(const std::string &line, std::string &resp) {
    std::string payload = line + "\n";
    size_t total = 0;
    while (total < payload.size()) {
        // MSG_NOSIGNAL：对端关闭（server 重启窗口期/长组合串）后写管道触发
        // SIGPIPE 会直接杀死 fcitx5 本进程——addon .so 寄宿在 fcitx5 内，
        // 不设进程级忽略，只在写路径屏蔽（2026-12-09 复核 P1，ROADMAP #25）。
        ssize_t n = ::send(fd_, payload.data() + total, payload.size() - total,
                           MSG_NOSIGNAL);
        if (n <= 0) {
            if (n < 0 && errno == EINTR) continue;
            closeFd();
            return false;
        }
        total += static_cast<size_t>(n);
    }
    resp.clear();
    char buf[4096];
    for (;;) {
        ssize_t n = ::read(fd_, buf, sizeof(buf));
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) {
            closeFd();
            return false;
        }
        resp.append(buf, static_cast<size_t>(n));
        if (resp.find('\n') != std::string::npos) break;
    }
    return true;
}

QueryResult IpcClient::query(const std::string &input, int limit,
                                const std::string &context) {
    QueryResult out;
    if (!ensureConnected()) return out;
    std::string resp;
    // A12: 恒声明认得前缀候选（本 addon 就是带 partial 的前端；旧 server
    // 忽略未知字段，请求里多这一个键不改变旧行为）
    if (!request(lxjson::make_query(input, limit, context, true), resp)) return out;
    lxjson::QueryResponse r;
    if (!lxjson::parse_query(resp, r) || !r.ok) return out;
    out.rerank = std::move(r.rerank);
    out.assoc_tail = r.assoc_tail;
    out.cands.reserve(r.cands.size());
    for (auto &c : r.cands) {
        out.cands.push_back(Candidate{std::move(c.text), c.partial});
    }
    return out;
}

// A19 句尾联想查询（不在逐键热路径：commit 后一次 + 链式续选一次 +
// A22 筛选就绪空闲续查）。context = 会话上文尾部 50 字（A22 LLM 筛选 prompt）。
lxjson::AssocNextResult IpcClient::assocNext(const std::string &input,
                                             const std::string &text,
                                             const std::string &context) {
    lxjson::AssocNextResult out;
    if (!ensureConnected()) return out;
    std::string resp;
    if (!request(lxjson::make_assoc_next(input, text, context), resp)) return out;
    lxjson::parse_assoc_next(resp, out);
    return out;
}

// A21 V 模式查询（逐键级：buffer 每键刷新——vmode::resolve 是纯字符串
// 规则，server 侧亚毫秒）。
std::vector<std::string> IpcClient::vmodeQuery(const std::string &input) {
    std::vector<std::string> out;
    if (!ensureConnected()) return out;
    std::string resp;
    if (!request(lxjson::make_vmode(input), resp)) return out;
    lxjson::parse_vmode(resp, out);
    return out;
}

HealthStatus IpcClient::health() {
    HealthStatus out;
    // 只探测已建立的连接（健康检查不触发 spawn/重连——连接问题的报警
    // 由 ensureConnected 的 spawn 失败通知负责，这里不重复）。
    if (!connected()) return out;
    std::string resp;
    if (!request(lxjson::make_health(), resp)) return out;
    lxjson::HealthResult r;
    if (!lxjson::parse_health(resp, r)) return out;
    out.reachable = true;
    out.ok = r.ok;
    out.version = std::move(r.version);
    out.total = r.total;
    return out;
}

void IpcClient::sendCommit(const std::string &text, const std::string &input,
                           const std::string &source) {
    if (!ensureConnected()) return;
    std::string resp;
    request(lxjson::make_commit(text, input, source), resp); // 失败静默（仅打点/学习用途）
}

// A18（2026-12-06）候选窗删词/置顶。请求-应答带重连一次（同 voiceRequest
// 口径：server 重启后旧连接先失败一次）；应答体 {"ok":true,"removed":bool} /
// {"ok":true,"boosted":true}。毫秒级（learned 内存操作+小文件写盘），按键
// 路径安全——调用点在组合态修饰键分支，不在逐键热路径上。
bool IpcClient::learnRemove(const std::string &input, const std::string &text) {
    std::string resp, err;
    for (int attempt = 0; attempt < 2; attempt++) {
        if (!ensureConnected()) return false;
        if (request(lxjson::make_learn_remove(input, text), resp)) break;
    }
    bool ok = false;
    return lxjson::parse_ok(resp, ok, err) && ok &&
           resp.find("\"removed\":true") != std::string::npos;
}

bool IpcClient::overrideBoost(const std::string &input, const std::string &text) {
    std::string resp, err;
    for (int attempt = 0; attempt < 2; attempt++) {
        if (!ensureConnected()) return false;
        if (request(lxjson::make_override_boost(input, text), resp)) break;
    }
    bool ok = false;
    return lxjson::parse_ok(resp, ok, err) && ok;
}

// A19 四轮（2026-12-06）候选窗删个人联想对。口径同 learnRemove：请求-应答
// 带重连一次；removed=false = 词库成组词条目（不在个人表）→ 调用方提示。
bool IpcClient::assocRemove(const std::string &input, const std::string &prev,
                            const std::string &next) {
    std::string resp, err;
    for (int attempt = 0; attempt < 2; attempt++) {
        if (!ensureConnected()) return false;
        if (request(lxjson::make_assoc_remove(input, prev, next), resp)) break;
    }
    bool ok = false;
    return lxjson::parse_ok(resp, ok, err) && ok &&
           resp.find("\"removed\":true") != std::string::npos;
}

VoiceStatus IpcClient::voiceRequest(const std::string &action) {
    VoiceStatus out;
    std::string resp;
    bool sent = false;
    // server 重启后旧连接会先失败一次；重连再试一次，避免语音热键第一下丢失。
    for (int attempt = 0; attempt < 2 && !sent; attempt++) {
        if (!ensureConnected()) {
            out.error = "引擎未连接";
            return out;
        }
        sent = request(lxjson::make_voice(action), resp);
    }
    if (!sent) {
        out.error = "语音请求失败";
        return out;
    }
    lxjson::VoiceResult r;
    if (!lxjson::parse_voice(resp, r)) {
        out.error = "语音响应解析失败";
        return out;
    }
    out.ok = r.ok;
    out.state = std::move(r.state);
    out.text = std::move(r.text);
    out.raw = std::move(r.raw);
    out.partial = std::move(r.partial);
    out.error = std::move(r.error);
    out.elapsed_ms = r.elapsed_ms;
    out.max_ms = r.max_ms;
    out.multiline_commit = r.multiline_commit;
    out.editor_commit = r.editor_commit;
    // A29 面板在线标志：仅 voice_poll 携带（start/stop/cancel 无此字段）
    out.panel = r.panel;
    return out;
}

VoiceStatus IpcClient::voiceStart(const std::string &mode, const std::string &target) {
    if (mode.empty() && target.empty()) return voiceRequest("start");
    VoiceStatus out;
    std::string resp;
    bool sent = false;
    // 与 voiceRequest 同款：server 重启后旧连接会先失败一次，重连再试一次。
    for (int attempt = 0; attempt < 2 && !sent; attempt++) {
        if (!ensureConnected()) {
            out.error = "引擎未连接";
            return out;
        }
        sent = request(lxjson::make_voice_start(mode, target), resp);
    }
    if (!sent) {
        out.error = "语音请求失败";
        return out;
    }
    lxjson::VoiceResult r;
    if (!lxjson::parse_voice(resp, r)) {
        out.error = "语音响应解析失败";
        return out;
    }
    out.ok = r.ok;
    out.state = std::move(r.state);
    out.text = std::move(r.text);
    out.raw = std::move(r.raw);
    out.partial = std::move(r.partial);
    out.error = std::move(r.error);
    out.elapsed_ms = r.elapsed_ms;
    out.max_ms = r.max_ms;
    out.multiline_commit = r.multiline_commit;
    out.editor_commit = r.editor_commit;
    // A29 面板在线标志：start/stop 响应同样携带——addon 第一帧渲染前即拿到
    out.panel = r.panel;
    return out;
}
VoiceStatus IpcClient::voiceStop() { return voiceRequest("stop"); }

VoiceStatus IpcClient::voicePoll(const std::string &focusTarget) {
    // 2026-12-22 编辑窗确认制：Confirming 态随 poll 捎带焦点程序名（页脚
    // 目标显示用），其余调用不带 target 字段——请求体逐字节同旧版。
    if (focusTarget.empty()) return voiceRequest("poll");
    VoiceStatus out;
    std::string resp;
    bool sent = false;
    for (int attempt = 0; attempt < 2 && !sent; attempt++) {
        if (!ensureConnected()) {
            out.error = "引擎未连接";
            return out;
        }
        sent = request(lxjson::make_voice_poll_target(focusTarget), resp);
    }
    if (!sent) {
        out.error = "语音请求失败";
        return out;
    }
    lxjson::VoiceResult r;
    if (!lxjson::parse_voice(resp, r)) {
        out.error = "语音响应解析失败";
        return out;
    }
    out.ok = r.ok;
    out.state = std::move(r.state);
    out.text = std::move(r.text);
    out.raw = std::move(r.raw);
    out.partial = std::move(r.partial);
    out.error = std::move(r.error);
    out.elapsed_ms = r.elapsed_ms;
    out.max_ms = r.max_ms;
    out.multiline_commit = r.multiline_commit;
    out.editor_commit = r.editor_commit;
    // A29 面板在线标志：start/stop 响应同样携带——addon 第一帧渲染前即拿到
    out.panel = r.panel;
    return out;
}

VoiceStatus IpcClient::voiceCancel() { return voiceRequest("cancel"); }

} // namespace lingxi
