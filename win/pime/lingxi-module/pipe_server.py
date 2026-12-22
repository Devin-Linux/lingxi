# 灵犀拼音 PIME 管道服务端（PIMELauncher 替代品，2026-11-05 定案 ③+R3）。
# 取代 C++ PIMELauncher.exe：本进程（pythonw 常驻，HKCU Run 自启）直接在
#   \\.\pipe\<用户名>\PIME\Lingxi
# 上收 DLL 的 message-mode 管道请求（JSON 一问一答，seqNum 关联），
# 会话=连接：每条连接一个线程一个 TextService 实例（原 launcher 的
# clientId 信封机制随 stdio 传输一起消亡，协议 JSON 逐字节不变）。
#
# 从旧 launcher 迁来的三样职责：
#   1. 管道 SDDL 安全描述符（AppContainer 应用能连）——PipeSecurity.cpp 逐条复刻；
#   2. 崩溃自愈：SetErrorMode + RegisterApplicationRestart（WER 拉起），
#      请求级 60s 看门狗（超时 RaiseException 硬崩触发 WER 重启，替代旧 30s 重启）；
#   3. 单实例：FILE_FLAG_FIRST_PIPE_INSTANCE（第二个 bind 不上同名管道即退）。
#
# 启动链：HKCU Run -> pythonw.exe pipe_server.py -> 本文件 chdir 到 PIME python
# 目录后 import 既有 serviceManager/textService（PF 内置 python 文件零改动）。
# 本文件经 junction 部署在 <PIME>\python\input_methods\lingxi\ 下，改它免提权。
import ctypes
import json
import logging
import logging.handlers
import os
import sys
import threading
import time
import traceback
from ctypes import wintypes

THIS_DIR = os.path.dirname(os.path.abspath(__file__))      # ...\python\input_methods\lingxi
PY_DIR = os.path.dirname(os.path.dirname(THIS_DIR))        # ...\python
PIPE_NAME = "\\\\.\\pipe\\%s\\PIME\\Lingxi"                # %s = 用户名（getPipeName 同构）

# ---- ctypes 常量 ------------------------------------------------------------
PIPE_ACCESS_DUPLEX = 0x3
FILE_FLAG_FIRST_PIPE_INSTANCE = 0x00080000
PIPE_TYPE_MESSAGE = 0x4
PIPE_READMODE_MESSAGE = 0x2
PIPE_WAIT = 0x0
PIPE_REJECT_REMOTE_CLIENTS = 0x8
PIPE_UNLIMITED_INSTANCES = 255
ERROR_PIPE_CONNECTED = 535
ERROR_MORE_DATA = 234
ERROR_FILE_NOT_FOUND = 2
ERROR_ACCESS_DENIED = 5
ERROR_PIPE_BUSY = 231
TOKEN_QUERY = 0x8
TokenGroups = 2
SE_GROUP_LOGON_ID = 0xC0000000
SE_KERNEL_OBJECT = 6
OWNER_SECURITY_INFORMATION = 1
GROUP_SECURITY_INFORMATION = 2
SDDL_REVISION_1 = 1

def _bad_handle(h):
    # 32 位下 restype=HANDLE 对 INVALID_HANDLE_VALUE 返回 0xFFFFFFFF，
    # 64 位下是 0xFFFFFFFFFFFFFFFF，None=空——三种都要认
    return h is None or h in (-1, 0xFFFFFFFF, 0xFFFFFFFFFFFFFFFF)

# SEM_FAILCRITICALERRORS|SEM_NOGPFAULTERRORBOX|SEM_NOALIGNMENTFAULTEXCEPT|SEM_NOOPENFILEERRORBOX
SEM_QUIET = 0x1 | 0x4 | 0x10 | 0x8000

_REQUEST_TIMEOUT = 60.0    # 看门狗：单请求超窗即硬崩让 WER 重启（旧 launcher 30s）
# 残余面（2026-12-22 #33 轮记录，同日补洞更新）：本看门狗兜的是 python
# 引擎自身的死锁（GIL 下软超时杀不掉卡死在 C 调用里的线程）。lingxi-server
# 挂死已不在此传导——客户端 ime_lingxi 的管道读侧 5s 超时 + 重连探测有界
# + 进程级熔断（#33 补洞），单请求卡死/半挂死按失败降级，不再拖垮引擎。
# 但引擎进程真被本看门狗硬崩时，语音编辑窗的未确认草稿随进程消失——
# 全仓唯一残余「静默丢弃」面，属兜底代价（文档 FEATURES 语音行同记）。
_CONNECT_POLL = 1.0

_k32 = ctypes.windll.kernel32
_a32 = ctypes.windll.advapi32

# 句柄级 API 必须显式 restype=HANDLE（默认 int 在 x64 截断）
for _fn, _res in [("CreateNamedPipeW", wintypes.HANDLE), ("CreateFileW", wintypes.HANDLE),
                  ("OpenProcessToken", wintypes.BOOL), ("WaitNamedPipeW", wintypes.BOOL),
                  ("ConnectNamedPipe", wintypes.BOOL), ("ReadFile", wintypes.BOOL),
                  ("WriteFile", wintypes.BOOL), ("DisconnectNamedPipe", wintypes.BOOL),
                  ("CloseHandle", wintypes.BOOL), ("GetUserNameW", wintypes.BOOL),
                  ("ConvertSidToStringSidW", wintypes.BOOL),
                  ("ConvertStringSecurityDescriptorToSecurityDescriptorW", wintypes.BOOL),
                  ("GetSecurityInfo", wintypes.DWORD),
                  ("GetTokenInformation", wintypes.BOOL),
                  ("RegisterApplicationRestart", ctypes.HRESULT),
                  ("RaiseException", None), ("SetErrorMode", wintypes.UINT)]:
    _f = getattr(_k32, _fn) if hasattr(_k32, _fn) else getattr(_a32, _fn)
    if _res is not None:
        _f.restype = _res

class SID_AND_ATTRIBUTES(ctypes.Structure):
    _fields_ = [("Sid", ctypes.c_void_p), ("Attributes", wintypes.DWORD)]

class TOKEN_GROUPS(ctypes.Structure):
    _fields_ = [("GroupCount", wintypes.DWORD), ("Groups", SID_AND_ATTRIBUTES * 1024)]

class SECURITY_ATTRIBUTES(ctypes.Structure):
    _fields_ = [("nLength", wintypes.DWORD),
                ("lpSecurityDescriptor", ctypes.c_void_p),
                ("bInheritHandle", wintypes.BOOL)]

# 实测（2026-11-05）：不带 argtypes 直接传 Structure 实例会在 x64 内核侧 AV
# （32 位 python 亦然），句柄/结构参数一律显式声明
_k32.CreateNamedPipeW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD,
                                  wintypes.DWORD, wintypes.DWORD, wintypes.DWORD,
                                  wintypes.DWORD, ctypes.POINTER(SECURITY_ATTRIBUTES)]
_k32.ReadFile.argtypes = [wintypes.HANDLE, ctypes.c_char_p, wintypes.DWORD,
                          ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
_k32.WriteFile.argtypes = [wintypes.HANDLE, ctypes.c_char_p, wintypes.DWORD,
                           ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]

# ---- 日志 -------------------------------------------------------------------
def _make_logger():
    d = os.path.join(os.environ.get("LOCALAPPDATA", ""), "PIME", "Log")
    os.makedirs(d, exist_ok=True)
    h = logging.handlers.RotatingFileHandler(
        os.path.join(d, "lingxi-pipe-server.log"),
        maxBytes=5 * 1024 * 1024, backupCount=5, encoding="utf-8")
    h.setFormatter(logging.Formatter("[%(asctime)s] [%(levelname)s] %(message)s"))
    log = logging.getLogger("pipe_server")
    log.addHandler(h)
    log.setLevel(logging.INFO)
    return log

log = _make_logger()

# ---- SDDL 安全描述符（复刻 PIMELauncher/PipeSecurity.cpp:113-150）------------
def _sid_to_str(sid):
    s = wintypes.LPWSTR()
    if not _a32.ConvertSidToStringSidW(sid, ctypes.byref(s)):
        return None
    out = s.value
    _k32.LocalFree(s)
    return out

def _logon_sid_str():
    tok = wintypes.HANDLE()
    if not _a32.OpenProcessToken(_k32.GetCurrentProcess(), TOKEN_QUERY, ctypes.byref(tok)):
        return None
    try:
        size = wintypes.DWORD(0)
        if not _a32.GetTokenInformation(tok, TokenGroups, None, 0, ctypes.byref(size)) \
                and _k32.GetLastError() != 122:  # ERROR_INSUFFICIENT_BUFFER 预期
            return None
        buf = ctypes.create_string_buffer(size.value)
        if not _a32.GetTokenInformation(tok, TokenGroups, buf, size.value, ctypes.byref(size)):
            return None
        groups = ctypes.cast(buf, ctypes.POINTER(TOKEN_GROUPS)).contents
        for i in range(groups.GroupCount):
            g = groups.Groups[i]
            if g.Attributes & SE_GROUP_LOGON_ID == SE_GROUP_LOGON_ID:
                return _sid_to_str(ctypes.c_void_p(g.Sid))
        return None
    finally:
        _k32.CloseHandle(tok)

def _process_owner_group():
    owner, group, sd = ctypes.c_void_p(), ctypes.c_void_p(), ctypes.c_void_p()
    ret = _a32.GetSecurityInfo(_k32.GetCurrentProcess(), SE_KERNEL_OBJECT,
                               OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION,
                               ctypes.byref(owner), ctypes.byref(group),
                               None, None, ctypes.byref(sd))
    if ret != 0:
        return None, None, None
    o, g = _sid_to_str(owner) if owner else None, _sid_to_str(group) if group else None
    _k32.LocalFree(sd)
    return o, g, None

def _pipe_security_attributes():
    """SECURITY_ATTRIBUTES（保持模块级引用防 GC）；失败返回 None 走系统默认 DACL。"""
    logon = _logon_sid_str()
    owner, group, _ = _process_owner_group()
    if not (logon and owner and group):
        log.warning("sid query failed, fallback default security")
        return None
    is_win8 = sys.getwindowsversion() >= (6, 2)
    sddl = "O:%sG:%sD:" % (owner, group)
    if is_win8:  # 拒网络 / SYSTEM / Administrators / ALL APPLICATION PACKAGES
        sddl += "(D;;GA;;;NU)(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;AC)"
    sddl += "(A;;0x1fffff;;;%s)" % logon  # PROCESS_ALL_ACCESS 给本 logon SID
    if sys.getwindowsversion() >= (6, 0):  # 低完整性标签（IE 保护模式类宿主）
        sddl += "S:(ML;;NWNR;;;LW)"
    psd = ctypes.c_void_p()
    if not _a32.ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl, SDDL_REVISION_1, ctypes.byref(psd), None):
        log.warning("sddl convert fail err=%d", _k32.GetLastError())
        return None
    sa = SECURITY_ATTRIBUTES()
    sa.nLength = ctypes.sizeof(sa)
    sa.lpSecurityDescriptor = psd.value
    sa.bInheritHandle = False
    return sa, psd  # 两者都必须常驻引用

_SA_KEEP = None

def security_attributes():
    global _SA_KEEP
    if _SA_KEEP is None:
        _SA_KEEP = _pipe_security_attributes()
    return _SA_KEEP[0] if _SA_KEEP else None

# ---- 会话（server.py Client 平移，修 isUiLess 覆盖 bug）----------------------
class Client(object):
    def __init__(self):
        self.service = None

    def init(self, msg):
        self.guid = msg["id"]
        self.isWindows8Above = msg.get("isWindows8Above", True)
        self.isMetroApp = msg.get("isMetroApp", False)
        self.isUiLess = msg.get("isUiLess", False)
        self.isConsole = msg.get("isConsole", False)  # server.py:38 旧版误写 isUiLess
        self.service = textServiceMgr.createService(self, self.guid)
        return self.service is not None

    def handleRequest(self, msg):
        method = msg.get("method")
        seqNum = msg.get("seqNum", 0)
        service = self.service
        if service:
            return service.handleRequest(msg)
        reply = {"seqNum": seqNum, "success": False}
        if method == "init":
            reply["success"] = self.init(msg)
        return reply

# ---- 看门狗 -------------------------------------------------------------------
_inflight = {}          # thread ident -> (起始时刻, 描述)
_inflight_lock = threading.Lock()

def _watchdog_begin(desc):
    with _inflight_lock:
        _inflight[threading.get_ident()] = (time.time(), desc)

def _watchdog_end():
    with _inflight_lock:
        _inflight.pop(threading.get_ident(), None)

def _watchdog_loop():
    while True:
        time.sleep(5)
        now = time.time()
        with _inflight_lock:
            stuck = [(t, desc) for t, (ts, desc) in _inflight.items()
                     if now - ts > _REQUEST_TIMEOUT]
        if stuck:
            # 硬崩触发 WER（RegisterApplicationRestart 已登记）：python 卡死的
            # 唯一可靠逃生口（GIL 下软超时杀不掉卡在 C 调用里的线程）
            log.error("watchdog: request stuck >%ss: %s -> hard crash for WER restart",
                      _REQUEST_TIMEOUT, stuck)
            _k32.RaiseException(0xDEADBEEF, 1, 0, None)

# ---- 管道连接处理 --------------------------------------------------------------
def _read_message(handle):
    chunks = []
    while True:
        buf = ctypes.create_string_buffer(65536)
        n = wintypes.DWORD(0)
        ok = _k32.ReadFile(handle, buf, 65536, ctypes.byref(n), None)
        err = _k32.GetLastError()
        chunks.append(buf.raw[:n.value])
        if ok:
            break  # 完整消息一次读完——err 可能是 ctypes 往返残留的旧值，
            # 误判 MORE_DATA 会多读一条把下一条消息吞进本次（2026-12-09 复核 P2）
        if err != ERROR_MORE_DATA:
            raise OSError(err or "eof")
    return b"".join(chunks)

def _write_message(handle, data):
    n = wintypes.DWORD(0)
    if not _k32.WriteFile(handle, data, len(data), ctypes.byref(n), None) \
            or n.value != len(data):
        raise OSError(_k32.GetLastError() or "short write")

def _client_thread(handle):
    conn = "%d" % handle
    # 宿主进程 pid（DLL 所在应用），配合 init 旗标定位分应用渲染差异
    pid = wintypes.DWORD(0)
    _k32.GetNamedPipeClientProcessId(handle, ctypes.byref(pid))
    log.info("client connect %s hostpid=%d", conn, pid.value)
    client = Client()
    try:
        while True:
            raw = _read_message(handle)
            msg = json.loads(raw.decode("utf-8"))
            if msg.get("method") == "init":
                log.info("init %s flags uiLess=%s console=%s metro=%s win8=%s",
                         conn, msg.get("isUiLess"), msg.get("isConsole"),
                         msg.get("isMetroApp"), msg.get("isWindows8Above"))
            _watchdog_begin("%s %s" % (conn, msg.get("method")))
            try:
                reply = client.handleRequest(msg)
            except Exception:
                log.error("handleRequest fail:\n%s", traceback.format_exc())
                # 回包必须带 seqNum：C++ 侧按序号配对，缺失=失配→整连接拆掉
                # 重连（PIMEClient.cpp callRpcMethod 失配即 closeRpcConnection）。
                # PF 方法分发自带 try/except 回填，此处几乎不可达，纯加固。
                seq = msg.get("seqNum", 0) if isinstance(msg, dict) else 0
                reply = {"seqNum": seq, "success": False}
            finally:
                _watchdog_end()
            _write_message(handle, json.dumps(reply, ensure_ascii=False).encode("utf-8"))
    except (OSError, ValueError):
        pass  # 断连=会话终结（旧协议 {"method":"close"} 随信封一起消亡）
    finally:
        with _inflight_lock:
            _inflight.pop(threading.get_ident(), None)
        _k32.DisconnectNamedPipe(handle)
        _k32.CloseHandle(handle)
        log.info("client disconnect %s", conn)

# ---- 启动 ----------------------------------------------------------------------
def _username():
    size = wintypes.DWORD(0)
    _a32.GetUserNameW(None, ctypes.byref(size))
    buf = ctypes.create_unicode_buffer(size.value)
    if not _a32.GetUserNameW(buf, ctypes.byref(size)):
        raise OSError("GetUserNameW fail")
    return buf.value

def _accept_loop(pipe_name, sa, first):
    """单管道 accept 循环：CreateNamedPipeW → ConnectNamedPipe → 交客户端线程。"""
    while True:
        open_mode = PIPE_ACCESS_DUPLEX | (FILE_FLAG_FIRST_PIPE_INSTANCE if first else 0)
        handle = _k32.CreateNamedPipeW(
            pipe_name, open_mode,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES, 65536, 65536, 0,
            ctypes.byref(sa) if sa else None)
        first = False
        if _bad_handle(handle):
            err = _k32.GetLastError()
            if err == ERROR_ACCESS_DENIED:
                log.error("pipe busy: another instance running, exit")
                os._exit(3)
            log.error("CreateNamedPipe fail %s err=%d, retry in %ss",
                      pipe_name, err, _CONNECT_POLL)
            time.sleep(_CONNECT_POLL)
            continue
        connected = _k32.ConnectNamedPipe(handle, None)
        if not connected and _k32.GetLastError() != ERROR_PIPE_CONNECTED:
            log.error("ConnectNamedPipe fail err=%d", _k32.GetLastError())
            _k32.CloseHandle(handle)
            continue
        threading.Thread(target=_client_thread, args=(handle,), daemon=True).start()

def main():
    _k32.SetErrorMode(SEM_QUIET)
    # WER 重启时以「本脚本路径」为参数重放（pythonw.exe 不变），双保险写法：
    # 若系统改为追加原参数也只是多个无害 argv
    _k32.RegisterApplicationRestart(' "%s"' % os.path.abspath(__file__), 0)
    os.chdir(PY_DIR)                       # serviceManager 用 CWD 相对 relpath 拼模块名
    sys.path.insert(0, PY_DIR)             # textService/keycodes/serviceManager 所在
    sys.path.append("python3")             # server.py:23 同款
    global textServiceMgr                  # 提升到模块级：Client.handleRequest 也要用
    from serviceManager import textServiceMgr  # chdir 后才准 import
    import ime_lingxi
    # 历史注记：ensure_fresh_server（R3 gen 代际校验）已随 2026-11-28 ⇥ 续写
    # 撤除删除（A14）——spawn env 不再有 AI 开关，换版走 11-24 换版定式。
    log.info("pipe server start pid=%d pipe=%s im=%d",
             os.getpid(), PIPE_NAME % _username(), len(textServiceMgr.services))
    threading.Thread(target=_watchdog_loop, daemon=True).start()

    threading.Thread(target=_accept_loop,
                     args=(PIPE_NAME % _username(), security_attributes(), True),
                     daemon=True).start()
    threading.Event().wait()   # 主线程挂起，accept 在守护线程里

if __name__ == "__main__":
    main()
