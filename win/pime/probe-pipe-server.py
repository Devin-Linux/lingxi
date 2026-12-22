# pipe_server.py 探针：模拟 DLL 连 Lingxi 管道发 init + filterKeyDown，打印应答。
# 用法：python probe-pipe-server.py   （嵌入式 python 运行即可）
import ctypes
import json
import msvcrt
import os
import sys
from ctypes import wintypes

PIPE_NAME = "\\\\.\\pipe\\%s\\PIME\\Lingxi" % os.environ["USERNAME"]
GUID = "{7498b91f-7703-4a63-a185-b865632c01e9}"  # ime.json lingxi
k32 = ctypes.windll.kernel32
k32.CreateFileW.restype = wintypes.HANDLE

def req(method, seq, **kw):
    m = {"method": method, "seqNum": seq}
    m.update(kw)
    return m

def send(fd, obj):
    fd.write((json.dumps(obj, ensure_ascii=False) + "\n").encode("utf-8"))
    fd.flush()

def recv(fd, tag):
    # message-mode 管道：一次 ReadFile = 一条完整消息，readline 语义不适用
    data = fd.read(65536)
    print("%s: %s" % (tag, data.decode("utf-8").strip()[:400]))

def main():
    if not k32.WaitNamedPipeW(PIPE_NAME, 2000):
        print("pipe not found: %s" % PIPE_NAME)
        return 1
    GENERIC_RW = 0xC0000000
    h = k32.CreateFileW(PIPE_NAME, GENERIC_RW, 0, None, 3, 0, None)
    if h in (None, -1, 0xFFFFFFFFFFFFFFFF):
        print("open fail err=%d" % k32.GetLastError())
        return 1
    readmode = wintypes.DWORD(2)  # PIPE_READMODE_MESSAGE
    k32.SetNamedPipeHandleState(h, ctypes.byref(readmode), None, None)
    fd = os.fdopen(msvcrt.open_osfhandle(h, 0), "r+b", buffering=0)
    send(fd, req("init", 1, id=GUID, isWindows8Above=True,
                 isMetroApp=False, isUiLess=False, isConsole=False))
    recv(fd, "init")
    # 'n' 键按下（keyCode 0x4E='N'，charCode 'n'）→ 期望开组合串
    key_states = [0] * 256
    key_states[0x4E] = 0x80
    send(fd, req("filterKeyDown", 2, charCode=ord("n"), keyCode=0x4E,
                 repeatCount=1, scanCode=49, isExtended=False,
                 keyStates=key_states, caretRect={"x": 100, "y": 100, "w": 10, "h": 20}))
    recv(fd, "filterKeyDown(n)")
    send(fd, req("close", 3))
    fd.close()
    return 0

if __name__ == "__main__":
    sys.exit(main())
