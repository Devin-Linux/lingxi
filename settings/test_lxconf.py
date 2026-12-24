#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""灵犀输入法设置——逻辑层单测（移植 win edit-llm-config.ps1 的 SelfTest/AutoSaveTest
用例 + Linux 两处细化）。全程临时目录，绝不指向真实配置。

跑法: python3 settings/test_lxconf.py   （或 python3 -m unittest discover settings）
"""

from __future__ import annotations

import json
import os
import shutil
import tempfile
import unittest
from pathlib import Path

sys_dir = Path(__file__).resolve().parent
import sys  # noqa: E402

sys.path.insert(0, str(sys_dir))

import lxconf  # noqa: E402
from lxconf import (Paths, conf_row, chain_candidates, chain_rows, extra_error,
                    find_platform,
                    fuzzy_parse, fuzzy_spec, load_all, move_sel, preset_apply,
                    prune_sel, read_addon_conf, read_conf_file, read_input_conf,
                    read_local_llm, read_voice_json, save_all, save_conf_file,
                    set_input_key, set_voice_local_asr, set_voice_model,
                    write_addon_keys, write_local_llm)


def sel_names(sels) -> list[str]:
    """勾选态（平台 dict 引用列表）→ 名称投影（断言用）。"""
    return [(p["name"] or "").strip() for p in sels]


def make_paths(root: Path) -> Paths:
    cfg = root / "config"
    data = root / "data"
    (cfg / "lingxi").mkdir(parents=True, exist_ok=True)
    (data / "lingxi" / "voice").mkdir(parents=True, exist_ok=True)
    return Paths.from_env(env={
        "XDG_CONFIG_HOME": str(cfg),
        "XDG_DATA_HOME": str(data),
        # LINGXI_* 均不设 → 走 config_home/data_home 缺省
    })


class TestConfIO(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="lxconf-io-"))
        self.p = make_paths(self.tmp)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_roundtrip_two_platforms_in_order(self):
        text = ("# 注释行\n[MiMo]\n名称 = MiMo\n地址 = https://a.example/v1/chat/completions\n"
                "模型 = mimo-v2.6-flash\nkey = sk-a\n超时 = 8000\n\n"
                "[DeepSeek]\nname = DeepSeek\nurl = https://b.example/chat/completions\n"
                "model = deepseek-flash\napi_key = sk-b\n")
        f = self.tmp / "chain.conf"
        f.write_text(text, encoding="utf-8")
        rows = read_conf_file(f)
        self.assertEqual(len(rows), 2)
        self.assertEqual((rows[0]["name"], rows[0]["url"], rows[0]["model"],
                          rows[0]["key"], rows[0]["timeout"]),
                         ("MiMo", "https://a.example/v1/chat/completions",
                          "mimo-v2.6-flash", "sk-a", "8000"))
        self.assertEqual((rows[1]["name"], rows[1]["key"], rows[1]["timeout"]),
                         ("DeepSeek", "sk-b", ""))

    def test_quotes_unknown_fields_empty_url_section(self):
        f = self.tmp / "loose.conf"
        f.write_text("[A]\nurl = \"https://a.example/x\"\n未知字段 = 忽略\nkey = 'sk-a'\n\n"
                     "[B]\n名称 = 空地址节\n\n[C]\nurl = https://c.example\n", encoding="utf-8")
        rows = read_conf_file(f)
        self.assertEqual(len(rows), 3)  # 解析层不丢节（server load_file 丢空地址节在收链时）
        self.assertEqual(rows[0]["url"], "https://a.example/x")
        self.assertEqual(rows[0]["key"], "sk-a")
        self.assertEqual(rows[1]["sec"], "B")

    def test_save_writes_bak_and_fields_and_0600(self):
        f = self.tmp / "reg.conf"
        f.write_text("[old]\n名称 = 旧\n", encoding="utf-8")
        os.chmod(f, 0o644)
        rows = [conf_row(sec="MiMo", name="MiMo", url="https://a/x", llm_model="m1",
                         llm_timeout="10000", key="sk-a", extra='{"thinking":{"type":"disabled"}}'),
                conf_row(sec="B", name="B", url="https://b/x", asr_model="a1", asr_timeout="6000")]
        save_conf_file(f, rows, ["# 头"])
        back = read_conf_file(f)
        self.assertEqual(back[0]["llm_model"], "m1")
        self.assertEqual(back[0]["extra"], '{"thinking":{"type":"disabled"}}')
        self.assertEqual(back[0]["timeout"], "")       # 链字段不串角色列
        self.assertEqual(back[1]["asr_timeout"], "6000")
        self.assertEqual(back[1]["llm_model"], "")
        txt = f.read_text(encoding="utf-8")
        self.assertTrue(txt.startswith("# 头\n"))
        self.assertIn("整理超时 = 10000", txt)
        self.assertIn("识别超时 = 60000" if False else "识别超时 = 6000", txt)
        self.assertNotIn("extra", txt.split("[B]")[1].split("[")[0])  # extra 只进有值的行
        self.assertTrue((self.tmp / "reg.conf.bak").exists(), ".bak 备份")
        self.assertEqual(os.stat(f).st_mode & 0o777, 0o644, "已存在文件权限保留")
        # 新文件缺省 0600（含 API key）
        f2 = self.tmp / "new.conf"
        save_conf_file(f2, rows, ["# 头"])
        self.assertEqual(os.stat(f2).st_mode & 0o777, 0o600)

    def test_atomic_write_no_partial_reads(self):
        # 写盘经临时文件+rename：目录里不应残留 .tmp（ except crash 路径）
        f = self.tmp / "x.conf"
        save_conf_file(f, [conf_row(name="A", url="https://a")], None)
        self.assertEqual([q.name for q in self.tmp.iterdir() if q.suffix == ".tmp"], [])


class TestMigration(unittest.TestCase):
    """首启迁移：从两链重建清单（Linux 节名合并 + 本地兜底占位）。"""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="lxconf-mig-"))
        self.p = make_paths(self.tmp)
        self.llm_text = (
            "# 灵犀云端大模型兜底链（旧头注释保留在原文件）\n\n"
            "[MiMo]\n名称 = MiMo\n地址 = https://a.example/v1/chat/completions\n"
            "模型 = chat-m\nkey = ka\n超时 = 10000\nextra = {\"thinking\":{\"type\":\"disabled\"}}\n\n"
            "[DeepSeek]\n名称 = DeepSeek\n地址 = https://b.example/chat/completions\n"
            "模型 = mb\nkey = kb\n超时 = \n\n"
            "[本地兜底]\n名称 = 本地4B\n地址 = http://127.0.0.1:8080\n模型 =\nkey =\n\n超时 = 10000\n")
        self.asr_text = (
            "# 云端识别链\n\n[MiMo]\n名称 = MiMo 云端语音识别\n"
            "地址 = https://a.example/v1/chat/completions\n模型 = asr-m\nkey = ka\n超时 = 25000\n")
        self.p.cloud_llm.write_text(self.llm_text, encoding="utf-8")
        self.p.cloud_asr.write_text(self.asr_text, encoding="utf-8")

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_rebuild_merges_by_section_and_keeps_chains(self):
        store = load_all(self.p, migrate_write=True)
        # 节名合并：MiMo 一行带双角色（asr 链的「MiMo 云端语音识别」名称并自 [MiMo] 节）
        self.assertEqual(len(store.registry), 3, f"三平台一行一个: {store.registry}")
        momo = find_platform(store.registry, sec="MiMo")
        self.assertIsNotNone(momo)
        self.assertEqual(momo["name"], "MiMo")
        self.assertEqual(momo["llm_model"], "chat-m")
        self.assertEqual(momo["llm_timeout"], "10000")
        self.assertEqual(momo["asr_model"], "asr-m")
        self.assertEqual(momo["asr_timeout"], "25000")
        self.assertEqual(momo["url"], "https://a.example/v1/chat/completions")
        self.assertEqual(momo["key"], "ka")
        # 本地兜底：模型留空 → 占位 local 保留勾选（决策 #3：保持原样勾选）
        local = find_platform(store.registry, sec="本地兜底")
        self.assertEqual(local["llm_model"], lxconf.LOCAL_MODEL_PLACEHOLDER)
        self.assertEqual(local["url"], "http://127.0.0.1:8080")
        # 勾选态 = 原链节序
        self.assertEqual(sel_names(store.sel_llm), ["MiMo", "DeepSeek", "本地4B"])
        self.assertEqual(sel_names(store.sel_asr), ["MiMo"])
        self.assertTrue(store.migrated)
        # 清单已落盘
        self.assertTrue(self.p.cloud_models.exists())
        # **两链字节未动**（迁移只写清单）
        self.assertEqual(self.p.cloud_llm.read_text(encoding="utf-8"), self.llm_text)
        self.assertEqual(self.p.cloud_asr.read_text(encoding="utf-8"), self.asr_text)
        # 清单回读字段完好
        rows = read_conf_file(self.p.cloud_models)
        self.assertEqual(rows[0]["llm_model"], "chat-m")
        self.assertEqual(rows[0]["asr_model"], "asr-m")
        self.assertEqual(rows[2]["llm_model"], "local")

    def test_dry_run_migrate_does_not_write(self):
        store = load_all(self.p, migrate_write=False)
        self.assertTrue(store.migrated)
        self.assertFalse(self.p.cloud_models.exists(), "预演不写盘")
        self.assertEqual(len(store.registry), 3)

    def test_new_format_registry_adopts_handedited_chains(self):
        load_all(self.p, migrate_write=True)  # 先迁移落清单
        # 新格式清单在场：外部手改链 → 重开收编（新平台导入 + 勾选）
        self.p.cloud_llm.write_text(
            "[MiMo]\n名称 = MiMo\n地址 = https://a.example/v1/chat/completions\n模型 = chat-m\n"
            "key = ka\n超时 = 10000\n\n"
            "[外部新平台]\n名称 = 外部新平台\n地址 = https://new.example/x\n模型 = nm\nkey = kn\n",
            encoding="utf-8")
        store = load_all(self.p, migrate_write=True)
        self.assertFalse(store.migrated)
        p = find_platform(store.registry, sec="外部新平台")
        self.assertIsNotNone(p, "链上清单没有的平台按原文导入")
        self.assertEqual(p["llm_model"], "nm")
        self.assertIn("外部新平台", sel_names(store.sel_llm))
        self.assertEqual(sel_names(store.sel_asr), ["MiMo"])


class TestSaveAll(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="lxconf-save-"))
        self.p = make_paths(self.tmp)
        self.p.cloud_llm.write_text(
            "[MiMo]\n名称 = MiMo\n地址 = https://a.example/x\n模型 = m1\nkey = k1\n超时 = 10000\n"
            "extra = {\"thinking\":{\"type\":\"disabled\"}}\n\n"
            "[DeepSeek]\n名称 = DeepSeek\n地址 = https://b.example/x\n模型 = m2\nkey = k2\n",
            encoding="utf-8")
        self.p.cloud_asr.write_text(
            "[MiMo]\n名称 = MiMo\n地址 = https://a.example/x\n模型 = asr1\nkey = k1\n超时 = 6000\n",
            encoding="utf-8")
        self.store = load_all(self.p, migrate_write=True)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_save_regenerates_both_chains(self):
        self.store.registry[1]["llm_model"] = "probe-model"
        self.store.registry[1]["key"] = "probe-key-123"
        ok, warns = save_all(self.p, self.store, "autosave-probe")
        self.assertTrue(ok, warns)
        self.assertEqual(warns, [])
        llm = read_conf_file(self.p.cloud_llm)
        asr = read_conf_file(self.p.cloud_asr)
        self.assertEqual([r["name"] for r in llm], ["MiMo", "DeepSeek"])
        self.assertEqual(llm[1]["model"], "probe-model")
        self.assertEqual(llm[1]["key"], "probe-key-123")
        self.assertEqual(llm[0]["extra"], '{"thinking":{"type":"disabled"}}')
        self.assertEqual([r["name"] for r in asr], ["MiMo"])
        self.assertEqual(asr[0]["model"], "asr1")
        self.assertEqual(asr[0]["timeout"], "6000")
        self.assertEqual(asr[0]["extra"], "", "extra 不进识别链")
        self.assertIn("灵犀输入法设置", self.p.cloud_llm.read_text(encoding="utf-8"),
                      "生成链带生成器头注释")

    def test_save_preserves_row_object_identity(self):
        """回归（2026-12-24 主人实机「新增平台后输入不保存、上移全消失」）：
        save_all 曾用「registry = [normalize_row(r) …]」整表换新 dict → GUI 行
        （PlatformRow.row）引用失联。行对象必须跨保存保持身份。"""
        before = list(self.store.registry)
        ok, warns = save_all(self.p, self.store, "identity-probe")
        self.assertTrue(ok, warns)
        self.assertEqual(len(before), len(self.store.registry))
        self.assertTrue(all(a is b for a, b in zip(before, self.store.registry)),
                        "保存后 registry 行 dict 必须仍是原对象（normalize 原位）")

    def test_gui_edit_after_save_reaches_disk(self):
        """复刻主人操作序列：新增平台→保存→在行引用上输入配置→去抖保存→上移。
        修复前：输入值写进失联副本永不落盘 + reg.index 按值失配抛 ValueError。"""
        reg = self.store.registry
        reg.append(conf_row(sec="新平台", name="新平台"))
        ui_row = reg[-1]  # PlatformRow.row 持有的引用（rebuild 后不再更换）
        ok, _ = save_all(self.p, self.store, "新增平台")
        self.assertTrue(ok)
        ui_row["url"] = "https://n.example/x"
        ui_row["llm_model"] = "np-1"
        ui_row["key"] = "sk-np"
        ok, _ = save_all(self.p, self.store, "清单已更新")  # 500ms 去抖等价物
        self.assertTrue(ok)
        disk = read_conf_file(self.p.cloud_models)
        self.assertEqual(disk[-1]["url"], "https://n.example/x", "保存后的行编辑必须落盘")
        self.assertEqual(disk[-1]["llm_model"], "np-1")
        self.assertEqual(disk[-1]["key"], "sk-np")
        idx = next((i for i, r in enumerate(reg) if r is ui_row), -1)
        self.assertEqual(idx, len(reg) - 1, "行引用仍在注册表内（上移按身份可定位）")

    def test_rename_keeps_selections(self):
        """回归（2026-12-24 主人实机「改名后语音失效」）：勾选曾按名称记账，
        MiMo 改名即被静默移出两链——识别链清空（语音本地识别=0 时语音直接
        不可用）、整理链丢首选。改按对象身份记账后：改名不触发修剪、两链
        原样保留，链随新名重生成且模型列不变。"""
        self.store.registry[0]["name"] = "MiMo Coding Plan"
        ok, warns = save_all(self.p, self.store, "改名")
        self.assertTrue(ok, warns)
        self.assertEqual(warns, [], "改名不得触发勾选修剪")
        self.assertEqual(sel_names(self.store.sel_llm), ["MiMo Coding Plan", "DeepSeek"])
        self.assertEqual(sel_names(self.store.sel_asr), ["MiMo Coding Plan"])
        asr = read_conf_file(self.p.cloud_asr)
        self.assertEqual([r["name"] for r in asr], ["MiMo Coding Plan"])
        self.assertEqual(asr[0]["model"], "asr1", "识别模型列不随改名变化")
        llm = read_conf_file(self.p.cloud_llm)
        self.assertEqual([r["name"] for r in llm], ["MiMo Coding Plan", "DeepSeek"])

    def test_reorder_and_unselect_regen(self):
        move_sel(self.store.sel_llm, 1, 0)
        self.store.sel_llm[:] = [p for p in self.store.sel_llm if p["name"] != "MiMo"]
        ok, _ = save_all(self.p, self.store)
        self.assertTrue(ok)
        llm = read_conf_file(self.p.cloud_llm)
        self.assertEqual([r["name"] for r in llm], ["DeepSeek"])

    def test_prune_when_role_cleared(self):
        self.store.registry[1]["asr_model"] = ""  # DeepSeek 本无识别模型——先勾入再修剪
        self.store.sel_asr.append(self.store.registry[1])
        warns = prune_sel(self.store)
        self.assertEqual(len(warns), 1)
        self.assertNotIn("DeepSeek", sel_names(self.store.sel_asr))
        # 清空 MiMo 整理模型 → 整理勾选被移出
        self.store.registry[0]["llm_model"] = ""
        warns2 = prune_sel(self.store)
        self.assertEqual(len(warns2), 1)
        self.assertNotIn("MiMo", sel_names(self.store.sel_llm))

    def test_bad_extra_refuses_save(self):
        self.store.registry[0]["extra"] = "not-json"
        ok, warns = save_all(self.p, self.store)
        self.assertFalse(ok)
        self.assertIn("extra 不是合法 JSON", warns[0])
        # 磁盘清单未被污染
        self.assertEqual(read_conf_file(self.p.cloud_models)[0]["extra"],
                         '{"thinking":{"type":"disabled"}}')

    def test_nonobject_extra_refuses_save(self):
        self.store.registry[0]["extra"] = "[1,2]"
        ok, warns = save_all(self.p, self.store)
        self.assertFalse(ok)
        self.assertIn("JSON 对象", warns[0])

    def test_external_edit_guard_registry(self):
        # 晚于基线 2s 的外部写入 → 拒绝整次保存（os.utime 伪造时间差，不真睡 2s）
        self.p.cloud_models.write_text("# external write\n[X]\n整理模型 = x\n", encoding="utf-8")
        t = __import__("time").time() - 10.0
        os.utime(self.p.cloud_models, (t, t))
        self.store.mtimes["models"] = t - 5.0  # 基线在写入之前
        ok, warns = save_all(self.p, self.store)
        self.assertFalse(ok)
        self.assertIn("外部被修改", warns[0])
        self.assertIn("external write", self.p.cloud_models.read_text(encoding="utf-8"),
                      "外部新值未被覆盖")

    def test_external_edit_soft_guard_chains(self):
        self.p.cloud_llm.write_text("# 手改\n[Z]\n地址 = https://z\n模型 = z\n", encoding="utf-8")
        t = __import__("time").time() - 10.0
        os.utime(self.p.cloud_llm, (t, t))
        self.store.mtimes["llm"] = t - 5.0
        ok, warns = save_all(self.p, self.store)
        self.assertTrue(ok, "软守卫不阻塞清单保存")
        self.assertTrue(any("整理链" in w and "未重生成" in w for w in warns))
        self.assertIn("# 手改", self.p.cloud_llm.read_text(encoding="utf-8"))


class TestInputConf(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="lxconf-input-"))
        self.p = make_paths(self.tmp)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_defaults_match_server(self):
        cfg = read_input_conf(self.p)
        self.assertEqual(cfg["scheme"], "全拼")
        self.assertFalse(cfg["fuzzy"])
        self.assertTrue(cfg["voice_multiline"])
        self.assertEqual(cfg["voice_organize_depth"], "自动")
        self.assertEqual(cfg["voice_deep_min_chars"], 40)
        self.assertEqual(cfg["voice_silence_stop_ms"], 2000)
        self.assertFalse(cfg["voice_editor"], "12-24 缺省直投")
        self.assertTrue(cfg["voice_local_asr"])
        self.assertEqual(cfg["voice_double_tap_ms"], 500)

    def test_parse_keys_and_aliases(self):
        # 联想四键已随 2026-12-24 撤除轮退场（FEATURES §4 A32）：conf 里的
        # 残留键按未知键忽略（server 同口径），不再进配置表。
        self.p.input_conf.write_text(
            "方案 = 小鹤\n模糊音 = zh-z, n-l\n句尾联想 = 1\n联想筛选 = 开\n"
            "voice_organize_depth = deep\n语音深整阈值 = 80\n联想词库门槛 = 10000\n"
            "assoc_min_popup_len = 1\n语音静音停毫秒 = 1500\n语音编辑窗 = 1\n"
            "voice_local_asr = false\n语音双击毫秒 = 300\n", encoding="utf-8")
        c = read_input_conf(self.p)
        self.assertEqual(c["scheme"], "小鹤")
        self.assertEqual(fuzzy_parse(c["fuzzy"]), (False, {"zh-z", "n-l"}))
        self.assertNotIn("assoc_tail", c)
        self.assertNotIn("assoc_llm_filter", c)
        self.assertEqual(c["voice_organize_depth"], "深")
        self.assertEqual(c["voice_deep_min_chars"], 80)
        self.assertEqual(c["voice_silence_stop_ms"], 1500)
        self.assertTrue(c["voice_editor"])
        self.assertFalse(c["voice_local_asr"])
        self.assertEqual(c["voice_double_tap_ms"], 300)

    def test_bad_values_fall_to_defaults(self):
        self.p.input_conf.write_text("方案 = 五笔\n语音静音停毫秒 = 两秒\n语音深整阈值 = 零\n"
                                     "语音编辑窗 = 也许\n", encoding="utf-8")
        c = read_input_conf(self.p)
        self.assertEqual(c["scheme"], "五笔")  # 未知方案原样显示（server 告警回落全拼是运行态）
        self.assertEqual(c["voice_silence_stop_ms"], 2000)
        self.assertEqual(c["voice_deep_min_chars"], 40)
        self.assertFalse(c["voice_editor"], "坏值按缺省（server 同款回落 false）")

    def test_set_key_replace_in_place_lf_crlf_bom(self):
        for bom in (False, True):
            for nl in ("\n", "\r\n"):
                body = nl.join(["# 头注释", "方案 = 全拼", "语音编辑窗 = 0", ""])
                data = (b"\xef\xbb\xbf" if bom else b"") + body.encode("utf-8")
                self.p.input_conf.write_bytes(data)
                set_input_key(self.p, "语音编辑窗", "1")
                raw = self.p.input_conf.read_bytes()
                self.assertEqual(raw.startswith(b"\xef\xbb\xbf"), bom, "BOM 保留")
                text = raw.decode("utf-8-sig")
                self.assertIn("# 头注释", text)
                self.assertIn("方案 = 全拼", text)
                self.assertNotIn("语音编辑窗 = 0", text, "原值已替换")
                self.assertIn("语音编辑窗 = 1", text)
                set_input_key(self.p, "语音编辑窗", "0")
                text = self.p.input_conf.read_bytes().decode("utf-8-sig")
                self.assertNotIn("语音编辑窗 = 1", text)
                self.assertIn("语音编辑窗 = 0", text)
                self.assertEqual(text.count("语音编辑窗 ="), 1)

    def test_set_key_alias_collapses_to_canonical(self):
        self.p.input_conf.write_text("voice_editor = on\n", encoding="utf-8")
        self.assertTrue(read_input_conf(self.p)["voice_editor"])
        set_input_key(self.p, "语音编辑窗", "0")
        text = self.p.input_conf.read_text(encoding="utf-8")
        self.assertNotIn("voice_editor", text, "别名键收敛为规范键")
        self.assertFalse(read_input_conf(self.p)["voice_editor"])

    def test_set_key_duplicate_lines_collapse(self):
        self.p.input_conf.write_text("语音编辑窗 = 0\n语音编辑窗 = 1\n", encoding="utf-8")
        set_input_key(self.p, "语音编辑窗", "0")
        text = self.p.input_conf.read_text(encoding="utf-8")
        self.assertEqual(text.count("语音编辑窗 ="), 1)
        self.assertFalse(read_input_conf(self.p)["voice_editor"])

    def test_set_key_append_and_create(self):
        self.p.input_conf.write_text("# 只有注释\r\n", encoding="utf-8")
        set_input_key(self.p, "语音编辑窗", "1")
        text = self.p.input_conf.read_text(encoding="utf-8")
        self.assertIn("# 只有注释", text)
        self.assertIn("语音编辑窗 = 1", text)
        self.assertTrue(read_input_conf(self.p)["voice_editor"])
        # 缺失文件新建（带头注释 + 键）
        os.remove(self.p.input_conf)
        set_input_key(self.p, "语音静音停毫秒", "0")
        text = self.p.input_conf.read_text(encoding="utf-8")
        self.assertIn("灵犀输入配置", text)
        self.assertIn("语音静音停毫秒 = 0", text)
        self.assertEqual(read_input_conf(self.p)["voice_silence_stop_ms"], 0)

    def test_empty_value_editor_means_on(self):
        # server parse：值空白 = 开确认制（「语音编辑窗 =」空行同 1）
        self.p.input_conf.write_text("语音编辑窗 =\n", encoding="utf-8")
        self.assertTrue(read_input_conf(self.p)["voice_editor"])


class TestAddonConf(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="lxconf-addon-"))
        self.p = make_paths(self.tmp)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_defaults_when_missing(self):
        ac = read_addon_conf(self.p)
        self.assertEqual(ac, {"VoiceCtrlDouble": True, "VoiceHotkey": "", "VoiceEditF9": True})

    def test_parse_and_write_preserves_other_lines(self):
        self.p.addon_conf.parent.mkdir(parents=True, exist_ok=True)
        self.p.addon_conf.write_text(
            "# lingxi 配置\nVoiceCtrlDouble=True\nVoiceEditF9=True\nVoiceHotkey=Alt+Space\n",
            encoding="utf-8")
        ac = read_addon_conf(self.p)
        self.assertTrue(ac["VoiceCtrlDouble"])
        self.assertEqual(ac["VoiceHotkey"], "Alt+Space")
        write_addon_keys(self.p, {"VoiceHotkey": "", "VoiceCtrlDouble": "False"})
        text = self.p.addon_conf.read_text(encoding="utf-8")
        self.assertIn("# lingxi 配置", text, "其余行保留")
        self.assertIn("VoiceCtrlDouble=False", text)
        self.assertIn("VoiceHotkey=", text)
        self.assertNotIn("Alt+Space", text)
        ac = read_addon_conf(self.p)
        self.assertFalse(ac["VoiceCtrlDouble"])
        self.assertEqual(ac["VoiceHotkey"], "")

    def test_write_appends_missing_keys(self):
        self.p.addon_conf.parent.mkdir(parents=True, exist_ok=True)
        self.p.addon_conf.write_text("# 仅有注释\n", encoding="utf-8")
        write_addon_keys(self.p, {"VoiceHotkey": "Ctrl+Alt+V"})
        text = self.p.addon_conf.read_text(encoding="utf-8")
        self.assertIn("# 仅有注释", text)
        self.assertIn("VoiceHotkey=Ctrl+Alt+V", text)
        ac = read_addon_conf(self.p)
        self.assertEqual(ac["VoiceHotkey"], "Ctrl+Alt+V")
        self.assertTrue(ac["VoiceCtrlDouble"], "缺键回落缺省开")


class TestVoiceJson(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="lxconf-voice-"))
        self.p = make_paths(self.tmp)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_model_roundtrip_and_flag_isolation(self):
        self.assertEqual(read_voice_json(self.p), {}, "缺文件=空")
        set_voice_model(self.p, "/tmp/probe-whisper.bin")
        self.assertEqual(read_voice_json(self.p)["model"], "/tmp/probe-whisper.bin")
        set_voice_local_asr(self.p, True)
        v = read_voice_json(self.p)
        self.assertEqual(v["model"], "/tmp/probe-whisper.bin", "开关不影响 model")
        self.assertTrue(v["local_asr"])
        set_voice_model(self.p, "/tmp/another.bin")
        v = read_voice_json(self.p)
        self.assertEqual(v["model"], "/tmp/another.bin")
        self.assertTrue(v["local_asr"], "切模型保留开关现值")
        set_voice_local_asr(self.p, False)
        self.assertFalse(read_voice_json(self.p)["local_asr"])

    def test_unknown_keys_preserved(self):
        self.p.voice_json.parent.mkdir(parents=True, exist_ok=True)
        self.p.voice_json.write_text('{"model": "/a.bin", "custom": 7}\n', encoding="utf-8")
        set_voice_local_asr(self.p, True)
        v = read_voice_json(self.p)
        self.assertEqual(v["custom"], 7, "未知键保留")
        self.assertEqual(v["model"], "/a.bin")

    def test_bad_json_falls_back_to_defaults(self):
        self.p.voice_json.parent.mkdir(parents=True, exist_ok=True)
        self.p.voice_json.write_text("{坏json", encoding="utf-8")
        self.assertEqual(read_voice_json(self.p), {})
        set_voice_model(self.p, "/b.bin")  # 坏文件被整体重写救回
        self.assertEqual(read_voice_json(self.p)["model"], "/b.bin")

    def test_model_items_and_item_path(self):
        models = self.p.whisper_models_dir
        models.mkdir(parents=True)
        (models / "ggml-b.bin").write_bytes(b"x")
        (models / "ggml-a.bin").write_bytes(b"x")
        items = lxconf.whisper_model_items(self.p, "")
        self.assertEqual(items, ["ggml-a.bin", "ggml-b.bin"], "按名排序")
        items = lxconf.whisper_model_items(self.p, "/elsewhere/big.bin")
        self.assertEqual(items[-1], "/elsewhere/big.bin", "清单外当前模型追加")
        self.assertEqual(lxconf.whisper_item_path(self.p, "ggml-a.bin"),
                         str(models / "ggml-a.bin"))
        self.assertEqual(lxconf.whisper_item_path(self.p, "/elsewhere/big.bin"),
                         "/elsewhere/big.bin")
        # resolve：env（文件须在盘，win 同款）> voice.json > 默认
        set_voice_model(self.p, str(models / "ggml-a.bin"))
        self.assertEqual(lxconf.resolve_whisper_model(self.p, env={}), str(models / "ggml-a.bin"))
        self.assertEqual(lxconf.resolve_whisper_model(self.p, env={"LINGXI_VOICE_ASR_MODEL": str(models / "ggml-b.bin")}),
                         str(models / "ggml-b.bin"), "env 文件在场优先")
        self.assertEqual(lxconf.resolve_whisper_model(self.p, env={"LINGXI_VOICE_ASR_MODEL": "/not/exist.bin"}),
                         str(models / "ggml-a.bin"), "env 文件缺失不优先（win 同款 Test-Path 门）")


class TestLocalLlm(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="lxconf-local-"))
        self.p = make_paths(self.tmp)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_read_write_first_section_preserves_header(self):
        self.assertEqual(read_local_llm(self.p)["url"], "http://127.0.0.1:8080", "缺文件缺省端点")
        self.p.local_llm.write_text(
            "# 本地重排端点（头注释保留）\n\n[本地重排]\n名称 = 8080现役大模型\n"
            "地址 = http://127.0.0.1:8080\n模型 =\nkey =\n超时 = 1000\n\n"
            "[备用]\n名称 = 备用节\n地址 = http://127.0.0.1:8099\n",
            encoding="utf-8")
        write_local_llm(self.p, "http://127.0.0.1:8080", "qwen-local", "1200")
        text = self.p.local_llm.read_text(encoding="utf-8")
        self.assertIn("# 本地重排端点（头注释保留）", text, "原头注释保留")
        self.assertIn("模型 = qwen-local", text)
        self.assertIn("超时 = 1200", text)
        self.assertIn("[备用节]", text, "其余节保留（节头=名称，win 生成口径）")
        self.assertIn("http://127.0.0.1:8099", text)
        rows = read_conf_file(self.p.local_llm)
        self.assertEqual(rows[0]["model"], "qwen-local")
        self.assertEqual(rows[1]["url"], "http://127.0.0.1:8099")
        write_local_llm(self.p, "http://127.0.0.1:8080", "", "1000")
        self.assertEqual(read_local_llm(self.p)["model"], "", "模型可清空=不带 model 字段")
        self.assertEqual(lxconf.llama_base_url(self.p), "http://127.0.0.1:8080")

    def test_write_default_header_when_missing(self):
        # 缺文件/无头注释 → 保存落缺省头（含「模型留空 = 请求体不带 model」语义
        # 行——该语义由 conf 头注释交代，设置页组顶说明已撤，win Get-LocalLlmHeader 同款）
        write_local_llm(self.p, "http://127.0.0.1:8080", "", "1000")
        text = self.p.local_llm.read_text(encoding="utf-8")
        self.assertIn("模型留空 = 请求体不带 model", text, "缺省头交代模型留空语义")
        self.assertEqual(read_local_llm(self.p)["model"], "")
        # 无头注释的现存文件 → 下次保存补缺省头；模型字段语义不破（留空仍不带 model 行）
        self.p.local_llm.write_text(
            "[本地重排]\n名称 = 本地重排\n地址 = http://127.0.0.1:8080\n超时 = 1000\n",
            encoding="utf-8")
        write_local_llm(self.p, "http://127.0.0.1:8080", "", "")
        text = self.p.local_llm.read_text(encoding="utf-8")
        self.assertIn("模型留空 = 请求体不带 model", text, "无头现存文件补缺省头")
        self.assertEqual(read_local_llm(self.p)["model"], "", "模型留空=不带 model 行")
        self.assertNotIn("模型 =", text.replace("模型留空 =", ""), "节内不得冒出模型行")

    def test_ss_listen_name_parse(self):
        # ss -tlnp 解析：端口整段匹配（:80800 ≠ :8080）+ users 字段取进程名/PID
        out = ('State  Recv-Q Send-Q Local Address:Port  Peer Address:PortProcess\n'
               'LISTEN 0      512        127.0.0.1:8080       0.0.0.0:*    '
               'users:(("llama-server",pid=45260,fd=17))\n'
               'LISTEN 0      512        127.0.0.1:8081       0.0.0.0:*    '
               'users:(("llama-server",pid=40062,fd=17))\n'
               'LISTEN 0      4096       127.0.0.1:631        0.0.0.0:*\n')
        self.assertEqual(lxconf._ss_listen_name(out, 8080), "llama-server（PID 45260）")
        self.assertEqual(lxconf._ss_listen_name(out, 8081), "llama-server（PID 40062）")
        self.assertEqual(lxconf._ss_listen_name(out, 631), "", "监听行无 users 字段=进程名未知")
        self.assertEqual(lxconf._ss_listen_name(out, 9099), "", "无监听行=空")
        out6 = 'LISTEN 0 128 [::]:80800 0.0.0.0:* users:(("ssh",pid=9,fd=6))\n'
        self.assertEqual(lxconf._ss_listen_name(out6, 8080), "", "端口前缀不得误配")
        out6b = 'LISTEN 0 128 [::]:8080 0.0.0.0:* users:(("sshd",pid=9,fd=6))\n'
        self.assertEqual(lxconf._ss_listen_name(out6b, 8080), "sshd（PID 9）", "IPv6 形态命中")

    def test_llama_status_listener_wiring(self):
        # PID 命中本机 llama-server → 不查监听者；无本机进程 → ss 监听者进 dict
        # （=「无本机进程 · 监听者 · 疑似隧道/远端」展示的数据源）
        orig = (lxconf.health_ok, lxconf.http_request, lxconf._pgrep_all,
                lxconf._listen_proc)
        try:
            lxconf.health_ok = lambda *a, **k: True
            lxconf.http_request = lambda *a, **k: (200, '{"models":[{"name":"qwen3"}]}')
            lxconf._pgrep_all = lambda *a, **k: ""
            lxconf._listen_proc = lambda *a, **k: "sshd（PID 9）"
            st = lxconf.llama_status(self.p)
            self.assertEqual(st["model"], "qwen3")
            self.assertIsNone(st["pid"])
            self.assertEqual(st["listener"], "sshd（PID 9）")
            lxconf._pgrep_all = lambda *a, **k: "40062/45260"
            st = lxconf.llama_status(self.p)
            self.assertEqual(st["pid"], "40062/45260", "多实例 a/b 连写")
            self.assertEqual(st["listener"], "", "本机进程命中时不查监听者")
        finally:
            (lxconf.health_ok, lxconf.http_request, lxconf._pgrep_all,
             lxconf._listen_proc) = orig


class TestLocalAsrEndpoint(unittest.TestCase):
    """语音页「语音识别 · 本地模型」对齐逐键重排轮（12-24 主人令）：现役基址
    三级、进程 -m 现役模型（whisper-server 无 /v1/models）、PID 四态文案、
    「语音本地超时毫秒」键。"""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="lxconf-asrep-"))
        self.p = make_paths(self.tmp)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_asr_base_url_priority(self):
        # conf > env LINGXI_VOICE_ASR_SERVER_URL > 缺省 :9081；去尾斜杠
        self.assertEqual(lxconf.asr_base_url(self.p, env={}),
                         "http://127.0.0.1:9081", "缺省 :9081")
        self.assertEqual(lxconf.asr_base_url(self.p, env={"LINGXI_WHISPER_PORT": "9099"}),
                         "http://127.0.0.1:9099", "LINGXI_WHISPER_PORT 改缺省端口")
        self.assertEqual(
            lxconf.asr_base_url(self.p, env={"LINGXI_VOICE_ASR_SERVER_URL": "http://127.0.0.1:19081/"}),
            "http://127.0.0.1:19081", "env 兜底 + 去尾斜杠")
        self.p.input_conf.write_text("语音本地端点 = http://127.0.0.1:19531/\n", encoding="utf-8")
        self.assertEqual(
            lxconf.asr_base_url(self.p, env={"LINGXI_VOICE_ASR_SERVER_URL": "http://env.example"}),
            "http://127.0.0.1:19531", "conf 压过 env + 去尾斜杠")

    def test_cmdline_opt_and_whisper_proc_model(self):
        args = ["whisper-server", "-m", "/models/big.bin", "--host", "127.0.0.1",
                "--port", "9081", "-l", "zh"]
        self.assertEqual(lxconf._cmdline_opt(args, "-m", "--model"), "/models/big.bin")
        self.assertEqual(lxconf._cmdline_opt(["x", "--model=/a.bin"], "-m", "--model"), "/a.bin")
        self.assertEqual(lxconf._cmdline_opt(["x"], "-m"), "")
        # 多实例按 --port 对号（无 --port = whisper.cpp 缺省 8080）；对不上号=空
        orig = lxconf._proc_cmdline
        try:
            lxconf._proc_cmdline = lambda pid: {
                11: ["whisper-server", "-m", "/a/one.bin", "--port", "9081"],
                12: ["whisper-server", "-m", "/b/two.bin"],  # 无 --port → 8080
            }[pid]
            self.assertEqual(lxconf._whisper_proc_model("11/12", 9081), "/a/one.bin")
            self.assertEqual(lxconf._whisper_proc_model("11/12", 8080), "/b/two.bin")
            self.assertEqual(lxconf._whisper_proc_model("11/12", 9999), "",
                             "对不上号=空（宁缺毋张冠李戴）")
        finally:
            lxconf._proc_cmdline = orig

    def test_whisper_status_wiring(self):
        # 在线 + 本机进程命中：不查监听者、带现役模型；无本机进程才查监听者；
        # 离线都不查（llama_status 同款口径）
        orig = (lxconf.health_ok, lxconf._pgrep_all, lxconf._listen_proc,
                lxconf._proc_cmdline)
        try:
            lxconf.health_ok = lambda *a, **k: True
            lxconf._pgrep_all = lambda *a, **k: "33/34"
            lxconf._listen_proc = lambda *a, **k: "sshd（PID 9）"
            lxconf._proc_cmdline = lambda pid: [
                "whisper-server", "-m", "/m/ggml-large-v3-turbo-q5_0.bin",
                "--port", "9081"]
            st = lxconf.whisper_status(self.p, env={})
            self.assertTrue(st["running"])
            self.assertEqual(st["pid"], "33/34", "多实例 a/b 连写")
            self.assertEqual(st["listener"], "", "本机进程命中不查监听者")
            self.assertEqual(st["proc_model"], "ggml-large-v3-turbo-q5_0.bin")
            self.assertEqual(st["base"], "http://127.0.0.1:9081")
            lxconf._pgrep_all = lambda *a, **k: ""
            st = lxconf.whisper_status(self.p, env={})
            self.assertIsNone(st["pid"])
            self.assertEqual(st["listener"], "sshd（PID 9）", "无本机进程才查监听者")
            lxconf.health_ok = lambda *a, **k: False
            lxconf._listen_proc = lambda *a, **k: self.fail("离线不得查监听者")
            st = lxconf.whisper_status(self.p, env={})
            self.assertFalse(st["running"])
            self.assertEqual(st["listener"], "")
        finally:
            (lxconf.health_ok, lxconf._pgrep_all, lxconf._listen_proc,
             lxconf._proc_cmdline) = orig

    def test_pid_status_text_four_states(self):
        self.assertEqual(lxconf.pid_status_text({"running": False}, "whisper-server"),
                         "未运行")
        self.assertEqual(
            lxconf.pid_status_text({"running": True, "pid": "5/6", "listener": ""},
                                   "whisper-server"),
            "PID 5/6（本机 whisper-server）")
        self.assertEqual(
            lxconf.pid_status_text({"running": True, "pid": None,
                                    "listener": "sshd（PID 9）"}, "whisper-server"),
            "无本机进程 · sshd（PID 9） · 疑似隧道/远端")
        self.assertEqual(
            lxconf.pid_status_text({"running": True, "pid": None, "listener": ""},
                                   "whisper-server"),
            "监听进程未知")

    def test_whisper_model_text_priority(self):
        # 离线 → 待识别
        self.assertEqual(lxconf.whisper_model_text({"running": False}),
                         ("未运行 · 待自动识别", True))
        # 现役（进程 -m）优先；同名 = 正常前景
        st = {"running": True, "proc_model": "big.bin", "model": "/m/big.bin"}
        self.assertEqual(lxconf.whisper_model_text(st), ("big.bin", False))
        # 现役与配置不同名 = 灰字（配置值未经服务证实）
        st["model"] = "/m/other.bin"
        self.assertEqual(lxconf.whisper_model_text(st), ("big.bin", True))
        # 仅配置模型 = 正常前景；在线无模型 = 模型未知灰字
        self.assertEqual(lxconf.whisper_model_text(
            {"running": True, "proc_model": "", "model": "/m/c.bin"}), ("c.bin", False))
        self.assertEqual(lxconf.whisper_model_text(
            {"running": True, "proc_model": "", "model": ""}), ("模型未知", True))

    def test_timeout_key_parse_and_roundtrip(self):
        self.assertEqual(lxconf.read_input_conf(self.p)["voice_local_asr_timeout_ms"],
                         0, "缺省 0=服务端默认")
        self.p.input_conf.write_text("语音本地超时毫秒 = 8000\n", encoding="utf-8")
        self.assertEqual(lxconf.read_input_conf(self.p)["voice_local_asr_timeout_ms"], 8000)
        self.p.input_conf.write_text("voice_local_asr_timeout_ms = 两秒\n", encoding="utf-8")
        self.assertEqual(lxconf.read_input_conf(self.p)["voice_local_asr_timeout_ms"],
                         0, "坏值落 0（server parse 失败=默认档同款）")
        # 写入回路：无该键的文件文末追加带注释；别名行原位收敛为规范键
        self.p.input_conf.write_text("方案 = 全拼\n", encoding="utf-8")
        lxconf.set_input_key(self.p, "语音本地超时毫秒", "500")
        text = self.p.input_conf.read_text(encoding="utf-8")
        self.assertIn("方案 = 全拼", text)
        self.assertIn("语音本地超时毫秒 = 500", text)
        self.assertIn("# 语音本地超时毫秒", text)
        lxconf.set_input_key(self.p, "语音本地超时毫秒", "0")
        text = self.p.input_conf.read_text(encoding="utf-8")
        self.assertEqual(text.count("语音本地超时毫秒 ="), 1)
        self.assertNotIn("语音本地超时毫秒 = 500", text)
        # 别名键收敛：写英文别名文件 → 规范键原位替换（不追加新行）
        self.p.input_conf.write_text("voice_local_asr_timeout_ms = 300\n", encoding="utf-8")
        lxconf.set_input_key(self.p, "语音本地超时毫秒", "600")
        text = self.p.input_conf.read_text(encoding="utf-8")
        self.assertNotIn("voice_local_asr_timeout_ms", text)
        self.assertIn("语音本地超时毫秒 = 600", text)


class TestFuzzy(unittest.TestCase):
    def test_roundtrip(self):
        all_on, groups = fuzzy_parse("all")
        self.assertTrue(all_on)
        self.assertEqual(len(groups), 11)
        on, g = fuzzy_parse("zh-z,ch-c")
        self.assertFalse(on)
        self.assertEqual(g, {"zh-z", "ch-c"})
        on, g = fuzzy_parse("")
        self.assertFalse(on)
        self.assertEqual(g, set())
        on, g = fuzzy_parse("zh-z,全部")
        self.assertTrue(on)
        spec = fuzzy_spec({"zh-z", "ch-c"}, False)
        self.assertEqual(fuzzy_parse(spec), (False, {"zh-z", "ch-c"}))
        self.assertEqual(fuzzy_spec(set(lxconf.FUZZY_GROUPS), False), "all")
        self.assertEqual(fuzzy_spec(set(), True), "all")


class TestExtras(unittest.TestCase):
    def test_move_sel_clamps(self):
        s = ["a", "b", "c"]
        move_sel(s, 0, 0)
        self.assertEqual(s, ["a", "b", "c"])
        move_sel(s, 0, 99)
        self.assertEqual(s, ["b", "c", "a"])
        move_sel(s, 2, 0)
        self.assertEqual(s, ["a", "b", "c"])
        move_sel(s, -1, 1)
        self.assertEqual(s, ["a", "b", "c"])

    def test_extra_error(self):
        self.assertIsNone(extra_error([conf_row(name="A")]))
        self.assertIsNone(extra_error([conf_row(name="A", extra='{"k":1}')]))
        self.assertIn("不是合法 JSON", extra_error([conf_row(name="A", extra="xx")]) or "")
        self.assertIn("JSON 对象", extra_error([conf_row(name="A", extra="12")]) or "")


class TestLocalAsrUrlKey(unittest.TestCase):
    """「语音本地端点」（2026-12-24 端点字段化）：解析/别名/读写回路。"""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="lxconf-asrurl-"))
        self.p = make_paths(self.tmp)
        self.p.input_conf.write_text(
            "方案 = 全拼\n语音本地识别 = 1\n语音本地端点 = http://127.0.0.1:9081\n",
            encoding="utf-8")

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_parse_alias_and_default(self):
        ic = lxconf.read_input_conf(self.p)
        self.assertEqual(ic["voice_local_asr_url"], "http://127.0.0.1:9081")
        self.assertEqual(lxconf.INPUT_DEFAULTS["voice_local_asr_url"], "")
        self.p.input_conf.write_text("方案 = 全拼\n", encoding="utf-8")
        self.assertEqual(lxconf.read_input_conf(self.p)["voice_local_asr_url"], "")

    def test_set_input_key_inplace_and_append(self):
        lxconf.set_input_key(self.p, "语音本地端点", "http://127.0.0.1:19081")
        text = self.p.input_conf.read_text(encoding="utf-8")
        self.assertEqual(text.count("语音本地端点"), 1)
        self.assertIn("http://127.0.0.1:19081", text)
        self.assertIn("方案 = 全拼", text)  # 其余行原样
        self.p.input_conf.write_text("方案 = 全拼\n", encoding="utf-8")
        lxconf.set_input_key(self.p, "语音本地端点", "http://127.0.0.1:9081")
        text = self.p.input_conf.read_text(encoding="utf-8")
        self.assertIn("语音本地端点", text)
        self.assertIn("# 语音本地端点", text)  # 追加带注释


class TestAddPlatformPersist(unittest.TestCase):
    """新增平台（2026-12-24 修复：点击即落盘）——空行在清单中持久化。"""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="lxconf-addplat-"))
        self.p = make_paths(self.tmp)
        self.p.cloud_llm.write_text(
            "[MiMo]\n名称 = MiMo\n地址 = https://a.example/x\n模型 = m1\nkey = k1\n超时 = 10000\n",
            encoding="utf-8")
        self.store = load_all(self.p, migrate_write=True)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_empty_row_survives_save_and_reload(self):
        self.store.registry.append(conf_row(sec="新平台", name="新平台"))
        ok, warns = save_all(self.p, self.store, "新增平台")
        self.assertTrue(ok, warns)
        text = self.p.cloud_models.read_text(encoding="utf-8")
        self.assertIn("[新平台]", text)
        store2 = load_all(self.p, migrate_write=False)
        names = [r.get("name", "") for r in store2.registry]
        self.assertIn("新平台", names)


class TestPresets(unittest.TestCase):
    """平台模板（2026-12-24 主人拍板：三平台固定参数，贴 key 即用）。"""

    def setUp(self):
        self.store = lxconf.Store(registry=[], sel_llm=[], sel_asr=[], mtimes={})

    def test_preset_creates_and_joins(self):
        created, msg = preset_apply(self.store, "MiMo Coding Plan", "sk-x",
                                    join_llm=True, join_asr=True)
        self.assertTrue(created)
        self.assertIn("已新增", msg)
        p = find_platform(self.store.registry, name="MiMo Coding Plan")
        tpl = lxconf.PLATFORM_PRESETS["MiMo Coding Plan"]
        self.assertEqual(p["url"], tpl["url"])
        self.assertEqual(p["llm_model"], "mimo-v2.6-flash")
        self.assertEqual(p["asr_model"], "mimo-v2.5-asr")
        self.assertEqual(p["key"], "sk-x")
        self.assertEqual(p["extra"], '{"thinking":{"type":"disabled"}}')
        self.assertEqual(sel_names(self.store.sel_llm), ["MiMo Coding Plan"])
        self.assertEqual(sel_names(self.store.sel_asr), ["MiMo Coding Plan"])

    def test_preset_refresh_snaps_params_keeps_key_and_sel(self):
        # 已有同名平台：参数漂移 + 已勾入整理链
        p = conf_row(sec="DeepSeek", name="DeepSeek", url="https://proxy.example/x",
                     llm_model="自定义", key="old-key")
        self.store.registry.append(p)
        self.store.sel_llm.append(p)
        created, msg = preset_apply(self.store, "DeepSeek", "", join_llm=False,
                                    join_asr=False)
        self.assertFalse(created)
        self.assertIn("key 未改动", msg)
        tpl = lxconf.PLATFORM_PRESETS["DeepSeek"]
        self.assertEqual(p["url"], tpl["url"], "参数吸附回固定值")
        self.assertEqual(p["llm_model"], "deepseek-flash")
        self.assertEqual(p["key"], "old-key", "key 留空=保留现值")
        self.assertEqual(sel_names(self.store.sel_llm), ["DeepSeek"], "勾选保留")

    def test_preset_refresh_updates_key_and_rejoins(self):
        p = conf_row(sec="DeepSeek", name="DeepSeek", key="old", llm_model="deepseek-flash")
        self.store.registry.append(p)  # 未勾链
        created, msg = preset_apply(self.store, "DeepSeek", "new-key",
                                    join_llm=True, join_asr=False)
        self.assertFalse(created)
        self.assertIn("key 已更新", msg)
        self.assertEqual(p["key"], "new-key")
        self.assertEqual(sel_names(self.store.sel_llm), ["DeepSeek"], "补勾入整理链")
        self.assertEqual(self.store.sel_asr, [], "模板无识别角色则不入识别链")

    def test_preset_blank_behaves_like_old_add(self):
        created, msg = preset_apply(self.store, "空白平台", "", join_llm=True,
                                    join_asr=True)
        self.assertTrue(created)
        self.assertIn("待填", msg)
        self.assertEqual([r["name"] for r in self.store.registry], ["新平台"])
        self.assertEqual(self.store.sel_llm, [], "空白平台不进链")

    def test_presets_save_into_chains(self):
        for nm, j_asr in (("MiMo Coding Plan", True), ("GLM Coding Plan", False),
                          ("DeepSeek", False)):
            preset_apply(self.store, nm, f"key-{nm[:4]}", join_llm=True, join_asr=j_asr)
        tmp = Path(tempfile.mkdtemp(prefix="lxconf-preset-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        pp = make_paths(tmp)
        ok, warns = save_all(pp, self.store, "preset-save")
        self.assertTrue(ok, warns)
        self.assertEqual(warns, [])
        llm = read_conf_file(pp.cloud_llm)
        self.assertEqual([r["name"] for r in llm],
                         ["MiMo Coding Plan", "GLM Coding Plan", "DeepSeek"])
        asr = read_conf_file(pp.cloud_asr)
        self.assertEqual([r["name"] for r in asr], ["MiMo Coding Plan"])
        self.assertEqual(asr[0]["model"], "mimo-v2.5-asr")


class TestChainCandidates(unittest.TestCase):
    """链候选池（「＋ 增加模型」弹窗/勾入下拉同源）：角色过滤 + 身份排除。"""

    @staticmethod
    def _reg() -> list[dict]:
        return [
            conf_row(sec="MiMo", name="MiMo Coding Plan", url="https://m",
                     llm_model="mimo-llm", asr_model="mimo-asr"),
            conf_row(sec="GLM", name="GLM Coding Plan", url="https://g",
                     llm_model="glm-llm"),
            conf_row(sec="DS", name="DeepSeek", url="https://d", llm_model="ds-llm"),
            conf_row(sec="X", name="讯飞ASR", url="https://x", asr_model="xf-asr"),
            conf_row(sec="E", name="空角色", url="https://e"),
        ]

    def test_role_filter_and_identity_exclusion(self):
        reg = self._reg()
        mimo = reg[0]
        sel = [mimo]  # MiMo 已入识别链
        pool = chain_candidates(reg, sel, "asr")
        # 仅剩带识别模型、未入链者：GLM/DeepSeek（纯整理）与空角色都不进池
        self.assertEqual([p["name"] for p in pool], ["讯飞ASR"])
        # 排除按 dict 身份：同名新对象 ≠ 已入链引用，不误伤
        twin = dict(mimo)
        reg2 = reg + [twin]  # 同一清单再挂一个同名副本
        pool2 = chain_candidates(reg2, [mimo], "asr")
        self.assertEqual([p["name"] for p in pool2], ["讯飞ASR", "MiMo Coding Plan"])
        # 整理链池：MiMo 未入链时全部三平台都在
        pool_llm = chain_candidates(reg, [], "llm")
        self.assertEqual([p["name"] for p in pool_llm],
                         ["MiMo Coding Plan", "GLM Coding Plan", "DeepSeek"])

    def test_pool_keeps_registry_order(self):
        reg = self._reg()
        pool = chain_candidates(reg, [reg[3]], "asr")  # 讯飞ASR 已入链
        self.assertEqual([p["name"] for p in pool], ["MiMo Coding Plan"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
