#!/usr/bin/env python3
"""P3-C1 验收: addon 配置化（fcitx5 官方配置机制）专项验证。

机制: addon 声明 Configurable=True + getConfig/setConfig（SocketPath/ServerCommand 两项，
默认空 = 现硬编码值）。fcitx5 创建 addon 后加载 ~/.config/fcitx5/conf/lingxi.conf
调 setConfig——配置写入后 addon 必须按新值行动。

验证策略（负路径法，零干扰）:
  1. 写入 conf: SocketPath 指向不存在的 socket + ServerCommand 指向不存在的二进制
     （后者保证 spawn 走失败分支、不弹"启动失败"桌面通知——spawnFailed_ 拦截）。
  2. D-Bus 重启 fcitx5 → typing: 组合态照常（addon 本地），但查询连不上 →
     无候选窗下发、空格上屏裸拼音 "nihao"（非 "你好"）——配置被读取并生效的铁证。
  3. 删 conf → 重启 fcitx5 → typing 恢复 nihao→你好（默认路径回归）。
  4. 主 E2E（139 项）为默认配置回归的完整证据（本脚本末尾不重复跑）。

注意: 步骤 2 期间 lingxi-server 若被 addon 拉起属竞态残留——用不存在的
ServerCommand 阻断；本脚本结束后恢复默认配置并重启 fcitx5。
"""
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__))))
from e2e_ibus_test import E2E, parse_lt_blocks, log_lines, log_has_new  # noqa: E402

CONF = os.path.expanduser("~/.config/fcitx5/conf/lingxi.conf")
BOGUS_SOCK = "/tmp/lingxi-c1-bogus.sock"
BOGUS_CMD = "/nonexistent/lingxi-server"
passed, failed = [], []


def check(name, cond, detail=""):
    (passed if cond else failed).append(name)
    print(("  ✓ " if cond else "  ✗ ") + name + (f"  [{detail}]" if detail else ""))


def restart_fcitx5():
    subprocess.run(["gdbus", "call", "--session", "--dest", "org.fcitx.Fcitx5",
                    "--object-path", "/controller",
                    "--method", "org.fcitx.Fcitx.Controller1.Restart"],
                   check=True, capture_output=True)
    time.sleep(3.5)
    # fcitx5 重启销毁全部 IBus 输入上下文——旧 IC 路径失效，必须重建
    e.connect_ic()
    e.focus_in()


e = None


def main():
    global e
    # 2026-12-24 加固：设置界面落地后 ~/.config/fcitx5/conf/lingxi.conf 是
    # 「主人会改的文件」（语音热键等）——开跑先备份，收尾恢复原文件；
    # 只有原本就无配置文件时才走删除路径（负路径法语义不变）。
    conf_backup = None
    if os.path.exists(CONF):
        with open(CONF, encoding="utf-8") as f:
            conf_backup = f.read()
    e = E2E()
    e.connect_ic()
    e.focus_in()
    # 锁屏会使面板检查假失败；负路径段不依赖面板，但末段恢复验证依赖 → 先探
    lock = subprocess.run(["gdbus", "call", "--session", "--dest",
                           "org.gnome.ScreenSaver", "--object-path",
                           "/org/gnome/ScreenSaver", "--method",
                           "org.gnome.ScreenSaver.GetActive"],
                          capture_output=True, text=True).stdout
    check("前置: 屏幕未锁定", "false" in lock, lock.strip())

    # ---- 1. 写入负路径配置 ----
    os.makedirs(os.path.dirname(CONF), exist_ok=True)
    with open(CONF, "w", encoding="utf-8") as f:
        f.write(f"SocketPath={BOGUS_SOCK}\nServerCommand={BOGUS_CMD}\n")
    restart_fcitx5()

    def cur_im():
        r = e.ctrl_controller("CurrentInputMethod")
        return r.unpack()[0] if r else "?"
    for _ in range(8):
        if cur_im() == "lingxi":
            break
        e.key("space", 4)
        e.pump(0.4)
    check("步骤2: 切到 lingxi", cur_im() == "lingxi", repr(cur_im()))

    # ---- 2. 配置生效验证: 查询走死路 → 无候选、空格裸上屏 ----
    import threading

    mon = subprocess.Popen(["dbus-monitor", "--session",
                            "type='method_call',interface='org.kde.impanel2'"],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    time.sleep(0.4)
    base = len(log_lines())  # 打点基线必须在打字前取（放后面断言恒真）
    e.ic_events.clear()
    t0 = time.monotonic()
    for ch in "nihao":
        e.key(ch)
    e.pump(3.0)  # 首键含 2s spawn 重试窗口
    dt = time.monotonic() - t0
    e.key("space")
    e.pump(1.0)
    mon.terminate()
    blocks = parse_lt_blocks(mon.stdout.read().decode(errors="replace"))
    mon.wait()
    commit = e.commits()
    check("步骤2: 配置的 socket 路径被采用（无候选下发）", not blocks,
          f"SetLookupTable 块×{len(blocks)}")
    check("步骤2: 空格上屏裸拼音 nihao（查询失败降级路径）",
          bool(commit) and commit[-1] == "nihao",
          f"上屏={commit[-1] if commit else '无'}")
    check("步骤2: 首键延迟体现 spawn 失败重试（配置的命令被采用）", dt > 1.0,
          f"typing+缓冲耗时 {dt:.1f}s（含首键 2s 重试窗口）")
    check("步骤2: 服务端无新打点（配置的命令不存在，server 未被拉起写日志）",
          not log_has_new("你好", base))

    # ---- 3. 恢复 ----
    if conf_backup is None:
        os.remove(CONF)
    else:
        with open(CONF, "w", encoding="utf-8") as f:
            f.write(conf_backup)
    restart_fcitx5()
    # fcitx5 重启后 server 可能残缺: 主动恢复一个默认配置 server
    subprocess.Popen([os.path.expanduser("~/.local/bin/lingxi-server")],
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                     start_new_session=True)
    for _ in range(40):
        try:
            import socket as _s
            p = subprocess.run(["bash", "-c",
                                "ls $XDG_RUNTIME_DIR/lingxi.sock 2>/dev/null"],
                               capture_output=True, text=True)
            if p.stdout.strip():
                break
        except OSError:
            pass
        time.sleep(0.2)
    for _ in range(8):
        if cur_im() == "lingxi":
            break
        e.key("space", 4)
        e.pump(0.4)
    e.focus_in()
    base = len(log_lines())
    e.ic_events.clear()
    for ch in "nihao":
        e.key(ch)
    e.key("space")
    e.pump(1.0)
    commit = e.commits()
    via_srv = log_has_new("你好", base)
    check("步骤3: 删配置后行为恢复（nihao→你好）",
          (bool(commit) and commit[-1] == "你好") or via_srv,
          f"上屏={commit[-1] if commit else '无'} 服务端打点={'有' if via_srv else '无'}")

    print(f"\n通过 {len(passed)} 项, 失败 {len(failed)} 项")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
