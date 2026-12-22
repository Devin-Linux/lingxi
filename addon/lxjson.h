// 灵犀 IPC 专用极简 JSON：生成请求行 + 解析响应（协议见 SPEC-M2）。
// 仅支持本协议需要的子集，避免引入第三方依赖。
#pragma once

#include <string>
#include <utility>
#include <vector>

namespace lxjson {

// 生成请求行（结尾不含 '\n'）
// A12 逐字/分词确认: partial=true 时带 `"partial":true`——声明本前端认得
// 响应里的前缀候选（旧 server 忽略未知字段，契约不变）。
// 历史注记：app 参数（N4 场景感知）随 2026-11-28 ⇥ 续写撤除删除
//（FEATURES §4 A14——唯一消费者是续写 prompt）。
std::string make_query(const std::string &input, int limit,
                       const std::string &context = "",
                       bool partial = false);
// M4: commit 携带 input（上屏时刻的组合态拼音，学习信号配对用）。
// input 为空时省略字段（两列审计行）。
// source = 上屏来源（"voice" 语音，server 侧不落盘）。空参省略字段。
// 历史注记：context 参数（P2 记忆配对）与 source="ghost"（续写上屏）随
// 2026-11-28 续写撤除删除。
std::string make_commit(const std::string &text, const std::string &input,
                        const std::string &source = "");
// 仅供 ctest 使用（生产链路 addon 不发 ping）。
std::string make_ping();

// A18（2026-12-06）候选窗删词/置顶：
//   {"op":"learn_remove","input":"...","text":"..."}
//   {"op":"override_boost","input":"...","text":"..."}
std::string make_learn_remove(const std::string &input, const std::string &text);
std::string make_override_boost(const std::string &input, const std::string &text);

// §3.4 握手: {"op":"health"}
std::string make_health();

// 2026-11 语音输入: 生成 {"op":"voice_start"|"voice_stop"|"voice_poll"|"voice_cancel"}
std::string make_voice(const std::string &action);

// P4 第二批 语音编辑: {"op":"voice_start","mode":"edit","target":"…"}。
// mode/target 均空时退化为普通 voice_start。
std::string make_voice_start(const std::string &mode, const std::string &target);

// 2026-12-22 编辑窗确认制: {"op":"voice_poll","target":"焦点程序名"}——
// Confirming 态页脚目标捎带（server 未知键跳过 → 旧 server 兼容）。
std::string make_voice_poll_target(const std::string &focus_target);

// query 响应:
// {"ok":true,"candidates":[{"text":"...","comment":null|"...","partial":4}],
//  "rerank":"off|pending|ready"}
// 历史注记: server 仍会在 AI 选中词上带 comment="AI↑"，但 addon 自 2026-11-29
// 起不消费不渲染（展现与 win 一致：两端候选窗均无 AI↑ 可视标记）——该键按
// 未知键跳过，协议字段保留是为了将来想恢复显示时零 server 改动。
struct QueryResponse {
    /// 一条候选（A12 起带可选 partial：该候选消耗的原始输入字符数）。
    struct Cand {
        std::string text;
        /// 0 = 整串候选（无 partial 键）；>0 = 前缀候选（单字/分词），
        /// 值 = 选中它要从组合里切掉的原始键数。
        size_t partial = 0;
    };
    bool ok = false;
    std::vector<Cand> cands;
    // A9 本地逐键级重排状态；无此字段（旧服务器）时为空串（按 off 处理）。
    // ready 时候选表已由 server 把 AI 选中词放好第 2 位（server 响应带
    // comment="AI↑"，addon 不渲染）
    std::string rerank;
    // A19 句尾联想开关（2026-12-06）：input.conf「句尾联想 =」的实时值，
    // 每次查询刷新——addon 缓存此键决定 commit 后是否查联想词。
    // 旧服务器无此键 → false（缺省关）。
    bool assoc_tail = false;
};

// 解析 query 响应。未知键一律跳过（协议向前演进的保障，ctest 钉住）。
bool parse_query(const std::string &resp, QueryResponse &out);

// A19 句尾联想：{"op":"assoc_next","input":"...","text":"..."} →
// {"ok":true,"items":[{"text":"快乐","py":"kuai le"},...]}
std::string make_assoc_next(const std::string &input, const std::string &text,
                            const std::string &context = "");

// A19 四轮（2026-12-06）：删个人联想对 → {"ok":true,"removed":bool}
// （prev=上一词文本, next=要删的联想词文本；input=上一词拼音）
std::string make_assoc_remove(const std::string &input, const std::string &prev,
                              const std::string &next);

struct AssocItem {
    std::string text;
    std::string py;
};
// A22（2026-12-06）：filter = off|pending|ready——pending 时 addon 空闲续查，
// ready 原窗替换为筛选序（两阶段联想，数据序先行不空窗）。
struct AssocNextResult {
    std::vector<AssocItem> items;
    std::string filter;
};
bool parse_assoc_next(const std::string &resp, AssocNextResult &out);

// A21 V 模式：{"op":"vmode_query","input":"vrq"} →
// {"ok":true,"items":["2026年12月6日",...]}（items=纯字符串数组）
std::string make_vmode(const std::string &input);
bool parse_vmode(const std::string &resp, std::vector<std::string> &out);

// 解析 {"ok":true} / {"ok":false,"error":"..."}。仅 ctest 使用
// （生产 addon 对 commit/voice 响应失败静默，不解析 error）。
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
    long max_ms = 0;  // 最长录音时长 ms（字段缺失时为 0）
    bool multiline_commit = false;  // 语音多行提交开关（input.conf；缺字段 = 旧 server = 关）
    bool editor_commit = false;     // 编辑窗确认制开关（input.conf；缺字段 = 旧 server = 关）
    bool panel = false;             // A29 面板在线标志（watch 订阅者非空；缺字段 = 旧 server = 缺席）
};
bool parse_voice(const std::string &resp, VoiceResult &out);

// §3.4 握手响应：{"ok":true,"version":"...","total":657068,...}
// 旧版 server 不认识 health op → 应答 ok=false 且无 version/total 字段
// （"无 version"本身即旧二进制判据；total<0 同义）。
struct HealthResult {
    bool ok = false;
    std::string version; // 空 = 旧版 server（无此字段）
    long total = -1;     // -1 = 旧版 server（无此字段）
};
bool parse_health(const std::string &resp, HealthResult &out);

// 测试与实现共用
std::string escape(const std::string &s);
bool parse_string(const std::string &s, size_t &i, std::string &out);

} // namespace lxjson
