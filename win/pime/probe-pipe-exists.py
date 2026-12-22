# 管道存在性一次性诊断（heredoc 绞反斜杠，落文件跑）。
# 两根现役管道：DLL↔python（\\.\pipe\<用户名>\PIME\Lingxi，pipe_server.py
# 同构）+ python↔server（\\.\pipe\lingxi）。旧 PIMELauncher 管道已随
# launcher-less 架构退场，不再探测。
import ctypes
import os

k32 = ctypes.windll.kernel32
for name in ["\\\\.\\pipe\\%s\\PIME\\Lingxi" % os.environ.get("USERNAME", ""),
             "\\\\.\\pipe\\lingxi"]:
    ok = k32.WaitNamedPipeW(name, 200)
    print(name, "->", bool(ok), "err=", k32.GetLastError())
