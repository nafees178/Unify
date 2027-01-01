#include "../include/virtual_camera_protocol.hpp"
#include "media_source.hpp"

#include <atomic>
#include <cstring>
#include <cwchar>
#include <new>
#include <windows.h>
#include <mfapi.h>
#include <mfvirtualcamera.h>
#include <shlwapi.h>
#include <wrl/client.h>

namespace unify::camera {

static HMODULE g_module = nullptr;
static std::atomic<long> g_ref_count{0};
static CRITICAL_SECTION g_session_lock{};
static Microsoft::WRL::ComPtr<IMFVirtualCamera> g_active_vcam;
static bool g_mf_started_by_us = false;

void DllAddRef() {
    g_ref_count.fetch_add(1, std::memory_order_relaxed);
}

void DllRelease() {
    g_ref_count.fetch_sub(1, std::memory_order_acq_rel);
}

class UnifyVirtualCameraClassFactory final : public IClassFactory {
public:
    UnifyVirtualCameraClassFactory() { DllAddRef(); }
    ~UnifyVirtualCameraClassFactory() { DllRelease(); }

    STDMETHODIMP QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == __uuidof(IUnknown) || riid == __uuidof(IClassFactory)) {
            *ppv = static_cast<IClassFactory*>(this);
            AddRef();
            return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }

    STDMETHODIMP_(ULONG) AddRef() override {
        return ref_count_.fetch_add(1, std::memory_order_relaxed) + 1;
    }

    STDMETHODIMP_(ULONG) Release() override {
        const ULONG c = ref_count_.fetch_sub(1, std::memory_order_acq_rel) - 1;
        if (c == 0) delete this;
        return c;
    }

    STDMETHODIMP CreateInstance(IUnknown* pUnkOuter, REFIID riid, void** ppvObject) override {
        if (!ppvObject) return E_POINTER;
        *ppvObject = nullptr;
        if (pUnkOuter) return CLASS_E_NOAGGREGATION;

        Microsoft::WRL::ComPtr<UnifyVirtualCameraSource> src;
        HRESULT hr = UnifyVirtualCameraSource::Create(&src);
        if (FAILED(hr)) return hr;
        return src->QueryInterface(riid, ppvObject);
    }

    STDMETHODIMP LockServer(BOOL fLock) override {
        if (fLock) DllAddRef();
        else DllRelease();
        return S_OK;
    }

private:
    std::atomic<ULONG> ref_count_{1};
};

namespace {

HRESULT SetRegString(HKEY root, const wchar_t* subkey, const wchar_t* name, const wchar_t* value) {
    HKEY key = nullptr;
    LSTATUS st = RegCreateKeyExW(
        root, subkey, 0, nullptr, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, nullptr, &key, nullptr);
    if (st != ERROR_SUCCESS) {
        return HRESULT_FROM_WIN32(st);
    }
    const DWORD bytes = static_cast<DWORD>((wcslen(value) + 1) * sizeof(wchar_t));
    st = RegSetValueExW(key, name, 0, REG_SZ, reinterpret_cast<const BYTE*>(value), bytes);
    RegCloseKey(key);
    return (st == ERROR_SUCCESS) ? S_OK : HRESULT_FROM_WIN32(st);
}

} // namespace

} // namespace unify::camera

BOOL APIENTRY DllMain(HMODULE hModule, DWORD ulReason, LPVOID) {
    switch (ulReason) {
        case DLL_PROCESS_ATTACH:
            unify::camera::g_module = hModule;
            InitializeCriticalSection(&unify::camera::g_session_lock);
            DisableThreadLibraryCalls(hModule);
            break;
        case DLL_PROCESS_DETACH:
            DeleteCriticalSection(&unify::camera::g_session_lock);
            break;
        default:
            break;
    }
    return TRUE;
}

STDAPI DllGetClassObject(REFCLSID rclsid, REFIID riid, LPVOID* ppv) {
    if (!ppv) return E_POINTER;
    *ppv = nullptr;
    if (rclsid != CLSID_UnifyVirtualCamera) {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    auto* factory = new (std::nothrow) unify::camera::UnifyVirtualCameraClassFactory();
    if (!factory) return E_OUTOFMEMORY;
    const HRESULT hr = factory->QueryInterface(riid, ppv);
    factory->Release();
    return hr;
}

STDAPI DllCanUnloadNow() {
    return (unify::camera::g_ref_count.load(std::memory_order_acquire) == 0) ? S_OK : S_FALSE;
}

STDAPI DllRegisterServer() {
    wchar_t modulePath[MAX_PATH]{};
    if (GetModuleFileNameW(unify::camera::g_module, modulePath, MAX_PATH) == 0) {
        return HRESULT_FROM_WIN32(GetLastError());
    }

    wchar_t clsidKey[128]{};
    swprintf_s(clsidKey, L"SOFTWARE\\Classes\\CLSID\\%s", UNIFY_VCAM_CLSID_STR);
    wchar_t inprocKey[160]{};
    swprintf_s(inprocKey, L"%s\\InprocServer32", clsidKey);

    HRESULT hr = unify::camera::SetRegString(HKEY_LOCAL_MACHINE, clsidKey, nullptr, UNIFY_VCAM_CLASS_DESC);
    if (FAILED(hr)) return hr;
    hr = unify::camera::SetRegString(HKEY_LOCAL_MACHINE, inprocKey, nullptr, modulePath);
    if (FAILED(hr)) return hr;
    hr = unify::camera::SetRegString(HKEY_LOCAL_MACHINE, inprocKey, L"ThreadingModel", L"Both");
    return hr;
}

STDAPI DllUnregisterServer() {
    wchar_t clsidKey[128]{};
    swprintf_s(clsidKey, L"SOFTWARE\\Classes\\CLSID\\%s", UNIFY_VCAM_CLSID_STR);
    const LSTATUS st = RegDeleteTreeW(HKEY_LOCAL_MACHINE, clsidKey);
    if (st == ERROR_SUCCESS || st == ERROR_FILE_NOT_FOUND) {
        return S_OK;
    }
    return HRESULT_FROM_WIN32(st);
}

extern "C" HRESULT __stdcall UnifyVCamStartSession(const wchar_t* friendlyName) {
    EnterCriticalSection(&unify::camera::g_session_lock);
    if (unify::camera::g_active_vcam) {
        LeaveCriticalSection(&unify::camera::g_session_lock);
        return S_OK;
    }

    if (!unify::camera::g_mf_started_by_us) {
        const HRESULT mfHr = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET);
        if (FAILED(mfHr)) {
            LeaveCriticalSection(&unify::camera::g_session_lock);
            return mfHr;
        }
        unify::camera::g_mf_started_by_us = true;
    }

    const wchar_t* name = (friendlyName && friendlyName[0] != L'\0')
        ? friendlyName
        : UNIFY_VCAM_FRIENDLY_NAME;

    Microsoft::WRL::ComPtr<IMFVirtualCamera> vcam;
    HRESULT hr = MFCreateVirtualCamera(
        MFVirtualCameraType_SoftwareCameraSource,
        MFVirtualCameraLifetime_Session,
        MFVirtualCameraAccess_CurrentUser,
        name,
        UNIFY_VCAM_CLSID_STR,
        nullptr,
        0,
        &vcam);
    if (FAILED(hr)) {
        LeaveCriticalSection(&unify::camera::g_session_lock);
        return hr;
    }

    hr = vcam->Start(nullptr);
    if (FAILED(hr)) {
        (void)vcam->Remove();
        LeaveCriticalSection(&unify::camera::g_session_lock);
        return hr;
    }

    unify::camera::g_active_vcam = vcam;
    LeaveCriticalSection(&unify::camera::g_session_lock);
    return S_OK;
}

extern "C" HRESULT __stdcall UnifyVCamStopSession() {
    EnterCriticalSection(&unify::camera::g_session_lock);
    HRESULT hr = S_OK;
    if (unify::camera::g_active_vcam) {
        const HRESULT stopHr = unify::camera::g_active_vcam->Stop();
        const HRESULT remHr = unify::camera::g_active_vcam->Remove();
        unify::camera::g_active_vcam.Reset();
        hr = FAILED(stopHr) ? stopHr : remHr;
    }
    if (unify::camera::g_mf_started_by_us) {
        (void)MFShutdown();
        unify::camera::g_mf_started_by_us = false;
    }
    LeaveCriticalSection(&unify::camera::g_session_lock);
    return hr;
}
