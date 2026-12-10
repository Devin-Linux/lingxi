# 两键探针：n+o 组合触发 ime_lingxi 查询 lingxi-server（验证 spawn 链：
# _server_alive ping 守卫 + 5s 节流 + prewarm；R3 的 gen 代际校验半边已随 A14 撤）。
import ctypes
import json
import msvcrt
import os
import sys
import time

PIPE_NAME = "\\\\.\\pipe\\%s\\PIME\\Lingxi" % os.environ["USERNAME"]
GUID = "{7498b91f-7703-4a63-a185-b865632c01e9}"
k32 = ctypes.windll.kernel32
k32.CreateFileW.restype = ctypes.c_void_p

def send(fd, obj):
    fd.write((json.dumps(obj, ensure_ascii=False) + "\n").encode("utf-8"))
    fd.flush()

def recv(fd, tag):
    data = fd.read(65536)
    print("%s: %s" % (tag, data.decode("utf-8").strip()[:300]))

def key(seq, ch, vk):
    ks = [0] * 256
    ks[vk] = 0x80
    return {"method": "filterKeyDown", "seqNum": seq, "charCode": ord(ch),
            "keyCode": vk, "repeatCount": 1, "scanCode": 0, "isExtended": False,
            "keyStates": ks}

def main():
    if not k32.WaitNamedPipeW(PIPE_NAME, 2000):
        print("pipe not found")
        return 1
    h = k32.CreateFileW(PIPE_NAME, 0xC0000000, 0, None, 3, 0, None)
    fd = os.fdopen(msvcrt.open_osfhandle(h, 0), "r+b", buffering=0)
    send(fd, {"method": "init", "seqNum": 1, "id": GUID, "isWindows8Above": True,
              "isMetroApp": False, "isUiLess": False, "isConsole": False})
    recv(fd, "init")
    send(fd, key(2, "n", 0x4E))
    recv(fd, "n")
    send(fd, key(3, "o", 0x4F))
    recv(fd, "no")
    time.sleep(5)   # 给 server spawn + 首查询留时间（pending 轮询在本连接会话里）
    fd.close()   # 断连=会话终结（close 信封随 stdio 传输消亡，不再发）
    return 0

if __name__ == "__main__":
    sys.exit(main())
