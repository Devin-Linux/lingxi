#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""灵犀输入法设置——逻辑层（纯标准库，无 GTK；界面层见 lingxi-settings.py）。

与 win/llm-config/edit-llm-config.ps1 同语义的 Python 移植（win 三页配置编辑器
的逻辑函数在此一一对应），供「灵犀输入法设置」GUI 与无头自检共用。

数据与文件（路径全部可被环境变量重定向，优先级与 server 侧一致；测试经
Paths.from_env 注入临时目录，绝不指向真实配置）：

  input.conf         ~/.config/lingxi/input.conf           （LINGXI_INPUT_CONF；
                       server 300ms mtime 热重载，addon 读「语音双击毫秒」）
  cloud-models.conf  ~/.config/lingxi/cloud-models.conf    （LINGXI_CLOUD_MODELS；
                       编辑器私有清单，server 不读——清单/使用分离，win 12-21 定案）
  cloud-llm.conf     ~/.config/lingxi/cloud-llm.conf       （LINGXI_VOICE_LLM_CHAIN；
                       server 每次整理现读=保存即生效；本工具按勾选生成=生成物）
  cloud-asr.conf     ~/.config/lingxi/cloud-asr.conf       （LINGXI_VOICE_ASR_CLOUD；同上）
  local-llm.conf     ~/.config/lingxi/local-llm.conf       （LINGXI_LOCAL_LLM_CHAIN；
                       :8080 逐键重排端点，server 每次调用现读）
  voice.json         ~/.local/share/lingxi/voice/voice.json（LINGXI_VOICE_DIR；模型选择）
  fcitx5 addon conf  ~/.config/fcitx5/conf/lingxi.conf      （语音热键；写后 D-Bus
                       ReloadAddonConfig 热生效，e2e_ibus_test.write_lingxi_conf 同款）

Linux 对 win 移植的两处细化（2026-12-24 主人定案）：
- 链↔清单合并键 = 节名 [MiMo] → 名称 → 地址：现役 cloud-asr.conf 的 MiMo 节带
  「名称 = MiMo 云端语音识别」，按名称合并会拆成两平台，按节名合并才得到
  一行带双角色的 MiMo（win 编辑器三轮「按平台一行」口径的 Linux 落地）；
- 整理链上「模型」留空的节（现役「本地兜底」= :8080 llama-server，不带 model
  字段）→ 清单「整理模型」填占位 local 保留勾选（llama-server 忽略 model 字段，
  2026-12-24 实测探针：带 "model":"local" 请求 200 OK 正常回答）。

安全口径：链/清单文件含 API key——写盘 = 先 .bak 再临时文件原子替换，权限
保留现值、新文件 0600；跨进程并发无损（server 只读）。
"""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path
from typing import Optional
from urllib.parse import urlparse

# ---------- 路径 ----------


@dataclass
class Paths:
    """全部配置文件落点。from_env 按环境变量解析（与 server paths.rs 同优先级）。"""

    config_home: Path
    input_conf: Path
    cloud_models: Path
    cloud_llm: Path
    cloud_asr: Path
    local_llm: Path
    voice_dir: Path
    addon_conf: Path

    @classmethod
    def from_env(cls, env: Optional[dict[str, str]] = None) -> "Paths":
        env = os.environ if env is None else env

        def pick(var: str, default: Path) -> Path:
            v = env.get(var)
            return Path(v) if v else default

        config_home = pick("XDG_CONFIG_HOME", Path.home() / ".config")
        data_home = pick("XDG_DATA_HOME", Path.home() / ".local" / "share")
        lingxi = config_home / "lingxi"
        return cls(
            config_home=config_home,
            input_conf=pick("LINGXI_INPUT_CONF", lingxi / "input.conf"),
            cloud_models=pick("LINGXI_CLOUD_MODELS", lingxi / "cloud-models.conf"),
            cloud_llm=pick("LINGXI_VOICE_LLM_CHAIN", lingxi / "cloud-llm.conf"),
            cloud_asr=pick("LINGXI_VOICE_ASR_CLOUD", lingxi / "cloud-asr.conf"),
            local_llm=pick("LINGXI_LOCAL_LLM_CHAIN", lingxi / "local-llm.conf"),
            voice_dir=pick("LINGXI_VOICE_DIR", data_home / "lingxi" / "voice"),
            addon_conf=config_home / "fcitx5" / "conf" / "lingxi.conf",
        )

    @property
    def voice_json(self) -> Path:
        return self.voice_dir / "voice.json"

    @property
    def whisper_models_dir(self) -> Path:
        return self.voice_dir / "models"

    @property
    def whisper_server_bin(self) -> Path:
        return self.voice_dir / "cuda" / "bin" / "whisper-server"

    @property
    def whisper_launcher(self) -> Path:
        # install.sh 建立的官方启停入口（= scripts/start-whisper-server.sh 同款语义，
        # 自带健康检查/防重入/GPU 钉卡——设置界面不另造启停路径）
        return Path.home() / ".local" / "bin" / "lingxi-whisper-server"

    @property
    def model_console(self) -> Path:
        # :8080 归模型控制台管（六选一互斥切换）——设置界面只读状态 + 跳转
        # （2026-12-24 主人定案：不夺权，合「不 kill 生产模型进程」红线）
        return Path.home() / "models" / "model-console.sh"


# ---------- 节式 conf 读写（对齐 server/src/llm_chain.rs::load_file 宽容解析）----------

_ROW_FIELDS = ("sec", "name", "url", "model", "key", "timeout", "extra",
               "llm_model", "llm_timeout", "asr_model", "asr_timeout")

_FIELD_KEYS = {
    "名称": "name", "名字": "name", "name": "name",
    "地址": "url", "url": "url", "endpoint": "url",
    "模型": "model", "model": "model",
    "key": "key", "api_key": "key", "apikey": "key",
    "超时": "timeout", "timeout": "timeout", "timeout_ms": "timeout",
    "extra": "extra",
    "整理模型": "llm_model", "llm_model": "llm_model",
    "整理超时": "llm_timeout", "llm_timeout": "llm_timeout",
    "识别模型": "asr_model", "asr_model": "asr_model",
    "识别超时": "asr_timeout", "asr_timeout": "asr_timeout",
}


def conf_row(**kw) -> dict:
    r = {f: "" for f in _ROW_FIELDS}
    r.update(kw)
    return r


def _read_text(path: Path) -> Optional[str]:
    try:
        return Path(path).read_bytes().decode("utf-8-sig", errors="replace")
    except OSError:
        return None


def getmtime(path: Path) -> float:
    try:
        return Path(path).stat().st_mtime
    except OSError:
        return 0.0


def read_conf_file(path: Path) -> list[dict]:
    """节式 conf → 有序行列表。#/; 注释忽略、节序=链序、值剥一层成对引号、
    未知键忽略（server 同款宽容）。sec=节名原样保留（合并键首选），name=名称
    （缺省=节名）——两字段并存是 Linux 节名合并细化的基础。"""
    rows: list[dict] = []
    text = _read_text(path)
    if text is None:
        return rows
    cur: Optional[dict] = None
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith(("#", ";")):
            continue
        if line.startswith("[") and line.endswith("]"):
            if cur is not None:
                rows.append(cur)
            cur = conf_row(sec=line[1:-1].strip(), name=line[1:-1].strip())
            continue
        if cur is None:
            continue
        if "=" not in line:
            continue
        k, _, v = line.partition("=")
        field = _FIELD_KEYS.get(k.strip().lower())
        if field is None:
            continue
        v = v.strip()
        if len(v) >= 2 and ((v[0] == '"' and v[-1] == '"') or (v[0] == "'" and v[-1] == "'")):
            v = v[1:-1]
        cur[field] = v
    if cur is not None:
        rows.append(cur)
    return rows


def _atomic_write_text(path: Path, text: str, mode: int, bom: bool = False) -> None:
    """临时文件 + os.replace 原子写（server 300ms mtime 轮询永不读到半截文件）。"""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    data = (b"\xef\xbb\xbf" if bom else b"") + text.encode("utf-8")
    fd, tmp = tempfile.mkstemp(dir=str(path.parent), prefix=path.name + ".", suffix=".tmp")
    try:
        with os.fdopen(fd, "wb") as f:
            f.write(data)
        os.chmod(tmp, mode)
        os.replace(tmp, path)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise


def save_conf_file(path: Path, rows: list[dict], header_lines: Optional[list[str]] = None,
                   mode: Optional[int] = None) -> None:
    """节式 conf 写盘：.bak 备份 + 原子替换；权限保留现值、新文件 0600（含 key）。
    无 BOM UTF-8（server read_to_string 对 BOM 会破坏首节节名）。行内实际存在的
    角色字段才写；名称/地址/key 恒写（win 编辑器同款生成口径）。header_lines=None
    时保留原文件现有头注释（local-llm.conf 编辑用；生成物显式传新头）。"""
    path = Path(path)
    if mode is None:
        mode = (path.stat().st_mode & 0o777) if path.exists() else 0o600
    if path.exists():
        shutil.copy2(path, str(path) + ".bak")
    lines = (list(header_lines) if header_lines else []) + [""]
    for i, r in enumerate(rows, 1):
        name = (r.get("name") or "").strip()
        sec = name or f"平台{i}"
        lines.append(f"[{sec}]")
        lines.append(f"名称 = {name}")
        lines.append(f"地址 = {(r.get('url') or '').strip()}")
        for label, field in (("模型", "model"), ("超时", "timeout"),
                             ("整理模型", "llm_model"), ("整理超时", "llm_timeout"),
                             ("识别模型", "asr_model"), ("识别超时", "asr_timeout")):
            v = (r.get(field) or "").strip()
            if v:
                lines.append(f"{label} = {v}")
        lines.append(f"key = {(r.get('key') or '').strip()}")
        extra = (r.get("extra") or "").strip()
        if extra:
            lines.append(f"extra = {extra}")
        lines.append("")
    text = "\n".join(lines)
    if not text.endswith("\n"):
        text += "\n"
    _atomic_write_text(path, text, mode)


# ---------- 云端清单/使用分离（win 12-21 定案的移植）----------

REG_HEADER = [
    "# 灵犀云端模型清单（「灵犀输入法设置」数据源；server 不读本文件）。按平台一行：",
    "# 地址/key/extra 平台共用；整理模型/整理超时、识别模型/识别超时按角色分列，",
    "# 一个平台可同时提供两类模型（如 MiMo）。角色模型留空 = 该平台不参与该功能。",
    "# 设置保存时按「语音」页①② 勾选顺序生成两条服务链：整理勾选 → cloud-llm.conf，",
    "# 识别勾选 → cloud-asr.conf。清单=全部已配置，勾选=实际使用（未勾选不进链）。",
    "# 字段: 名称 / 地址 / 整理模型 / 整理超时(毫秒) / 识别模型 / 识别超时(毫秒) /",
    "#       key / extra(单行 JSON，仅整理请求体)。手改请先关设置窗口（打开期间被覆盖）。",
]

LLM_CHAIN_HEADER = [
    "# 灵犀云端整理链——由「灵犀输入法设置」生成（清单 cloud-models.conf 中勾入",
    "# 「整理模型」的平台，顺序=设置「语音」页② 列表序）。server 每次调用现读",
    "# 本文件，保存即生效无需重启。按节序依次尝试：某平台挂了/超时/key 错自动",
    "# 换下一个；全部失败自动上屏语音原文（断网无需整理）。",
    "# 字段: 名称 / 地址 / 模型 / key / 超时(毫秒) / extra(单行 JSON，浅并入请求体)。",
    "# 地址 = 完整请求路径（server 不自动拼 /v1/chat/completions）；超时空白=服务端默认。",
    "# 加平台/调序/勾选走「灵犀输入法设置」（勿手改本文件，设置会按清单重新生成）。",
]

ASR_CHAIN_HEADER = [
    "# 灵犀云端识别链——由「灵犀输入法设置」生成（清单 cloud-models.conf 中勾入",
    "# 「识别模型」的平台，顺序=设置「语音」页① 列表序）。本地 whisper 失败/未配置，",
    "# 或录音>60s 时按序启用；协议 = chat/completions + input_audio（MiMo ASR 同款）。",
    "# 字段: 名称 / 地址 / 模型 / key / 超时(毫秒)。地址 = 完整请求路径。",
    "# extra 不进识别链（仅整理请求体）。维护走「灵犀输入法设置」。",
]

LOCAL_MODEL_PLACEHOLDER = "local"


def has_llm_role(r: dict) -> bool:
    return bool(r.get("llm_model", "").strip())


def has_asr_role(r: dict) -> bool:
    return bool(r.get("asr_model", "").strip())


def normalize_row(r: dict) -> dict:
    out = conf_row(**r)
    for f in _ROW_FIELDS:
        out[f] = (out.get(f) or "").strip()
    if not out["sec"]:
        out["sec"] = out["name"]
    return out


def normalize_rows_inplace(rows: list[dict]) -> None:
    """原位规范化：**不得替换 dict 对象**（2026-12-24 主人实机「新增平台后输入
    不保存、上移全消失」根因）。界面行（lingxi-settings PlatformRow.row）持有
    registry 里同一 dict 的引用；save_all 曾用「registry = [normalize_row(r) …]」
    整表换新对象 → 行引用失联：此后界面编辑写进失联副本永不落盘（界面看着已改、
    盘上还是旧值），move_platform 按内容 index 匹配失配抛 ValueError。清空重填
    保持身份，写盘/勾选/移动全部继续命中同一对象。"""
    for r in rows:
        n = normalize_row(r)
        r.clear()
        r.update(n)


def find_platform(reg: list[dict], sec: str = "", name: str = "", url: str = "") -> Optional[dict]:
    """合并键 = 节名 → 名称 → 地址（Linux 细化；win 只按名称）。"""
    sec, name, url = sec.strip(), name.strip(), url.strip()
    if sec:
        for r in reg:
            if r.get("sec", "").strip() == sec:
                return r
    if name:
        for r in reg:
            if r.get("name", "").strip() == name:
                return r
    if url:
        for r in reg:
            if r.get("url", "").strip() == url:
                return r
    return None


def _absorb_chain_rows(reg: list[dict], rows: list[dict], role: str) -> list[dict]:
    """把一条链的行收进清单：已有平台按 节名→名称→地址 合并角色列（地址/key/extra
    以先到者为准，win 同款）；缺失则导入新平台（外部手改链的收编点）。整理链
    「模型」留空的节（本地 llama）→ 占位 local 保留勾选。返回平台 dict 引用
    （勾选态按对象身份记账——2026-12-24 修复：曾按名称记账，改名即静默掉链，
    MiMo 改名后识别链被清空=语音不可用、整理链丢首选）。"""
    out: list[dict] = []
    for r in rows:
        sec, name, url = r["sec"].strip(), r["name"].strip(), r["url"].strip()
        if not name or not url:
            continue
        p = find_platform(reg, sec, name, url)
        model = r["model"].strip()
        if role == "llm" and not model:
            model = LOCAL_MODEL_PLACEHOLDER
        if p is None:
            p = conf_row(sec=sec or name, name=name, url=url, key=r["key"].strip(),
                         extra=(r["extra"].strip() if role == "llm" else ""))
            reg.append(p)
        if role == "llm":
            p["llm_model"], p["llm_timeout"] = model, r["timeout"].strip()
        else:
            p["asr_model"], p["asr_timeout"] = model, r["timeout"].strip()
        out.append(p)
    return out


@dataclass
class Store:
    registry: list[dict]
    sel_llm: list[dict]
    sel_asr: list[dict]
    mtimes: dict
    migrated: bool = False


def load_all(paths: Paths, *, migrate_write: bool) -> Store:
    """装载清单+勾选态。清单缺失/无角色列（旧格式）→ 从两条链重建（只进内存；
    migrate_write=True 时把清单落盘——**只写清单、不动两链**，两链到界面首次
    保存才重生成，迁移零行为变化）。勾选态恒=现链节序（存平台 dict 引用，
    名称只作显示）；链上清单没有的平台按原文导入。"""
    reg_rows = read_conf_file(paths.cloud_models)
    new_format = any(has_llm_role(r) or has_asr_role(r) for r in reg_rows)
    registry = reg_rows if new_format else []
    migrated = not new_format
    sel_llm = _absorb_chain_rows(registry, read_conf_file(paths.cloud_llm), "llm")
    sel_asr = _absorb_chain_rows(registry, read_conf_file(paths.cloud_asr), "asr")
    mtimes = {"models": getmtime(paths.cloud_models), "llm": getmtime(paths.cloud_llm),
              "asr": getmtime(paths.cloud_asr)}
    if migrated and migrate_write:
        save_conf_file(paths.cloud_models, registry, REG_HEADER)
        mtimes["models"] = getmtime(paths.cloud_models)
    return Store(registry=registry, sel_llm=sel_llm, sel_asr=sel_asr,
                 mtimes=mtimes, migrated=migrated)


def externally_modified(path: Path, baseline: float) -> bool:
    """外部修改守卫（win 同款）：晚于基线 2s 的外部写入才算（写盘/读盘竞态容差）；
    基线=0（打开时文件不存在）不拦——与 win 口径一致，外部新建在重开时收编。"""
    if baseline <= 0.0:
        return False
    m = getmtime(path)
    return m > baseline + 2.0 and m != baseline


def extra_error(registry: list[dict]) -> Optional[str]:
    """extra 非法/非对象 → 拒绝整次保存（win 口径：编辑器不替主人吞错误）。"""
    for i, r in enumerate(registry, 1):
        extra = (r.get("extra") or "").strip()
        if not extra:
            continue
        try:
            v = json.loads(extra)
        except json.JSONDecodeError:
            return f"第 {i} 个平台「{(r.get('name') or '').strip()}」extra 不是合法 JSON：{extra}"
        if not isinstance(v, dict):
            return f"第 {i} 个平台「{(r.get('name') or '').strip()}」extra 须为 JSON 对象：{extra}"
    return None


def prune_sel(store: Store) -> list[str]:
    """勾选态修剪：平台对应角色模型已清空 → 自动移出（返回提示）。勾选存
    平台 dict 引用，与清单天然同步（改名/调序不掉链）；唯一移出条件=角色
    模型被清空。"""
    warns: list[str] = []
    for attr, field, zh in (("sel_llm", "llm_model", "整理"), ("sel_asr", "asr_model", "识别")):
        sels: list[dict] = getattr(store, attr)
        kept = [p for p in sels if p[field].strip()]
        for p in sels:
            if not p[field].strip():
                nm = (p["name"] or "").strip() or "(未命名)"
                warns.append(f"{zh}勾选「{nm}」的平台已无{zh}模型，自动移出")
        sels[:] = kept
    return warns


def move_sel(sels: list[str], idx: int, new_idx: int) -> None:
    if idx < 0 or idx >= len(sels):
        return
    new_idx = max(0, min(len(sels) - 1, new_idx))
    if idx == new_idx:
        return
    sels.insert(new_idx, sels.pop(idx))


def chain_candidates(registry: list[dict], sel: list[dict], role: str) -> list[dict]:
    """链候选池（GUI「增加模型」弹窗/勾入下拉同源一值）：清单里提供该角色
    模型、且未入链的平台，保持清单序。排除按 dict 身份（is）——同名平台
    不误伤（勾选存引用，改名不掉链的同一口径）。"""
    field = "llm_model" if role == "llm" else "asr_model"
    return [p for p in registry
            if p[field].strip() and not any(s is p for s in sel)]


def chain_rows(store: Store, role: str) -> list[dict]:
    """按勾选序生成一条服务链的行（整理链带 extra；识别链不带）。勾选存
    平台 dict 引用，直接取角色列——名称是显示标签，改了名链照常生成。"""
    rows = []
    sels = store.sel_llm if role == "llm" else store.sel_asr
    for p in sels:
        if role == "llm":
            if not has_llm_role(p):
                continue
            rows.append(conf_row(name=p["name"], url=p["url"], model=p["llm_model"],
                                 key=p["key"], timeout=p["llm_timeout"], extra=p["extra"]))
        else:
            if not has_asr_role(p):
                continue
            rows.append(conf_row(name=p["name"], url=p["url"], model=p["asr_model"],
                                 key=p["key"], timeout=p["asr_timeout"]))
    return rows


# ---------- 平台模板（固定参数：2026-12-24 主人拍板——三平台内置，下次只贴 key）----------

PLATFORM_PRESETS: dict[str, dict] = {
    "MiMo Coding Plan": {
        "url": "https://token-plan-cn.xiaomimimo.com/v1/chat/completions",
        "llm_model": "mimo-v2.6-flash", "llm_timeout": "10000",
        "asr_model": "mimo-v2.5-asr", "asr_timeout": "25000",
        "extra": '{"thinking":{"type":"disabled"}}',
    },
    "GLM Coding Plan": {
        "url": "https://open.bigmodel.cn/api/coding/paas/v4/chat/completions",
        "llm_model": "glm-5.3-flash",
        "extra": '{"thinking":{"type":"disabled"}}',
    },
    "DeepSeek": {
        "url": "https://api.deepseek.com/chat/completions",
        "llm_model": "deepseek-flash", "llm_timeout": "10000",
        "extra": '{"thinking":{"type":"disabled"}}',
    },
}


def preset_names() -> list[str]:
    """模板名清单（GUI 下拉序=插入序）。"""
    return list(PLATFORM_PRESETS)


def preset_apply(store: Store, name: str, key: str,
                 join_llm: bool, join_asr: bool) -> tuple[bool, str]:
    """模板落地：地址/两角色模型/超时/extra 恒吸附模板固定值。同名平台已存在
    → 参数刷新、key 有输入才覆盖、勾选保留并按需补勾（换 key 即续用）；
    不存在 → 新建并按勾选入链。name 不在模板表 = 空白平台（原「新增平台」
    行为：唯一命名空行，join 无效）。join 仅在模板提供对应角色时生效。
    返回 (是否新建, 提示语)。"""
    key = key.strip()
    if name not in PLATFORM_PRESETS:
        taken = {(r.get("sec", "") or "").strip() for r in store.registry}
        taken |= {(r.get("name", "") or "").strip() for r in store.registry}
        nm, i = "新平台", 2
        while nm in taken:
            nm = f"新平台{i}"
            i += 1
        store.registry.append(conf_row(sec=nm, name=nm, key=key))
        return True, f"已新增「{nm}」（空白，参数待填）"
    p = find_platform(store.registry, name=name)
    created = p is None
    if created:
        p = conf_row(sec=name, name=name, key=key)
        store.registry.append(p)
    elif key:
        p["key"] = key
    p["url"] = PLATFORM_PRESETS[name]["url"]
    p["llm_model"] = PLATFORM_PRESETS[name].get("llm_model", "")
    p["llm_timeout"] = PLATFORM_PRESETS[name].get("llm_timeout", "")
    p["asr_model"] = PLATFORM_PRESETS[name].get("asr_model", "")
    p["asr_timeout"] = PLATFORM_PRESETS[name].get("asr_timeout", "")
    p["extra"] = PLATFORM_PRESETS[name].get("extra", "")
    joined: list[str] = []
    if join_llm and p["llm_model"].strip() and not any(s is p for s in store.sel_llm):
        store.sel_llm.append(p)
        joined.append("整理")
    if join_asr and p["asr_model"].strip() and not any(s is p for s in store.sel_asr):
        store.sel_asr.append(p)
        joined.append("识别")
    if created:
        tail = "并勾入" + "、".join(joined) + "链" if joined else ""
        msg = f"已新增「{name}」（固定参数就位）" + ("，" + tail if tail else "，未勾链")
        if not key:
            msg += "；key 待填"
    else:
        tail = "并补勾入" + "、".join(joined) + "链" if joined else "勾选保留"
        msg = f"已刷新「{name}」固定参数（{tail}" + ("；key 已更新）" if key else "；key 未改动）")
    return created, msg


def save_all(paths: Paths, store: Store, why: str = "") -> tuple[bool, list[str]]:
    """清单落盘 + 按勾选态生成两条服务链。清单外部改动=拒绝整次保存（硬守卫）；
    两链=生成物，外部改过 → 跳过重生成并提示（软守卫，重开收编）。"""
    if externally_modified(paths.cloud_models, store.mtimes.get("models", 0.0)):
        return False, ["清单 cloud-models.conf 在外部被修改，已放弃本次覆盖（关闭设置窗口重开以加载新值）"]
    bad = extra_error(store.registry)
    if bad:
        return False, [bad]
    normalize_rows_inplace(store.registry)
    save_conf_file(paths.cloud_models, store.registry, REG_HEADER)
    store.mtimes["models"] = getmtime(paths.cloud_models)
    warns = prune_sel(store)
    if externally_modified(paths.cloud_llm, store.mtimes.get("llm", 0.0)):
        warns.append("整理链 cloud-llm.conf 在外部被改过，未重生成（重开设置窗口加载）")
    else:
        save_conf_file(paths.cloud_llm, chain_rows(store, "llm"), LLM_CHAIN_HEADER)
        store.mtimes["llm"] = getmtime(paths.cloud_llm)
    if externally_modified(paths.cloud_asr, store.mtimes.get("asr", 0.0)):
        warns.append("识别链 cloud-asr.conf 在外部被改过，未重生成（重开设置窗口加载）")
    else:
        save_conf_file(paths.cloud_asr, chain_rows(store, "asr"), ASR_CHAIN_HEADER)
        store.mtimes["asr"] = getmtime(paths.cloud_asr)
    return True, warns


# ---------- input.conf（server 300ms 热重载；键语义逐项对照 server/src/input_conf.rs）----------

INPUT_KEY_SPECS: dict[str, dict] = {
    "方案": {"aliases": ("scheme", "双拼"),
             "comment": "# 双拼方案：全拼(缺省) | 小鹤 | 自然码 | 微软"},
    "模糊音": {"aliases": ("fuzzy",),
               "comment": "# 模糊音：逗号分组 zh-z,ch-c,sh-s,n-l,l-r,f-h,an-ang,en-eng,in-ing,ian-iang,uan-uang；all/全部=全开；缺省=关"},
    "语音多行提交": {"aliases": ("voice_multiline",),
                   "comment": "# 语音多行提交：缺省开=保留分行逐段提交；0=压平单行"},
    "语音整理深度": {"aliases": ("voice_organize_depth",),
                   "comment": "# 语音整理深度：自动(缺省)/轻/深"},
    "语音深整阈值": {"aliases": ("voice_deep_min_chars",),
                   "comment": "# 语音深整阈值：自动档转写 ≥ 此字数走深整理（缺省 40）"},
    "语音静音停毫秒": {"aliases": ("voice_silence_stop_ms",),
                     "comment": "# 语音静音停毫秒：说话后连续静音达此时长自动结束录音（0=关，缺省 2000）"},
    "语音编辑窗": {"aliases": ("voice_editor",),
                 "comment": "# 语音编辑窗（2026-12-24 缺省 0=直接上屏；1=弹编辑窗确认制）"},
    "语音本地识别": {"aliases": ("voice_local_asr",),
                   "comment": "# 语音本地识别（缺省 1）：0=转写跳过本地 whisper 直走云端识别链"},
    "语音本地端点": {"aliases": ("voice_local_asr_url",),
                   "comment": "# 语音本地端点（缺省 http://127.0.0.1:9081）：本地识别服务地址；conf 优先于 env；转写臂每轮现读=保存即生效"},
    "语音本地超时毫秒": {"aliases": ("voice_local_asr_timeout_ms",),
                     "comment": "# 语音本地超时毫秒（0=服务端默认 25000）：本地识别单次转写超时；只管本地臂，云端识别超时另有各平台「识别超时」列"},
    "语音双击毫秒": {"aliases": ("voice_double_tap_ms",),
                   "comment": "# 语音双击毫秒：双击左 Ctrl 开录的窗宽（缺省 500，0=禁开录）"},
}

INPUT_DEFAULTS = {
    "scheme": "全拼", "fuzzy": "", "voice_multiline": True,
    "voice_organize_depth": "自动", "voice_deep_min_chars": 40,
    "voice_silence_stop_ms": 2000, "voice_editor": False, "voice_local_asr": True,
    "voice_local_asr_timeout_ms": 0,
    "voice_double_tap_ms": 500, "voice_local_asr_url": "",
}

SCHEME_DISPLAY = {
    "": "全拼", "quanpin": "全拼", "qp": "全拼", "full": "全拼", "全拼": "全拼",
    "flypy": "小鹤", "xiaohe": "小鹤", "xh": "小鹤", "小鹤": "小鹤",
    "zrm": "自然码", "ziranma": "自然码", "自然码": "自然码",
    "mspy": "微软", "ms": "微软", "weiruan": "微软", "微软": "微软",
}

SCHEME_VALUES = ("全拼", "小鹤", "自然码", "微软")

FUZZY_GROUPS = ("zh-z", "ch-c", "sh-s", "n-l", "l-r", "f-h",
                "an-ang", "en-eng", "in-ing", "ian-iang", "uan-uang")


def _conf_bool(val: str, when_empty: bool, default: bool) -> bool:
    """与 server parse 对齐的两层回落：空值按该键空值语义（如「语音编辑窗 =」
    空白=开确认制），未知值按该键缺省（server 告警回落）。"""
    v = val.lower()
    if v in ("1", "true", "on", "开"):
        return True
    if v in ("0", "false", "off", "关"):
        return False
    return when_empty if val == "" else default


def read_input_conf(paths: Paths) -> dict:
    cfg = dict(INPUT_DEFAULTS)
    text = _read_text(paths.input_conf)
    if not text:
        return cfg
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith(("#", ";")) or "=" not in line:
            continue
        k, _, v = line.partition("=")
        key = k.strip().lower()
        val = v.strip()
        if key in ("方案", "scheme", "双拼"):
            cfg["scheme"] = SCHEME_DISPLAY.get(val.lower(), val) if val else "全拼"
        elif key in ("模糊音", "fuzzy"):
            cfg["fuzzy"] = val
        elif key in ("语音多行提交", "voice_multiline"):
            cfg["voice_multiline"] = _conf_bool(val, True, default=True)
        elif key in ("语音整理深度", "voice_organize_depth"):
            cfg["voice_organize_depth"] = {
                "": "自动", "auto": "自动", "自动": "自动",
                "light": "轻", "轻": "轻", "deep": "深", "深": "深",
            }.get(val.lower(), "自动")
        elif key in ("语音深整阈值", "voice_deep_min_chars"):
            try:
                n = int(val)
                cfg["voice_deep_min_chars"] = n if n > 0 else 40
            except ValueError:
                pass
        elif key in ("语音静音停毫秒", "voice_silence_stop_ms"):
            try:
                cfg["voice_silence_stop_ms"] = max(0, int(val))
            except ValueError:
                pass
        elif key in ("语音编辑窗", "voice_editor"):
            cfg["voice_editor"] = _conf_bool(val, when_empty=True, default=False)
        elif key in ("语音本地识别", "voice_local_asr"):
            cfg["voice_local_asr"] = _conf_bool(val, True, default=True)
        elif key in ("语音本地端点", "voice_local_asr_url"):
            cfg["voice_local_asr_url"] = val
        elif key in ("语音本地超时毫秒", "voice_local_asr_timeout_ms"):
            try:
                cfg["voice_local_asr_timeout_ms"] = max(0, int(val))
            except ValueError:
                pass  # 坏值落缺省 0（server 同款：parse 失败 = None 落默认档）
        elif key in ("语音双击毫秒", "voice_double_tap_ms"):
            try:
                cfg["voice_double_tap_ms"] = max(0, int(val))
            except ValueError:
                pass
    return cfg


def fuzzy_spec(groups_on: set[str], all_on: bool) -> str:
    if all_on or set(FUZZY_GROUPS) <= groups_on:
        return "all"
    return ",".join(g for g in FUZZY_GROUPS if g in groups_on)


def fuzzy_parse(spec: str) -> tuple[bool, set[str]]:
    spec = (spec or "").strip()
    if not spec:
        return False, set()
    if spec.lower() in ("all", "全部"):
        return True, set(FUZZY_GROUPS)
    parts = {p.strip().lower() for p in spec.split(",") if p.strip()}
    if "all" in parts or "全部" in parts:
        return True, set(FUZZY_GROUPS)
    return False, parts & set(FUZZY_GROUPS)


def set_input_key(paths: Paths, key: str, value: str, *, reload_addon_after: bool = False) -> None:
    """input.conf 单键写（win Write-VoiceEditorConf 泛化）：首个命中键行原位替换、
    其余同键行丢弃（防后行覆盖回写值）、别名键收敛为中文规范键、无该键则文末
    追加（带注释行）；BOM/换行风格/其余行原样保留；原子写。server 300ms 热重载；
    reload_addon_after=True 时再推 ReloadAddonConfig（addon 只在启动读一次的键，
    如「语音双击毫秒」）。"""
    spec = INPUT_KEY_SPECS[key]
    path = paths.input_conf
    if path.exists():
        raw = path.read_bytes()
        has_bom = raw.startswith(b"\xef\xbb\xbf")
        text = raw.decode("utf-8-sig", errors="replace")
        nl = "\r\n" if "\r\n" in text else "\n"
        mode = path.stat().st_mode & 0o777
    else:
        has_bom, nl, mode = False, "\n", 0o644
        text = "# 灵犀输入配置（server 热重载，改完即生效）\n"
    keys = {k.lower() for k in (key, *spec["aliases"])}
    lines = text.replace("\r\n", "\n").split("\n")
    out: list[str] = []
    replaced = False
    for line in lines:
        t = line.strip()
        hit = False
        if t and not t.startswith(("#", ";")) and "=" in t:
            hit = t.split("=", 1)[0].strip().lower() in keys
        if hit:
            if not replaced:
                out.append(f"{key} = {value}")
                replaced = True
            continue  # 其余同键行丢弃
        out.append(line)
    if not replaced:
        if out and out[-1].strip():
            out.append("")
        if spec.get("comment"):
            out.append(spec["comment"])
        out.append(f"{key} = {value}")
    new_text = nl.join(out)
    if not new_text.endswith(nl):
        new_text += nl
    _atomic_write_text(path, new_text, mode, bom=has_bom)
    if reload_addon_after:
        reload_addon_config()


# ---------- fcitx5 addon conf（语音热键；ReloadAddonConfig 热生效）----------

ADDON_DEFAULTS: dict[str, object] = {
    "VoiceCtrlDouble": True,   # 双击左 Ctrl 开录（A24）
    "VoiceHotkey": "",         # 自定义触发键（A25，缺省空=不启用）
    "VoiceEditF9": True,       # F9 语音改写（P4）
}


def read_addon_conf(paths: Paths) -> dict:
    out = dict(ADDON_DEFAULTS)
    text = _read_text(paths.addon_conf)
    if not text:
        return out
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith(("#", ";", "[")) or "=" not in line:
            continue
        k, _, v = line.partition("=")
        key = k.strip()
        if key not in out:
            continue
        if isinstance(out[key], bool):
            out[key] = v.strip().lower() in ("true", "1", "on", "开")
        else:
            out[key] = v.strip()
    return out


def write_addon_keys(paths: Paths, updates: dict[str, str]) -> None:
    """只动传入键，其余行原样保留；缺键文末追加。写后宜调 reload_addon_config()。"""
    path = paths.addon_conf
    text = _read_text(path) or ""
    pending = dict(updates)
    out: list[str] = []
    for line in text.replace("\r\n", "\n").split("\n"):
        t = line.strip()
        k = None
        if t and not t.startswith(("#", ";", "[")) and "=" in t:
            k = t.split("=", 1)[0].strip()
        if k in pending:
            out.append(f"{k}={pending.pop(k)}")
        else:
            out.append(line)
    for k, v in pending.items():
        if out and out[-1].strip():
            out.append("")
        out.append(f"{k}={v}")
    new_text = "\n".join(out)
    if not new_text.endswith("\n"):
        new_text += "\n"
    mode = (path.stat().st_mode & 0o777) if path.exists() else 0o644
    _atomic_write_text(path, new_text, mode)


def reload_addon_config() -> bool:
    """D-Bus ReloadAddonConfig("lingxi")——fcitx5 热重读 addon conf（e2e 同款）。"""
    try:
        r = subprocess.run(
            ["gdbus", "call", "--session", "--dest", "org.fcitx.Fcitx5",
             "--object-path", "/controller",
             "--method", "org.fcitx.Fcitx.Controller1.ReloadAddonConfig", "lingxi"],
            capture_output=True, timeout=5, check=False)
        return r.returncode == 0
    except (OSError, subprocess.TimeoutExpired):
        return False


# ---------- voice.json（本地识别模型 + local_asr 语义归 start-whisper-server.sh）----------


def read_voice_json(paths: Paths) -> dict:
    text = _read_text(paths.voice_json)
    if not text:
        return {}
    try:
        v = json.loads(text)
        return v if isinstance(v, dict) else {}
    except json.JSONDecodeError:
        return {}  # 坏 JSON 落缺省（server/启停脚本同口径静默落默认模型）


def _write_voice_json(paths: Paths, updates: dict) -> None:
    data = read_voice_json(paths)
    data.update(updates)
    path = paths.voice_json
    mode = (path.stat().st_mode & 0o777) if path.exists() else 0o664
    _atomic_write_text(path, json.dumps(data, ensure_ascii=False, indent=2) + "\n", mode)


def set_voice_model(paths: Paths, model_path: str) -> None:
    """只改 model，保留其余键（切模型不碰开关——win 同款）。"""
    _write_voice_json(paths, {"model": model_path})


def set_voice_local_asr(paths: Paths, on: bool) -> None:
    """只改 local_asr（缺=关），保留 model 等其余键（win 同款）。"""
    _write_voice_json(paths, {"local_asr": bool(on)})


WHISPER_DEFAULT_MODEL = "ggml-large-v3-turbo-q5_0.bin"


def resolve_whisper_model(paths: Paths, env: Optional[dict[str, str]] = None) -> str:
    """当前生效模型路径：env LINGXI_VOICE_ASR_MODEL > voice.json > 默认（与
    start-whisper-server.sh 三级一致；均要求文件在盘，显示层语义）。"""
    env = os.environ if env is None else env
    m = env.get("LINGXI_VOICE_ASR_MODEL", "")
    if m and Path(m).exists():
        return m
    m = str(read_voice_json(paths).get("model") or "")
    if m and Path(m).exists():
        return m
    d = paths.whisper_models_dir / WHISPER_DEFAULT_MODEL
    return str(d) if d.exists() else ""


def whisper_model_items(paths: Paths, current: str) -> list[str]:
    """下拉项：models 目录 *.bin 按名排序 + 清单外当前模型绝对路径（win 同款）。"""
    d = paths.whisper_models_dir
    items = sorted(p.name for p in d.glob("*.bin") if p.is_file()) if d.is_dir() else []
    cur = (current or "").strip()
    if cur and cur not in items and Path(cur).name not in items:
        items.append(cur)
    return items


def whisper_item_path(paths: Paths, item: str) -> str:
    if not item:
        return ""
    if "/" in item:
        return item
    return str(paths.whisper_models_dir / item)


# ---------- 本地逐键重排端点（local-llm.conf 首节；server 每次调用现读）----------


def read_local_llm(paths: Paths) -> dict:
    rows = read_conf_file(paths.local_llm)
    if rows:
        return rows[0]
    return conf_row(sec="本地重排", name="本地重排", url="http://127.0.0.1:8080",
                    model="", key="", timeout="")


def _leading_header(path: Path) -> list[str]:
    text = _read_text(path)
    if not text:
        return []
    out: list[str] = []
    for line in text.replace("\r\n", "\n").split("\n"):
        if line.strip().startswith("["):
            break
        out.append(line.rstrip("\r"))
    while out and not out[-1].strip():
        out.pop()
    return out


LOCAL_LLM_HEADER = [
    "# 灵犀逐键重排本地端点（server 每次调用现读首节，保存即生效）。",
    "# 地址 = 基址（含端口；server 缺省拼 /v1/chat/completions，显式路径按完整",
    "#   请求路径用）；模型留空 = 请求体不带 model（本地 llama-server 口径，",
    "#   缺省推荐——设置界面只读自动识别展示；手填模型直接改本文件〔设置界面",
    "#   不提供入口〕，请求体即带该 model）；",
    "# 超时(毫秒)留空 = 服务端默认 250ms。图形入口：「灵犀输入法设置」→「逐键重排」页。",
]


def write_local_llm(paths: Paths, url: str, model: str, timeout: str) -> None:
    """改首节（地址/模型/超时）；保留原文件头注释与其余节；模型留空=请求体不带
    model（本地 llama-server 口径——该语义由本头注释交代，win Get-LocalLlmHeader
    同款）。界面保存路径不得改写模型字段：调用方把 conf 现值原样传回（win
    Save-RerankEndpoint 同款）。"""
    rows = read_conf_file(paths.local_llm)
    header = _leading_header(paths.local_llm) or LOCAL_LLM_HEADER
    if not rows:
        rows = [conf_row(sec="本地重排", name="本地重排")]
    rows[0]["url"] = url.strip()
    rows[0]["model"] = model.strip()
    rows[0]["timeout"] = timeout.strip()
    save_conf_file(paths.local_llm, rows, header)


def llama_base_url(paths: Paths, env: Optional[dict[str, str]] = None) -> str:
    rows = read_conf_file(paths.local_llm)
    for r in rows:
        u = r["url"].strip()
        if u:
            return u.rstrip("/")
    env = os.environ if env is None else env
    return env.get("LINGXI_LOCAL_LLM_URL", "http://127.0.0.1:8080").rstrip("/")


# ---------- 进程/网络探针与控制（GUI 线程外调用；不 kill 生产模型进程）----------


def http_request(method: str, url: str, body: Optional[dict] = None, key: str = "",
                 timeout: float = 20.0) -> tuple[int, str]:
    import urllib.error
    import urllib.request
    headers = {"Content-Type": "application/json"}
    if key:
        headers["Authorization"] = "Bearer " + key
    data = json.dumps(body).encode("utf-8") if body is not None else None
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return resp.status, resp.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        try:
            return e.code, e.read().decode("utf-8", "replace")
        except OSError:
            return e.code, ""
    except (urllib.error.URLError, OSError, TimeoutError, ValueError):
        return 0, ""


def health_ok(base: str, timeout: float = 2.0) -> bool:
    st, _ = http_request("GET", base.rstrip("/") + "/health", timeout=timeout)
    return st == 200


def _pgrep_all(name: str) -> str:
    """全部命中 PID（"a/b" 连写，win `Get-Process llama-server | Id -join "/"`
    同款）；无命中 → ""。llama-server 本机可能多实例（多端口并存），只报第一个
    会张冠李戴——展示层要全部。"""
    try:
        r = subprocess.run(["pgrep", "-x", name], capture_output=True, text=True, timeout=5)
        return "/".join(r.stdout.split())
    except (OSError, subprocess.TimeoutExpired):
        pass
    return ""


def _ss_listen_name(out: str, port: int) -> str:
    """ss -tlnp 输出 → 指定端口监听行「进程名（PID n）」；端口无监听行或监听行
    无进程名（他人进程无权限读）→ 空串（=「监听进程未知」）。"""
    for line in out.splitlines():
        cols = line.split()
        if len(cols) < 5 or cols[0] != "LISTEN":
            continue
        if cols[3].rsplit(":", 1)[-1] != str(port):
            continue  # 本地地址列端口须整段相等（:80800 ≠ :8080）
        m = re.search(r'users:\(\("([^"]+)",pid=(\d+)', line)
        if m:
            return f"{m.group(1)}（PID {m.group(2)}）"
        return ""
    return ""


def _listen_proc(base: str, default_port: int = 8080) -> str:
    """端点端口监听者「进程名（PID n）」（ss -tlnp，win Get-NetTCPConnection 同
    职责）；端口取地址显式端口、缺省 default_port（逐键重排 8080 / 本地识别
    9081，whisper_port 口径）。无本机对应进程而端口在听 = 隧道/远端形态
    （主人 12-24 令据此展示区分）。"""
    try:
        port = urlparse(base).port
    except ValueError:
        port = None
    if not port:
        port = default_port
    try:
        r = subprocess.run(["ss", "-tlnp"], capture_output=True, text=True, timeout=5)
    except (OSError, subprocess.TimeoutExpired):
        return ""
    return _ss_listen_name(r.stdout, port)


def _proc_cmdline(pid: int) -> list[str]:
    """/proc/<pid>/cmdline NUL 分隔参数表；进程消失/不可读 → []。"""
    try:
        raw = Path(f"/proc/{pid}/cmdline").read_bytes()
    except OSError:
        return []
    return [t.decode("utf-8", "replace") for t in raw.split(b"\0") if t]


def _cmdline_opt(args: list[str], *flags: str) -> str:
    """进程参数表取选项值：`-m X` 与 `--model=X` 两种写法都认（whisper.cpp
    server：-m 模型 --port 端口，start-whisper-server.sh 同款）；无 → ""。"""
    for i, a in enumerate(args):
        for f in flags:
            if a == f and i + 1 < len(args):
                return args[i + 1]
            if a.startswith(f + "="):
                return a[len(f) + 1:]
    return ""


def _whisper_proc_model(pids: str, port: int) -> str:
    """本机 whisper-server 现役模型路径（/proc cmdline 的 -m）：whisper-server
    无 /v1/models（whisper.cpp 1.9.5 路由仅 /inference /load /health），现役
    模型只能从进程命令行读。多实例按 --port 对号（无 --port = whisper.cpp
    缺省 8080）；对不上号 → ""（宁缺毋张冠李戴）。"""
    for tok in (pids or "").split("/"):
        try:
            pid = int(tok)
        except ValueError:
            continue
        args = _proc_cmdline(pid)
        try:
            pport = int(_cmdline_opt(args, "--port") or 8080)
        except ValueError:
            pport = 8080
        if pport == port:
            return _cmdline_opt(args, "-m", "--model")
    return ""


def llama_status(paths: Paths, env: Optional[dict[str, str]] = None) -> dict:
    """:8080 现役模型只读状态（启停归模型控制台，设置界面不碰）。pid=本机全部
    llama-server（"a/b" 连写，多实例不张冠李戴）；listener=端口监听者（仅 pid
    未命中时才查，win Get-LlamaStatus 同款）——无本机进程而端口有监听者 →
    隧道/远端形态可辨。"""
    base = llama_base_url(paths, env)
    running = health_ok(base)
    model = ""
    if running:
        st, text = http_request("GET", base + "/v1/models", timeout=3)
        if st == 200:
            try:
                j = json.loads(text)
                arr = j.get("models") or j.get("data") or []
                if arr:
                    model = str(arr[0].get("name") or arr[0].get("id") or "")
            except json.JSONDecodeError:
                pass
    pid = _pgrep_all("llama-server") or None
    listener = _listen_proc(base) if (running and not pid) else ""
    return {"running": running, "model": model, "pid": pid, "url": base,
            "listener": listener}


def whisper_port(env: Optional[dict[str, str]] = None) -> int:
    env = os.environ if env is None else env
    try:
        return int(env.get("LINGXI_WHISPER_PORT", "9081"))
    except ValueError:
        return 9081


def asr_base_url(paths: Paths, env: Optional[dict[str, str]] = None) -> str:
    """本地识别现役基址（GUI 地址行与探测同源一值，对位 llama_base_url）：
    input.conf「语音本地端点」> env LINGXI_VOICE_ASR_SERVER_URL（旧装机口径）
    > http://127.0.0.1:9081。conf 优先 = 设置字段是用户显式意图（server
    voice.rs 同款优先级）。"""
    env = os.environ if env is None else env
    url = (read_input_conf(paths).get("voice_local_asr_url") or "").strip()
    if url:
        return url.rstrip("/")
    url = env.get("LINGXI_VOICE_ASR_SERVER_URL", "").strip()
    if url:
        return url.rstrip("/")
    return f"http://127.0.0.1:{whisper_port(env)}"


def whisper_status(paths: Paths, env: Optional[dict[str, str]] = None) -> dict:
    """本地识别服务只读状态（12-24 语音页本地模型组对齐逐键重排页；启停归
    start-whisper-server.sh，设置界面不碰）。base=现役基址（asr_base_url
    三级）；pid=本机全部 whisper-server（"a/b" 连写）；listener=端口监听者
    （仅 pid 未命中才查，llama_status 同款）；proc_model=现役模型文件名
    （/proc cmdline -m——whisper-server 无 /v1/models，多实例按 --port
    对号）；model=配置模型绝对路径（resolve_whisper_model 三级）。"""
    base = asr_base_url(paths, env)
    try:
        port = urlparse(base).port
    except ValueError:
        port = None
    if not port:
        port = whisper_port(env)
    model = resolve_whisper_model(paths, env)
    running = health_ok(base, timeout=1.5)
    pids = _pgrep_all("whisper-server")
    listener = _listen_proc(base, default_port=whisper_port(env)) if (running and not pids) else ""
    proc_model = Path(_whisper_proc_model(pids, port)).name if pids else ""
    return {
        "base": base,
        "port": port,
        "installed": paths.whisper_server_bin.exists(),
        "running": running,
        "pid": pids or None,
        "listener": listener,
        "model": model,
        "proc_model": proc_model,
        "model_items": whisper_model_items(paths, model),
    }


def pid_status_text(st: dict, proc: str) -> str:
    """「PID（自动识别）」行文案（逐键重排/语音两页共用，win 同款四态）：
    本机进程 → PID a/b（本机 <proc>）；无本机进程而端口有监听者 → 疑似
    隧道/远端；查不到监听进程名 → 监听进程未知；离线 → 未运行。"""
    if not st.get("running"):
        return "未运行"
    pid = st.get("pid")
    ll = (st.get("listener") or "").strip()
    if pid:
        return f"PID {pid}（本机 {proc}）"
    if ll:
        return f"无本机进程 · {ll} · 疑似隧道/远端"
    return "监听进程未知"


def whisper_model_text(st: dict) -> tuple[str, bool]:
    """语音页「模型（自动识别）」行文案：现役（进程 -m 文件名）优先 → 配置
    模型文件名（voice.json 三级）→ 在线「模型未知」/ 离线「待自动识别」。
    返回 (文案, 是否灰字)：现役与配置同名（或仅有其一）=正常前景（现役即
    事实/配置即意图）；仅现役且与配置不同名=灰字（配置值未经服务证实）。"""
    if not st.get("running"):
        return "未运行 · 待自动识别", True
    pm = (st.get("proc_model") or "").strip()
    cm = Path(st.get("model") or "").name.strip() if (st.get("model") or "").strip() else ""
    if pm:
        return pm, bool(cm) and pm != cm
    if cm:
        return cm, False
    return "模型未知", True


def spawn_detached(argv: list[str], env: Optional[dict[str, str]] = None) -> None:
    subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                     stderr=subprocess.DEVNULL, start_new_session=True, env=env)


def start_whisper(paths: Paths) -> None:
    spawn_detached([str(paths.whisper_launcher)])


def stop_whisper(paths: Paths) -> None:
    launcher = paths.whisper_launcher
    if not launcher.exists():
        return
    try:
        subprocess.run([str(launcher), "--stop"], capture_output=True, timeout=15, check=False)
    except (OSError, subprocess.TimeoutExpired):
        pass


def test_llm_endpoint(row: dict, timeout: float = 20.0) -> tuple[bool, str]:
    """「测试整理口」探针（win Test-Endpoint 同款）：地址即完整请求路径。"""
    url = (row.get("url") or "").strip()
    if not url:
        return False, "地址为空"
    body: dict = {"messages": [{"role": "user", "content": "1+1=?只回答数字"}], "max_tokens": 16}
    model = (row.get("model") or row.get("llm_model") or "").strip()
    if model:
        body["model"] = model
    extra = (row.get("extra") or "").strip()
    if extra:
        try:
            ex = json.loads(extra)
        except json.JSONDecodeError:
            return False, f"extra 不是合法 JSON：{extra}"
        if not isinstance(ex, dict):
            return False, f"extra 须为 JSON 对象：{extra}"
        body.update(ex)
    st, text = http_request("POST", url, body=body, key=(row.get("key") or "").strip(),
                            timeout=timeout)
    if st == 0:
        return False, "连接失败（地址不可达或超时）"
    if st != 200:
        return False, f"HTTP {st}：{text[:200] or '(无响应体)'}"
    try:
        j = json.loads(text)
        content = j["choices"][0]["message"]["content"]
        if content is None:
            content = text[:120]
        return True, str(content).replace("\r", "").replace("\n", " ⏎ ")
    except (json.JSONDecodeError, KeyError, IndexError, TypeError):
        return False, "响应不是 OpenAI chat 形态：" + text[:200]


# ---------- 无头自检（--dry-run：只读、key 打码、不写任何文件）----------


def mask_key(k: str) -> str:
    k = (k or "").strip()
    if not k:
        return "(空)"
    if len(k) <= 8:
        return "***"
    return k[:4] + "…" + k[-2:]


def dry_run_report(paths: Paths, env: Optional[dict[str, str]] = None) -> str:
    env = os.environ if env is None else env
    out: list[str] = []
    store = load_all(paths, migrate_write=False)
    out.append("== 路径 ==")
    for label, p in (("input.conf", paths.input_conf), ("cloud-models.conf", paths.cloud_models),
                     ("cloud-llm.conf", paths.cloud_llm), ("cloud-asr.conf", paths.cloud_asr),
                     ("local-llm.conf", paths.local_llm), ("voice.json", paths.voice_json),
                     ("fcitx5 addon", paths.addon_conf)):
        out.append(f"  {label:18s} = {p}{'（缺失）' if not Path(p).exists() else ''}")
    out.append("")
    out.append("== 云端清单（cloud-models.conf）==")
    if store.migrated:
        out.append("  清单缺失/旧格式 → 将从两条服务链迁移重建（本预演不写盘；"
                   "实际首启只写清单、不动两链）")
    for i, r in enumerate(store.registry, 1):
        cols = [f"[{r['sec'] or r['name']}]"]
        cols.append(f"名称={r['name'] or '(空)'}")
        cols.append(f"地址={r['url'] or '(空)'}")
        if r["llm_model"]:
            cols.append(f"整理={r['llm_model']}({r['llm_timeout'] or '默认超时'})")
        if r["asr_model"]:
            cols.append(f"识别={r['asr_model']}({r['asr_timeout'] or '默认超时'})")
        cols.append(f"key={mask_key(r['key'])}")
        if r["extra"]:
            cols.append(f"extra={r['extra']}")
        out.append(f"  {i:2d}. " + "  ".join(cols))
    out.append("")
    out.append("== 勾选（保存时按此序生成服务链）==")
    fmt = lambda sels: (" → ".join((p["name"] or "").strip() for p in sels) if sels else "（空）")
    out.append("  整理链: " + fmt(store.sel_llm))
    out.append("  识别链: " + fmt(store.sel_asr))
    out.append("")
    llm = read_local_llm(paths)
    out.append("== 逐键重排（local-llm.conf 首节）==")
    out.append(f"  地址={llm['url'] or '(空)'}  模型={llm['model'] or '(空=不带 model)'}"
               f"  超时={llm['timeout'] or '(服务端默认)'}")
    out.append("")
    ic = read_input_conf(paths)
    fz_all, fz_set = fuzzy_parse(ic["fuzzy"])
    fz = "全开" if fz_all else ("、".join(sorted(fz_set)) if fz_set else "关")
    out.append("== input.conf 当前值 ==")
    out.append(f"  方案={ic['scheme']}  模糊音={fz}")
    out.append(f"  语音整理深度={ic['voice_organize_depth']}(阈值{ic['voice_deep_min_chars']})"
               f"  静音停={ic['voice_silence_stop_ms']}ms  多行提交={'开' if ic['voice_multiline'] else '关'}")
    out.append(f"  语音编辑窗={'开(确认制)' if ic['voice_editor'] else '关(直投,缺省)'}"
               f"  本地识别={'开' if ic['voice_local_asr'] else '关'}  双击毫秒={ic['voice_double_tap_ms']}")
    out.append(f"  本地识别端点={ic['voice_local_asr_url'] or '(conf 未设→env/缺省)'}"
               f"  本地超时毫秒={ic['voice_local_asr_timeout_ms'] or '(0=服务端默认)'}"
               f"  现役基址={asr_base_url(paths, env)}")
    out.append("")
    ac = read_addon_conf(paths)
    out.append("== fcitx5 addon（lingxi.conf）==")
    out.append(f"  双击左Ctrl={'开' if ac['VoiceCtrlDouble'] else '关'}"
               f"  自定义键={ac['VoiceHotkey'] or '(空=不启用)'}  F9改写={'开' if ac['VoiceEditF9'] else '关'}")
    out.append("")
    vj = read_voice_json(paths)
    out.append("== voice.json ==")
    out.append(f"  model={vj.get('model') or '(未设=默认 large-v3-turbo)'}"
               f"  local_asr={'开' if vj.get('local_asr') else '关(缺省)'}")
    out.append("")
    out.append("== 状态 ==")
    try:
        ls = llama_status(paths, env)
        out.append("  :8080 llama " + ("运行中 · " + (Path(ls['model']).name if ls['model'] else "模型名未知")
                   if ls["running"] else "未运行（重排静默跳过，云端链不受影响）"))
    except Exception as e:  # noqa: BLE001 —— 状态探针失败不影响预演
        out.append(f"  :8080 llama 探测失败：{e}")
    try:
        ws = whisper_status(paths, env)
        tip = "运行中" if ws["running"] else ("未安装" if not ws["installed"] else "未运行（转写走云端链）")
        detail = ""
        if ws["running"]:
            bits = []
            if ws.get("proc_model"):
                bits.append(f"现役={ws['proc_model']}")
            if ws.get("pid"):
                bits.append(f"PID={ws['pid']}")
            elif ws.get("listener"):
                bits.append(f"监听={ws['listener']}")
            detail = f" · {' '.join(bits)}" if bits else ""
        out.append(f"  :{ws['port']} whisper {tip}{detail}（基址 {ws['base']}）")
    except Exception as e:  # noqa: BLE001
        out.append(f"  whisper 探测失败：{e}")
    return "\n".join(out)
