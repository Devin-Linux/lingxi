// 灵犀 IPC 专用极简 JSON：生成请求行 + 解析响应（协议见 SPEC-M2）。
// 仅支持本协议需要的子集，避免引入第三方依赖。
#pragma once

#include <string>
#include <utility>
#include <vector>

namespace lxjson {

// 生成请求行（结尾不含 '\n'）
std::string make_query(const std::string &input, int limit,
                       const std::string &context = "");
// M4: commit 携带 input（上屏时刻的组合态拼音，学习信号配对用）。
// input 为空时省略字段（与 M2 旧格式逐字节一致，向后兼容）。
// P2: context = 上屏前的会话上文（用户记忆配对用）；source = 上屏来源
// （"voice" 语音 / "ghost" 续写，server 侧语音入记忆、续写只打点）。
// 空参省略字段（旧 server 忽略未知字段，双端向后兼容）。
std::string make_commit(const std::string &text, const std::string &input,
                        const std::string &context = "",
                        const std::string &source = "");
std::string make_ping();

// 2026-11 语音输入: 生成 {"op":"voice_start"|"voice_stop"|"voice_poll"|"voice_cancel"}
std::string make_voice(const std::string &action);

// P4 第二批 语音编辑: {"op":"voice_start","mode":"edit","target":"…"}。
// mode/target 均空时退化为普通 voice_start（旧 server 忽略未知字段，双端兼容）。
std::string make_voice_start(const std::string &mode, const std::string &target);

// query 响应（M3 扩展，旧字段向后兼容）:
// {"ok":true,"candidates":[{"text":"...","comment":null|"..."}],"enhance":"off|pending|ready"}
struct QueryResponse {
    bool ok = false;
    // (text, comment)；comment 为 null 时填空串
    std::vector<std::pair<std::string, std::string>> cands;
    // "off" | "pending" | "ready"；旧服务器无此字段时为空串（按 off 处理）
    std::string enhance;
    // P0b 续写短语；无此字段/null 时为空串（旧服务器全兼容）
    std::string ghost;
};

// 解析 query 响应。未知键一律跳过（协议向后兼容的关键，ctest 钉住）。
bool parse_query(const std::string &resp, QueryResponse &out);

// 兼容旧签名（丢弃 enhance 字段）。
// 解析 {"ok":true,"candidates":[...]}；ok==true 时返回 true。
bool parse_candidates(const std::string &resp, bool &ok,
                      std::vector<std::pair<std::string, std::string>> &out);

// 解析 {"ok":true} / {"ok":false,"error":"..."}
bool parse_ok(const std::string &resp, bool &ok, std::string &error);

// 语音响应：{"ok":true,"state":"idle|recording|processing|ready|error",
//            "text":"...","raw":"...","partial":"...","error":"...","elapsed_ms":123}
// partial 是录音/识别期间最新的流式转写文本（悬浮面板/preedit 实时显示用）。
struct VoiceResult {
    bool ok = false;
    std::string state;
    std::string text;
    std::string raw;
    std::string partial;
    std::string error;
    long elapsed_ms = 0;
};
bool parse_voice(const std::string &resp, VoiceResult &out);

// 测试与实现共用
std::string escape(const std::string &s);
bool parse_string(const std::string &s, size_t &i, std::string &out);

} // namespace lxjson
