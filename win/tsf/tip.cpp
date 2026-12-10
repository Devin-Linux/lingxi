// 灵犀拼音 W2-2 TSF 文本服务（TIP）——引擎接线版。
// 行为约定（AI_PLAN-WIN.md）：
//  - 字母键进组合态，每键经命名管道全量 query lingxi-server（协议与 Linux
//    addon 逐字节同一套，lxjson 同源移植）；候选窗贴光标展示；
//  - 空格/数字上屏候选，回车/方向键上屏拼音原文，Esc 取消，退格改串；
//    无组合时可打印键直接提交（TIP 自理落字，不依赖系统代劳翻译）；
//  - 上屏后发 commit 回 server（学习器配对信号）；
//  - 修饰键/功能键不吞，原样放行；
//  - 语言栏条目文本/图标恒「灵」（任务栏指示器）；
//  - 诊断日志：%LOCALAPPDATA%\lingxi\tip.log（W2 期排障用，W3 收敛）；
//  - 一切失败路径只返回错误码/降级原文，绝不抛出/崩溃——TIP 崩溃连坐宿主进程。
//
// 构建：bash win/tsf/build.sh（产物 lingxi-tip.dll，静态链接零第三方依赖）。
#include <initguid.h>
#include <windows.h>
#include <olectl.h>
#include <msctf.h>
#include <new>
#include <stdio.h>
#include <stdarg.h>
#include <string>
#include <vector>
#include "tsf_langbar.h"
#include "lxjson.h"

// TIP 类 CLSID（regtip.cpp 亦使用，改这里必须同步）
// {0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}
static const GUID kTipClsid = {
    0x0004a1d8, 0xd7fc, 0x44bd, {0x98, 0xfc, 0xda, 0xd2, 0xfc, 0x80, 0x53, 0xca}};
// 语言栏模式条目自身 GUID
// {a756a2e9-2a22-452f-bdd7-1e5f36cdfe9a}
static const GUID kModeItemGuid = {
    0xa756a2e9, 0x2a22, 0x452f, {0xbd, 0xd7, 0x1e, 0x5f, 0x36, 0xcd, 0xfe, 0x9a}};

// ITfTextInputProcessorEx（MinGW 头文件缺；IID 取自 windows-rs）。
// 现代输入管线先 QI 本接口拿 ActivateEx——没有它 TIP 会被判不合规
// （系统分发拒绝激活、语言名单 Add 静默失败）。
// {6e4e2102-f9cd-433d-b496-303ce03a6507}
DEFINE_GUID(IID_ITfTextInputProcessorExt, 0x6e4e2102, 0xf9cd, 0x433d, 0xb4, 0x96,
            0x30, 0x3c, 0xe0, 0x3a, 0x65, 0x07);
struct ITfTextInputProcessorExt : public ITfTextInputProcessor {
  virtual HRESULT STDMETHODCALLTYPE ActivateEx(ITfThreadMgr* ptim,
                                              TfClientId tid, DWORD dwFlags) = 0;
};

// 语言栏接口 IID（windows-rs 数值；msctf.h 缺声明，见 tsf_langbar.h 头注）
// {73540d69-edeb-4ee9-96c9-23aa30b25916}
DEFINE_GUID(IID_ITfLangBarItemExt, 0x73540d69, 0xedeb, 0x4ee9, 0x96, 0xc9, 0x23,
            0xaa, 0x30, 0xb2, 0x59, 0x16);
// {28c7f1d0-de25-11d2-afdd-00105a2799b5}
DEFINE_GUID(IID_ITfLangBarItemButtonExt, 0x28c7f1d0, 0xde25, 0x11d2, 0xaf, 0xdd,
            0x00, 0x10, 0x5a, 0x27, 0x99, 0xb5);
// {6f8a98e4-aaa0-4f15-8c5b-07e0df0a3dd8}
DEFINE_GUID(IID_ITfMenuExt, 0x6f8a98e4, 0xaaa0, 0x4f15, 0x8c, 0x5b, 0x07, 0xe0,
            0xdf, 0x0a, 0x3d, 0xd8);
// {ba468c55-9956-4fb1-a59d-52a7dd7cc6aa}
DEFINE_GUID(IID_ITfLangBarItemMgrExt, 0xba468c55, 0x9956, 0x4fb1, 0xa5, 0x9d,
            0x52, 0xa7, 0xdd, 0x7c, 0xc6, 0xaa);

namespace {

LONG g_locks = 0;
LONG g_objs = 0;
HMODULE g_hinst = nullptr;

// ---- 诊断日志（W2 期排障）----
// 写入位置双保险：%LOCALAPPDATA%\lingxi\tip.log 优先；打包应用（AppContainer）
// 写不了则回退 C:\Users\Public\lingxi\lingxi-tip.log（各上下文均可写）。
void LogLine(const char* fmt, ...) {
  char buf[256];
  va_list ap;
  va_start(ap, fmt);
  int len = vsnprintf(buf, sizeof(buf) - 2, fmt, ap);
  va_end(ap);
  if (len < 0) len = 0;
  if (len > (int)sizeof(buf) - 2) len = (int)sizeof(buf) - 2;
  buf[len++] = '\r';
  buf[len++] = '\n';

  WCHAR path[MAX_PATH] = {};
  HANDLE h = INVALID_HANDLE_VALUE;
  DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", path, MAX_PATH);
  if (n && n < MAX_PATH - 32) {
    lstrcatW(path, L"\\lingxi");
    CreateDirectoryW(path, nullptr);
    lstrcatW(path, L"\\tip.log");
    h = CreateFileW(path, FILE_APPEND_DATA,
                    FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr, OPEN_ALWAYS,
                    FILE_ATTRIBUTE_NORMAL, nullptr);
  }
  if (h == INVALID_HANDLE_VALUE) {
    h = CreateFileW(L"C:\\Users\\Public\\lingxi\\lingxi-tip.log",
                    FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE,
                    nullptr, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
  }
  if (h == INVALID_HANDLE_VALUE) return;
  DWORD written = 0;
  WriteFile(h, buf, (DWORD)len, &written, nullptr);
  CloseHandle(h);
}

// ---- 编码转换（管道协议是 UTF-8，TIP 内部是 UTF-16）----
std::string ToUtf8(const WCHAR* s) {
  std::string out;
  if (!s || !*s) return out;
  int n = WideCharToMultiByte(CP_UTF8, 0, s, -1, nullptr, 0, nullptr, nullptr);
  if (n <= 1) return out;
  out.resize(n - 1);
  WideCharToMultiByte(CP_UTF8, 0, s, -1, &out[0], n, nullptr, nullptr);
  return out;
}
std::wstring FromUtf8(const std::string& s) {
  std::wstring out;
  if (s.empty()) return out;
  int n = MultiByteToWideChar(CP_UTF8, 0, s.c_str(), (int)s.size(), nullptr, 0);
  if (n <= 0) return out;
  out.resize(n);
  MultiByteToWideChar(CP_UTF8, 0, s.c_str(), (int)s.size(), &out[0], n);
  return out;
}

}  // namespace

BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID) {
  if (reason == DLL_PROCESS_ATTACH) {
    g_hinst = inst;
    // 测试期加载证据（诊断用，W2-4 撤）：谁加载了 TIP、加载自哪个路径
    WCHAR proc[MAX_PATH] = {};
    GetModuleFileNameW(nullptr, proc, MAX_PATH);
    WCHAR dll[MAX_PATH] = {};
    GetModuleFileNameW(inst, dll, MAX_PATH);
    char name[MAX_PATH * 2] = {};
    WideCharToMultiByte(CP_UTF8, 0, proc, -1, name, sizeof(name) - 1, nullptr,
                        nullptr);
    char where[MAX_PATH * 2] = {};
    WideCharToMultiByte(CP_UTF8, 0, dll, -1, where, sizeof(where) - 1, nullptr,
                        nullptr);
    LogLine("loaded by %s (dll=%s)", name, where);
  }
  return TRUE;
}

namespace {

// 提交文本的编辑会话（commitString 等价物：插字符 → 落字）
class CommitSession : public ITfEditSession {
 public:
  CommitSession(ITfContext* ctx, const WCHAR* text, ULONG len)
      : ref_(1), ctx_(ctx), len_(len < (ULONG)kMax ? len : (ULONG)kMax) {
    ctx_->AddRef();
    for (ULONG i = 0; i < len_; i++) text_[i] = text[i];
    InterlockedIncrement(&g_objs);
  }

  STDMETHODIMP QueryInterface(REFIID riid, void** out) override {
    if (!out) return E_POINTER;
    *out = nullptr;
    if (riid == IID_IUnknown || riid == IID_ITfEditSession) {
      *out = static_cast<ITfEditSession*>(this);
      AddRef();
      return S_OK;
    }
    return E_NOINTERFACE;
  }
  STDMETHODIMP_(ULONG) AddRef() override {
    return static_cast<ULONG>(InterlockedIncrement(&ref_));
  }
  STDMETHODIMP_(ULONG) Release() override {
    LONG r = InterlockedDecrement(&ref_);
    if (r == 0) delete this;
    return static_cast<ULONG>(r);
  }

  STDMETHODIMP DoEditSession(TfEditCookie ec) override {
    ITfInsertAtSelection* ias = nullptr;
    if (FAILED(ctx_->QueryInterface(IID_ITfInsertAtSelection,
                                    reinterpret_cast<void**>(&ias)))) {
      LogLine("commit: no ITfInsertAtSelection");
      return S_OK;
    }
    ITfRange* range = nullptr;
    HRESULT hr = ias->InsertTextAtSelection(ec, 0, text_, len_, &range);
    if (range) range->Release();
    ias->Release();
    LogLine("commit hr=0x%08lx", (long)hr);
    return S_OK;
  }

 private:
  enum { kMax = 64 };
  virtual ~CommitSession() {
    ctx_->Release();
    InterlockedDecrement(&g_objs);
  }
  LONG ref_;
  ITfContext* ctx_;
  WCHAR text_[kMax];
  ULONG len_;
};

// 画一个「灵」字图标（语言栏/任务栏指示器用）
HICON MakeTextIcon(const wchar_t* text) {
  const int sz = 16;
  HDC screen = GetDC(nullptr);
  if (!screen) return nullptr;
  HDC dc = CreateCompatibleDC(screen);
  HBITMAP color = CreateCompatibleBitmap(screen, sz, sz);
  if (!dc || !color) {
    if (color) DeleteObject(color);
    if (dc) DeleteDC(dc);
    ReleaseDC(nullptr, screen);
    return nullptr;
  }
  HGDIOBJ old = SelectObject(dc, color);
  RECT rc{0, 0, sz, sz};
  HBRUSH bg = CreateSolidBrush(GetSysColor(COLOR_WINDOW));
  FillRect(dc, &rc, bg);
  DeleteObject(bg);
  SetBkMode(dc, TRANSPARENT);
  SetTextColor(dc, GetSysColor(COLOR_WINDOWTEXT));
  HFONT font = CreateFontW(-12, 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET,
                           0, 0, 0, 0, L"Microsoft YaHei");
  HGDIOBJ oldf = SelectObject(dc, font);
  DrawTextW(dc, text, -1, &rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
  SelectObject(dc, oldf);
  DeleteObject(font);
  SelectObject(dc, old);
  DeleteDC(dc);
  ReleaseDC(nullptr, screen);
  HBITMAP mask = CreateBitmap(sz, sz, 1, 1, nullptr);
  ICONINFO ii{};
  ii.fIcon = TRUE;
  ii.hbmMask = mask;
  ii.hbmColor = color;
  HICON icon = CreateIconIndirect(&ii);
  DeleteObject(mask);
  DeleteObject(color);
  return icon;
}

// 语言栏条目：文本/图标恒为「灵」（任务栏指示器）。
// ITfSource 必须实现（SampleIME/Weasel 的条目都有）——AddItem 会 QI 它，
// 缺失即 E_FAIL（实测）。
class LingxiModeItem : public ITfLangBarItemButtonExt, public ITfSource {
 public:
  LingxiModeItem() : ref_(1) { InterlockedIncrement(&g_objs); }

  STDMETHODIMP QueryInterface(REFIID riid, void** out) override {
    if (!out) return E_POINTER;
    *out = nullptr;
    if (riid == IID_IUnknown || riid == IID_ITfLangBarItemExt) {
      *out = static_cast<ITfLangBarItemExt*>(this);
      AddRef();
      return S_OK;
    }
    if (riid == IID_ITfLangBarItemButtonExt) {
      *out = static_cast<ITfLangBarItemButtonExt*>(this);
      AddRef();
      return S_OK;
    }
    if (riid == IID_ITfSource) {
      *out = static_cast<ITfSource*>(this);
      AddRef();
      return S_OK;
    }
    return E_NOINTERFACE;
  }

  // ITfSource：管理器经此挂条目 sink（我们静态文本，收下即可）
  STDMETHODIMP AdviseSink(REFIID, IUnknown* punk, DWORD* pdwCookie) override {
    if (!pdwCookie) return E_POINTER;
    sink_ = punk;
    if (sink_) sink_->AddRef();
    *pdwCookie = 1;
    return S_OK;
  }
  STDMETHODIMP UnadviseSink(DWORD dwCookie) override {
    if (dwCookie == 1 && sink_) {
      sink_->Release();
      sink_ = nullptr;
    }
    return S_OK;
  }
  STDMETHODIMP_(ULONG) AddRef() override {
    return static_cast<ULONG>(InterlockedIncrement(&ref_));
  }
  STDMETHODIMP_(ULONG) Release() override {
    LONG r = InterlockedDecrement(&ref_);
    if (r == 0) delete this;
    return static_cast<ULONG>(r);
  }

  // ITfLangBarItem
  STDMETHODIMP GetInfo(TF_LANGBARITEMINFO_EXT* pinfo) override {
    if (!pinfo) return E_POINTER;
    *pinfo = TF_LANGBARITEMINFO_EXT{};
    pinfo->clsidService = kTipClsid;
    pinfo->guidItem = kModeItemGuid;
    // 样式与 SampleIME::CLangBarItemButton 同款
    pinfo->dwStyle = TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_SHOWNINTRAY;
    pinfo->ulSort = 0;
    lstrcpynW(pinfo->szDescription, L"灵犀拼音", 32);
    return S_OK;
  }
  STDMETHODIMP GetStatus(DWORD* pdwStatus) override {
    if (!pdwStatus) return E_POINTER;
    *pdwStatus = 0;  // 可见、可用
    return S_OK;
  }
  STDMETHODIMP Show(BOOL) override { return S_OK; }
  STDMETHODIMP GetTooltipString(BSTR* pbstrTooltip) override {
    if (!pbstrTooltip) return E_POINTER;
    *pbstrTooltip = SysAllocString(L"灵犀拼音");
    return *pbstrTooltip ? S_OK : E_OUTOFMEMORY;
  }

  // ITfLangBarItemButton
  STDMETHODIMP OnClick(TfLBIClickExt, POINT, const RECT*) override {
    LogLine("item OnClick");
    return S_OK;
  }
  STDMETHODIMP InitMenu(ITfMenuExt*) override { return S_OK; }
  STDMETHODIMP OnMenuSelect(UINT) override { return S_OK; }
  STDMETHODIMP GetIcon(HICON* phIcon) override {
    if (!phIcon) return E_POINTER;
    *phIcon = MakeTextIcon(L"灵");
    return *phIcon ? S_OK : E_FAIL;
  }
  STDMETHODIMP GetText(BSTR* pbstrText) override {
    if (!pbstrText) return E_POINTER;
    *pbstrText = SysAllocString(L"灵");
    return *pbstrText ? S_OK : E_OUTOFMEMORY;
  }

 private:
  virtual ~LingxiModeItem() {
    if (sink_) sink_->Release();
    InterlockedDecrement(&g_objs);
  }
  LONG ref_;
  IUnknown* sink_ = nullptr;
};

// 取本线程语言栏条目管理器：先 QI 线程管理器（SampleIME 同款路径），再
// 动态取 TF_CreateLangBarItemMgr 兜底（mingw 导入库缺该符号）
ITfLangBarItemMgrExt* GetLangBarItemMgr(ITfThreadMgr* ptim) {
  if (!ptim) return nullptr;
  ITfLangBarItemMgrExt* lbm = nullptr;
  HRESULT hr = ptim->QueryInterface(IID_ITfLangBarItemMgrExt,
                                    reinterpret_cast<void**>(&lbm));
  if (SUCCEEDED(hr) && lbm) {
    LogLine("lbm QI ok");
    return lbm;
  }
  typedef HRESULT(WINAPI* FnCreate)(ITfLangBarItemMgrExt**);
  HMODULE msctf = GetModuleHandleW(L"msctf.dll");
  if (!msctf) msctf = LoadLibraryW(L"msctf.dll");
  if (msctf) {
    auto fn = reinterpret_cast<FnCreate>(reinterpret_cast<void*>(
        GetProcAddress(msctf, "TF_CreateLangBarItemMgr")));
    if (fn && SUCCEEDED(fn(&lbm)) && lbm) {
      LogLine("lbm created via TF_CreateLangBarItemMgr");
      return lbm;
    }
  }
  LogLine("lbm QI hr=0x%08lx, fallback failed", (long)hr);
  return nullptr;
}

// ---- 引擎管道客户端（\\.\pipe\lingxi，行分隔 JSON，一问一答）----
// 与 Linux addon 同协议（AI_PLAN-WIN.md：W2 只消费不扩展）。
// 超时/断线即降级：候选退化为拼音原文，绝不让宿主线程久等。
LONG g_server_spawned = 0;

class EnginePipe {
 public:
  EnginePipe() = default;
  ~EnginePipe() { Close(); }

  bool Query(const WCHAR* pinyin, int limit, lxjson::QueryResponse& out) {
    std::string resp;
    if (!Transact(lxjson::make_query(ToUtf8(pinyin), limit), resp)) return false;
    return lxjson::parse_query(resp, out);
  }
  void Commit(const WCHAR* text, const WCHAR* input) {
    std::string resp;
    Transact(lxjson::make_commit(ToUtf8(text), ToUtf8(input)), resp);
    lxjson::QueryResponse dump;  // commit 响应只收不解析（学习器尽力而为）
  }

 private:
  void Close() {
    if (h_ != INVALID_HANDLE_VALUE) {
      CloseHandle(h_);
      h_ = INVALID_HANDLE_VALUE;
    }
  }

  // 首次连接前拉起 lingxi-server（单实例由 server 自身保证）
  static void SpawnServer() {
    if (InterlockedCompareExchange(&g_server_spawned, 1, 0) != 0) return;
    WCHAR path[MAX_PATH] = {};
    // 1) %LOCALAPPDATA%\lingxi\lingxi-server.exe（正式部署位）
    DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", path, MAX_PATH);
    if (n && n < MAX_PATH - 32) {
      lstrcatW(path, L"\\lingxi\\lingxi-server.exe");
    }
    if (GetFileAttributesW(path) == INVALID_FILE_ATTRIBUTES && g_hinst) {
      // 2) 与 TIP DLL 同目录
      if (GetModuleFileNameW(g_hinst, path, MAX_PATH)) {
        WCHAR* slash = wcsrchr(path, L'\\');
        if (slash) lstrcpyW(slash + 1, L"lingxi-server.exe");
      }
    }
    if (GetFileAttributesW(path) == INVALID_FILE_ATTRIBUTES) return;
    STARTUPINFOW si{};
    si.cb = sizeof(si);
    PROCESS_INFORMATION pi{};
    if (CreateProcessW(path, nullptr, nullptr, nullptr, FALSE,
                       CREATE_NO_WINDOW, nullptr, nullptr, &si, &pi)) {
      LogLine("server spawned");
      CloseHandle(pi.hThread);
      CloseHandle(pi.hProcess);
    } else {
      LogLine("server spawn err=%lu", GetLastError());
    }
  }

  bool Ensure() {
    if (h_ != INVALID_HANDLE_VALUE) return true;
    SpawnServer();
    if (!WaitNamedPipeW(L"\\\\.\\pipe\\lingxi", 400)) return false;
    h_ = CreateFileW(L"\\\\.\\pipe\\lingxi", GENERIC_READ | GENERIC_WRITE, 0,
                     nullptr, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, nullptr);
    if (h_ == INVALID_HANDLE_VALUE) return false;
    DWORD mode = PIPE_READMODE_BYTE;
    SetNamedPipeHandleState(h_, &mode, nullptr, nullptr);
    return true;
  }

  bool Transact(const std::string& req, std::string& resp) {
    resp.clear();
    if (!Ensure()) return false;
    std::string line = req;
    line += '\n';
    OVERLAPPED ov{};
    ov.hEvent = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    if (!ov.hEvent) { Close(); return false; }
    DWORD w = 0;
    if (!WriteFile(h_, line.data(), (DWORD)line.size(), &w, &ov)) {
      if (GetLastError() != ERROR_IO_PENDING ||
          WaitForSingleObject(ov.hEvent, 300) != WAIT_OBJECT_0 ||
          !GetOverlappedResult(h_, &ov, &w, FALSE)) {
        CancelIo(h_);
        CloseHandle(ov.hEvent);
        Close();
        return false;
      }
    }
    char buf[1024];
    for (;;) {
      ResetEvent(ov.hEvent);
      DWORD r = 0;
      if (!ReadFile(h_, buf, sizeof(buf), &r, &ov)) {
        if (GetLastError() != ERROR_IO_PENDING ||
            WaitForSingleObject(ov.hEvent, 500) != WAIT_OBJECT_0 ||
            !GetOverlappedResult(h_, &ov, &r, FALSE)) {
          CancelIo(h_);
          CloseHandle(ov.hEvent);
          Close();
          return false;
        }
      }
      if (r == 0) {  // EOF：server 退了
        CloseHandle(ov.hEvent);
        Close();
        return false;
      }
      resp.append(buf, r);
      size_t nl = resp.find('\n');
      if (nl != std::string::npos) {
        resp.resize(nl);
        break;
      }
    }
    CloseHandle(ov.hEvent);
    return true;
  }

  HANDLE h_ = INVALID_HANDLE_VALUE;
};

// ---- 候选窗（贴光标小窗，不抢焦点）----
class CandWnd {
 public:
  void Show(const WCHAR* pinyin, const std::vector<std::wstring>& cands) {
    if (!hwnd_ && !Create()) return;
    pinyin_ = pinyin ? pinyin : L"";
    cands_ = cands;
    LayoutAndPaint();
  }
  void Hide() {
    if (hwnd_) ShowWindow(hwnd_, SW_HIDE);
  }

 private:
  bool Create() {
    static ATOM atom = 0;
    if (!atom) {
      WNDCLASSEXW wc{};
      wc.cbSize = sizeof(wc);
      wc.lpfnWndProc = WndProc;
      wc.hInstance = g_hinst;
      wc.hCursor = LoadCursorW(nullptr, reinterpret_cast<LPCWSTR>(IDC_ARROW));
      wc.hbrBackground = nullptr;
      wc.lpszClassName = L"LingxiCandWnd";
      atom = RegisterClassExW(&wc);
    }
    if (!atom) return false;
    hwnd_ = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                            L"LingxiCandWnd", L"", WS_POPUP, 0, 0, 10, 10,
                            nullptr, nullptr, g_hinst, this);
    return hwnd_ != nullptr;
  }

  static LRESULT CALLBACK WndProc(HWND hwnd, UINT msg, WPARAM wp,
                                  LPARAM lp) {
    if (msg == WM_NCCREATE) {
      auto* self = static_cast<CandWnd*>(
          reinterpret_cast<CREATESTRUCTW*>(lp)->lpCreateParams);
      SetWindowLongPtrW(hwnd, GWLP_USERDATA,
                        reinterpret_cast<LONG_PTR>(self));
      return DefWindowProcW(hwnd, msg, wp, lp);
    }
    auto* self = reinterpret_cast<CandWnd*>(
        GetWindowLongPtrW(hwnd, GWLP_USERDATA));
    switch (msg) {
      case WM_PAINT: {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(hwnd, &ps);
        if (self) self->Paint(dc);
        EndPaint(hwnd, &ps);
        return 0;
      }
      case WM_MOUSEACTIVATE:
        return MA_NOACTIVATE;
      case WM_ERASEBKGND:
        return 1;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
  }

  void Paint(HDC dc) {
    RECT rc;
    GetClientRect(hwnd_, &rc);
    HBRUSH bg = CreateSolidBrush(RGB(255, 255, 255));
    FillRect(dc, &rc, bg);
    DeleteObject(bg);
    FrameRect(dc, &rc, static_cast<HBRUSH>(GetStockObject(GRAY_BRUSH)));
    HFONT font = CreateFontW(-14, 0, 0, 0, FW_NORMAL, 0, 0, 0,
                             DEFAULT_CHARSET, 0, 0, 0, 0, L"Microsoft YaHei");
    HGDIOBJ old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT);
    // 第一行：拼音串
    SetTextColor(dc, RGB(90, 90, 160));
    RECT line1{10, 6, rc.right - 10, 28};
    DrawTextW(dc, pinyin_.c_str(), -1, &line1, DT_LEFT | DT_SINGLELINE);
    // 第二行：候选 1.你好 2.拟好 …
    SetTextColor(dc, RGB(20, 20, 20));
    int x = 10;
    RECT line2{10, 30, rc.right - 10, 58};
    for (size_t i = 0; i < cands_.size(); i++) {
      wchar_t num = (wchar_t)(L'1' + i);
      std::wstring item;
      item += num;
      item += L'.';
      item += cands_[i];
      item += L' ';
      RECT itemrc{x, line2.top, x + 1000, line2.bottom};
      DrawTextW(dc, item.c_str(), -1, &itemrc,
                DT_LEFT | DT_SINGLELINE | DT_CALCRECT);
      DrawTextW(dc, item.c_str(), -1, &itemrc, DT_LEFT | DT_SINGLELINE);
      x = itemrc.right + 4;
    }
    SelectObject(dc, old);
    DeleteObject(font);
  }

  void LayoutAndPaint() {
    // 估算尺寸：拼音行 + 候选行
    HDC dc = GetDC(hwnd_);
    HFONT font = CreateFontW(-14, 0, 0, 0, FW_NORMAL, 0, 0, 0,
                             DEFAULT_CHARSET, 0, 0, 0, 0, L"Microsoft YaHei");
    HGDIOBJ old = SelectObject(dc, font);
    int w = 60;
    {
      RECT r{0, 0, 0, 0};
      DrawTextW(dc, pinyin_.c_str(), -1, &r,
                DT_LEFT | DT_SINGLELINE | DT_CALCRECT);
      if (r.right > w) w = r.right;
    }
    for (size_t i = 0; i < cands_.size(); i++) {
      std::wstring item;
      item += (wchar_t)(L'1' + i);
      item += L'.';
      item += cands_[i];
      RECT r{0, 0, 0, 0};
      DrawTextW(dc, item.c_str(), -1, &r,
                DT_LEFT | DT_SINGLELINE | DT_CALCRECT);
      w += r.right + 4;
    }
    SelectObject(dc, old);
    DeleteObject(font);
    ReleaseDC(hwnd_, dc);
    if (w > 560) w = 560;
    int h = 62;
    // 贴光标：caret 底部下方；取不到则屏幕底部居中
    POINT pt{-1, -1};
    GUITHREADINFO gi{};
    gi.cbSize = sizeof(gi);
    if (GetGUIThreadInfo(GetCurrentThreadId(), &gi) && gi.hwndCaret) {
      RECT cr = gi.rcCaret;
      MapWindowPoints(gi.hwndCaret, nullptr, reinterpret_cast<POINT*>(&cr), 2);
      pt.x = cr.left;
      pt.y = cr.bottom + 4;
    } else {
      HWND fg = GetForegroundWindow();
      if (fg && GetCaretPos(&pt)) ClientToScreen(fg, &pt);
    }
    if (pt.x < 0) {
      pt.x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
      pt.y = GetSystemMetrics(SM_CYSCREEN) - h - 80;
    }
    // 夹进工作区
    MONITORINFO mi{};
    mi.cbSize = sizeof(mi);
    HMONITOR mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    if (GetMonitorInfoW(mon, &mi)) {
      if (pt.x + w > mi.rcWork.right) pt.x = mi.rcWork.right - w - 4;
      if (pt.x < mi.rcWork.left) pt.x = mi.rcWork.left + 4;
      if (pt.y + h > mi.rcWork.bottom) pt.y = mi.rcWork.bottom - h - 4;
      if (pt.y < mi.rcWork.top) pt.y = mi.rcWork.top + 4;
    }
    SetWindowPos(hwnd_, HWND_TOPMOST, pt.x, pt.y, w, h,
                 SWP_NOACTIVATE | SWP_SHOWWINDOW);
    InvalidateRect(hwnd_, nullptr, TRUE);
    UpdateWindow(hwnd_);
  }

  HWND hwnd_ = nullptr;
  std::wstring pinyin_;
  std::vector<std::wstring> cands_;
};

class LingxiTip : public ITfTextInputProcessorExt, public ITfKeyEventSink {
 public:
  LingxiTip() : ref_(1) { InterlockedIncrement(&g_objs); }

  // IUnknown
  STDMETHODIMP QueryInterface(REFIID riid, void** out) override {
    if (!out) return E_POINTER;
    *out = nullptr;
    if (riid == IID_IUnknown || riid == IID_ITfTextInputProcessor ||
        riid == IID_ITfTextInputProcessorExt) {
      *out = static_cast<ITfTextInputProcessor*>(this);
      AddRef();
      return S_OK;
    }
    if (riid == IID_ITfKeyEventSink) {
      *out = static_cast<ITfKeyEventSink*>(this);
      AddRef();
      return S_OK;
    }
    return E_NOINTERFACE;
  }
  STDMETHODIMP_(ULONG) AddRef() override {
    return static_cast<ULONG>(InterlockedIncrement(&ref_));
  }
  STDMETHODIMP_(ULONG) Release() override {
    LONG r = InterlockedDecrement(&ref_);
    if (r == 0) delete this;
    return static_cast<ULONG>(r);
  }

  // ITfTextInputProcessor
  STDMETHODIMP Activate(ITfThreadMgr* ptim, TfClientId tid) override {
    if (mgr_) Deactivate();  // 防御性：重复激活先拆旧
    mgr_ = ptim;
    client_id_ = tid;
    LogLine("Activate tid=%u", (unsigned)tid);
    if (ptim) {
      ITfKeystrokeMgr* ksm = nullptr;
      HRESULT hr = ptim->QueryInterface(IID_ITfKeystrokeMgr,
                                        reinterpret_cast<void**>(&ksm));
      if (SUCCEEDED(hr)) {
        HRESULT h1 = ksm->AdviseKeyEventSink(tid, this, TRUE);
        LogLine("Advise(tid,fg) hr=0x%08lx", (long)h1);
        if (FAILED(h1)) {
          HRESULT h2 = ksm->AdviseKeyEventSink(tid, this, FALSE);
          LogLine("Advise(tid,nonfg) hr=0x%08lx", (long)h2);
        }
        ksm->Release();
      } else {
        LogLine("QI ITfKeystrokeMgr hr=0x%08lx", (long)hr);
      }
      if (!item_) item_ = new (std::nothrow) LingxiModeItem();
      if (item_) {
        ITfLangBarItemMgrExt* lbm = GetLangBarItemMgr(ptim);
        if (lbm) {
          HRESULT hr2 = lbm->AddItem(item_);
          LogLine("AddItem hr=0x%08lx", (long)hr2);
          lbm->Release();
        }
      }
    }
    return S_OK;
  }
  STDMETHODIMP ActivateEx(ITfThreadMgr* ptim, TfClientId tid,
                          DWORD /*dwFlags*/) override {
    LogLine("ActivateEx");
    return Activate(ptim, tid);
  }
  STDMETHODIMP Deactivate() override {
    if (mgr_) {
      ITfKeystrokeMgr* ksm = nullptr;
      if (SUCCEEDED(mgr_->QueryInterface(IID_ITfKeystrokeMgr,
                                         reinterpret_cast<void**>(&ksm)))) {
        ksm->UnadviseKeyEventSink(client_id_);
        ksm->Release();
      }
      if (item_) {
        ITfLangBarItemMgrExt* lbm = GetLangBarItemMgr(mgr_);
        if (lbm) {
          lbm->RemoveItem(item_);
          lbm->Release();
        }
        item_->Release();
        item_ = nullptr;
      }
      LogLine("Deactivate");
    }
    ResetComposing();
    mgr_ = nullptr;
    return S_OK;
  }

  // ITfKeyEventSink
  STDMETHODIMP OnSetFocus(BOOL fForeground) override {
    if (!fForeground) ResetComposing();  // 焦点切走丢弃组合态
    return S_OK;
  }
  STDMETHODIMP OnTestKeyDown(ITfContext*, WPARAM wp, LPARAM lp,
                             BOOL* pfEaten) override {
    if (pfEaten) *pfEaten = WouldEat(wp, lp) ? TRUE : FALSE;
    return S_OK;
  }
  STDMETHODIMP OnTestKeyUp(ITfContext*, WPARAM, LPARAM, BOOL* pfEaten) override {
    if (pfEaten) *pfEaten = FALSE;  // 键起不拦
    return S_OK;
  }
  STDMETHODIMP OnKeyDown(ITfContext* pic, WPARAM wp, LPARAM lp,
                         BOOL* pfEaten) override {
    BOOL eaten = FALSE;
    if (pic) eaten = HandleKey(pic, wp, lp);
    if (pfEaten) *pfEaten = eaten;
    return S_OK;
  }
  STDMETHODIMP OnKeyUp(ITfContext*, WPARAM, LPARAM, BOOL* pfEaten) override {
    if (pfEaten) *pfEaten = FALSE;
    return S_OK;
  }
  STDMETHODIMP OnPreservedKey(ITfContext*, REFGUID, BOOL* pfEaten) override {
    if (pfEaten) *pfEaten = FALSE;
    return S_OK;
  }

 private:
  virtual ~LingxiTip() {
    if (item_) item_->Release();
    InterlockedDecrement(&g_objs);
  }

  // 按键 → 可打印文本（替代布局 0x08040804 语义 = 中文(简体)美式键盘）。
  // 修饰键/功能键/控制字符返回 0（放行）。
  static ULONG Translate(WPARAM wp, LPARAM, WCHAR* out) {
    BYTE ks[256];
    if (!GetKeyboardState(ks)) return 0;
    if (ks[VK_CONTROL] & 0x8000) return 0;
    if (ks[VK_MENU] & 0x8000) return 0;
    if (ks[VK_LWIN] & 0x8000 || ks[VK_RWIN] & 0x8000) return 0;
    UINT sc = MapVirtualKeyW((UINT)wp, MAPVK_VK_TO_VSC);
    WCHAR buf[8] = {};
    int n = ToUnicodeEx((UINT)wp, sc, ks, buf, 8, 0,
                        reinterpret_cast<HKL>(static_cast<ULONG_PTR>(0x08040804)));
    if (n <= 0) return 0;
    ULONG outn = 0;
    for (int i = 0; i < n; i++) {
      if (buf[i] >= 0x20 && buf[i] != 0x7F) out[outn++] = buf[i];
    }
    return outn;
  }

  static bool HasMod() {
    BYTE ks[256];
    if (!GetKeyboardState(ks)) return false;
    return (ks[VK_CONTROL] & 0x8000) || (ks[VK_MENU] & 0x8000) ||
           (ks[VK_LWIN] & 0x8000) || (ks[VK_RWIN] & 0x8000);
  }

  // TestKeyDown 预测（无副作用版 HandleKey 判定）
  bool WouldEat(WPARAM wp, LPARAM lp) {
    bool composing = comp_len_ > 0;
    if (HasMod()) return false;
    if (!composing) {
      if (wp == VK_BACK || wp == VK_RETURN || wp == VK_ESCAPE) return false;
      WCHAR buf[8];
      return Translate(wp, lp, buf) > 0;
    }
    if (wp == VK_SPACE || wp == VK_RETURN || wp == VK_ESCAPE ||
        wp == VK_BACK) {
      return true;
    }
    if (wp >= VK_LEFT && wp <= VK_DOWN) return false;
    WCHAR buf[8];
    return Translate(wp, lp, buf) > 0;
  }

  // 按键状态机（组合态：字母组词；空格/数字上屏；回车原文；Esc 取消）
  BOOL HandleKey(ITfContext* pic, WPARAM wp, LPARAM lp) {
    WCHAR buf[8];
    bool composing = comp_len_ > 0;

    if (HasMod()) {
      if (composing) CommitRaw(pic);  // 带修饰的操作：先上屏原文再放行
      return FALSE;
    }

    if (composing) {
      switch (wp) {
        case VK_SPACE: {
          CommitSel(pic, 0);
          return TRUE;
        }
        case VK_RETURN:
          CommitRaw(pic);
          return TRUE;
        case VK_ESCAPE:
          ResetComposing();
          return TRUE;
        case VK_BACK:
          if (comp_len_ > 0) comp_len_--;
          if (comp_len_ == 0) ResetComposing();
          else RunQuery();
          return TRUE;
        case VK_LEFT:
        case VK_RIGHT:
        case VK_UP:
        case VK_DOWN:
          CommitRaw(pic);
          return FALSE;
        default:
          break;
      }
    } else {
      switch (wp) {
        case VK_BACK:
        case VK_RETURN:
        case VK_ESCAPE:
          return FALSE;  // 应用自理
        default:
          break;
      }
    }

    ULONG n = Translate(wp, lp, buf);
    if (n == 0) {
      if (composing) {
        CommitRaw(pic);  // 其他功能键：上屏原文后放行
        return FALSE;
      }
      return FALSE;
    }

    WCHAR ch = buf[0];
    if ((ch >= L'a' && ch <= L'z') || (ch >= L'A' && ch <= L'Z')) {
      if (comp_len_ + 1 < kCompMax) {
        comp_[comp_len_++] = (ch >= L'A' && ch <= L'Z')
                                 ? (WCHAR)(ch - L'A' + L'a')
                                 : ch;
        comp_[comp_len_] = 0;
        RunQuery();
        return TRUE;
      }
      return TRUE;  // 满了：吞掉多余字母，不再无限长
    }

    if (composing) {
      if (ch >= L'1' && ch <= L'9') {
        CommitSel(pic, (int)(ch - L'1'));
        return TRUE;
      }
      if (ch == L'0') {
        CommitSel(pic, 0);
        return TRUE;
      }
      // 标点等：先上屏首选，再落该字符
      CommitSel(pic, 0);
      CommitText(pic, buf, n);
      return TRUE;
    }

    // 无组合：可打印键 TIP 自理落字
    CommitText(pic, buf, n);
    return TRUE;
  }

  void RunQuery() {
    cands_.clear();
    lxjson::QueryResponse resp;
    if (comp_len_ > 0 && pipe_.Query(comp_, kMaxCands, resp)) {
      for (auto& c : resp.cands) cands_.push_back(FromUtf8(c.first));
    }
    if (cands_.empty()) {
      cands_.push_back(comp_);  // 降级：原文即唯一候选
    }
    cand_wnd_.Show(comp_, cands_);
    LogLine("query '%ls' -> %d cands", comp_, (int)cands_.size());
  }

  void CommitSel(ITfContext* pic, int idx) {
    if (comp_len_ == 0) return;
    std::wstring text;
    if (idx >= 0 && idx < (int)cands_.size()) text = cands_[idx];
    else text = comp_;
    pipe_.Commit(text.c_str(), comp_);
    CommitText(pic, text.c_str(), (ULONG)text.size());
    ResetComposing();
  }

  void CommitRaw(ITfContext* pic) {
    if (comp_len_ == 0) return;
    CommitText(pic, comp_, comp_len_);
    ResetComposing();
  }

  void ResetComposing() {
    comp_len_ = 0;
    comp_[0] = 0;
    cands_.clear();
    cand_wnd_.Hide();
  }

  void CommitText(ITfContext* ctx, const WCHAR* text, ULONG len) {
    auto* s = new (std::nothrow) CommitSession(ctx, text, len);
    if (!s) return;
    HRESULT hr = S_OK;
    ctx->RequestEditSession(client_id_, s,
                            TF_ES_SYNC | TF_ES_READWRITE, &hr);
    s->Release();
  }

  enum { kCompMax = 64, kMaxCands = 9 };

  LONG ref_;
  ITfThreadMgr* mgr_ = nullptr;
  TfClientId client_id_ = 0;
  LingxiModeItem* item_ = nullptr;
  EnginePipe pipe_;
  CandWnd cand_wnd_;
  WCHAR comp_[kCompMax] = {};
  ULONG comp_len_ = 0;
  std::vector<std::wstring> cands_;
};

class TipFactory : public IClassFactory {
 public:
  TipFactory() : ref_(1) { InterlockedIncrement(&g_objs); }

  STDMETHODIMP QueryInterface(REFIID riid, void** out) override {
    if (!out) return E_POINTER;
    *out = nullptr;
    if (riid == IID_IUnknown || riid == IID_IClassFactory) {
      *out = static_cast<IClassFactory*>(this);
      AddRef();
      return S_OK;
    }
    return E_NOINTERFACE;
  }
  STDMETHODIMP_(ULONG) AddRef() override {
    return static_cast<ULONG>(InterlockedIncrement(&ref_));
  }
  STDMETHODIMP_(ULONG) Release() override {
    LONG r = InterlockedDecrement(&ref_);
    if (r == 0) delete this;
    return static_cast<ULONG>(r);
  }

  STDMETHODIMP CreateInstance(IUnknown* outer, REFIID riid, void** out) override {
    if (!out) return E_POINTER;
    *out = nullptr;
    if (outer) return CLASS_E_NOAGGREGATION;
    auto* tip = new (std::nothrow) LingxiTip();
    if (!tip) return E_OUTOFMEMORY;
    HRESULT hr = tip->QueryInterface(riid, out);
    tip->Release();
    return hr;
  }

  STDMETHODIMP LockServer(BOOL lock) override {
    if (lock) InterlockedIncrement(&g_locks);
    else InterlockedDecrement(&g_locks);
    return S_OK;
  }

 private:
  virtual ~TipFactory() { InterlockedDecrement(&g_objs); }
  LONG ref_;
};

}  // namespace

extern "C" {

__declspec(dllexport) HRESULT STDAPICALLTYPE DllGetClassObject(REFCLSID rclsid,
                                                               REFIID riid,
                                                               void** out) {
  if (!out) return E_POINTER;
  *out = nullptr;
  if (rclsid != kTipClsid) return CLASS_E_CLASSNOTAVAILABLE;
  auto* factory = new (std::nothrow) TipFactory();
  if (!factory) return E_OUTOFMEMORY;
  HRESULT hr = factory->QueryInterface(riid, out);
  factory->Release();
  return hr;
}

__declspec(dllexport) HRESULT STDAPICALLTYPE DllCanUnloadNow() {
  return (g_objs == 0 && g_locks == 0) ? S_OK : S_FALSE;
}

// regsvr32 兼容出口（仅写 HKCU，无需管理员）；日常注册走 regtip.exe。
__declspec(dllexport) HRESULT STDAPICALLTYPE DllRegisterServer() {
  wchar_t path[MAX_PATH] = {};
  if (!g_hinst || !GetModuleFileNameW(g_hinst, path, MAX_PATH))
    return SELFREG_E_CLASS;
  wchar_t clsidKey[160];
  swprintf(clsidKey, 160,
           L"Software\\Classes\\CLSID\\"
           L"{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}\\InprocServer32");
  HKEY key;
  LONG rc = RegCreateKeyExW(HKEY_CURRENT_USER, clsidKey, 0, nullptr, 0,
                            KEY_SET_VALUE, nullptr, &key, nullptr);
  if (rc != ERROR_SUCCESS) return SELFREG_E_CLASS;
  rc = RegSetValueExW(key, nullptr, 0, REG_SZ,
                      reinterpret_cast<const BYTE*>(path),
                      static_cast<DWORD>((wcslen(path) + 1) * sizeof(wchar_t)));
  if (rc == ERROR_SUCCESS) {
    const wchar_t* apartment = L"Apartment";
    rc = RegSetValueExW(key, L"ThreadingModel", 0, REG_SZ,
                        reinterpret_cast<const BYTE*>(apartment),
                        static_cast<DWORD>(sizeof(L"Apartment")));
  }
  RegCloseKey(key);
  return rc == ERROR_SUCCESS ? S_OK : SELFREG_E_CLASS;
}

__declspec(dllexport) HRESULT STDAPICALLTYPE DllUnregisterServer() {
  RegDeleteTreeW(HKEY_CURRENT_USER,
                 L"Software\\Classes\\CLSID\\"
                 L"{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}");
  return S_OK;
}

}  // extern "C"
