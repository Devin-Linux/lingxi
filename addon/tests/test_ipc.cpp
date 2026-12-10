// IpcClient 集成测试：进程内起一个线程版假 server（真实 socket 协议），
// 验证 query/commit/ping 全链路与断线重连。
#include "ipc_client.h"

#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

#include <atomic>
#include <cassert>
#include <cstdio>
#include <cstring>
#include <string>
#include <thread>
#include <vector>

#include "lxjson.h"

// 假 server：应答 ping/commit 为 {"ok":true}，query 返回两个固定候选
static std::string kSockPath;

// A12: 记录 query 请求行是否声明了 partial（addon 恒带 "partial":true）
static std::atomic<bool> kQueryDeclaredPartial{false};

static void fake_server(std::atomic<bool> &running, std::atomic<int> &queries) {
    int lfd = ::socket(AF_UNIX, SOCK_STREAM, 0);
    sockaddr_un addr{};
    addr.sun_family = AF_UNIX;
    strncpy(addr.sun_path, kSockPath.c_str(), sizeof(addr.sun_path) - 1);
    ::unlink(kSockPath.c_str());
    ::bind(lfd, reinterpret_cast<sockaddr *>(&addr), sizeof(addr));
    ::listen(lfd, 4);
    while (running) {
        int cfd = ::accept(lfd, nullptr, nullptr);
        if (cfd < 0) continue;
        std::string buf;
        char tmp[1024];
        while (running) {
            ssize_t n = ::read(cfd, tmp, sizeof(tmp));
            if (n <= 0) break;
            buf.append(tmp, static_cast<size_t>(n));
            size_t nl;
            while ((nl = buf.find('\n')) != std::string::npos) {
                std::string line = buf.substr(0, nl);
                buf.erase(0, nl + 1);
                std::string resp;
                if (line.find("\"query\"") != std::string::npos) {
                    queries++;
                    kQueryDeclaredPartial.store(
                        line.find("\"partial\":true") != std::string::npos);
                    resp = R"({"ok":true,"candidates":[{"text":"你好","comment":null},{"text":"你号","comment":null}],"rerank":"ready"})";
                } else if (line.find("\"voice_start\"") != std::string::npos) {
                    resp = R"({"ok":true,"state":"recording"})";
                } else if (line.find("\"voice_stop\"") != std::string::npos) {
                    resp = R"({"ok":true,"state":"processing"})";
                } else if (line.find("\"voice_poll\"") != std::string::npos) {
                    resp = R"({"ok":true,"state":"ready","text":"语音结果","raw":"语音结果","partial":"语音实时","error":"","elapsed_ms":123})";
                } else if (line.find("\"voice_cancel\"") != std::string::npos) {
                    resp = R"({"ok":true,"state":"idle"})";
                } else {
                    resp = R"({"ok":true})";
                }
                resp += "\n";
                size_t sent = 0;
                while (sent < resp.size()) {
                    ssize_t w = ::write(cfd, resp.data() + sent, resp.size() - sent);
                    if (w <= 0) break;
                    sent += static_cast<size_t>(w);
                }
            }
        }
        ::close(cfd);
    }
    ::close(lfd);
    ::unlink(kSockPath.c_str());
}

int main() {
    kSockPath = "/tmp/lingxi-test-ipc-" + std::to_string(::getpid()) + ".sock";

    std::atomic<bool> running{true};
    std::atomic<int> queries{0};
    std::thread server(fake_server, std::ref(running), std::ref(queries));

    // 等假 server 就绪
    for (int i = 0; i < 100; i++) {
        if (::access(kSockPath.c_str(), F_OK) == 0) break;
        usleep(10000);
    }

    {
        lingxi::IpcClient client(kSockPath, "");
        auto res = client.query("nihao", 10);
        // A12: 前端恒声明认得前缀候选（旧 server 忽略未知字段）
        assert(kQueryDeclaredPartial.load());
        assert(res.cands.size() == 2);
        assert(res.cands[0].text == "你好");
        assert(res.rerank == "ready"); // A9 字段透传
        assert(queries.load() == 1);
        client.sendCommit("你好", "nihao"); // M4: commit 携带组合态拼音
        // 复用同一连接再查
        res = client.query("ni", 10);
        assert(res.cands[0].text == "你好");
        assert(queries.load() == 2);

        // 2026-11 语音输入：四个短请求走同一连接
        auto vs = client.voiceStart();
        assert(vs.ok && vs.state == "recording");
        vs = client.voiceStop();
        assert(vs.ok && vs.state == "processing");
        vs = client.voicePoll();
        assert(vs.ok && vs.state == "ready" && vs.text == "语音结果" &&
               vs.partial == "语音实时" && vs.elapsed_ms == 123);
        vs = client.voiceCancel();
        assert(vs.ok && vs.state == "idle");
    }

    // server 挂掉后的行为：连接失败 → 尝试 spawn（路径不存在 → 通知路径）→ 空候选不崩
    running = false;
    server.join();
    {
        lingxi::IpcClient client(kSockPath, "/nonexistent/lingxi-server");
        auto res = client.query("a", 10);
        assert(res.cands.empty());
        assert(res.rerank.empty());
    }

    printf("test-ipc: all passed\n");
    return 0;
}
