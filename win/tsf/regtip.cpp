// 灵犀拼音 W2-0 注册/枚举工具。
//
// 用法：regtip.exe <register|unregister|enum|raw-user|raw-user-clean>
//   register        正路：HKCU 写 COM 类注册 + ITfInputProcessorProfiles/
//                   ITfCategoryMgr COM API 注册语言档案（Plan A）
//   raw-user        兜底：绕过 API，直接把 HKCU\Software\Microsoft\CTF\TIP
//                   按本机现役布局镜像（Plan B；register 不可用时实测用）
//   unregister      清掉 register 写的东西；raw-user-clean 清 raw-user 的
//   enum            列出 CTF 实际枚举到的全部简体中文语言档案（验收信号）
//
// 全程只写 HKCU，不要求管理员；输出 ASCII，便于脚本判定。
#include <initguid.h>
#include <windows.h>
#include <msctf.h>
#include <stdio.h>
#include <string.h>

// {0004a1d8-d7fc-44bd-98fc-dad2fc8053ca} — 与 tip.cpp 同步
static const GUID kTipClsid = {
    0x0004a1d8, 0xd7fc, 0x44bd, {0x98, 0xfc, 0xda, 0xd2, 0xfc, 0x80, 0x53, 0xca}};
// {e1ccb4f1-ba2b-4cf5-b998-e9685f8f682d} — 语言档案 GUID
static const GUID kProfileGuid = {
    0xe1ccb4f1, 0xba2b, 0x4cf5, {0xb9, 0x98, 0xe9, 0x68, 0x5f, 0x8f, 0x68, 0x2d}};

static const LANGID kLangZhCn = 0x0804;
static const wchar_t* kTipName = L"灵犀拼音";

// 分类镜像（微软拼音 10 个公共分类 + 自身 CLSID 自分类，双向索引）
static const wchar_t* kCategoryGuidStrs[] = {
    L"{046B8C80-1647-40F7-9B21-B93B81AABC1B}",
    L"{13A016DF-560B-46CD-947A-4C3AF1E0E35D}",
    L"{25504FB4-7BAB-4BC1-9C69-CF81890F0EF5}",
    L"{34745C63-B2F0-4784-8B67-5E12C8701A31}",
    L"{364215D9-75BC-11D7-A6EF-00065B84435C}",
    L"{3AF314A2-D79F-4B1B-9992-15086D339B05}",
    L"{49D2F9CE-1F5E-11D7-A6D3-00065B84435C}",
    L"{49D2F9CF-1F5E-11D7-A6D3-00065B84435C}",
    L"{74769EE9-4A66-4F9D-90D6-BF8B7C3EB461}",
    L"{CCF05DD7-4A87-11D7-A6E2-00065B84435C}",
    L"{0004A1D8-D7FC-44BD-98FC-DAD2FC8053CA}",  // 自身 CLSID 作自分类
};

// ITfInputProcessorProfileMgr::RegisterProfile 的 dwFlags（MinGW 头文件缺，
// 按微软官方 msctf.h 补齐）
#define TF_RP_HIDDENINSETTINGUI 0x00000001
#define TF_RP_LOCALPROCESS 0x00000002
#define TF_RP_LOCALTHREAD 0x00000004

static void FormatGuid(const GUID& g, wchar_t* buf) {
  StringFromGUID2(g, buf, 40);
}

// ---------- 注册表小工具（HKCU 专用） ----------

static LONG WriteStringValue(HKEY root, const wchar_t* path, const wchar_t* name,
                             const wchar_t* value, DWORD type = REG_SZ) {
  HKEY key;
  LONG rc = RegCreateKeyExW(root, path, 0, nullptr, 0, KEY_SET_VALUE, nullptr,
                            &key, nullptr);
  if (rc != ERROR_SUCCESS) return rc;
  rc = RegSetValueExW(key, name, 0, type,
                      reinterpret_cast<const BYTE*>(value),
                      static_cast<DWORD>((wcslen(value) + 1) * sizeof(wchar_t)));
  RegCloseKey(key);
  return rc;
}

static LONG WriteDwordValue(HKEY root, const wchar_t* path, const wchar_t* name,
                            DWORD value) {
  HKEY key;
  LONG rc = RegCreateKeyExW(root, path, 0, nullptr, 0, KEY_SET_VALUE, nullptr,
                            &key, nullptr);
  if (rc != ERROR_SUCCESS) return rc;
  rc = RegSetValueExW(key, name, 0, REG_DWORD,
                      reinterpret_cast<const BYTE*>(&value), sizeof(value));
  RegCloseKey(key);
  return rc;
}

static wchar_t g_clsidPath[128];
static wchar_t g_tipNamePath[128];

static void BuildPaths() {
  // HKCU\Software\Classes\CLSID\{clsid}
  swprintf(g_clsidPath, 128,
           L"Software\\Classes\\CLSID\\{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}");
  // HKCU\Software\Microsoft\CTF\TIP\{clsid}
  swprintf(g_tipNamePath, 128,
           L"Software\\Microsoft\\CTF\\TIP\\{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}");
}

// COM 类注册（CoCreateInstance 能解析到我们的 DLL）。
// 运行时 DLL 优先用 C:\Users\Public\lingxi\lingxi-tip.dll——打包应用
// （AppContainer，如记事本）访问不了 D:\dev 的父路径链，只有 Public 这类
// 公共位置可达；exe 同目录副本仅作开发期回退。
static LONG RegisterComClass() {
  wchar_t exePath[MAX_PATH] = {};
  const wchar_t* publicDll = L"C:\\Users\\Public\\lingxi\\lingxi-tip.dll";
  if (GetFileAttributesW(publicDll) != INVALID_FILE_ATTRIBUTES) {
    lstrcpynW(exePath, publicDll, MAX_PATH);
  } else {
    if (!GetModuleFileNameW(nullptr, exePath, MAX_PATH)) return GetLastError();
    wchar_t* slash = wcsrchr(exePath, L'\\');
    if (!slash) return E_FAIL;
    wcscpy(slash + 1, L"lingxi-tip.dll");
  }

  wchar_t clsidKey[160];
  swprintf(clsidKey, 160, L"%ls\\InprocServer32", g_clsidPath);
  LONG rc = WriteStringValue(HKEY_CURRENT_USER, clsidKey, nullptr, exePath);
  if (rc != ERROR_SUCCESS) return rc;
  rc = WriteStringValue(HKEY_CURRENT_USER, clsidKey, L"ThreadingModel",
                        L"Apartment");
  wprintf(L"dll=%ls\n", exePath);
  return rc;
}

// ---------- Plan A：TSF COM API ----------

static HRESULT RegisterViaApi() {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(hr)) return hr;

  ITfInputProcessorProfiles* profiles = nullptr;
  hr = CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                        CLSCTX_INPROC_SERVER, IID_ITfInputProcessorProfiles,
                        reinterpret_cast<void**>(&profiles));
  wprintf(L"CoCreateInstance(profiles) hr=0x%08lX\n", static_cast<long>(hr));
  if (SUCCEEDED(hr)) {
    hr = profiles->Register(kTipClsid);
    wprintf(L"Register(tip) hr=0x%08lX\n", static_cast<long>(hr));
    if (SUCCEEDED(hr)) {
      HRESULT hr2 = profiles->AddLanguageProfile(
          kTipClsid, kLangZhCn, kProfileGuid, kTipName,
          static_cast<ULONG>(wcslen(kTipName)), nullptr, 0, 0);
      wprintf(L"AddLanguageProfile hr=0x%08lX\n", static_cast<long>(hr2));
    }
  }

  if (SUCCEEDED(hr)) {
    ITfCategoryMgr* catmgr = nullptr;
    HRESULT hr3 = CoCreateInstance(CLSID_TF_CategoryMgr, nullptr,
                                   CLSCTX_INPROC_SERVER, IID_ITfCategoryMgr,
                                   reinterpret_cast<void**>(&catmgr));
    wprintf(L"CoCreateInstance(categorymgr) hr=0x%08lX\n",
            static_cast<long>(hr3));
    if (SUCCEEDED(hr3)) {
      hr3 = catmgr->RegisterCategory(kTipClsid, GUID_TFCAT_TIP_KEYBOARD,
                                     kTipClsid);
      wprintf(L"RegisterCategory(keyboard) hr=0x%08lX\n",
              static_cast<long>(hr3));
      catmgr->Release();
    }
  }
  if (profiles) profiles->Release();
  CoUninitialize();
  return hr;
}

// Plan A'：新版 Mgr 接口（Vista+，"registers the text service and the profile"
// 一并完成；实测对用户进程是否可写）
static HRESULT RegisterViaMgr() {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(hr)) return hr;

  ITfInputProcessorProfiles* profiles = nullptr;
  hr = CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                        CLSCTX_INPROC_SERVER, IID_ITfInputProcessorProfiles,
                        reinterpret_cast<void**>(&profiles));
  wprintf(L"CoCreateInstance(profiles) hr=0x%08lX\n", static_cast<long>(hr));
  if (SUCCEEDED(hr)) {
    ITfInputProcessorProfileMgr* mgr = nullptr;
    hr = profiles->QueryInterface(IID_ITfInputProcessorProfileMgr,
                                  reinterpret_cast<void**>(&mgr));
    wprintf(L"QI(profilemgr) hr=0x%08lX\n", static_cast<long>(hr));
    if (SUCCEEDED(hr)) {
      hr = mgr->RegisterProfile(kTipClsid, kLangZhCn, kProfileGuid, kTipName,
                                static_cast<ULONG>(wcslen(kTipName)), nullptr,
                                0, 0, nullptr, 0, TRUE, 0);
      wprintf(L"RegisterProfile hr=0x%08lX\n", static_cast<long>(hr));
      mgr->Release();
    }
  }
  if (SUCCEEDED(hr)) {
    ITfCategoryMgr* catmgr = nullptr;
    HRESULT hr3 = CoCreateInstance(CLSID_TF_CategoryMgr, nullptr,
                                   CLSCTX_INPROC_SERVER, IID_ITfCategoryMgr,
                                   reinterpret_cast<void**>(&catmgr));
    if (SUCCEEDED(hr3)) {
      hr3 = catmgr->RegisterCategory(kTipClsid, GUID_TFCAT_TIP_KEYBOARD,
                                     kTipClsid);
      wprintf(L"RegisterCategory(keyboard) hr=0x%08lX\n",
              static_cast<long>(hr3));
      catmgr->Release();
    }
  }
  if (profiles) profiles->Release();
  CoUninitialize();
  return hr;
}

static HRESULT UnregisterViaMgr() {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(hr)) return hr;
  HRESULT hr_all = S_OK;
  ITfInputProcessorProfiles* profiles = nullptr;
  if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                 CLSCTX_INPROC_SERVER,
                                 IID_ITfInputProcessorProfiles,
                                 reinterpret_cast<void**>(&profiles)))) {
    ITfInputProcessorProfileMgr* mgr = nullptr;
    if (SUCCEEDED(profiles->QueryInterface(IID_ITfInputProcessorProfileMgr,
                                           reinterpret_cast<void**>(&mgr)))) {
      HRESULT hr2 = mgr->UnregisterProfile(kTipClsid, kLangZhCn, kProfileGuid,
                                           0);
      if (FAILED(hr2)) hr_all = hr2;
      mgr->Release();
    }
    profiles->Release();
  }
  CoUninitialize();
  return hr_all;
}

static HRESULT UnregisterViaApi() {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(hr)) return hr;
  HRESULT hr_all = S_OK;

  ITfCategoryMgr* catmgr = nullptr;
  if (SUCCEEDED(CoCreateInstance(CLSID_TF_CategoryMgr, nullptr,
                                 CLSCTX_INPROC_SERVER, IID_ITfCategoryMgr,
                                 reinterpret_cast<void**>(&catmgr)))) {
    HRESULT hr2 = catmgr->UnregisterCategory(kTipClsid,
                                             GUID_TFCAT_TIP_KEYBOARD, kTipClsid);
    if (FAILED(hr2)) hr_all = hr2;
    catmgr->Release();
  }
  ITfInputProcessorProfiles* profiles = nullptr;
  if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                 CLSCTX_INPROC_SERVER,
                                 IID_ITfInputProcessorProfiles,
                                 reinterpret_cast<void**>(&profiles)))) {
    HRESULT hr2 = profiles->RemoveLanguageProfile(kTipClsid, kLangZhCn,
                                                  kProfileGuid);
    if (FAILED(hr2)) hr_all = hr2;
    hr2 = profiles->Unregister(kTipClsid);
    if (FAILED(hr2)) hr_all = hr2;
    profiles->Release();
  }
  CoUninitialize();
  return hr_all;
}

// ---------- Plan B：HKCU CTF 键镜像（照本机现役布局） ----------

static LONG RegisterRawUser() {
  // LanguageProfile\0x0804\{profile-guid}
  wchar_t profKey[220];
  swprintf(profKey, 220,
           L"%ls\\LanguageProfile\\0x00000804\\"
           L"{e1ccb4f1-ba2b-4cf5-b998-e9685f8f682d}",
           g_tipNamePath);
  LONG rc = WriteStringValue(HKEY_CURRENT_USER, profKey, L"Description",
                             kTipName);
  if (rc != ERROR_SUCCESS) return rc;
  rc = WriteDwordValue(HKEY_CURRENT_USER, profKey, L"Enable", 1);
  if (rc != ERROR_SUCCESS) return rc;
  rc = WriteStringValue(HKEY_CURRENT_USER, profKey, L"IconFile", L"");
  if (rc != ERROR_SUCCESS) return rc;
  rc = WriteDwordValue(HKEY_CURRENT_USER, profKey, L"IconIndex", 0);
  if (rc != ERROR_SUCCESS) return rc;

  // Category\Category\{GUID_TFCAT_TIP_KEYBOARD}\{clsid}（空键即注册项）
  wchar_t catKey[220];
  swprintf(catKey, 220,
           L"%ls\\Category\\Category\\{34745C63-B2F0-4784-8B67-5E12C8701A31}\\"
           L"{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}",
           g_tipNamePath);
  HKEY key;
  rc = RegCreateKeyExW(HKEY_CURRENT_USER, catKey, 0, nullptr, 0, KEY_SET_VALUE,
                       nullptr, &key, nullptr);
  if (rc == ERROR_SUCCESS) RegCloseKey(key);
  return rc;
}

static LONG UnregisterRawUser() {
  wchar_t catKey[220];
  swprintf(catKey, 220,
           L"%ls\\Category", g_tipNamePath);
  RegDeleteTreeW(HKEY_CURRENT_USER, catKey);
  wchar_t profKey[220];
  swprintf(profKey, 220, L"%ls\\LanguageProfile", g_tipNamePath);
  RegDeleteTreeW(HKEY_CURRENT_USER, profKey);
  return ERROR_SUCCESS;
}

// ---------- 验收信号：CTF 实际枚举 ----------

static void EnumProfiles() {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(hr)) {
    wprintf(L"CoInitializeEx failed hr=0x%08lX\n", static_cast<long>(hr));
    return;
  }
  ITfInputProcessorProfiles* profiles = nullptr;
  hr = CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                        CLSCTX_INPROC_SERVER, IID_ITfInputProcessorProfiles,
                        reinterpret_cast<void**>(&profiles));
  if (FAILED(hr)) {
    wprintf(L"CoCreateInstance failed hr=0x%08lX\n", static_cast<long>(hr));
    CoUninitialize();
    return;
  }
  IEnumTfLanguageProfiles* penum = nullptr;
  hr = profiles->EnumLanguageProfiles(kLangZhCn, &penum);
  wprintf(L"EnumLanguageProfiles(0x0804) hr=0x%08lX\n", static_cast<long>(hr));
  if (SUCCEEDED(hr)) {
    bool found = false;
    TF_LANGUAGEPROFILE arr[16];
    ULONG fetched = 0;
    // 注意：IEnumXxx::Next 在"最后一批不足请求数"时返回 S_FALSE 而非 S_OK，
    // 只认 S_OK 会把最后一批（甚至唯一一批）全部漏掉。
    HRESULT hrNext;
    do {
      hrNext = penum->Next(16, arr, &fetched);
      for (ULONG i = 0; i < fetched; ++i) {
        wchar_t tip[40], prof[40];
        FormatGuid(arr[i].clsid, tip);
        FormatGuid(arr[i].guidProfile, prof);
        if (arr[i].clsid == kTipClsid) found = true;
        wprintf(L"  tip=%ls prof=%ls active=%d\n", tip, prof, arr[i].fActive);
      }
    } while (hrNext == S_OK && fetched > 0);
    penum->Release();
    wprintf(L"RESULT: %ls\n", found ? L"FOUND(ours enumerated)" : L"NOT-FOUND");
  }
  profiles->Release();
  CoUninitialize();
}

// 自检：HKCU 的 COM 类注册能否被 CoCreateInstance 解析（与 CTF 无关，
// 用于把"E_FAIL 归因于 TSF 拒写"与"我们自己注册坏了"区分开）
static void SelfTest() {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(hr)) {
    wprintf(L"CoInitializeEx hr=0x%08lX\n", static_cast<long>(hr));
    return;
  }
  ITfTextInputProcessor* tip = nullptr;
  hr = CoCreateInstance(kTipClsid, nullptr, CLSCTX_INPROC_SERVER,
                        IID_ITfTextInputProcessor,
                        reinterpret_cast<void**>(&tip));
  wprintf(L"CoCreateInstance(tip) hr=0x%08lX\n", static_cast<long>(hr));
  if (SUCCEEDED(hr)) {
    HRESULT hr2 = tip->Activate(nullptr, 0);
    wprintf(L"Activate hr=0x%08lX\n", static_cast<long>(hr2));
    tip->Deactivate();
    tip->Release();
  }
  CoUninitialize();
}

// Plan C：管理员一次性，按本机现役布局写 HKLM 完整注册（COM 类 + CTF
// TIP/Category/LanguageProfile）。输出全部写 build/register-admin.log
// （提权进程没有继承控制台）。
// Weasel Register.cpp 的官方分类清单（GUID 值取自 windows-rs；MinGW 头文件
// 缺 TFCAT 定义）。CATEGORY_OF_TIP 是"这是一个 TIP"的主分类——微软拼音的
// 注册表清单里没有它，但 Weasel（可正常工作的第三方 TIP）注册它。
static const GUID kWeaselCatGuids[] = {
    {0x534c48c1, 0x0607, 0x4098, {0xa5, 0x21, 0x4f, 0xc8, 0x99, 0xc7, 0x3e, 0x90}},  // CATEGORY_OF_TIP
    {0x34745c63, 0xb2f0, 0x4784, {0x8b, 0x67, 0x5e, 0x12, 0xc8, 0x70, 0x1a, 0x31}},  // TIP_KEYBOARD
    {0x49d2f9ce, 0x1f5e, 0x11d7, {0xa6, 0xd3, 0x00, 0x06, 0x5b, 0x84, 0x43, 0x5c}},  // TIPCAP_SECUREMODE
    {0x49d2f9cf, 0x1f5e, 0x11d7, {0xa6, 0xd3, 0x00, 0x06, 0x5b, 0x84, 0x43, 0x5c}},  // TIPCAP_UIELEMENTENABLED
    {0xccf05dd7, 0x4a87, 0x11d7, {0xa6, 0xe2, 0x00, 0x06, 0x5b, 0x84, 0x43, 0x5c}},  // TIPCAP_INPUTMODECOMPARTMENT
    {0x364215d9, 0x75bc, 0x11d7, {0xa6, 0xef, 0x00, 0x06, 0x5b, 0x84, 0x43, 0x5c}},  // TIPCAP_COMLESS
    {0x364215da, 0x75bc, 0x11d7, {0xa6, 0xef, 0x00, 0x06, 0x5b, 0x84, 0x43, 0x5c}},  // TIPCAP_WOW16
    {0x13a016df, 0x560b, 0x46cd, {0x94, 0x7a, 0x4c, 0x3a, 0xf1, 0xe0, 0xe3, 0x5d}},  // TIPCAP_IMMERSIVESUPPORT
    {0x25504fb4, 0x7bab, 0x4bc1, {0x9c, 0x69, 0xcf, 0x81, 0x89, 0x0f, 0x0e, 0xf5}},  // TIPCAP_SYSTRAYSUPPORT
    {0x9b7be3a9, 0xe8ab, 0x4d47, {0xa8, 0xfe, 0x25, 0x4f, 0xa4, 0x23, 0x43, 0x6d}},  // PROP_AUDIODATA
    {0x7c6a82ae, 0xb0d7, 0x4f14, {0xa7, 0x45, 0x14, 0xf2, 0x8b, 0x00, 0x9d, 0x61}},  // PROP_INKDATA
    {0x565fb8d8, 0x6bd4, 0x4ca1, {0xb2, 0x23, 0x0f, 0x2c, 0xcb, 0x8f, 0x4f, 0x96}},  // PROPSTYLE_STATIC
    {0x046b8c80, 0x1647, 0x40f7, {0x9b, 0x21, 0xb9, 0x3b, 0x81, 0xaa, 0xbc, 0x1b}},  // DISPLAYATTRIBUTEPROVIDER
    {0xb95f181b, 0xea4c, 0x4af1, {0x80, 0x56, 0x7c, 0x32, 0x1a, 0xbb, 0xb0, 0x91}},  // DISPLAYATTRIBUTEPROPERTY
    {0x0004a1d8, 0xd7fc, 0x44bd, {0x98, 0xfc, 0xda, 0xd2, 0xfc, 0x80, 0x53, 0xca}},  // 自身 CLSID 自分类
};

// 运行时 DLL 位置：Public 副本优先（AppContainer 可达），exe 同目录兜底
static const wchar_t* kPublicDll = L"C:\\Users\\Public\\lingxi\\lingxi-tip.dll";

static int RegisterViaHklm() {
  char logPath[MAX_PATH];
  GetModuleFileNameA(nullptr, logPath, MAX_PATH);
  char* slash = strrchr(logPath, '\\');
  if (slash) strcpy(slash + 1, "register-admin.log");
  FILE* log = fopen(logPath, "w");

  auto logf = [&](const char* fmt, auto... args) {
    if (log) fprintf(log, fmt, args...);
    printf(fmt, args...);
  };
  auto logw = [&](const wchar_t* fmt, auto... args) {
    if (log) fwprintf(log, fmt, args...);
    wprintf(fmt, args...);
  };

  // DLL 路径：Public 副本优先
  wchar_t dllPath[MAX_PATH] = {};
  if (GetFileAttributesW(kPublicDll) != INVALID_FILE_ATTRIBUTES) {
    lstrcpynW(dllPath, kPublicDll, MAX_PATH);
  } else {
    if (!GetModuleFileNameW(nullptr, dllPath, MAX_PATH)) return 1;
    wchar_t* wslash = wcsrchr(dllPath, L'\\');
    if (!wslash) return 1;
    wcscpy(wslash + 1, L"lingxi-tip.dll");
  }

  // ① COM 类（Weasel RegisterServer 同款）：CLSID 键默认值 = 描述串，
  //    InprocServer32 = DLL 全路径 + ThreadingModel=Apartment
  wchar_t clsidKey[160];
  swprintf(clsidKey, 160,
           L"Software\\Classes\\CLSID\\"
           L"{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}");
  LONG rc = WriteStringValue(HKEY_LOCAL_MACHINE, clsidKey, nullptr, kTipName);
  logw(L"clsid desc rc=%ld\n", rc);
  wchar_t inprocKey[200];
  swprintf(inprocKey, 200, L"%ls\\InprocServer32", clsidKey);
  rc = WriteStringValue(HKEY_LOCAL_MACHINE, inprocKey, nullptr, dllPath);
  WriteStringValue(HKEY_LOCAL_MACHINE, inprocKey, L"ThreadingModel",
                   L"Apartment");
  logw(L"inprocserver32 rc=%ld dll=%ls\n", rc, dllPath);
  if (rc != ERROR_SUCCESS) {
    logf("HINT: need admin (UAC)\n");
    if (log) fclose(log);
    return 1;
  }

  // ②-前置：复刻 Weasel 0.17.4 的**实测配方**（对照实验定案：它在本机
  //    能收键、能进名单）——System32 部署 + Weasel 全分类清单（含两个
  //    文档外私有 GUID）
  CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  {
    // DLL 部署到可信位置 System32（Weasel 同款）
    wchar_t sys32[MAX_PATH] = {};
    GetSystemDirectoryW(sys32, MAX_PATH);
    wchar_t dst[MAX_PATH];
    swprintf(dst, MAX_PATH, L"%ls\\lingxi-tip.dll", sys32);
    if (CopyFileW(dllPath, dst, FALSE)) {
      lstrcpynW(dllPath, dst, MAX_PATH);  // 后续 InprocServer32 指向 System32
      logf("deployed to system32 OK\n");
      // ①块写的是旧路径——重写 InprocServer32 到 System32
      wchar_t inprocKey[200];
      swprintf(inprocKey, 200,
               L"Software\\Classes\\CLSID\\"
               L"{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}\\InprocServer32");
      WriteStringValue(HKEY_LOCAL_MACHINE, inprocKey, nullptr, dllPath);
    } else {
      logf("deploy to system32 FAILED err=%lu\n", GetLastError());
    }

    ITfCategoryMgr* cm = nullptr;
    if (SUCCEEDED(CoCreateInstance(CLSID_TF_CategoryMgr, nullptr,
                                   CLSCTX_INPROC_SERVER, IID_ITfCategoryMgr,
                                   reinterpret_cast<void**>(&cm)))) {
      // 先清（历次清单并集）
      static const GUID kAll[] = {
          {0x534c48c1, 0x0607, 0x4098, {0xa5, 0x21, 0x4f, 0xc8, 0x99, 0xc7, 0x3e, 0x90}},
          {0x49d2f9ce, 0x1f5e, 0x11d7, {0xa6, 0xd3, 0x00, 0x06, 0x5b, 0x84, 0x43, 0x5c}},
          {0x49d2f9cf, 0x1f5e, 0x11d7, {0xa6, 0xd3, 0x00, 0x06, 0x5b, 0x84, 0x43, 0x5c}},
          {0xccf05dd7, 0x4a87, 0x11d7, {0xa6, 0xe2, 0x00, 0x06, 0x5b, 0x84, 0x43, 0x5c}},
          {0x364215d9, 0x75bc, 0x11d7, {0xa6, 0xef, 0x00, 0x06, 0x5b, 0x84, 0x43, 0x5c}},
          {0x364215da, 0x75bc, 0x11d7, {0xa6, 0xef, 0x00, 0x06, 0x5b, 0x84, 0x43, 0x5c}},
          {0x13a016df, 0x560b, 0x46cd, {0x94, 0x7a, 0x4c, 0x3a, 0xf1, 0xe0, 0xe3, 0x5d}},
          {0x25504fb4, 0x7bab, 0x4bc1, {0x9c, 0x69, 0xcf, 0x81, 0x89, 0x0f, 0x0e, 0xf5}},
          {0x9b7be3a9, 0xe8ab, 0x4d47, {0xa8, 0xfe, 0x25, 0x4f, 0xa4, 0x23, 0x43, 0x6d}},
          {0x7c6a82ae, 0xb0d7, 0x4f14, {0xa7, 0x45, 0x14, 0xf2, 0x8b, 0x00, 0x9d, 0x61}},
          {0x565fb8d8, 0x6bd4, 0x4ca1, {0xb2, 0x23, 0x0f, 0x2c, 0xcb, 0x8f, 0x4f, 0x96}},
          {0x046b8c80, 0x1647, 0x40f7, {0x9b, 0x21, 0xb9, 0x3b, 0x81, 0xaa, 0xbc, 0x1b}},
          {0xb95f181b, 0xea4c, 0x4af1, {0x80, 0x56, 0x7c, 0x32, 0x1a, 0xbb, 0xb0, 0x91}},
          {0x3af314a2, 0xd79f, 0x4b1b, {0x99, 0x92, 0x15, 0x08, 0x6d, 0x33, 0x9b, 0x05}},
          {0x74769ee9, 0x4a66, 0x4f9d, {0x90, 0xd6, 0xbf, 0x8b, 0x7c, 0x3e, 0xb4, 0x61}},
          {0x24af3031, 0x852d, 0x40a2, {0xbc, 0x09, 0x89, 0x92, 0x89, 0x8c, 0xe7, 0x22}},
          {0x85f9794b, 0x4d19, 0x40d8, {0x88, 0x64, 0x4e, 0x74, 0x73, 0x71, 0xa6, 0x6d}},
          {0x0004a1d8, 0xd7fc, 0x44bd, {0x98, 0xfc, 0xda, 0xd2, 0xfc, 0x80, 0x53, 0xca}},
      };
      for (const GUID& g : kAll)
        cm->UnregisterCategory(kTipClsid, g, kTipClsid);
      // Weasel 的 17 个（实测配方）
      int ok = 0;
      for (const GUID& g : kAll)
        if (SUCCEEDED(cm->RegisterCategory(kTipClsid, g, kTipClsid))) ok++;
      logf("weasel-recipe categories %d/17\n", ok);
      cm->Release();
    }
  }

  // ② 官方注册序列（Weasel RegisterProfiles/RegisterCategories 同款）：
  //    手工镜像的注册表能过枚举/切换器，但线程激活不认——必须走 API
  CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  ITfInputProcessorProfiles* pf = nullptr;
  if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                 CLSCTX_INPROC_SERVER,
                                 IID_ITfInputProcessorProfiles,
                                 reinterpret_cast<void**>(&pf)))) {
    ITfInputProcessorProfileMgr* mgr = nullptr;
    if (SUCCEEDED(pf->QueryInterface(IID_ITfInputProcessorProfileMgr,
                                     reinterpret_cast<void**>(&mgr)))) {
      // RegisterProfile：desc + icon=DLL 路径 + 默认启用；hklsubstitute=NULL
      //（Weasel 同款——按键翻译由 TIP 自理，不依赖替代布局）
      HRESULT hr = mgr->RegisterProfile(
          kTipClsid, kLangZhCn, kProfileGuid, kTipName,
          static_cast<ULONG>(wcslen(kTipName)), dllPath,
          static_cast<ULONG>(wcslen(dllPath)), 0, nullptr, 0, TRUE, 0);
      logw(L"RegisterProfile hr=0x%08lx\n", (long)hr);
      mgr->Release();
    }
    ITfCategoryMgr* catmgr = nullptr;
    if (SUCCEEDED(CoCreateInstance(CLSID_TF_CategoryMgr, nullptr,
                                   CLSCTX_INPROC_SERVER, IID_ITfCategoryMgr,
                                   reinterpret_cast<void**>(&catmgr)))) {
      // 分类已在 ②-前置 按微软清单注册（验证器对齐），此处不再叠加
      catmgr->Release();
    }
    HRESULT he = pf->EnableLanguageProfile(kTipClsid, kLangZhCn, kProfileGuid,
                                           TRUE);
    logw(L"EnableLanguageProfile hr=0x%08lx\n", (long)he);
    pf->Release();
  } else {
    logf("FATAL: CoCreateInstance(profiles) failed\n");
  }
  CoUninitialize();

  // ③ 档案值形状归一（对照微软五笔/拼音的实测形状——Set-WinUserLanguageList
  //    的验证器按系统 IME 形状校验，缺 Display Description/IconFile 或
  //    Enable 形状不对会被静默丢弃）：
  //    Description(REG_SZ) / Display Description(REG_EXPAND_SZ) /
  //    Enable=0(REG_DWORD, 机器默认关+用户态启用) /
  //    IconFile(REG_EXPAND_SZ, 共享 IME 图标库) / IconIndex=0
  {
    wchar_t profKey[220];
    swprintf(profKey, 220,
             L"Software\\Microsoft\\CTF\\TIP\\"
             L"{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}\\LanguageProfile\\"
             L"0x00000804\\{e1ccb4f1-ba2b-4cf5-b998-e9685f8f682d}");
    LONG r1 = WriteStringValue(HKEY_LOCAL_MACHINE, profKey, L"Description",
                               kTipName);
    LONG r2 = WriteStringValue(HKEY_LOCAL_MACHINE, profKey,
                               L"Display Description", kTipName,
                               REG_EXPAND_SZ);
    WriteDwordValue(HKEY_LOCAL_MACHINE, profKey, L"Enable", 0);
    LONG r3 = WriteStringValue(
        HKEY_LOCAL_MACHINE, profKey, L"IconFile",
        L"%SystemRoot%\\system32\\InputMethod\\Shared\\ResourceDll.dll",
        REG_EXPAND_SZ);
    WriteDwordValue(HKEY_LOCAL_MACHINE, profKey, L"IconIndex", 0);
    logf("shape-normalize desc=%ld dispdesc=%ld iconfile=%ld\n", r1, r2, r3);
  }

  // ④ Weasel 精确形状尾调：档案值逐位对齐 + 0x1404 镜像档案
  //    （对照实验：它的 Description=小狼毫/IconFile=自身DLL(REG_SZ)/
  //    Enable=0/无 Display Description；档案注册 langid=0x1404）
  {
    wchar_t profKey[220];
    swprintf(profKey, 220,
             L"Software\\Microsoft\\CTF\\TIP\\"
             L"{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}\\LanguageProfile\\"
             L"0x00000804\\{e1ccb4f1-ba2b-4cf5-b998-e9685f8f682d}");
    HKEY hk;
    if (RegOpenKeyExW(HKEY_LOCAL_MACHINE, profKey, 0, KEY_SET_VALUE, &hk) ==
        ERROR_SUCCESS) {
      RegDeleteValueW(hk, L"Display Description");
      RegCloseKey(hk);
    }
    WriteStringValue(HKEY_LOCAL_MACHINE, profKey, L"IconFile", dllPath);
    WriteDwordValue(HKEY_LOCAL_MACHINE, profKey, L"Enable", 0);
    // CLSID 默认值改 ASCII 名（Weasel 同款）
    WriteStringValue(HKEY_LOCAL_MACHINE,
                     L"Software\\Classes\\CLSID\\"
                     L"{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}",
                     nullptr, L"lingxi");
    // 0x1404 镜像档案（Weasel 的注册 langid——验证器怪癖假设）
    ITfInputProcessorProfiles* pf2 = nullptr;
    if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                   CLSCTX_INPROC_SERVER,
                                   IID_ITfInputProcessorProfiles,
                                   reinterpret_cast<void**>(&pf2)))) {
      ITfInputProcessorProfileMgr* mgr2 = nullptr;
      if (SUCCEEDED(pf2->QueryInterface(IID_ITfInputProcessorProfileMgr,
                                        reinterpret_cast<void**>(&mgr2)))) {
        HRESULT hz = mgr2->RegisterProfile(
            kTipClsid, 0x1404, kProfileGuid, kTipName,
            static_cast<ULONG>(wcslen(kTipName)), dllPath,
            static_cast<ULONG>(wcslen(dllPath)), 0, nullptr, 0, TRUE, 0);
        logf("RegisterProfile(0x1404) hr=0x%08lx\n", (long)hz);
        mgr2->Release();
      }
      pf2->Release();
    }
  }

  // 自证：枚举里应当能看到我们了
  EnumProfiles();
  if (log) {
    fprintf(log, "done\n");
    fclose(log);
  }
  return 0;
}

// 写读回环探针：同一进程内写 HKCU 键再读回。若读回成功而 reg.exe 看不见，
// 即沙箱对注册表写做了虚拟化（进程外不可见）。
static void Probe() {
  const wchar_t* path =
      L"Software\\Classes\\CLSID\\{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}\\"
      L"InprocServer32";
  HKEY key;
  LONG rc = RegCreateKeyExW(HKEY_CURRENT_USER, path, 0, nullptr, 0,
                            KEY_SET_VALUE | KEY_QUERY_VALUE, nullptr, &key,
                            nullptr);
  printf("create rc=%ld\n", rc);
  if (rc != ERROR_SUCCESS) return;
  const wchar_t* val = L"probe-value";
  rc = RegSetValueExW(key, nullptr, 0, REG_SZ,
                      reinterpret_cast<const BYTE*>(val),
                      static_cast<DWORD>((wcslen(val) + 1) * sizeof(wchar_t)));
  printf("set rc=%ld\n", rc);
  wchar_t buf[MAX_PATH] = {};
  DWORD cb = sizeof(buf);
  rc = RegGetValueW(HKEY_CURRENT_USER, path, nullptr, RRF_RT_REG_SZ, nullptr,
                    buf, &cb);
  wprintf(L"get rc=%ld value=%ls\n", rc, buf);
  RegCloseKey(key);
}

// 重启输入服务：ctfmon/TextInputHost 的内存态 TIP 表在登录时构建，
// 之后的注册变更（尤其官方 RegisterProfile）不会刷新它们——杀掉后秒级
// 自动重生，重建干净表。ctfmon 为受保护进程，普通权限 taskkill 会被拒。
static void RestartInput() {
  system("taskkill /f /im TextInputHost.exe 2>nul");
  system("taskkill /f /im ctfmon.exe 2>nul");
  Sleep(3000);
  system("tasklist | findstr /i \"ctfmon TextInputHost\"");
}

// register-admin 的对称清理（同样需管理员）
static int UnregisterViaHklm() {
  RegDeleteTreeW(HKEY_LOCAL_MACHINE,
                 L"Software\\Classes\\CLSID\\"
                 L"{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}");
  RegDeleteTreeW(HKEY_LOCAL_MACHINE,
                 L"Software\\Microsoft\\CTF\\TIP\\"
                 L"{0004a1d8-d7fc-44bd-98fc-dad2fc8053ca}");
  printf("hklm unregister done\n");
  EnumProfiles();
  return 0;
}

// 启用语言档案（HKLM 注册完成后若枚举不到，先补启用这一步）
static void EnableProfile() {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(hr)) return;
  ITfInputProcessorProfiles* profiles = nullptr;
  if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                 CLSCTX_INPROC_SERVER,
                                 IID_ITfInputProcessorProfiles,
                                 reinterpret_cast<void**>(&profiles)))) {
    BOOL enabled = FALSE;
    HRESULT hr0 = profiles->IsEnabledLanguageProfile(kTipClsid, kLangZhCn,
                                                     kProfileGuid, &enabled);
    wprintf(L"IsEnabled hr=0x%08lX enabled=%d\n", static_cast<long>(hr0),
            static_cast<int>(enabled));
    HRESULT hr1 = profiles->EnableLanguageProfile(kTipClsid, kLangZhCn,
                                                  kProfileGuid, TRUE);
    wprintf(L"EnableLanguageProfile hr=0x%08lX\n", static_cast<long>(hr1));
    enabled = FALSE;
    hr0 = profiles->IsEnabledLanguageProfile(kTipClsid, kLangZhCn,
                                             kProfileGuid, &enabled);
    wprintf(L"IsEnabled hr=0x%08lX enabled=%d\n", static_cast<long>(hr0),
            static_cast<int>(enabled));
    profiles->Release();
  }
  CoUninitialize();
}

// 程序化切换当前会话活动输入法到灵犀拼音（等价于用户在切换器里选中它；
// Win+Space 可切回）
static void ActivateProfile() {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(hr)) return;
  ITfInputProcessorProfiles* profiles = nullptr;
  if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                 CLSCTX_INPROC_SERVER,
                                 IID_ITfInputProcessorProfiles,
                                 reinterpret_cast<void**>(&profiles)))) {
    ITfInputProcessorProfileMgr* mgr = nullptr;
    if (SUCCEEDED(profiles->QueryInterface(IID_ITfInputProcessorProfileMgr,
                                           reinterpret_cast<void**>(&mgr)))) {
      HRESULT hr1 = mgr->ActivateProfile(TF_PROFILETYPE_INPUTPROCESSOR,
                                         kLangZhCn, kTipClsid, kProfileGuid,
                                         reinterpret_cast<HKL>(
                                             static_cast<ULONG_PTR>(0x08040804)),
                                         0);
      wprintf(L"ActivateProfile hr=0x%08lX\n", static_cast<long>(hr1));
      mgr->Release();
    }
    profiles->Release();
  }
  CoUninitialize();
}

// COM 路线注册分类（若 HKLM 拒写则 E_FAIL/E_ACCESSDENIED，走 register-admin）
static void RegisterCategoriesCom() {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(hr)) return;
  ITfCategoryMgr* catmgr = nullptr;
  hr = CoCreateInstance(CLSID_TF_CategoryMgr, nullptr, CLSCTX_INPROC_SERVER,
                        IID_ITfCategoryMgr, reinterpret_cast<void**>(&catmgr));
  wprintf(L"CoCreateInstance(categorymgr) hr=0x%08lX\n", static_cast<long>(hr));
  if (SUCCEEDED(hr)) {
    for (const wchar_t* s : kCategoryGuidStrs) {
      GUID cat;
      if (FAILED(CLSIDFromString(s, &cat))) continue;
      HRESULT hr2 = catmgr->RegisterCategory(kTipClsid, cat, kTipClsid);
      wprintf(L"  %ls hr=0x%08lX\n", s, static_cast<long>(hr2));
    }
    catmgr->Release();
  }
  CoUninitialize();
}

// 事件强刷：开关一次档案，触发 ITfInputProcessorProfileEventSink 通知，
// 让 TextInputHost 重建输入法列表（裸注册表写入不产生事件，切换器会一直陈旧）
static void Nudge() {
  HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  if (FAILED(hr)) return;
  ITfInputProcessorProfiles* profiles = nullptr;
  if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                 CLSCTX_INPROC_SERVER,
                                 IID_ITfInputProcessorProfiles,
                                 reinterpret_cast<void**>(&profiles)))) {
    HRESULT h1 = profiles->EnableLanguageProfile(kTipClsid, kLangZhCn,
                                                 kProfileGuid, FALSE);
    HRESULT h2 = profiles->EnableLanguageProfile(kTipClsid, kLangZhCn,
                                                 kProfileGuid, TRUE);
    wprintf(L"nudge: disable=0x%08lX enable=0x%08lX\n", static_cast<long>(h1),
            static_cast<long>(h2));
    profiles->Release();
  }
  CoUninitialize();
}

int main(int argc, char** argv) {
  BuildPaths();
  const char* mode = argc > 1 ? argv[1] : "";
  if (!strcmp(mode, "register")) {
    LONG rc = RegisterComClass();
    wprintf(L"RegisterComClass rc=%ld\n", rc);
    HRESULT hr = RegisterViaApi();
    wprintf(L"RegisterViaApi hr=0x%08lX\n", static_cast<long>(hr));
    EnumProfiles();
  } else if (!strcmp(mode, "unregister")) {
    UnregisterViaApi();
    RegDeleteTreeW(HKEY_CURRENT_USER, g_clsidPath);
    wprintf(L"unregister done\n");
  } else if (!strcmp(mode, "raw-user")) {
    LONG rc = RegisterComClass();
    wprintf(L"RegisterComClass rc=%ld\n", rc);
    rc = RegisterRawUser();
    wprintf(L"RegisterRawUser rc=%ld\n", rc);
    EnumProfiles();
  } else if (!strcmp(mode, "raw-user-clean")) {
    UnregisterRawUser();
    RegDeleteTreeW(HKEY_CURRENT_USER, g_clsidPath);
    wprintf(L"raw-user-clean done\n");
  } else if (!strcmp(mode, "mgr-register")) {
    LONG rc = RegisterComClass();
    wprintf(L"RegisterComClass rc=%ld\n", rc);
    HRESULT hr = RegisterViaMgr();
    wprintf(L"RegisterViaMgr hr=0x%08lX\n", static_cast<long>(hr));
    EnumProfiles();
  } else if (!strcmp(mode, "mgr-unregister")) {
    UnregisterViaMgr();
    RegDeleteTreeW(HKEY_CURRENT_USER, g_clsidPath);
    wprintf(L"mgr-unregister done\n");
  } else if (!strcmp(mode, "enum")) {
    EnumProfiles();
  } else if (!strcmp(mode, "selftest")) {
    SelfTest();
  } else if (!strcmp(mode, "enable")) {
    EnableProfile();
  } else if (!strcmp(mode, "enabledefault")) {
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    char lg[MAX_PATH];
    GetModuleFileNameA(nullptr, lg, MAX_PATH);
    char* s = strrchr(lg, '\\');
    if (s) strcpy(s + 1, "enabledefault.log");
    FILE* f = fopen(lg, "w");
    ITfInputProcessorProfiles* profiles = nullptr;
    if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                   CLSCTX_INPROC_SERVER,
                                   IID_ITfInputProcessorProfiles,
                                   reinterpret_cast<void**>(&profiles)))) {
      // Weasel 安装器同款: 机器级默认启用——正式安装的收尾一步, 缺它
      // 添加验证/线程分发都把我们当半安装状态
      HRESULT h1 = profiles->EnableLanguageProfileByDefault(
          kTipClsid, kLangZhCn, kProfileGuid, TRUE);
      wprintf(L"EnableLanguageProfileByDefault hr=0x%08lX\n",
              static_cast<long>(h1));
      if (f) fprintf(f, "EnableLanguageProfileByDefault hr=0x%08lx\n",
                     (long)h1);
      HRESULT h2 = profiles->EnableLanguageProfile(kTipClsid, kLangZhCn,
                                                   kProfileGuid, TRUE);
      wprintf(L"EnableLanguageProfile hr=0x%08lX\n", static_cast<long>(h2));
      if (f) fprintf(f, "EnableLanguageProfile hr=0x%08lx\n", (long)h2);
      profiles->Release();
    } else if (f) {
      fprintf(f, "CoCreate(profiles) FAILED\n");
    }
    if (f) fclose(f);
    CoUninitialize();
  } else if (!strcmp(mode, "enumip")) {
    // 老枚举(Add 验证器的判据源嫌疑): EnumInputProcessorInfo = 已注册 TIP
    // 类目录 + 默认档案查询
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    ITfInputProcessorProfiles* profiles = nullptr;
    if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                   CLSCTX_INPROC_SERVER,
                                   IID_ITfInputProcessorProfiles,
                                   reinterpret_cast<void**>(&profiles)))) {
      IEnumGUID* penum = nullptr;
      HRESULT hr = profiles->EnumInputProcessorInfo(&penum);
      wprintf(L"EnumInputProcessorInfo hr=0x%08lX\n", static_cast<long>(hr));
      if (SUCCEEDED(hr) && penum) {
        GUID arr[32];
        ULONG fetched = 0;
        bool found = false;
        HRESULT hrN;
        do {
          hrN = penum->Next(32, arr, &fetched);
          for (ULONG i = 0; i < fetched; ++i) {
            wchar_t c[40];
            FormatGuid(arr[i], c);
            if (arr[i] == kTipClsid) found = true;
            wprintf(L"  clsid=%ls\n", c);
          }
        } while (hrN == S_OK && fetched > 0);
        penum->Release();
        wprintf(L"RESULT: %ls\n",
                found ? L"FOUND-IN-ENUMIP" : L"NOT-IN-ENUMIP");
      }
      // 默认档案（名单/Add 判据的另一嫌疑）
      CLSID dcls = {};
      GUID dprof = {};
      HRESULT hd = profiles->GetDefaultLanguageProfile(
          0x0804, GUID_TFCAT_TIP_KEYBOARD, &dcls, &dprof);
      wchar_t dc[40], dg[40];
      FormatGuid(dcls, dc);
      FormatGuid(dprof, dg);
      wprintf(L"GetDefaultLanguageProfile hr=0x%08lX clsid=%ls prof=%ls\n",
              static_cast<long>(hd), dc, dg);
      profiles->Release();
    }
    CoUninitialize();
  } else if (!strcmp(mode, "enummgr")) {
    // 第三条枚举路: ProfileMgr::EnumProfiles——Set-WinUserLanguageList
    // 持久化过滤的判据源嫌疑(Add 不抛异常、Set 静默丢条目)
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    ITfInputProcessorProfiles* profiles = nullptr;
    if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                   CLSCTX_INPROC_SERVER,
                                   IID_ITfInputProcessorProfiles,
                                   reinterpret_cast<void**>(&profiles)))) {
      ITfInputProcessorProfileMgr* mgr = nullptr;
      if (SUCCEEDED(profiles->QueryInterface(IID_ITfInputProcessorProfileMgr,
                                             reinterpret_cast<void**>(&mgr)))) {
        IEnumTfInputProcessorProfiles* penum = nullptr;
        HRESULT hr = mgr->EnumProfiles(0x0804, &penum);
        wprintf(L"EnumProfiles(0x0804) hr=0x%08lX\n", static_cast<long>(hr));
        if (SUCCEEDED(hr) && penum) {
          TF_INPUTPROCESSORPROFILE arr[16];
          ULONG fetched = 0;
          bool found = false;
          HRESULT hrN;
          do {
            hrN = penum->Next(16, arr, &fetched);
            for (ULONG i = 0; i < fetched; ++i) {
              wchar_t c[40], g[40];
              FormatGuid(arr[i].clsid, c);
              FormatGuid(arr[i].guidProfile, g);
              if (arr[i].clsid == kTipClsid) found = true;
            wprintf(L"  type=%u lang=0x%04x clsid=%ls prof=%ls caps=0x%x "
                    L"flags=0x%x hkl=%p hklSub=%p\n",
                    arr[i].dwProfileType, arr[i].langid, c, g, arr[i].dwCaps,
                    arr[i].dwFlags, arr[i].hkl, arr[i].hklSubstitute);
            }
          } while (hrN == S_OK && fetched > 0);
          penum->Release();
          wprintf(L"RESULT: %ls\n",
                  found ? L"FOUND-IN-ENUMMGR" : L"NOT-IN-ENUMMGR");
        }
        mgr->Release();
      }
      profiles->Release();
    }
    CoUninitialize();
  } else if (!strcmp(mode, "activate")) {
    ActivateProfile();
  } else if (!strcmp(mode, "getactive")) {
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    ITfInputProcessorProfiles* profiles = nullptr;
    if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                   CLSCTX_INPROC_SERVER,
                                   IID_ITfInputProcessorProfiles,
                                   reinterpret_cast<void**>(&profiles)))) {
      ITfInputProcessorProfileMgr* mgr = nullptr;
      if (SUCCEEDED(profiles->QueryInterface(IID_ITfInputProcessorProfileMgr,
                                             reinterpret_cast<void**>(&mgr)))) {
        TF_INPUTPROCESSORPROFILE prof{};
        HRESULT hr = mgr->GetActiveProfile(GUID_TFCAT_TIP_KEYBOARD, &prof);
        wprintf(L"GetActiveProfile hr=0x%08lX type=%u lang=0x%04x\n",
                static_cast<long>(hr), (unsigned)prof.dwProfileType,
                (unsigned)prof.langid);
        wchar_t cls[40], gp[40];
        FormatGuid(prof.clsid, cls);
        FormatGuid(prof.guidProfile, gp);
        wprintf(L"  active clsid=%ls profile=%ls hkl=%p hklSub=%p\n", cls, gp,
                prof.hkl, prof.hklSubstitute);
        wprintf(L"RESULT: %ls\n",
                prof.clsid == kTipClsid ? L"OURS-ACTIVE" : L"OTHER-ACTIVE");
        mgr->Release();
      }
      profiles->Release();
    }
    CoUninitialize();
  } else if (!strcmp(mode, "cats")) {
    RegisterCategoriesCom();
  } else if (!strcmp(mode, "subhk")) {
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    ITfInputProcessorProfiles* profiles = nullptr;
    if (SUCCEEDED(CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr,
                                   CLSCTX_INPROC_SERVER,
                                   IID_ITfInputProcessorProfiles,
                                   reinterpret_cast<void**>(&profiles)))) {
      // 替代键盘布局 = 中文(简体)美式键盘 HKL(0x08040804)——按键翻译成字符
      // 靠它; 缺失时 TIP 激活后按键无 WM_CHAR("没法打字")
      HRESULT h1 = profiles->SubstituteKeyboardLayout(kTipClsid, kLangZhCn,
                                                      kProfileGuid,
                                                      reinterpret_cast<HKL>(
                                                          static_cast<ULONG_PTR>(
                                                              0x08040804)));
      wprintf(L"SubstituteKeyboardLayout(0x08040804) hr=0x%08lX\n",
              static_cast<long>(h1));
      profiles->Release();
    }
    CoUninitialize();
  } else if (!strcmp(mode, "nudge")) {
    Nudge();
  } else if (!strcmp(mode, "probe")) {
    Probe();
  } else if (!strcmp(mode, "register-admin")) {
    return RegisterViaHklm();
  } else if (!strcmp(mode, "restart-input")) {
    RestartInput();
  } else if (!strcmp(mode, "unregister-admin")) {
    return UnregisterViaHklm();
  } else {
    wprintf(L"usage: regtip <register|unregister|mgr-register|mgr-unregister|"
            L"enum|selftest|probe|raw-user|raw-user-clean|register-admin|"
            L"unregister-admin|cats|nudge|enable|activate>\n");
    return 2;
  }
  return 0;
}
