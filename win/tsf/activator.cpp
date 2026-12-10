// 进程内 TSF 激活实验台：拿系统切换器一直藏起来的第一手 HRESULT。
// 用真实 ThreadMgr/DocumentMgr 上下文逐步执行激活链，定位卡在哪一环。
#include <initguid.h>
#include <windows.h>
#include <msctf.h>
#include <stdio.h>

// {0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}
static const GUID kTipClsid = {
    0x0004a1d8, 0xd7fc, 0x44bd, {0x98, 0xfc, 0xda, 0xd2, 0xfc, 0x80, 0x53, 0xca}};
// {e1ccb4f1-ba2b-4cf5-b998-e9685f8f682d}
static const GUID kProfileGuid = {
    0xe1ccb4f1, 0xba2b, 0x4cf5, {0xb9, 0x98, 0xe9, 0x68, 0x5f, 0x8f, 0x68, 0x2d}};
// 微软拼音（对照）
static const GUID kMsClsid = {
    0x81d4e9c9, 0x1d3b, 0x41bc, {0x9e, 0x6c, 0x4b, 0x40, 0xbf, 0x79, 0xe3, 0x5e}};
static const GUID kMsProfile = {
    0xfa550b04, 0x5ad7, 0x411f, {0xa5, 0xac, 0xca, 0x03, 0x8e, 0xc5, 0x15, 0xd7}};

static void Log(const char* name, HRESULT hr) {
  printf("%-30s hr=0x%08lX %s\n", name, static_cast<long>(hr),
         SUCCEEDED(hr) ? "OK" : "*** FAIL ***");
}

// 独立最小 sink（单继承对照组 + ITfSource）——判别 E_INVALIDARG 是对象形状
// 还是 API/上下文；ITfSource 是 AddItem 修复的同款假设（系统 QI 它）
class SoloSink : public ITfKeyEventSink, public ITfSource {
 public:
  SoloSink() : ref_(1) {}
  STDMETHODIMP QueryInterface(REFIID riid, void** out) override {
    if (!out) return E_POINTER;
    *out = nullptr;
    // QI 探针：Advise 校验时查询什么接口，日志直接留名
    wchar_t g[40];
    StringFromGUID2(riid, g, 40);
    wprintf(L"SoloSink::QI riid=%ls\n", g);
    fflush(stdout);
    if (riid == IID_IUnknown || riid == IID_ITfKeyEventSink) {
      *out = static_cast<ITfKeyEventSink*>(this);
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
  STDMETHODIMP AdviseSink(REFIID, IUnknown*, DWORD* c) override {
    if (c) *c = 1;
    return S_OK;
  }
  STDMETHODIMP UnadviseSink(DWORD) override { return S_OK; }
  STDMETHODIMP_(ULONG) AddRef() override {
    return static_cast<ULONG>(InterlockedIncrement(&ref_));
  }
  STDMETHODIMP_(ULONG) Release() override {
    LONG r = InterlockedDecrement(&ref_);
    if (r == 0) delete this;
    return static_cast<ULONG>(r);
  }
  STDMETHODIMP OnSetFocus(BOOL) override { return S_OK; }
  STDMETHODIMP OnTestKeyDown(ITfContext*, WPARAM, LPARAM, BOOL* p) override {
    if (p) *p = FALSE;
    return S_OK;
  }
  STDMETHODIMP OnTestKeyUp(ITfContext*, WPARAM, LPARAM, BOOL* p) override {
    if (p) *p = FALSE;
    return S_OK;
  }
  STDMETHODIMP OnKeyDown(ITfContext*, WPARAM, LPARAM, BOOL* p) override {
    if (p) *p = FALSE;
    return S_OK;
  }
  STDMETHODIMP OnKeyUp(ITfContext*, WPARAM, LPARAM, BOOL* p) override {
    if (p) *p = FALSE;
    return S_OK;
  }
  STDMETHODIMP OnPreservedKey(ITfContext*, REFGUID, BOOL* p) override {
    if (p) *p = FALSE;
    return S_OK;
  }

 private:
  LONG ref_;
};

int main() {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(hr)) return 1;

  // ① 线程管理器（真实 TSF 线程）
  ITfThreadMgr* tm = nullptr;
  hr = CoCreateInstance(CLSID_TF_ThreadMgr, nullptr, CLSCTX_INPROC_SERVER,
                        IID_ITfThreadMgr, reinterpret_cast<void**>(&tm));
  Log("CoCreate(ThreadMgr)", hr);
  if (!tm) return 1;
  TfClientId tid = 0;
  hr = tm->Activate(&tid);
  Log("ThreadMgr::Activate", hr);

  // ② 文档管理器 + 编辑上下文
  ITfDocumentMgr* dm = nullptr;
  hr = tm->CreateDocumentMgr(&dm);
  Log("CreateDocumentMgr", hr);
  ITfContext* ctx = nullptr;
  if (dm) {
    DWORD cookie = 0;
    hr = dm->CreateContext(tid, 0, nullptr, &ctx, &cookie);
    Log("CreateContext", hr);
    hr = dm->Push(ctx);
    Log("Push(context)", hr);
  }
  hr = tm->SetFocus(dm);
  Log("SetFocus(docmgr)", hr);

  // ③ COM 直连我们的 TIP（DLL 能否加载立刻见分晓）
  ITfTextInputProcessor* tip = nullptr;
  hr = CoCreateInstance(kTipClsid, nullptr, CLSCTX_INPROC_SERVER,
                        IID_ITfTextInputProcessor,
                        reinterpret_cast<void**>(&tip));
  Log("CoCreate(our TIP)", hr);
  if (SUCCEEDED(hr) && tip) {
    hr = tip->Activate(tm, tid);
    Log("our TIP::Activate", hr);
    tip->Deactivate();
    tip->Release();
  }

  // ④ 官方切换路径：ProfileMgr::ActivateProfile（本线程）——先让灵犀成为前台
  ITfInputProcessorProfiles* pf = nullptr;
  hr = CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                        CLSCTX_INPROC_SERVER, IID_ITfInputProcessorProfiles,
                        reinterpret_cast<void**>(&pf));
  Log("CoCreate(Profiles)", hr);
  if (pf) {
    ITfInputProcessorProfileMgr* mgr = nullptr;
    hr = pf->QueryInterface(IID_ITfInputProcessorProfileMgr,
                            reinterpret_cast<void**>(&mgr));
    Log("QI(ProfileMgr)", hr);
    if (mgr) {
      hr = mgr->ActivateProfile(TF_PROFILETYPE_INPUTPROCESSOR, 0x0804,
                                kTipClsid, kProfileGuid, nullptr, 0);
      Log("ActivateProfile(OURS)", hr);
      {
        TF_INPUTPROCESSORPROFILE prof{};
        HRESULT ha = mgr->GetActiveProfile(GUID_TFCAT_TIP_KEYBOARD, &prof);
        wchar_t c[40];
        StringFromGUID2(prof.clsid, c, 40);
        wprintf(L"after-OURS: getactive hr=0x%08lX clsid=%ls %s\n",
                (long)ha, c,
                (prof.clsid == kTipClsid) ? L"== OURS" : L"!= OURS");
      }
      mgr->Release();
    }
    pf->Release();
  }

  // ⑤ 自举序列假设：先经 ITfSource 挂 ITfThreadMgrEventSink（注册为活跃
  //    客户端），再 AdviseKeyEventSink——AddItem/ITfSource 先例的同款模式
  {
    class TmSink : public ITfThreadMgrEventSink {
     public:
      TmSink() : ref_(1) {}
      STDMETHODIMP QueryInterface(REFIID riid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (riid == IID_IUnknown || riid == IID_ITfThreadMgrEventSink) {
          *out = static_cast<ITfThreadMgrEventSink*>(this);
          AddRef();
          return S_OK;
        }
        return E_NOINTERFACE;
      }
      STDMETHODIMP_(ULONG) AddRef() override {
        return (ULONG)InterlockedIncrement(&ref_);
      }
      STDMETHODIMP_(ULONG) Release() override {
        LONG r = InterlockedDecrement(&ref_);
        if (r == 0) delete this;
        return (ULONG)r;
      }
      STDMETHODIMP OnInitDocumentMgr(ITfDocumentMgr*) override { return S_OK; }
      STDMETHODIMP OnUninitDocumentMgr(ITfDocumentMgr*) override { return S_OK; }
      STDMETHODIMP OnSetFocus(ITfDocumentMgr*, ITfDocumentMgr*) override {
        return S_OK;
      }
      STDMETHODIMP OnPushContext(ITfContext*) override { return S_OK; }
      STDMETHODIMP OnPopContext(ITfContext*) override { return S_OK; }

     private:
      LONG ref_;
    };
    ITfSource* src = nullptr;
    if (SUCCEEDED(tm->QueryInterface(IID_ITfSource,
                                     reinterpret_cast<void**>(&src)))) {
      TmSink* ts = new TmSink();
      DWORD cookie = 0;
      HRESULT ha = src->AdviseSink(IID_ITfThreadMgrEventSink,
                                   static_cast<ITfThreadMgrEventSink*>(ts),
                                   &cookie);
      Log("AdviseSink(TmEventSink)", ha);
      ITfKeystrokeMgr* ksm = nullptr;
      if (SUCCEEDED(tm->QueryInterface(IID_ITfKeystrokeMgr,
                                       reinterpret_cast<void**>(&ksm)))) {
        SoloSink* solo = new SoloSink();
        HRESULT hs = ksm->AdviseKeyEventSink(tid, solo, TRUE);
        Log("Advise(after-TmSink)", hs);
        if (SUCCEEDED(hs)) ksm->UnadviseKeyEventSink(tid);
        solo->Release();
        ksm->Release();
      }
      if (SUCCEEDED(ha)) src->UnadviseSink(cookie);
      ts->Release();
      src->Release();
    }
  }

  // ⑥ vtable 槽位扫描（参数化单槽，崩溃也留临终记录）
  {
    int slot = getenv("PROBE_SLOT") ? atoi(getenv("PROBE_SLOT")) : -1;
    ITfKeystrokeMgr* ksm = nullptr;
    if (SUCCEEDED(tm->QueryInterface(IID_ITfKeystrokeMgr,
                                     reinterpret_cast<void**>(&ksm)))) {
      SoloSink* solo = new SoloSink();
      void** vtbl = *reinterpret_cast<void***>(ksm);
      printf("vtbl=%p ksm=%p probe-slot=%d\n", (void*)vtbl, (void*)ksm, slot);
      fflush(stdout);
      if (slot >= 0) {
        using FnA = HRESULT(STDMETHODCALLTYPE*)(void*, DWORD, void*, int);
        FnA f = reinterpret_cast<FnA>(vtbl[slot]);
        printf("calling slot %d...\n", slot);
        fflush(stdout);
        HRESULT h = f(ksm, (DWORD)tid, (void*)solo, 1);
        printf("slot%d-as-Advise hr=0x%08lx\n", slot, (long)h);
        fflush(stdout);
      }
      solo->Release();
      ksm->Release();
    }
  }

  if (ctx) ctx->Release();
  if (dm) dm->Release();
  tm->Deactivate();
  tm->Release();
  CoUninitialize();
  printf("done\n");
  return 0;
}
