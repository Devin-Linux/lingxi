# 完整协议探针：init + onActivate + filterKeyDown + onKeyDown（真实 TSF 顺序）。
# 打印每个回包的 keys，检查 addButton/openKeyboard/compositionString/candidateList。
import ctypes
import json
import msvcrt
import os
import sys

PIPE_NAME = "\\\\.\\pipe\\%s\\PIME\\Lingxi" % os.environ["USERNAME"]
GUID = "{7498b91f-7703-4a63-a185-b865632c01e9}"
k32 = ctypes.windll.kernel32
k32.CreateFileW.restype = ctypes.c_void_p

def send(fd, obj):
    fd.write((json.dumps(obj, ensure_ascii=False) + "\n").encode("utf-8"))
    fd.flush()

def recv(fd, tag):
    d = fd.read(65536).decode("utf-8")
    try:
        r = json.loads(d)
        print("%s keys=%s" % (tag, sorted(r.keys())))
        for k in ("addButton", "openKeyboard", "compositionString",
                  "candidateList", "showCandidates", "commitString"):
            if k in r:
                v = r[k]
                print("   %s = %s" % (k, json.dumps(v, ensure_ascii=False)[:160]))
    except ValueError:
        print("%s RAW %s" % (tag, d[:200]))

def key(seq, method, ch, vk):
    ks = [0] * 256
    ks[vk] = 0x80
    return {"method": method, "seqNum": seq, "charCode": ord(ch),
            "keyCode": vk, "repeatCount": 1, "scanCode": 0,
            "isExtended": False, "keyStates": ks}

def main():
    if not k32.WaitNamedPipeW(PIPE_NAME, 2000):
        print("pipe not found")
        return 1
    h = k32.CreateFileW(PIPE_NAME, 0xC0000000, 0, None, 3, 0, None)
    fd = os.fdopen(msvcrt.open_osfhandle(h, 0), "r+b", buffering=0)
    send(fd, {"method": "init", "seqNum": 1, "id": GUID,
              "isWindows8Above": True, "isMetroApp": False,
              "isUiLess": False, "isConsole": False})
    recv(fd, "init")
    send(fd, {"method": "onActivate", "seqNum": 2, "isKeyboardOpen": False})
    recv(fd, "onActivate")
    send(fd, key(3, "filterKeyDown", "n", 0x4E))
    recv(fd, "filterKeyDown(n)")
    send(fd, key(4, "onKeyDown", "n", 0x4E))
    recv(fd, "onKeyDown(n)")
    send(fd, key(5, "filterKeyDown", "o", 0x4F))
    recv(fd, "filterKeyDown(o)")
    send(fd, key(6, "onKeyDown", "o", 0x4F))
    recv(fd, "onKeyDown(o)")
    fd.close()   # 断连=会话终结（close 信封随 stdio 传输消亡，不再发）
    return 0

if __name__ == "__main__":
    sys.exit(main())
