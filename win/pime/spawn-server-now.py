# 手动拉起 lingxi-server（stdout 落 fresh 文件），恢复打字/换版用。
# 复用 ime_lingxi._server_env()，与 IME 自动拉起保持同一套 A24 语音 env（零漂移）。
import os
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                "lingxi-module"))
import ime_lingxi  # noqa: E402

exe = ime_lingxi.SERVER_EXE
out = open(os.path.join(os.path.dirname(exe), "server-live.log"), "ab")
env = ime_lingxi._server_env()
subprocess.Popen([exe], creationflags=0x08000000, env=env,
                 stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT)
out.close()
print("spawned")
