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

static bool skip_value(const std::string &s, size_t &i);

static bool skip_object(const std::string &s, size_t &i) {
    i++; // {
    skip_ws(s, i);
    if (i < s.size() && s[i] == '}') { i++; return true; }
    for (;;) {
        skip_ws(s, i);
        std::string key;
        if (!parse_string(s, i, key)) return false;
        skip_ws(s, i);
        if (i >= s.size() || s[i++] != ':') return false;
        if (!skip_value(s, i)) return false;
        skip_ws(s, i);
        if (i >= s.size()) return false;
        if (s[i] == ',') { i++; continue; }
        if (s[i] == '}') { i++; return true; }
        return false;
    }
}

static bool skip_array(const std::string &s, size_t &i) {
    i++; // [
    skip_ws(s, i);
    if (i < s.size() && s[i] == ']') { i++; return true; }
    for (;;) {
        if (!skip_value(s, i)) return false;
        skip_ws(s, i);
        if (i >= s.size()) return false;
        if (s[i] == ',') { i++; continue; }
        if (s[i] == ']') { i++; return true; }
        return false;
    }
}

static bool skip_value(const std::string &s, size_t &i) {
    skip_ws(s, i);
    if (i >= s.size()) return false;
    char c = s[i];
    if (c == '"') { std::string tmp; return parse_string(s, i, tmp); }
    if (c == '{') return skip_object(s, i);
    if (c == '[') return skip_array(s, i);
    // 数字/true/false/null
    size_t start = i;
    while (i < s.size() && s[i] != ',' && s[i] != '}' && s[i] != ']' &&
           s[i] != ' ' && s[i] != '\n' && s[i] != '\r' && s[i] != '\t')
        i++;
    return i > start;
}

static bool parse_bool(const std::string &s, size_t &i, bool &out) {
    skip_ws(s, i);
    if (s.compare(i, 4, "true") == 0) { i += 4; out = true; return true; }
    if (s.compare(i, 5, "false") == 0) { i += 5; out = false; return true; }
    return false;
}

// 解析 candidates 数组内容（已跳过 '['）
static bool parse_candidate_items(const std::string &s, size_t &i,
                                  std::vector<std::pair<std::string, std::string>> &out) {
    skip_ws(s, i);
    if (i < s.size() && s[i] == ']') { i++; return true; }
    for (;;) {
        skip_ws(s, i);
        if (i >= s.size() || s[i] != '{') return false;
        i++;
        std::string text, comment;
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
                    if (!parse_string(s, i, text)) return false;
                    hasText = true;
                } else if (key == "comment") {
                    skip_ws(s, i);
                    if (i < s.size() && s[i] == 'n') {
                        if (s.compare(i, 4, "null") != 0) return false;
                        i += 4;
                    } else if (!parse_string(s, i, comment)) {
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
        out.emplace_back(std::move(text), std::move(comment));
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
    auto &enhance = out.enhance;
    auto &ghost = out.ghost;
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
        } else if (key == "enhance") {
            // M3 扩展字段；值域 off|pending|ready，其他值按空（off）处理
            if (!parse_string(resp, i, enhance)) return false;
        } else if (key == "ghost") {
            // P0b 续写字段；null（服务器未下发）按空串处理
            skip_ws(resp, i);
            if (i < resp.size() && resp[i] == 'n') { // null
                if (!skip_value(resp, i)) return false;
            } else if (!parse_string(resp, i, ghost)) {
                return false;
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

bool parse_candidates(const std::string &resp, bool &ok,
                      std::vector<std::pair<std::string, std::string>> &out) {
    QueryResponse r;
    bool good = parse_query(resp, r);
    ok = r.ok;
    out = std::move(r.cands);
    return good;
}

bool parse_ok(const std::string &resp, bool &ok, std::string &error) {
    error.clear();
    std::vector<std::pair<std::string, std::string>> cands;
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
    (void)cands;
    return hasOk;
}

std::string make_query(const std::string &input, int limit,
                       const std::string &context) {
    std::string out = "{\"op\":\"query\",\"input\":\"" + escape(input) +
                      "\",\"limit\":" + std::to_string(limit);
    // P0a: 上文非空才带字段（空 = 与旧版请求逐字节一致，旧 server 全兼容）
    if (!context.empty()) {
        out += ",\"context\":\"" + escape(context) + "\"";
    }
    return out + "}";
}

std::string make_commit(const std::string &text, const std::string &input,
                        const std::string &context, const std::string &source) {
    std::string out = "{\"op\":\"commit\",\"text\":\"" + escape(text) + "\"";
    if (!input.empty()) {
        out += ",\"input\":\"" + escape(input) + "\"";
    }
    if (!context.empty()) {
        out += ",\"context\":\"" + escape(context) + "\"";
    }
    if (!source.empty()) {
        out += ",\"source\":\"" + escape(source) + "\"";
    }
    return out + "}";
}

std::string make_ping() { return "{\"op\":\"ping\"}"; }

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
