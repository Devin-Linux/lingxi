// MinGW 的 msctf.h 缺语言栏接口（ITfLangBarItem*）声明。此处按 windows-rs
// （微软 Win32 元数据机器生成）的 vtable 顺序补声明——**顺序与签名不得改动**，
// 错位即宿主进程内崩溃（TIP 崩溃连坐宿主）。IID 取值同 windows-rs。
// 接口名一律加 Ext 后缀，规避与 msctf.h 潜在前向声明的冲突。
#pragma once
#include <windows.h>
#include <oleauto.h>

struct ITfMenuExt;
struct IEnumTfLangBarItemsExt;

// TF_LANGBARITEMINFO：clsidService/guidItem/dwStyle/ulSort/szDescription[32]
struct TF_LANGBARITEMINFO_EXT {
  GUID clsidService;
  GUID guidItem;
  DWORD dwStyle;
  ULONG ulSort;
  WCHAR szDescription[32];
};

// TfLBIClick：TF_LBI_CLK_RIGHT=1 / TF_LBI_CLK_LEFT=2
typedef DWORD TfLBIClickExt;
#define TF_LBI_CLK_RIGHT 1
#define TF_LBI_CLK_LEFT 2

// dwStyle 行为旗标（TF_LBI_STYLE_*，win32metadata 数值）
#define TF_LBI_STYLE_HIDDENSTATUSCONTROL 0x00000001
#define TF_LBI_STYLE_SHOWNINTRAY 0x00000002
#define TF_LBI_STYLE_HIDEONNOOTHERITEMS 0x00000004
#define TF_LBI_STYLE_SHOWNINTRAYONLY 0x00000008
#define TF_LBI_STYLE_HIDDENBYDEFAULT 0x00000010
#define TF_LBI_STYLE_TEXTCOLORICON 0x00000020
#define TF_LBI_STYLE_BTN_BUTTON 0x00010000
#define TF_LBI_STYLE_BTN_MENU 0x00020000
#define TF_LBI_STYLE_BTN_TOGGLE 0x00040000

// ITfLangBarItem：GetInfo/GetStatus/Show/GetTooltipString
struct ITfLangBarItemExt : public IUnknown {
  virtual HRESULT STDMETHODCALLTYPE GetInfo(TF_LANGBARITEMINFO_EXT* pinfo) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetStatus(DWORD* pdwStatus) = 0;
  virtual HRESULT STDMETHODCALLTYPE Show(BOOL fShow) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetTooltipString(BSTR* pbstrTooltip) = 0;
};

// ITfLangBarItemButton：+ OnClick/InitMenu/OnMenuSelect/GetIcon/GetText
struct ITfLangBarItemButtonExt : public ITfLangBarItemExt {
  virtual HRESULT STDMETHODCALLTYPE OnClick(TfLBIClickExt click, POINT pt,
                                            const RECT* prcArea) = 0;
  virtual HRESULT STDMETHODCALLTYPE InitMenu(ITfMenuExt* pMenu) = 0;
  virtual HRESULT STDMETHODCALLTYPE OnMenuSelect(UINT wID) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetIcon(HICON* phIcon) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetText(BSTR* pbstrText) = 0;
};

// ITfMenu：AddMenuItem
struct ITfMenuExt : public IUnknown {
  virtual HRESULT STDMETHODCALLTYPE AddMenuItem(UINT uID, DWORD dwFlags,
                                                HBITMAP hbmp, HBITMAP hbmpMask,
                                                const WCHAR* pch, ULONG cch,
                                                ITfMenuExt** ppmenu) = 0;
};

// ITfLangBarItemMgr：12 方法，顺序按 vtable
struct ITfLangBarItemMgrExt : public IUnknown {
  virtual HRESULT STDMETHODCALLTYPE EnumItems(IEnumTfLangBarItemsExt** ppEnum) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetItem(const GUID* rguid,
                                            ITfLangBarItemExt** ppItem) = 0;
  virtual HRESULT STDMETHODCALLTYPE AddItem(ITfLangBarItemExt* punk) = 0;
  virtual HRESULT STDMETHODCALLTYPE RemoveItem(ITfLangBarItemExt* punk) = 0;
  virtual HRESULT STDMETHODCALLTYPE AdviseItemSink(IUnknown* punk,
                                                   DWORD* pdwCookie,
                                                   const GUID* rguidItem) = 0;
  virtual HRESULT STDMETHODCALLTYPE UnadviseItemSink(DWORD dwCookie) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetItemFloatingRect(DWORD dwThreadId,
                                                        const GUID* rguid,
                                                        RECT* prc) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetItemsStatus(ULONG ulCount,
                                                   const GUID* prgguid,
                                                   DWORD* pdwStatus) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetItemNum(ULONG* pulCount) = 0;
  virtual HRESULT STDMETHODCALLTYPE GetItems(ULONG ulCount,
                                             ITfLangBarItemExt** ppItem,
                                             TF_LANGBARITEMINFO_EXT* pInfo,
                                             DWORD* pdwStatus,
                                             ULONG* pcFetched) = 0;
  virtual HRESULT STDMETHODCALLTYPE AdviseItemsSink(ULONG ulCount,
                                                    IUnknown* const* ppunk,
                                                    const GUID* pguidItem,
                                                    DWORD* pdwCookie) = 0;
  virtual HRESULT STDMETHODCALLTYPE UnadviseItemsSink(ULONG ulCount,
                                                      const DWORD* pdwCookie) = 0;
};
