//! 灵犀 server 逻辑库：IPC 协议 / 个人学习 / 逐键重排 / 语音输入 / HTTP 客户端。
//!
//! lib+bin 拆分（2026-11，AI 方案里程碑 0）缘起是基准工具 bench-llm 复用
//! 生产代码（该工具已随整句撤除退役，见 CHANGELOG 2026-11-26）；拆分保留
//! ——集成测试复用真实生产代码，评测口径与线上零镜像漂移。

pub mod en_dict;
pub mod http;
pub mod https;
pub mod input_conf;
pub mod ipc;
pub mod learn;
pub mod llm_chain;
pub mod local_llm;
pub mod paths;
pub mod postfix;
pub mod protocol;
pub mod sync;
pub mod vmode;
pub mod voice;

/// §3.4 部署/握手版本：`--version` 打印、health op 返回、addon 比对、
/// install.sh 自检核验。部署形态有变更（协议/词典要求/启动语义）时递增。
/// 旧版 server 的 health 应答无此字段——"无 version"本身就是旧二进制的
/// 判据（P0#3：旧残留只加载覆盖词典，total 也会异常低，双判据互补）。
/// 2026.11.1 = A9 本地逐键级通道（query.rerank 字段 + assoc op）+ 词库 v2。
/// 2026.11.2 = 撤除句尾联想（主人 11-22 实机判定鸡肋：assoc op/通道全删，
/// 协议未知 op 回 ok:false）。
/// 2026.11.3 = 撤除 AI 整句增强（主人 11-26 实机判定无用：enhance 收敛为
/// 纯续写，S1 重排/AI直译行/LINGXI_ENHANCE_RERANK 连带删除，续写缓存 v3）。
/// 2026.11.4 = 撤除 ⇥ 续写（主人 11-28 实机判定鸡肋：enhance/memory 模块
/// 整删，query.enhance/ghost/dictLimit/app 字段与 memory_clear·status op
/// 连带删除；P0a 上文保留=重排同源消费。FEATURES §4 A14）。
pub const VERSION: &str = "2026.12.9";
