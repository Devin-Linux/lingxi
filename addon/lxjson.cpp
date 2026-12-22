#include "lxjson.h"

#include <cstdint>
#include <cstdlib>

namespace lxjson {

std::string escape(const std::string &s) {
    std::string out;
    out.reserve(s.size() + 8);
    for (unsigned char c : s) {
        switch (c) {
        case '"': out += "\\\""; break;
        case '\\': out += "\\\\"; break;
        case '\n': out += "\\n"; break;
        case '\r': out += "\\r"; break;
        case '\t': out += "\\t"; break;
        default:
            if (c < 0x20) {
                char buf[8];
                snprintf(buf, sizeof(buf), "\\u%04x", c);
                out += buf;
            } else {
                out += static_cast<char>(c);
            }
        }
    }
    return out;
}

static void append_utf8(std::string &out, uint32_t cp) {
    if (cp < 0x80) {
        out += static_cast<char>(cp);
    } else if (cp < 0x800) {
        out += static_cast<char>(0xC0 | (cp >> 6));
        out += static_cast<char>(0x80 | (cp & 0x3F));
    } else if (cp < 0x10000) {
        out += static_cast<char>(0xE0 | (cp >> 12));
        out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
        out += static_cast<char>(0x80 | (cp & 0x3F));
    } else {
        out += static_cast<char>(0xF0 | (cp >> 18));
        out += static_cast<char>(0x80 | ((cp >> 12) & 0x3F));
        out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
        out += static_cast<char>(0x80 | (cp & 0x3F));
    }
}

static int hex4(const std::string &s, size_t i) {
    int v = 0;
    for (int k = 0; k < 4; k++) {
        char c = s[i + static_cast<size_t>(k)];
        v <<= 4;
        if (c >= '0' && c <= '9') v |= c - '0';
        else if (c >= 'a' && c <= 'f') v |= c - 'a' + 10;
        else if (c >= 'A' && c <= 'F') v |= c - 'A' + 10;
        else return -1;
    }
    return v;
}

bool parse_string(const std::string &s, size_t &i, std::string &out) {
    if (i >= s.size() || s[i] != '"') return false;
    i++;
    out.clear();
    while (i < s.size()) {
        char c = s[i++];
        if (c == '"') return true;
        if (c != '\\') {
            out += c;
            continue;
        }
        if (i >= s.size()) return false;
        char e = s[i++];
        switch (e) {
        case '"': out += '"'; break;
        case '\\': out += '\\'; break;
        case '/': out += '/'; break;
        case 'b': out += '\b'; break;
        case 'f': out += '\f'; break;
        case 'n': out += '\n'; break;
        case 'r': out += '\r'; break;
        case 't': out += '\t'; break;
        case 'u': {
            if (i + 4 > s.size()) return false;
            int cp = hex4(s, i);
            if (cp < 0) return false;
            i += 4;
            // 代理对
            if (cp >= 0xD800 && cp <= 0xDBFF && i + 6 <= s.size() &&
                s[i] == '\\' && s[i + 1] == 'u') {
                int lo = hex4(s, i + 2);
                if (lo >= 0xDC00 && lo <= 0xDFFF) {
                    cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                    i += 6;
                }
            }
            append_utf8(out, static_cast<uint32_t>(cp));
            break;
        }
        default: return false;
        }
    }
    return false; // 未闭合
}

static void skip_ws(const std::string &s, size_t &i) {
    while (i < s.size() && (s[i] == ' ' || s[i] == '\t' || s[i] == '\n' || s[i] == '\r'))
        i++;
}

// skip_* 三兄弟互递归。深度闸：server 回包现役形态嵌套极浅（对象一层套
// 小数组），64 层远超所需——深嵌套坏回包判废，防互递归栈溢出 fcitx5
// （本机 server 可信，纯防护项；2026-12-09 复核 P2，ROADMAP #28）。
// 计层口径：每进一层 {} 或 [] 计 1（2026-12-09 复查收尾修正——旧实现
// object/array→value 双递减，64 预算实际只放行约 32 层嵌套，与「64 层」
// 语义不符）。标量不消耗预算。
static constexpr int kSkipMaxDepth = 64;

static bool skip_value(const std::string &s, size_t &i, int depth);

static bool skip_object(const std::string &s, size_t &i, int depth) {
    if (depth <= 0) return false;
    i++; // {
    skip_ws(s, i);
    if (i < s.size() && s[i] == '}') { i++; return true; }
    for (;;) {
        skip_ws(s, i);
        std::string key;
        if (!parse_string(s, i, key)) return false;
        skip_ws(s, i);
        if (i >= s.size() || s[i++] != ':') return false;
        if (!skip_value(s, i, depth - 1)) return false;
        skip_ws(s, i);
        if (i >= s.size()) return false;
        if (s[i] == ',') { i++; continue; }
        if (s[i] == '}') { i++; return true; }
        return false;
    }
}

static bool skip_array(const std::string &s, size_t &i, int depth) {
    if (depth <= 0) return false;
    i++; // [
    skip_ws(s, i);
    if (i < s.size() && s[i] == ']') { i++; return true; }
    for (;;) {
        if (!skip_value(s, i, depth - 1)) return false;
        skip_ws(s, i);
        if (i >= s.size()) return false;
        if (s[i] == ',') { i++; continue; }
        if (s[i] == ']') { i++; return true; }
        return false;
    }
}

static bool skip_value(const std::string &s, size_t &i, int depth) {
    skip_ws(s, i);
    if (i >= s.size()) return false;
    char c = s[i];
    if (c == '"') { std::string tmp; return parse_string(s, i, tmp); }
    // 容器按当前预算入闸（预算在 skip_object/skip_array 入口检查并消耗）
    if (c == '{') return skip_object(s, i, depth);
    if (c == '[') return skip_array(s, i, depth);
    // 数字/true/false/null
    size_t start = i;
    while (i < s.size() && s[i] != ',' && s[i] != '}' && s[i] != ']' &&
           s[i] != ' ' && s[i] != '\n' && s[i] != '\r' && s[i] != '\t')
        i++;
    return i > start;
}

// 外层入口：全部调用点从整份深度预算起步（容器每进一层计 1）
static bool skip_value(const std::string &s, size_t &i) {
    return skip_value(s, i, kSkipMaxDepth);
}

static bool parse_bool(const std::string &s, size_t &i, bool &out) {
    skip_ws(s, i);
    if (s.compare(i, 4, "true") == 0) { i += 4; out = true; return true; }
    if (s.compare(i, 5, "false") == 0) { i += 5; out = false; return true; }
    return false;
}

// 解析非负整数（A12 前缀候选的 partial 值）。非数字/溢出返回 false 且不推进
// 调用方（由 skip_value 兜底跳过，partial 按缺省 0 = 整串候选处理）。
static bool parse_uint(const std::string &s, size_t &i, size_t &out) {
    skip_ws(s, i);
    size_t j = i; // 失败时不推进 i——调用方随后用 skip_value 跳过整个值
    unsigned long long v = 0;
    while (j < s.size() && s[j] >= '0' && s[j] <= '9') {
        v = v * 10 + static_cast<unsigned long long>(s[j] - '0');
        if (v > (1ull << 31)) return false; // 溢出/垃圾值：不当成合法 partial
        j++;
    }
    if (j == i) return false;
    out = static_cast<size_t>(v);
    i = j;
    return true;
}

// 解析 candidates 数组内容（已跳过 '['）
static bool parse_candidate_items(const std::string &s, size_t &i,
                                  std::vector<QueryResponse::Cand> &out) {
    skip_ws(s, i);
    if (i < s.size() && s[i] == ']') { i++; return true; }
    for (;;) {
        skip_ws(s, i);
        if (i >= s.size() || s[i] != '{') return false;
        i++;
        QueryResponse::Cand cand;
        bool hasText = false;
        skip_ws(s, i);
        if (i < s.size() && s[i] == '}') {
            i++;
        } else {
            for (;;) {
                skip_ws(s, i);
                std::string key;
                if (!parse_string(s, i, key)) return false;
                skip_ws(s, i);
                if (i >= s.size() || s[i++] != ':') return false;
                if (key == "text") {
                    if (!parse_string(s, i, cand.text)) return false;
                    hasText = true;
                } else if (key == "partial") {
                    // A12: 前缀候选消耗的原始键数；脏值按缺省 0（整串）跳过，
                    // 不让单个坏字段废掉整张候选表
                    size_t n = 0;
                    if (parse_uint(s, i, n)) {
                        cand.partial = n;
                    } else if (!skip_value(s, i)) {
                        return false;
                    }
                } else if (!skip_value(s, i)) {
                    return false;
                }
                skip_ws(s, i);
                if (i >= s.size()) return false;
                if (s[i] == ',') { i++; continue; }
                if (s[i] == '}') { i++; break; }
                return false;
            }
        }
        if (!hasText) return false;
        out.push_back(std::move(cand));
        skip_ws(s, i);
        if (i >= s.size()) return false;
        if (s[i] == ',') { i++; continue; }
        if (s[i] == ']') { i++; return true; }
        return false;
    }
}

bool parse_query(const std::string &resp, QueryResponse &out) {
    out = QueryResponse{};
    auto &ok = out.ok;
    auto &cands = out.cands;
    auto &rerank = out.rerank;
    size_t i = 0;
    skip_ws(resp, i);
    if (i >= resp.size() || resp[i] != '{') return false;
    i++;
    bool hasOk = false;
    skip_ws(resp, i);
    if (i < resp.size() && resp[i] == '}') return false;
    for (;;) {
        skip_ws(resp, i);
        std::string key;
        if (!parse_string(resp, i, key)) return false;
        skip_ws(resp, i);
        if (i >= resp.size() || resp[i++] != ':') return false;
        if (key == "ok") {
            if (!parse_bool(resp, i, ok)) return false;
            hasOk = true;
        } else if (key == "candidates") {
            skip_ws(resp, i);
            if (i >= resp.size() || resp[i] != '[') return false;
            i++;
            if (!parse_candidate_items(resp, i, cands)) return false;
        } else if (key == "rerank") {
            // A9 本地逐键级重排字段；值域 off|pending|ready，其他值按空（off）处理
            if (!parse_string(resp, i, rerank)) return false;
        } else if (key == "assoc_tail") {
            // A19 句尾联想开关（缺省 false = 关/旧服务器）
            if (!parse_bool(resp, i, out.assoc_tail)) return false;
        } else if (!skip_value(resp, i)) {
            // enhance/ghost/ghost_long 已随 2026-11-28 续写撤除（FEATURES §4
            // A14）；旧 server 的残留字段走 skip_value 未知键路径。
            return false;
        }
        skip_ws(resp, i);
        if (i >= resp.size()) return false;
        if (resp[i] == ',') { i++; continue; }
        if (resp[i] == '}') { i++; break; }
        return false;
    }
    return hasOk;
}

bool parse_ok(const std::string &resp, bool &ok, std::string &error) {
    error.clear();
    size_t i = 0;
    skip_ws(resp, i);
    if (i >= resp.size() || resp[i] != '{') return false;
    // 复用顶层对象解析：ok 必有；error 可选
    i++;
    bool hasOk = false;
    skip_ws(resp, i);
    if (i < resp.size() && resp[i] == '}') { i++; return false; }
    for (;;) {
        skip_ws(resp, i);
        std::string key;
        if (!parse_string(resp, i, key)) return false;
        skip_ws(resp, i);
        if (i >= resp.size() || resp[i++] != ':') return false;
        if (key == "ok") {
            if (!parse_bool(resp, i, ok)) return false;
            hasOk = true;
        } else if (key == "error") {
            if (!parse_string(resp, i, error)) return false;
        } else if (!skip_value(resp, i)) {
            return false;
        }
        skip_ws(resp, i);
        if (i >= resp.size()) return false;
        if (resp[i] == ',') { i++; continue; }
        if (resp[i] == '}') { i++; break; }
        return false;
    }
    return hasOk;
}

std::string make_query(const std::string &input, int limit,
                       const std::string &context,
                       bool partial) {
    std::string out = "{\"op\":\"query\",\"input\":\"" + escape(input) +
                      "\",\"limit\":" + std::to_string(limit);
    // P0a: 上文非空才带字段（现役消费方 = A9 重排的个性化缓存键/prompt）
    if (!context.empty()) {
        out += ",\"context\":\"" + escape(context) + "\"";
    }
    // A12 逐字/分词确认：声明认得前缀候选（旧 server 忽略未知字段）
    if (partial) {
        out += ",\"partial\":true";
    }
    return out + "}";
}

std::string make_commit(const std::string &text, const std::string &input,
                        const std::string &source) {
    std::string out = "{\"op\":\"commit\",\"text\":\"" + escape(text) + "\"";
    if (!input.empty()) {
        out += ",\"input\":\"" + escape(input) + "\"";
    }
    if (!source.empty()) {
        out += ",\"source\":\"" + escape(source) + "\"";
    }
    return out + "}";
}

std::string make_ping() { return "{\"op\":\"ping\"}"; }

// A18（2026-12-06）候选窗删词/置顶：input+text 双键口径同 commit（server 侧
// canonical_input 归一后定位学习条目/写 overrides 持久层）。
std::string make_learn_remove(const std::string &input, const std::string &text) {
    return "{\"op\":\"learn_remove\",\"input\":\"" + escape(input) +
           "\",\"text\":\"" + escape(text) + "\"}";
}

std::string make_override_boost(const std::string &input, const std::string &text) {
    return "{\"op\":\"override_boost\",\"input\":\"" + escape(input) +
           "\",\"text\":\"" + escape(text) + "\"}";
}

// A19 句尾联想：{"op":"assoc_next","input":"…","text":"…"}；A22 起可带
// context（会话上文，LLM 筛选 prompt 用；空=不带字段，旧 server 语义不变）
std::string make_assoc_next(const std::string &input, const std::string &text,
                            const std::string &context) {
    std::string out = "{\"op\":\"assoc_next\",\"input\":\"" + escape(input) +
                      "\",\"text\":\"" + escape(text) + "\"";
    if (!context.empty()) {
        out += ",\"context\":\"" + escape(context) + "\"";
    }
    return out + "}";
}

// A19 四轮（2026-12-06）候选窗删个人联想对：{"op":"assoc_remove","input":
// 上一词拼音,"prev":"上一词","next":"要删的联想词"} → {"ok":true,"removed":bool}
std::string make_assoc_remove(const std::string &input, const std::string &prev,
                              const std::string &next) {
    return "{\"op\":\"assoc_remove\",\"input\":\"" + escape(input) +
           "\",\"prev\":\"" + escape(prev) +
           "\",\"next\":\"" + escape(next) + "\"}";
}

// A21 V 模式：{"op":"vmode_query","input":"…"}
std::string make_vmode(const std::string &input) {
    return "{\"op\":\"vmode_query\",\"input\":\"" + escape(input) + "\"}";
}

// 解析 {"ok":true,"items":["...","..."]}
bool parse_vmode(const std::string &resp, std::vector<std::string> &out) {
    out.clear();
    size_t i = 0;
    skip_ws(resp, i);
    if (i >= resp.size() || resp[i] != '{') return false;
    i++;
    bool hasOk = false;
    skip_ws(resp, i);
    for (;;) {
        skip_ws(resp, i);
        std::string key;
        if (!parse_string(resp, i, key)) return false;
        skip_ws(resp, i);
        if (i >= resp.size() || resp[i++] != ':') return false;
        if (key == "ok") {
            if (!parse_bool(resp, i, hasOk)) return false;
        } else if (key == "items") {
            skip_ws(resp, i);
            if (i >= resp.size() || resp[i] != '[') return false;
            i++;
            skip_ws(resp, i);
            if (i < resp.size() && resp[i] == ']') {
                i++;
            } else {
                for (;;) {
                    std::string s;
                    if (!parse_string(resp, i, s)) return false;
                    out.push_back(std::move(s));
                    skip_ws(resp, i);
                    if (i < resp.size() && resp[i] == ',') { i++; continue; }
                    if (i < resp.size() && resp[i] == ']') { i++; break; }
                    return false;
                }
            }
        } else if (!skip_value(resp, i)) {
            return false;
        }
        skip_ws(resp, i);
        if (i >= resp.size()) return false;
        if (resp[i] == ',') { i++; continue; }
        if (resp[i] == '}') { i++; break; }
        return false;
    }
    return hasOk;
}

bool parse_assoc_next(const std::string &resp, AssocNextResult &out) {
    out.items.clear();
    out.filter.clear();
    size_t i = 0;
    skip_ws(resp, i);
    if (i >= resp.size() || resp[i] != '{') return false;
    i++;
    bool hasOk = false;
    skip_ws(resp, i);
    for (;;) {
        skip_ws(resp, i);
        std::string key;
        if (!parse_string(resp, i, key)) return false;
        skip_ws(resp, i);
        if (i >= resp.size() || resp[i++] != ':') return false;
        if (key == "ok") {
            if (!parse_bool(resp, i, hasOk)) return false;
        } else if (key == "items") {
            skip_ws(resp, i);
            if (i >= resp.size() || resp[i] != '[') return false;
            i++;
            skip_ws(resp, i);
            if (i < resp.size() && resp[i] == ']') {
                i++;
            } else {
                for (;;) {
                    AssocItem it;
                    skip_ws(resp, i);
                    if (i >= resp.size() || resp[i] != '{') return false;
                    i++;
                    skip_ws(resp, i);
                    for (;;) {
                        std::string k;
                        if (!parse_string(resp, i, k)) return false;
                        skip_ws(resp, i);
                        if (i >= resp.size() || resp[i++] != ':') return false;
                        if (k == "text") {
                            if (!parse_string(resp, i, it.text)) return false;
                        } else if (k == "py") {
                            if (!parse_string(resp, i, it.py)) return false;
                        } else if (!skip_value(resp, i)) {
                            return false;
                        }
                        skip_ws(resp, i);
                        if (i < resp.size() && resp[i] == ',') { i++; continue; }
                        if (i < resp.size() && resp[i] == '}') { i++; break; }
                        return false;
                    }
                    out.items.push_back(std::move(it));
                    skip_ws(resp, i);
                    if (i < resp.size() && resp[i] == ',') { i++; continue; }
                    if (i < resp.size() && resp[i] == ']') { i++; break; }
                    return false;
                }
            }
        } else if (key == "filter") {
            if (!parse_string(resp, i, out.filter)) return false;
        } else if (!skip_value(resp, i)) {
            return false;
        }
        skip_ws(resp, i);
        if (i >= resp.size()) return false;
        if (resp[i] == ',') { i++; continue; }
        if (resp[i] == '}') { i++; break; }
        return false;
    }
    return hasOk;
}

std::string make_health() { return "{\"op\":\"health\"}"; }

std::string make_voice(const std::string &action) {
    return "{\"op\":\"voice_" + action + "\"}";
}

std::string make_voice_start(const std::string &mode, const std::string &target) {
    std::string out = "{\"op\":\"voice_start\"";
    if (!mode.empty()) {
        out += ",\"mode\":\"" + escape(mode) + "\"";
    }
    if (!target.empty()) {
        out += ",\"target\":\"" + escape(target) + "\"";
    }
    return out + "}";
}

// 2026-12-22 编辑窗确认制：Confirming 态 poll 捎带焦点程序名（server 更新
// 页脚目标并广播 watch）。旧 server 未知键跳过，协议向后兼容。
std::string make_voice_poll_target(const std::string &focus_target) {
    return "{\"op\":\"voice_poll\",\"target\":\"" + escape(focus_target) + "\"}";
}

static bool parse_long(const std::string &s, size_t &i, long &out) {
    skip_ws(s, i);
    size_t start = i;
    bool neg = false;
    if (i < s.size() && s[i] == '-') { neg = true; i++; }
    while (i < s.size() && s[i] >= '0' && s[i] <= '9') i++;
    if (i == start + (neg ? 1 : 0)) return false;
    char *end = nullptr;
    long v = std::strtol(s.c_str() + start, &end, 10);
    if (end != s.c_str() + i) return false;
    out = v;
    return true;
}

bool parse_voice(const std::string &resp, VoiceResult &out) {
    out = VoiceResult{};
    size_t i = 0;
    skip_ws(resp, i);
    if (i >= resp.size() || resp[i] != '{') return false;
    i++;
    bool hasOk = false;
    skip_ws(resp, i);
    if (i < resp.size() && resp[i] == '}') return false;
    for (;;) {
        skip_ws(resp, i);
        std::string key;
        if (!parse_string(resp, i, key)) return false;
        skip_ws(resp, i);
        if (i >= resp.size() || resp[i++] != ':') return false;
        if (key == "ok") {
            if (!parse_bool(resp, i, out.ok)) return false;
            hasOk = true;
        } else if (key == "state") {
            if (!parse_string(resp, i, out.state)) return false;
        } else if (key == "text") {
            if (!parse_string(resp, i, out.text)) return false;
        } else if (key == "raw") {
            if (!parse_string(resp, i, out.raw)) return false;
        } else if (key == "partial") {
            if (!parse_string(resp, i, out.partial)) return false;
        } else if (key == "error") {
            if (!parse_string(resp, i, out.error)) return false;
        } else if (key == "elapsed_ms") {
            if (!parse_long(resp, i, out.elapsed_ms)) return false;
        } else if (key == "max_ms") {
            if (!parse_long(resp, i, out.max_ms)) return false;
        } else if (key == "multiline_commit") {
            if (!parse_bool(resp, i, out.multiline_commit)) return false;
        } else if (key == "editor") {
            // 2026-12-22 编辑窗确认制开关（旧 server 无此键=按关）
            if (!parse_bool(resp, i, out.editor_commit)) return false;
        } else if (key == "panel") {
            // A29 面板在线标志（2026-12-23，旧 server 无此键=面板缺席）
            if (!parse_bool(resp, i, out.panel)) return false;
        } else if (!skip_value(resp, i)) {
            return false;
        }
        skip_ws(resp, i);
        if (i >= resp.size()) return false;
        if (resp[i] == ',') { i++; continue; }
        if (resp[i] == '}') { i++; break; }
        return false;
    }
    return hasOk;
}

bool parse_health(const std::string &resp, HealthResult &out) {
    out = HealthResult{};
    size_t i = 0;
    bool hasOk = false;
    skip_ws(resp, i);
    if (i >= resp.size() || resp[i] != '{') return false;
    i++;
    skip_ws(resp, i);
    if (i < resp.size() && resp[i] == '}') return false;
    for (;;) {
        skip_ws(resp, i);
        std::string key;
        if (!parse_string(resp, i, key)) return false;
        skip_ws(resp, i);
        if (i >= resp.size() || resp[i++] != ':') return false;
        if (key == "ok") {
            if (!parse_bool(resp, i, out.ok)) return false;
            hasOk = true;
        } else if (key == "version") {
            if (!parse_string(resp, i, out.version)) return false;
        } else if (key == "total") {
            if (!parse_long(resp, i, out.total)) return false;
        } else if (!skip_value(resp, i)) {
            return false;
        }
        skip_ws(resp, i);
        if (i >= resp.size()) return false;
        if (resp[i] == ',') { i++; continue; }
        if (resp[i] == '}') { i++; break; }
        return false;
    }
    return hasOk;
}

} // namespace lxjson
