#include "media_source.hpp"
#include "../include/virtual_camera_protocol.hpp"

#include <ksmedia.h>
#include <mferror.h>
#include <new>
#include <shlwapi.h>

namespace unify::camera {

namespace {

constexpr UINT32 kFrameRateNum = 30;
constexpr UINT32 kFrameRateDen = 1;
constexpr LONGLONG kFrameDuration100ns = 10'000'000LL / kFrameRateNum; // 333,333

struct ModeSpec {
    GUID subtype;
    UINT32 width;
    UINT32 height;
};

// NV12 first (preferred by Windows 11 24H2 FrameServer / Teams / Zoom), RGB32 fallback.
const ModeSpec kSupportedModes[6] = {
    {MFVideoFormat_NV12,  1280, 720},
    {MFVideoFormat_NV12,  640,  480},
    {MFVideoFormat_NV12,  1920, 1080},
    {MFVideoFormat_RGB32, 1280, 720},
    {MFVideoFormat_RGB32, 640,  480},
    {MFVideoFormat_RGB32, 1920, 1080},
};

HRESULT BuildVideoMediaType(const ModeSpec& spec, IMFMediaType** outType) {
    if (!outType) {
        return E_POINTER;
    }
    Microsoft::WRL::ComPtr<IMFMediaType> type;
    HRESULT hr = MFCreateMediaType(&type);
    if (FAILED(hr)) {
        return hr;
    }

    const bool isNv12 = (spec.subtype == MFVideoFormat_NV12);
    const UINT32 stride = isNv12 ? spec.width : (spec.width * 4u);
    const UINT32 sampleSize = isNv12
        ? (spec.width * spec.height * 3u / 2u)
        : (spec.width * spec.height * 4u);
    const UINT64 avgBitrate = static_cast<UINT64>(sampleSize) * 8u * kFrameRateNum / kFrameRateDen;

    if (FAILED(hr = type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video))) return hr;
    if (FAILED(hr = type->SetGUID(MF_MT_SUBTYPE, spec.subtype))) return hr;
    if (FAILED(hr = MFSetAttributeSize(type.Get(), MF_MT_FRAME_SIZE, spec.width, spec.height))) return hr;
    if (FAILED(hr = MFSetAttributeRatio(type.Get(), MF_MT_FRAME_RATE, kFrameRateNum, kFrameRateDen))) return hr;
    if (FAILED(hr = MFSetAttributeRatio(type.Get(), MF_MT_FRAME_RATE_RANGE_MIN, kFrameRateNum, kFrameRateDen))) return hr;
    if (FAILED(hr = MFSetAttributeRatio(type.Get(), MF_MT_FRAME_RATE_RANGE_MAX, kFrameRateNum, kFrameRateDen))) return hr;
    if (FAILED(hr = MFSetAttributeRatio(type.Get(), MF_MT_PIXEL_ASPECT_RATIO, 1, 1))) return hr;
    if (FAILED(hr = type->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive))) return hr;
    if (FAILED(hr = type->SetUINT32(MF_MT_ALL_SAMPLES_INDEPENDENT, TRUE))) return hr;
    if (FAILED(hr = type->SetUINT32(MF_MT_FIXED_SIZE_SAMPLES, TRUE))) return hr;
    if (FAILED(hr = type->SetUINT32(MF_MT_DEFAULT_STRIDE, stride))) return hr;
    if (FAILED(hr = type->SetUINT32(MF_MT_SAMPLE_SIZE, sampleSize))) return hr;
    if (FAILED(hr = type->SetUINT32(MF_MT_AVG_BITRATE, static_cast<UINT32>(avgBitrate)))) return hr;

    if (isNv12) {
        (void)type->SetUINT32(MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT601);
        (void)type->SetUINT32(MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235);
        (void)type->SetUINT32(MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709);
        (void)type->SetUINT32(MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709);
    }

    *outType = type.Detach();
    return S_OK;
}

int64_t GetCurrentUnixMs() {
    FILETIME ft{};
    GetSystemTimeAsFileTime(&ft);
    ULARGE_INTEGER uli{};
    uli.LowPart = ft.dwLowDateTime;
    uli.HighPart = ft.dwHighDateTime;
    constexpr uint64_t kEpochDiff100ns = 116444736000000000ULL;
    if (uli.QuadPart < kEpochDiff100ns) {
        return 0;
    }
    return static_cast<int64_t>((uli.QuadPart - kEpochDiff100ns) / 10000ULL);
}

class CritLock {
public:
    explicit CritLock(CRITICAL_SECTION& cs) : cs_(cs) { EnterCriticalSection(&cs_); }
    ~CritLock() { LeaveCriticalSection(&cs_); }
    CritLock(const CritLock&) = delete;
    CritLock& operator=(const CritLock&) = delete;
private:
    CRITICAL_SECTION& cs_;
};

} // namespace

// ---------------------------------------------------------------------------
// UnifyMediaTypeHandler
// ---------------------------------------------------------------------------

UnifyMediaTypeHandler::UnifyMediaTypeHandler(IMFMediaType** types, DWORD count) {
    InitializeCriticalSection(&lock_);
    type_count_ = (count <= 6) ? count : 6;
    for (DWORD i = 0; i < type_count_; ++i) {
        types_[i] = types[i];
    }
    if (type_count_ > 0) {
        current_type_ = types_[0];
    }
}

UnifyMediaTypeHandler::~UnifyMediaTypeHandler() {
    DeleteCriticalSection(&lock_);
}

STDMETHODIMP UnifyMediaTypeHandler::QueryInterface(REFIID riid, void** ppv) {
    if (!ppv) return E_POINTER;
    if (riid == __uuidof(IUnknown) || riid == __uuidof(IMFMediaTypeHandler)) {
        *ppv = static_cast<IMFMediaTypeHandler*>(this);
        AddRef();
        return S_OK;
    }
    *ppv = nullptr;
    return E_NOINTERFACE;
}

STDMETHODIMP_(ULONG) UnifyMediaTypeHandler::AddRef() {
    return ref_count_.fetch_add(1, std::memory_order_relaxed) + 1;
}

STDMETHODIMP_(ULONG) UnifyMediaTypeHandler::Release() {
    const ULONG c = ref_count_.fetch_sub(1, std::memory_order_acq_rel) - 1;
    if (c == 0) delete this;
    return c;
}

bool UnifyMediaTypeHandler::matches_type(IMFMediaType* candidate, IMFMediaType* supported) {
    if (!candidate || !supported) return false;
    GUID cMajor{}, sMajor{}, cSub{}, sSub{};
    if (FAILED(candidate->GetGUID(MF_MT_MAJOR_TYPE, &cMajor)) ||
        FAILED(supported->GetGUID(MF_MT_MAJOR_TYPE, &sMajor)) ||
        cMajor != sMajor) {
        return false;
    }
    if (FAILED(candidate->GetGUID(MF_MT_SUBTYPE, &cSub)) ||
        FAILED(supported->GetGUID(MF_MT_SUBTYPE, &sSub)) ||
        cSub != sSub) {
        return false;
    }
    UINT32 cw = 0, ch = 0, sw = 0, sh = 0;
    if (SUCCEEDED(MFGetAttributeSize(candidate, MF_MT_FRAME_SIZE, &cw, &ch)) &&
        SUCCEEDED(MFGetAttributeSize(supported, MF_MT_FRAME_SIZE, &sw, &sh))) {
        if (cw != sw || ch != sh) return false;
    }
    return true;
}

STDMETHODIMP UnifyMediaTypeHandler::IsMediaTypeSupported(IMFMediaType* pMediaType, IMFMediaType** ppMediaType) {
    if (!pMediaType) return E_POINTER;
    if (ppMediaType) *ppMediaType = nullptr;
    CritLock guard(lock_);
    for (DWORD i = 0; i < type_count_; ++i) {
        if (matches_type(pMediaType, types_[i].Get())) {
            if (ppMediaType) {
                Microsoft::WRL::ComPtr<IMFMediaType> copy;
                if (SUCCEEDED(MFCreateMediaType(&copy)) && SUCCEEDED(types_[i]->CopyAllItems(copy.Get()))) {
                    *ppMediaType = copy.Detach();
                }
            }
            return S_OK;
        }
    }
    return MF_E_INVALIDMEDIATYPE;
}

STDMETHODIMP UnifyMediaTypeHandler::GetMediaTypeCount(DWORD* pdwTypeCount) {
    if (!pdwTypeCount) return E_POINTER;
    *pdwTypeCount = type_count_;
    return S_OK;
}

STDMETHODIMP UnifyMediaTypeHandler::GetMediaTypeByIndex(DWORD dwIndex, IMFMediaType** ppType) {
    if (!ppType) return E_POINTER;
    *ppType = nullptr;
    if (dwIndex >= type_count_) return MF_E_NO_MORE_TYPES;
    Microsoft::WRL::ComPtr<IMFMediaType> copy;
    HRESULT hr = MFCreateMediaType(&copy);
    if (FAILED(hr)) return hr;
    hr = types_[dwIndex]->CopyAllItems(copy.Get());
    if (FAILED(hr)) return hr;
    *ppType = copy.Detach();
    return S_OK;
}

STDMETHODIMP UnifyMediaTypeHandler::SetCurrentMediaType(IMFMediaType* pMediaType) {
    if (!pMediaType) return E_POINTER;
    CritLock guard(lock_);
    for (DWORD i = 0; i < type_count_; ++i) {
        if (matches_type(pMediaType, types_[i].Get())) {
            current_type_ = types_[i];
            return S_OK;
        }
    }
    return MF_E_INVALIDMEDIATYPE;
}

STDMETHODIMP UnifyMediaTypeHandler::GetCurrentMediaType(IMFMediaType** ppMediaType) {
    if (!ppMediaType) return E_POINTER;
    *ppMediaType = nullptr;
    CritLock guard(lock_);
    if (!current_type_) return MF_E_NOT_INITIALIZED;
    Microsoft::WRL::ComPtr<IMFMediaType> copy;
    HRESULT hr = MFCreateMediaType(&copy);
    if (FAILED(hr)) return hr;
    hr = current_type_->CopyAllItems(copy.Get());
    if (FAILED(hr)) return hr;
    *ppMediaType = copy.Detach();
    return S_OK;
}

STDMETHODIMP UnifyMediaTypeHandler::GetMajorType(GUID* pguidMajorType) {
    if (!pguidMajorType) return E_POINTER;
    *pguidMajorType = MFMediaType_Video;
    return S_OK;
}

HRESULT UnifyMediaTypeHandler::get_current_format(
    uint32_t& width, uint32_t& height, OutputFormat& fmt, uint32_t& sampleSize) const {
    CritLock guard(lock_);
    if (!current_type_) return MF_E_NOT_INITIALIZED;
    GUID sub{};
    HRESULT hr = current_type_->GetGUID(MF_MT_SUBTYPE, &sub);
    if (FAILED(hr)) return hr;
    UINT32 w = 0, h = 0;
    hr = MFGetAttributeSize(current_type_.Get(), MF_MT_FRAME_SIZE, &w, &h);
    if (FAILED(hr)) return hr;
    width = w;
    height = h;
    if (sub == MFVideoFormat_NV12) {
        fmt = OutputFormat::NV12;
        sampleSize = w * h * 3u / 2u;
    } else if (sub == MFVideoFormat_RGB32) {
        fmt = OutputFormat::RGB32;
        sampleSize = w * h * 4u;
    } else {
        return MF_E_INVALIDMEDIATYPE;
    }
    return S_OK;
}

// ---------------------------------------------------------------------------
// UnifyVirtualCameraStream
// ---------------------------------------------------------------------------

HRESULT UnifyVirtualCameraStream::Create(UnifyVirtualCameraSource* source, UnifyVirtualCameraStream** outStream) {
    if (!source || !outStream) return E_POINTER;
    *outStream = nullptr;
    auto* stream = new (std::nothrow) UnifyVirtualCameraStream(source);
    if (!stream) return E_OUTOFMEMORY;
    HRESULT hr = stream->Initialize();
    if (FAILED(hr)) {
        stream->Release();
        return hr;
    }
    *outStream = stream;
    return S_OK;
}

UnifyVirtualCameraStream::UnifyVirtualCameraStream(UnifyVirtualCameraSource* source)
    : source_(source) {
    InitializeCriticalSection(&lock_);
    stop_event_ = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    DllAddRef();
}

UnifyVirtualCameraStream::~UnifyVirtualCameraStream() {
    frame_reader_.close();
    if (stop_event_) {
        CloseHandle(stop_event_);
        stop_event_ = nullptr;
    }
    DeleteCriticalSection(&lock_);
    DllRelease();
}

HRESULT UnifyVirtualCameraStream::Initialize() {
    HRESULT hr = MFCreateEventQueue(&event_queue_);
    if (FAILED(hr)) return hr;

    hr = MFCreateAttributes(&attributes_, 8);
    if (FAILED(hr)) return hr;

    // Key attributes for Windows 11 Camera FrameServer compatibility.
    (void)attributes_->SetGUID(MF_DEVICESTREAM_STREAM_CATEGORY, PINNAME_VIDEO_CAPTURE);
    (void)attributes_->SetUINT32(MF_DEVICESTREAM_STREAM_ID, 0);
    (void)attributes_->SetUINT32(MF_DEVICESTREAM_FRAMESERVER_SHARED, 1);

    Microsoft::WRL::ComPtr<IMFMediaType> rawTypes[6];
    IMFMediaType* ptrs[6]{};
    for (DWORD i = 0; i < 6; ++i) {
        hr = BuildVideoMediaType(kSupportedModes[i], &rawTypes[i]);
        if (FAILED(hr)) return hr;
        ptrs[i] = rawTypes[i].Get();
    }

    type_handler_.Attach(new (std::nothrow) UnifyMediaTypeHandler(ptrs, 6));
    if (!type_handler_) return E_OUTOFMEMORY;

    hr = MFCreateStreamDescriptor(0, 6, ptrs, &stream_descriptor_);
    if (FAILED(hr)) return hr;

    (void)stream_descriptor_->SetString(MF_SD_STREAM_NAME, L"Unify Video");

    Microsoft::WRL::ComPtr<IMFMediaTypeHandler> sdHandler;
    if (SUCCEEDED(stream_descriptor_->GetMediaTypeHandler(&sdHandler))) {
        (void)sdHandler->SetCurrentMediaType(ptrs[0]); // NV12 1280x720@30 default
    }

    return S_OK;
}

HRESULT UnifyVirtualCameraStream::CheckShutdown() const {
    return shutdown_ ? MF_E_SHUTDOWN : S_OK;
}

STDMETHODIMP UnifyVirtualCameraStream::QueryInterface(REFIID riid, void** ppv) {
    if (!ppv) return E_POINTER;
    if (riid == __uuidof(IUnknown) ||
        riid == __uuidof(IMFMediaEventGenerator) ||
        riid == __uuidof(IMFMediaStream) ||
        riid == __uuidof(IMFMediaStream2)) {
        *ppv = static_cast<IMFMediaStream2*>(this);
        AddRef();
        return S_OK;
    }
    if (riid == __uuidof(IMFAttributes)) {
        *ppv = static_cast<IMFAttributes*>(this);
        AddRef();
        return S_OK;
    }
    if (riid == __uuidof(IKsControl)) {
        *ppv = static_cast<IKsControl*>(this);
        AddRef();
        return S_OK;
    }
    *ppv = nullptr;
    return E_NOINTERFACE;
}

STDMETHODIMP_(ULONG) UnifyVirtualCameraStream::AddRef() {
    return ref_count_.fetch_add(1, std::memory_order_relaxed) + 1;
}

STDMETHODIMP_(ULONG) UnifyVirtualCameraStream::Release() {
    const ULONG c = ref_count_.fetch_sub(1, std::memory_order_acq_rel) - 1;
    if (c == 0) delete this;
    return c;
}

// IMFMediaEventGenerator
STDMETHODIMP UnifyVirtualCameraStream::GetEvent(DWORD dwFlags, IMFMediaEvent** ppEvent) {
    Microsoft::WRL::ComPtr<IMFMediaEventQueue> q;
    {
        CritLock guard(lock_);
        HRESULT hr = CheckShutdown();
        if (FAILED(hr)) return hr;
        q = event_queue_;
    }
    return q->GetEvent(dwFlags, ppEvent);
}

STDMETHODIMP UnifyVirtualCameraStream::BeginGetEvent(IMFAsyncCallback* pCallback, IUnknown* punkState) {
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    return event_queue_->BeginGetEvent(pCallback, punkState);
}

STDMETHODIMP UnifyVirtualCameraStream::EndGetEvent(IMFAsyncResult* pResult, IMFMediaEvent** ppEvent) {
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    return event_queue_->EndGetEvent(pResult, ppEvent);
}

STDMETHODIMP UnifyVirtualCameraStream::QueueEvent(MediaEventType met, REFGUID guidExtendedType, HRESULT hrStatus, const PROPVARIANT* pvValue) {
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    return event_queue_->QueueEventParamVar(met, guidExtendedType, hrStatus, pvValue);
}

// IMFMediaStream
STDMETHODIMP UnifyVirtualCameraStream::GetMediaSource(IMFMediaSource** ppMediaSource) {
    if (!ppMediaSource) return E_POINTER;
    *ppMediaSource = nullptr;
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    if (!source_) return MF_E_SHUTDOWN;
    return source_->QueryInterface(__uuidof(IMFMediaSource), reinterpret_cast<void**>(ppMediaSource));
}

STDMETHODIMP UnifyVirtualCameraStream::GetStreamDescriptor(IMFStreamDescriptor** ppStreamDescriptor) {
    if (!ppStreamDescriptor) return E_POINTER;
    *ppStreamDescriptor = nullptr;
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    *ppStreamDescriptor = stream_descriptor_.Get();
    (*ppStreamDescriptor)->AddRef();
    return S_OK;
}

STDMETHODIMP UnifyVirtualCameraStream::RequestSample(IUnknown* pToken) {
    uint32_t width = 1280, height = 720, sampleSize = 0;
    OutputFormat fmt = OutputFormat::NV12;
    LONGLONG target100ns = 0;
    Microsoft::WRL::ComPtr<IMFMediaEventQueue> q;

    {
        CritLock guard(lock_);
        HRESULT hr = CheckShutdown();
        if (FAILED(hr)) return hr;
        if (state_ == MF_STREAM_STATE_STOPPED) {
            return MF_E_MEDIA_SOURCE_WRONGSTATE;
        }
        // Keep our internal handler synced with the stream descriptor's current media type.
        Microsoft::WRL::ComPtr<IMFMediaTypeHandler> sdHandler;
        Microsoft::WRL::ComPtr<IMFMediaType> sdType;
        if (SUCCEEDED(stream_descriptor_->GetMediaTypeHandler(&sdHandler)) &&
            SUCCEEDED(sdHandler->GetCurrentMediaType(&sdType))) {
            (void)type_handler_->SetCurrentMediaType(sdType.Get());
        }
        hr = type_handler_->get_current_format(width, height, fmt, sampleSize);
        if (FAILED(hr)) return hr;

        const LONGLONG now100ns = MFGetSystemTime();
        if (next_frame_100ns_ == 0 || (now100ns - next_frame_100ns_) > (kFrameDuration100ns * 4)) {
            next_frame_100ns_ = now100ns;
        }
        target100ns = next_frame_100ns_;
        next_frame_100ns_ += kFrameDuration100ns;
        q = event_queue_;
    }

    // Gentle 30 fps pacing outside the lock; woken immediately on Stop()/Shutdown().
    const LONGLONG nowBeforeWait = MFGetSystemTime();
    if (target100ns > nowBeforeWait) {
        const DWORD waitMs = static_cast<DWORD>(
            ((target100ns - nowBeforeWait) + 9999LL) / 10000LL);
        if (waitMs > 0 && waitMs <= 50 && stop_event_) {
            if (WaitForSingleObject(stop_event_, waitMs) == WAIT_OBJECT_0) {
                return MF_E_MEDIA_SOURCE_WRONGSTATE;
            }
        }
    }

    Microsoft::WRL::ComPtr<IMFSample> sample;
    HRESULT hr = MFCreateSample(&sample);
    if (FAILED(hr)) return hr;

    Microsoft::WRL::ComPtr<IMFMediaBuffer> buffer;
    hr = MFCreateMemoryBuffer(sampleSize, &buffer);
    if (FAILED(hr)) return hr;

    BYTE* data = nullptr;
    DWORD maxLen = 0;
    hr = buffer->Lock(&data, &maxLen, nullptr);
    if (FAILED(hr)) return hr;

    {
        CritLock guard(lock_);
        if (shutdown_) {
            (void)buffer->Unlock();
            return MF_E_SHUTDOWN;
        }
        int64_t producerTs = 0;
        frame_reader_.read_or_standby(data, sampleSize, width, height, fmt, GetCurrentUnixMs(), &producerTs);
    }

    (void)buffer->Unlock();
    (void)buffer->SetCurrentLength(sampleSize);

    (void)sample->AddBuffer(buffer.Get());
    (void)sample->SetSampleTime(MFGetSystemTime());
    (void)sample->SetSampleDuration(kFrameDuration100ns);
    (void)sample->SetUINT32(MFSampleExtension_CleanPoint, TRUE);
    if (pToken) {
        (void)sample->SetUnknown(MFSampleExtension_Token, pToken);
    }

    return q->QueueEventParamUnk(MEMediaSample, GUID_NULL, S_OK, sample.Get());
}

// IMFMediaStream2
STDMETHODIMP UnifyVirtualCameraStream::SetStreamState(MF_STREAM_STATE value) {
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    if (state_ == value) return S_OK;
    state_ = value;
    if (value == MF_STREAM_STATE_STOPPED) {
        if (stop_event_) SetEvent(stop_event_);
        return event_queue_->QueueEventParamVar(MEStreamStopped, GUID_NULL, S_OK, nullptr);
    }
    if (value == MF_STREAM_STATE_RUNNING) {
        if (stop_event_) ResetEvent(stop_event_);
        next_frame_100ns_ = MFGetSystemTime();
        PROPVARIANT empty{};
        PropVariantInit(&empty);
        return event_queue_->QueueEventParamVar(MEStreamStarted, GUID_NULL, S_OK, &empty);
    }
    if (value == MF_STREAM_STATE_PAUSED) {
        return event_queue_->QueueEventParamVar(MEStreamPaused, GUID_NULL, S_OK, nullptr);
    }
    return S_OK;
}

STDMETHODIMP UnifyVirtualCameraStream::GetStreamState(MF_STREAM_STATE* value) {
    if (!value) return E_POINTER;
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    *value = state_;
    return S_OK;
}

// Stream lifecycle
HRESULT UnifyVirtualCameraStream::Start(const PROPVARIANT* varStart) {
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    if (stop_event_) ResetEvent(stop_event_);
    state_ = MF_STREAM_STATE_RUNNING;
    next_frame_100ns_ = MFGetSystemTime();
    return event_queue_->QueueEventParamVar(MEStreamStarted, GUID_NULL, S_OK, varStart);
}

HRESULT UnifyVirtualCameraStream::Stop() {
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    state_ = MF_STREAM_STATE_STOPPED;
    if (stop_event_) SetEvent(stop_event_);
    return event_queue_->QueueEventParamVar(MEStreamStopped, GUID_NULL, S_OK, nullptr);
}

HRESULT UnifyVirtualCameraStream::Shutdown() {
    CritLock guard(lock_);
    if (shutdown_) return MF_E_SHUTDOWN;
    shutdown_ = true;
    state_ = MF_STREAM_STATE_STOPPED;
    source_ = nullptr;
    if (stop_event_) SetEvent(stop_event_);
    frame_reader_.close();
    if (event_queue_) {
        (void)event_queue_->Shutdown();
        event_queue_.Reset();
    }
    attributes_.Reset();
    stream_descriptor_.Reset();
    type_handler_.Reset();
    return S_OK;
}

// IMFAttributes forwarding
STDMETHODIMP UnifyVirtualCameraStream::GetItem(REFGUID k, PROPVARIANT* v) { return attributes_ ? attributes_->GetItem(k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetItemType(REFGUID k, MF_ATTRIBUTE_TYPE* t) { return attributes_ ? attributes_->GetItemType(k, t) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::CompareItem(REFGUID k, REFPROPVARIANT v, BOOL* r) { return attributes_ ? attributes_->CompareItem(k, v, r) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::Compare(IMFAttributes* t, MF_ATTRIBUTES_MATCH_TYPE m, BOOL* r) { return attributes_ ? attributes_->Compare(t, m, r) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetUINT32(REFGUID k, UINT32* v) { return attributes_ ? attributes_->GetUINT32(k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetUINT64(REFGUID k, UINT64* v) { return attributes_ ? attributes_->GetUINT64(k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetDouble(REFGUID k, double* v) { return attributes_ ? attributes_->GetDouble(k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetGUID(REFGUID k, GUID* v) { return attributes_ ? attributes_->GetGUID(k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetStringLength(REFGUID k, UINT32* l) { return attributes_ ? attributes_->GetStringLength(k, l) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetString(REFGUID k, LPWSTR s, UINT32 c, UINT32* l) { return attributes_ ? attributes_->GetString(k, s, c, l) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetAllocatedString(REFGUID k, LPWSTR* s, UINT32* l) { return attributes_ ? attributes_->GetAllocatedString(k, s, l) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetBlobSize(REFGUID k, UINT32* s) { return attributes_ ? attributes_->GetBlobSize(k, s) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetBlob(REFGUID k, UINT8* b, UINT32 c, UINT32* s) { return attributes_ ? attributes_->GetBlob(k, b, c, s) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetAllocatedBlob(REFGUID k, UINT8** b, UINT32* s) { return attributes_ ? attributes_->GetAllocatedBlob(k, b, s) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetUnknown(REFGUID k, REFIID r, LPVOID* p) { return attributes_ ? attributes_->GetUnknown(k, r, p) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::SetItem(REFGUID k, REFPROPVARIANT v) { return attributes_ ? attributes_->SetItem(k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::DeleteItem(REFGUID k) { return attributes_ ? attributes_->DeleteItem(k) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::DeleteAllItems() { return attributes_ ? attributes_->DeleteAllItems() : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::SetUINT32(REFGUID k, UINT32 v) { return attributes_ ? attributes_->SetUINT32(k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::SetUINT64(REFGUID k, UINT64 v) { return attributes_ ? attributes_->SetUINT64(k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::SetDouble(REFGUID k, double v) { return attributes_ ? attributes_->SetDouble(k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::SetGUID(REFGUID k, REFGUID v) { return attributes_ ? attributes_->SetGUID(k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::SetString(REFGUID k, LPCWSTR v) { return attributes_ ? attributes_->SetString(k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::SetBlob(REFGUID k, const UINT8* b, UINT32 c) { return attributes_ ? attributes_->SetBlob(k, b, c) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::SetUnknown(REFGUID k, IUnknown* p) { return attributes_ ? attributes_->SetUnknown(k, p) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::LockStore() { return attributes_ ? attributes_->LockStore() : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::UnlockStore() { return attributes_ ? attributes_->UnlockStore() : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetCount(UINT32* c) { return attributes_ ? attributes_->GetCount(c) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::GetItemByIndex(UINT32 i, GUID* k, PROPVARIANT* v) { return attributes_ ? attributes_->GetItemByIndex(i, k, v) : MF_E_SHUTDOWN; }
STDMETHODIMP UnifyVirtualCameraStream::CopyAllItems(IMFAttributes* d) { return attributes_ ? attributes_->CopyAllItems(d) : MF_E_SHUTDOWN; }

// IKsControl minimal stubs
STDMETHODIMP UnifyVirtualCameraStream::KsProperty(PKSPROPERTY, ULONG, LPVOID, ULONG, ULONG* BytesReturned) {
    if (BytesReturned) *BytesReturned = 0;
    return HRESULT_FROM_WIN32(ERROR_SET_NOT_FOUND);
}
STDMETHODIMP UnifyVirtualCameraStream::KsMethod(PKSMETHOD, ULONG, LPVOID, ULONG, ULONG* BytesReturned) {
    if (BytesReturned) *BytesReturned = 0;
    return HRESULT_FROM_WIN32(ERROR_SET_NOT_FOUND);
}
STDMETHODIMP UnifyVirtualCameraStream::KsEvent(PKSEVENT, ULONG, LPVOID, ULONG, ULONG* BytesReturned) {
    if (BytesReturned) *BytesReturned = 0;
    return HRESULT_FROM_WIN32(ERROR_SET_NOT_FOUND);
}

// ---------------------------------------------------------------------------
// UnifyVirtualCameraSource
// ---------------------------------------------------------------------------

HRESULT UnifyVirtualCameraSource::Create(UnifyVirtualCameraSource** outSource) {
    if (!outSource) return E_POINTER;
    *outSource = nullptr;
    auto* src = new (std::nothrow) UnifyVirtualCameraSource();
    if (!src) return E_OUTOFMEMORY;
    HRESULT hr = src->Initialize();
    if (FAILED(hr)) {
        src->Release();
        return hr;
    }
    *outSource = src;
    return S_OK;
}

UnifyVirtualCameraSource::UnifyVirtualCameraSource() {
    InitializeCriticalSection(&lock_);
    DllAddRef();
}

UnifyVirtualCameraSource::~UnifyVirtualCameraSource() {
    DeleteCriticalSection(&lock_);
    DllRelease();
}

HRESULT UnifyVirtualCameraSource::Initialize() {
    HRESULT hr = MFCreateEventQueue(&event_queue_);
    if (FAILED(hr)) return hr;

    hr = MFCreateAttributes(&attributes_, 8);
    if (FAILED(hr)) return hr;

    (void)attributes_->SetGUID(MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID);
    (void)attributes_->SetString(MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, UNIFY_VCAM_FRIENDLY_NAME);

    hr = UnifyVirtualCameraStream::Create(this, &stream_);
    if (FAILED(hr)) return hr;

    IMFStreamDescriptor* sds[1] = { stream_->stream_descriptor() };
    hr = MFCreatePresentationDescriptor(1, sds, &presentation_descriptor_);
    if (FAILED(hr)) return hr;

    return presentation_descriptor_->SelectStream(0);
}

HRESULT UnifyVirtualCameraSource::CheckShutdown() const {
    return shutdown_ ? MF_E_SHUTDOWN : S_OK;
}

STDMETHODIMP UnifyVirtualCameraSource::QueryInterface(REFIID riid, void** ppv) {
    if (!ppv) return E_POINTER;
    if (riid == __uuidof(IUnknown) ||
        riid == __uuidof(IMFMediaEventGenerator) ||
        riid == __uuidof(IMFMediaSource) ||
        riid == __uuidof(IMFMediaSourceEx)) {
        *ppv = static_cast<IMFMediaSourceEx*>(this);
        AddRef();
        return S_OK;
    }
    if (riid == __uuidof(IMFAttributes)) {
        if (!attributes_) return E_NOINTERFACE;
        return attributes_->QueryInterface(riid, ppv);
    }
    if (riid == __uuidof(IMFGetService)) {
        *ppv = static_cast<IMFGetService*>(this);
        AddRef();
        return S_OK;
    }
    if (riid == __uuidof(IKsControl)) {
        *ppv = static_cast<IKsControl*>(this);
        AddRef();
        return S_OK;
    }
    *ppv = nullptr;
    return E_NOINTERFACE;
}

STDMETHODIMP_(ULONG) UnifyVirtualCameraSource::AddRef() {
    return ref_count_.fetch_add(1, std::memory_order_relaxed) + 1;
}

STDMETHODIMP_(ULONG) UnifyVirtualCameraSource::Release() {
    const ULONG c = ref_count_.fetch_sub(1, std::memory_order_acq_rel) - 1;
    if (c == 0) delete this;
    return c;
}

// IMFMediaEventGenerator
STDMETHODIMP UnifyVirtualCameraSource::GetEvent(DWORD dwFlags, IMFMediaEvent** ppEvent) {
    Microsoft::WRL::ComPtr<IMFMediaEventQueue> q;
    {
        CritLock guard(lock_);
        HRESULT hr = CheckShutdown();
        if (FAILED(hr)) return hr;
        q = event_queue_;
    }
    return q->GetEvent(dwFlags, ppEvent);
}

STDMETHODIMP UnifyVirtualCameraSource::BeginGetEvent(IMFAsyncCallback* pCallback, IUnknown* punkState) {
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    return event_queue_->BeginGetEvent(pCallback, punkState);
}

STDMETHODIMP UnifyVirtualCameraSource::EndGetEvent(IMFAsyncResult* pResult, IMFMediaEvent** ppEvent) {
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    return event_queue_->EndGetEvent(pResult, ppEvent);
}

STDMETHODIMP UnifyVirtualCameraSource::QueueEvent(MediaEventType met, REFGUID guidExtendedType, HRESULT hrStatus, const PROPVARIANT* pvValue) {
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    return event_queue_->QueueEventParamVar(met, guidExtendedType, hrStatus, pvValue);
}

// IMFMediaSource
STDMETHODIMP UnifyVirtualCameraSource::GetCharacteristics(DWORD* pdwCharacteristics) {
    if (!pdwCharacteristics) return E_POINTER;
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    *pdwCharacteristics = MFMEDIASOURCE_IS_LIVE;
    return S_OK;
}

STDMETHODIMP UnifyVirtualCameraSource::CreatePresentationDescriptor(IMFPresentationDescriptor** ppPresentationDescriptor) {
    if (!ppPresentationDescriptor) return E_POINTER;
    *ppPresentationDescriptor = nullptr;
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    return presentation_descriptor_->Clone(ppPresentationDescriptor);
}

STDMETHODIMP UnifyVirtualCameraSource::Start(
    IMFPresentationDescriptor* pPresentationDescriptor,
    const GUID* pguidTimeFormat,
    const PROPVARIANT* pvarStartPosition) {
    if (!pPresentationDescriptor || !pvarStartPosition) return E_INVALIDARG;
    if (pguidTimeFormat && *pguidTimeFormat != GUID_NULL) return MF_E_UNSUPPORTED_TIME_FORMAT;

    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;

    BOOL selected = FALSE;
    Microsoft::WRL::ComPtr<IMFStreamDescriptor> sd;
    hr = pPresentationDescriptor->GetStreamDescriptorByIndex(0, &selected, &sd);
    if (FAILED(hr)) return hr;

    if (selected) {
        if (!started_) {
            hr = event_queue_->QueueEventParamUnk(
                MENewStream,
                GUID_NULL,
                S_OK,
                static_cast<IMFMediaStream2*>(stream_.Get()));
            if (FAILED(hr)) return hr;
            started_ = true;
        }
        hr = stream_->Start(pvarStartPosition);
        if (FAILED(hr)) return hr;
    }

    return event_queue_->QueueEventParamVar(MESourceStarted, GUID_NULL, S_OK, pvarStartPosition);
}

STDMETHODIMP UnifyVirtualCameraSource::Stop() {
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    if (stream_) {
        (void)stream_->Stop();
    }
    return event_queue_->QueueEventParamVar(MESourceStopped, GUID_NULL, S_OK, nullptr);
}

STDMETHODIMP UnifyVirtualCameraSource::Pause() {
    return MF_E_INVALID_STATE_TRANSITION;
}

STDMETHODIMP UnifyVirtualCameraSource::Shutdown() {
    CritLock guard(lock_);
    if (shutdown_) return MF_E_SHUTDOWN;
    shutdown_ = true;
    started_ = false;
    if (stream_) {
        (void)stream_->Shutdown();
        stream_.Reset();
    }
    if (event_queue_) {
        (void)event_queue_->Shutdown();
        event_queue_.Reset();
    }
    attributes_.Reset();
    presentation_descriptor_.Reset();
    return S_OK;
}

// IMFMediaSourceEx
STDMETHODIMP UnifyVirtualCameraSource::GetSourceAttributes(IMFAttributes** ppAttributes) {
    if (!ppAttributes) return E_POINTER;
    *ppAttributes = nullptr;
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    *ppAttributes = attributes_.Get();
    (*ppAttributes)->AddRef();
    return S_OK;
}

STDMETHODIMP UnifyVirtualCameraSource::GetStreamAttributes(DWORD dwStreamIdentifier, IMFAttributes** ppAttributes) {
    if (!ppAttributes) return E_POINTER;
    *ppAttributes = nullptr;
    CritLock guard(lock_);
    HRESULT hr = CheckShutdown();
    if (FAILED(hr)) return hr;
    if (dwStreamIdentifier != 0 || !stream_) return E_INVALIDARG;
    return stream_->QueryInterface(__uuidof(IMFAttributes), reinterpret_cast<void**>(ppAttributes));
}

STDMETHODIMP UnifyVirtualCameraSource::SetD3DManager(IUnknown*) {
    // Software shared-memory source; FrameServer handles CPU->GPU uploads.
    return S_OK;
}

// IMFGetService
STDMETHODIMP UnifyVirtualCameraSource::GetService(REFGUID, REFIID riid, LPVOID* ppvObject) {
    if (!ppvObject) return E_POINTER;
    *ppvObject = nullptr;
    if (riid == __uuidof(IKsControl)) {
        *ppvObject = static_cast<IKsControl*>(this);
        AddRef();
        return S_OK;
    }
    return MF_E_UNSUPPORTED_SERVICE;
}

// IKsControl minimal stubs
STDMETHODIMP UnifyVirtualCameraSource::KsProperty(PKSPROPERTY, ULONG, LPVOID, ULONG, ULONG* BytesReturned) {
    if (BytesReturned) *BytesReturned = 0;
    return HRESULT_FROM_WIN32(ERROR_SET_NOT_FOUND);
}
STDMETHODIMP UnifyVirtualCameraSource::KsMethod(PKSMETHOD, ULONG, LPVOID, ULONG, ULONG* BytesReturned) {
    if (BytesReturned) *BytesReturned = 0;
    return HRESULT_FROM_WIN32(ERROR_SET_NOT_FOUND);
}
STDMETHODIMP UnifyVirtualCameraSource::KsEvent(PKSEVENT, ULONG, LPVOID, ULONG, ULONG* BytesReturned) {
    if (BytesReturned) *BytesReturned = 0;
    return HRESULT_FROM_WIN32(ERROR_SET_NOT_FOUND);
}

} // namespace unify::camera
