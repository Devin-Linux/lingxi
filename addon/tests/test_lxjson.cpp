// lxjson 单元测试：生成与解析（含转义、未知键跳过、错误形态）。
// 2026-11-29 起候选 "comment" 键按未知键跳过（addon 不消费 AI↑ 注记，
// 展现与 win 对齐；server 协议字段保留），夹具里的 comment 键即钉此路径。
#include "lxjson.h"

#include <cassert>
#include <cstdio>

using namespace lxjson;

int main() {
    // ---- 生成 ----
    assert(make_query("nihao", 10) == "{\"op\":\"query\",\"input\":\"nihao\",\"limit\":10}");
    assert(make_query("nihao", 10, "聊聊今天") ==
           "{\"op\":\"query\",\"input\":\"nihao\",\"limit\":10,\"context\":\"聊聊今天\"}");
    // A12 逐字/分词确认: partial=true 才带字段（缺省 false = 旧契约逐字节不变）
    assert(make_query("zhuyuanzhang", 50, "", true) ==
           "{\"op\":\"query\",\"input\":\"zhuyuanzhang\",\"limit\":50,\"partial\":true}");
    assert(make_query("zhuyuanzhang", 50, "聊聊今天", true) ==
           "{\"op\":\"query\",\"input\":\"zhuyuanzhang\",\"limit\":50,\"context\":\"聊聊今天\",\"partial\":true}");
    assert(make_ping() == "{\"op\":\"ping\"}");
    // M4: input 为空时省略字段
    assert(make_commit("你\"好\n", "") == "{\"op\":\"commit\",\"text\":\"你\\\"好\\n\"}");
    // M4: 带 input = 追加字段（学习配对信号）
    assert(make_commit("实践", "shijian") ==
           "{\"op\":\"commit\",\"text\":\"实践\",\"input\":\"shijian\"}");
    assert(make_commit("你好", "ni\"hao") ==
           "{\"op\":\"commit\",\"text\":\"你好\",\"input\":\"ni\\\"hao\"}");
    // source 附加字段（空参省略字段；历史注记：context/ghost 参数随
    // 2026-11-28 续写撤除删除，FEATURES §4 A14）
    assert(make_commit("语音文本", "", "voice") ==
           "{\"op\":\"commit\",\"text\":\"语音文本\",\"source\":\"voice\"}");

    // ---- 正常响应（parse_query）----
    QueryResponse qr;
    // comment（null 与字符串两形态）= 未知键跳过，不影响文本解析
    std::string resp = R"({"ok":true,"candidates":[{"text":"你好","comment":null},{"text":"你号","comment":"备注"}]})";
    assert(parse_query(resp, qr));
    assert(qr.ok);
    assert(qr.cands.size() == 2);
    assert(qr.cands[0].text == "你好");
    assert(qr.cands[1].text == "你号");

    // 空候选
    assert(parse_query(R"({"ok":true,"candidates":[]})", qr) && qr.ok && qr.cands.empty());

    // 错误响应
    assert(parse_query(R"({"ok":false,"error":"x"})", qr) && !qr.ok);
    assert(parse_query("notjson", qr) == false);
    assert(parse_query(R"({"ok":true})", qr) && qr.ok && qr.cands.empty()); // 无 candidates 字段

    // \uXXXX 转义 + 代理对 (U+4F60 = 你 → 你; U+2A61A 代理对)
    resp = "{\"ok\":true,\"candidates\":[{\"text\":\"\\u4f60\\u597d\",\"comment\":null}]}";
    assert(parse_query(resp, qr) && qr.ok);
    assert(qr.cands[0].text == "你好");

    // 合法代理对: U+2A61A = D869 DE1A（注意高代理是 D869、低代理是 DE1A——
    // 旧测试写的 D86A DC1A 解码出的是 U+2A81A，assert 恢复后曾在此翻车）
    resp = "{\"ok\":true,\"candidates\":[{\"text\":\"\\ud869\\ude1a\",\"comment\":null}]}";
    assert(parse_query(resp, qr) && qr.ok);
    assert(qr.cands[0].text == "\xF0\xAA\x98\x9A"); // UTF-8 of U+2A61A

    // parse_ok
    bool ok = false;
    std::string err;
    assert(parse_ok(R"({"ok":true})", ok, err) && ok && err.empty());
    assert(parse_ok(R"({"ok":false,"error":"boom"})", ok, err) && !ok && err == "boom");

    // 字段顺序无关（先 candidates 后 ok）
    resp = R"({"candidates":[{"text":"中","comment":null}],"ok":true})";
    assert(parse_query(resp, qr) && qr.ok && qr.cands[0].text == "中");

    // ---- A9: rerank 字段 + 未知键跳过 ----
    assert(parse_query(R"({"ok":true,"candidates":[{"text":"你好","comment":null}],"rerank":"pending"})", qr));
    assert(qr.ok && qr.cands.size() == 1 && qr.rerank == "pending");
    // 已撤除字段（enhance/ghost/ghost_long，2026-11-28 A14）走未知键跳过
    resp = R"({"ok":true,"candidates":[{"text":"今天","comment":null}],"enhance":"ready","ghost":"接着说","ghost_long":"长档"})";
    assert(parse_query(resp, qr) && qr.rerank.empty() && qr.cands.size() == 1);

    // 无 rerank 字段 → 空串（按 off 处理）
    assert(parse_query(R"({"ok":true,"candidates":[]})", qr) && qr.rerank.empty());

    // 未知键跳过（协议向后兼容的关键）：顶层未来字段、嵌套对象/数组、
    // 候选项内未知键——任一不跳过都会解析失败
    resp = R"({"ok":true,"future":{"a":[1,2,{"b":null}]},"candidates":[{"text":"中","comment":null,"weight":1.5,"tags":["x"]}],"rerank":"off","seq":7})";
    assert(parse_query(resp, qr) && qr.ok && qr.rerank == "off");
    assert(qr.cands.size() == 1 && qr.cands[0].text == "中");

    // ---- A12 逐字/分词确认: 候选上的可选 partial 键 ----
    // 无该字段 = 整串候选（partial 缺省 0，Linux 契约里旧 server 响应如此）
    resp = R"({"ok":true,"candidates":[{"text":"朱院长","comment":null},{"text":"你","comment":null}]})";
    assert(parse_query(resp, qr) && qr.ok && qr.cands.size() == 2);
    assert(qr.cands[0].partial == 0 && qr.cands[1].partial == 0);
    // 有该字段 = 前缀候选，值照实解析（消耗的原始输入字符数）
    resp = R"({"ok":true,"candidates":[{"text":"朱院长","comment":null},)"
           R"({"text":"朱","comment":null,"partial":4},{"text":"朱","comment":null,"partial":4}]})";
    assert(parse_query(resp, qr) && qr.cands.size() == 3);
    assert(qr.cands[0].partial == 0 && qr.cands[1].partial == 4 && qr.cands[2].partial == 4);
    // 混合形态：整串 + 多个不同长度的前缀块（首音节 4 / 分词 6），键序任意
    resp = R"({"ok":true,"candidates":[{"partial":6,"text":"疼的","comment":null},)"
           R"({"text":"疼","comment":null,"partial":4},{"text":"腾地","comment":null,"partial":6}]})";
    assert(parse_query(resp, qr) && qr.cands.size() == 3);
    assert(qr.cands[0].text == "疼的" && qr.cands[0].partial == 6);
    assert(qr.cands[1].partial == 4 && qr.cands[2].partial == 6);
    // 脏值（字符串/负数）不废表：按缺省 0（整串）处理，其余候选照常
    resp = R"({"ok":true,"candidates":[{"text":"朱","comment":null,"partial":"4"},)"
           R"({"text":"疼","comment":null,"partial":-1},{"text":"疼的","comment":null}]})";
    assert(parse_query(resp, qr) && qr.cands.size() == 3);
    assert(qr.cands[0].partial == 0 && qr.cands[1].partial == 0 && qr.cands[2].partial == 0);

    // ---- 2026-11 语音 IPC ----
    assert(make_voice("start") == R"({"op":"voice_start"})");
    assert(make_voice("poll") == R"({"op":"voice_poll"})");
    // P4 第二批 语音编辑: mode/target 序列化 + JSON 转义；空参退化为普通 start
    assert(make_voice_start("", "") == R"({"op":"voice_start"})");
    assert(make_voice_start("edit", "你好世界") ==
           R"({"op":"voice_start","mode":"edit","target":"你好世界"})");
    assert(make_voice_start("edit", "带\"引号\"和\\反斜杠") ==
           R"({"op":"voice_start","mode":"edit","target":"带\"引号\"和\\反斜杠"})");

    VoiceResult vr;
    assert(parse_voice(
        R"({"ok":true,"state":"ready","text":"我们明天去公园吧。","raw":"嗯那个我们明天去公园吧","error":"","elapsed_ms":4321,"llm_used":true})",
        vr));
    assert(vr.ok && vr.state == "ready");
    assert(vr.text == "我们明天去公园吧。");
    assert(vr.raw == "嗯那个我们明天去公园吧");
    assert(vr.error.empty());
    assert(vr.elapsed_ms == 4321);
    // 未知字段（llm_used）跳过；error 可为空
    assert(parse_voice(R"({"ok":false,"state":"idle","error":"语音输入未启用"})", vr));
    assert(!vr.ok && vr.state == "idle" && vr.error == "语音输入未启用");
    assert(!parse_voice("notjson", vr));
    assert(!parse_voice(R"({"state":"idle"})", vr)); // 缺 ok 应失败

    // ---- 2026-12-22 编辑窗确认制 ----
    // poll target 请求体（Confirming 态页脚目标捎带）
    assert(make_voice_poll_target("org.gnome.TextEditor") ==
           R"({"op":"voice_poll","target":"org.gnome.TextEditor"})");
    // editor 开关字段解析（缺字段 = 旧 server = 关）
    assert(parse_voice(
        R"({"ok":true,"state":"confirming","text":"","editor":true,"multiline_commit":true})",
        vr));
    assert(vr.state == "confirming" && vr.editor_commit && vr.multiline_commit);
    assert(parse_voice(R"({"ok":true,"state":"ready","text":"x"})", vr));
    assert(!vr.editor_commit);

    // ---- A29 面板在线标志（2026-12-23）：panel 字段解析（缺字段 = 旧
    // server = 面板缺席，preedit 兜底照旧）----
    assert(parse_voice(
        R"({"ok":true,"state":"recording","panel":true,"elapsed_ms":2500,"max_ms":180000})",
        vr));
    assert(vr.panel && vr.state == "recording");
    assert(parse_voice(R"({"ok":true,"state":"idle"})", vr));
    assert(!vr.panel);

    // ---- §3.4 握手 health ----
    assert(make_health() == "{\"op\":\"health\"}");
    HealthResult hr;
    assert(parse_health(
        R"({"ok":true,"version":"2026.11.0","dict_dir":"/d","total":657068,"learned":73,"quality_on":true})",
        hr));
    assert(hr.ok && hr.version == "2026.11.0" && hr.total == 657068);
    // 旧版 server: ok=false + 无 version/total → 判据字段保持缺省
    assert(parse_health(
        R"({"ok":false,"error":"请求解析失败: unknown variant `health`"})", hr));
    assert(!hr.ok && hr.version.empty() && hr.total == -1);
    // version 在场但 total 缺失（异常形态）→ total 保持 -1
    assert(parse_health(R"({"ok":true,"version":"x","learned":0})", hr));
    assert(hr.ok && hr.version == "x" && hr.total == -1);
    // 未知字段跳过；非 JSON/缺 ok 失败
    assert(parse_health(R"({"ok":true,"version":"v","total":5,"extra":[1,2]})", hr) &&
           hr.total == 5);
    assert(!parse_health("notjson", hr));
    assert(!parse_health(R"({"version":"v"})", hr));

    // ---- ROADMAP #28（2026-12-09 复核 P2）：skip_* 互递归深度闸 ----
    // 深嵌套未知字段（>64 层）判废整包不崩；现役浅嵌套照常解析
    {
        // 手工拼 200 层嵌套数组（合法 JSON，深度闸须拦住）
        std::string nested;
        for (int i = 0; i < 200; i++) nested += "[";
        nested += "1";
        for (int i = 0; i < 200; i++) nested += "]";
        std::string bad = "{\"ok\":true,\"candidates\":[],\"x\":" + nested + "}";
        QueryResponse qb;
        assert(!parse_query(bad, qb) && "深嵌套回包须判废");
        std::string ok = "{\"ok\":true,\"candidates\":[],\"x\":[[1],[2,[3]]]}";
        assert(parse_query(ok, qb) && qb.ok && "现役浅嵌套照常");
    }
    // 2026-12-09 复查收尾：深度闸计层口径锁定——每进一层容器计 1，预算
    // =真实嵌套层数（旧实现 object/array→value 双递减，64 预算只放行约
    // 32 层；200 层判废在新旧两种实现下都过，锁不住语义，须贴边断言）
    {
        auto wrap = [](int n) {
            std::string t;
            for (int i = 0; i < n; i++) t += "[";
            t += "1";
            for (int i = 0; i < n; i++) t += "]";
            return "{\"ok\":true,\"candidates\":[],\"x\":" + t + "}";
        };
        QueryResponse qb;
        assert(parse_query(wrap(64), qb) && "恰好 64 层须放行（预算=嵌套层数）");
        assert(!parse_query(wrap(65), qb) && "65 层判废");
    }

    printf("test-lxjson: all passed\n");
    return 0;
}
