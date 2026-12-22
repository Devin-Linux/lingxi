# 直连 lingxi-server 管道发真实 query，打印原始回包（二分：server 侧 vs python 侧）。
import ctypes
import json
import msvcrt
import os
import sys

PIPE = "\\\\.\\pipe\\lingxi"
k32 = ctypes.windll.kernel32
k32.CreateFileW.restype = ctypes.c_void_p


def main():
    if not k32.WaitNamedPipeW(PIPE, 2000):
        print("server pipe not found")
        return 1
    h = k32.CreateFileW(PIPE, 0xC0000000, 0, None, 3, 0, None)
    fd = os.fdopen(msvcrt.open_osfhandle(h, 0), "r+b", buffering=0)
    for line in (
        json.dumps({"op": "ping"}),
        json.dumps({"op": "query", "input": "no", "limit": 50}),
        json.dumps({"op": "query", "input": "jintiantianqihenhao", "limit": 50}),
        json.dumps({"op": "query", "input": "jintiantianqihenhao", "limit": 50}),
    ):
        fd.write((line + "\n").encode("utf-8"))
        fd.flush()
        r = fd.readline().decode("utf-8", "replace").strip()
        try:
            j = json.loads(r)
            if j.get("op") == "pong" or "candidates" not in j:
                print("->", r[:200])
                continue
            cands = j["candidates"]
            print("input=%s ok=%s rerank=%s n=%s" % (
                json.loads(line)["input"], j.get("ok"), j.get("rerank"), len(cands)))
            for c in cands[:4]:
                print("   ", c.get("text"), "|", c.get("comment"))
            print("   last:", cands[-1].get("text") if cands else None,
                  "|", cands[-1].get("comment") if cands else None)
        except ValueError:
            print("RAW:", r[:300])
    fd.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
