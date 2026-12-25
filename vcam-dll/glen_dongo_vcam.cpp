// Glen Dongo Virtual Camera — Minimal self-contained DirectShow Source Filter (x64)
// Shared memory protocol matches app/src-tauri/src/vcam.rs.
// Registers ONLY:
//   HKCR\CLSID\{D8C7A1F2-4B6E-4E91-9A3C-7F2B5D8E1A40}
//   HKCR\CLSID\{860BB310-5D01-11D0-BD3B-00A0C911CE86}\Instance\{D8C7A1F2-4B6E-4E91-9A3C-7F2B5D8E1A40}
// Fully reversible via: regsvr32.exe /u glen_dongo_vcam.dll

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <unknwn.h>
#include <objbase.h>
#include <dshow.h>
#include <dvdmedia.h>
#include <initguid.h>
#include <mmsystem.h>
#include <stdint.h>
#include <string.h>
#include <stdio.h>
#include <new>

// {D8C7A1F2-4B6E-4E91-9A3C-7F2B5D8E1A40}
DEFINE_GUID(CLSID_GlenDongoVCam,
    0xd8c7a1f2, 0x4b6e, 0x4e91, 0x9a, 0x3c, 0x7f, 0x2b, 0x5d, 0x8e, 0x1a, 0x40);

static const wchar_t* kClsidStr = L"{D8C7A1F2-4B6E-4E91-9A3C-7F2B5D8E1A40}";
static const wchar_t* kCatStr = L"{860BB310-5D01-11D0-BD3B-00A0C911CE86}"; // CLSID_VideoInputDeviceCategory
static const wchar_t* kFriendlyName = L"Glen Dongo Virtual Camera";
static const wchar_t* kShmName = L"Local\\GlenDongoVCamFrame";

static const uint32_t kShmMagic = 0x47445643u; // "GDVC"
static const uint32_t kShmVersion = 1u;
static const uint32_t kMaxDim = 1920u;
static const size_t kMaxPixelsBytes = (size_t)1920u * (size_t)1080u * 3u;

#pragma pack(push, 1)
struct VCamSharedHeader {
    uint32_t magic;
    uint32_t version;
    uint32_t active;
    uint32_t width;
    uint32_t height;
    uint32_t fps;
    uint64_t seq;
    uint64_t heartbeat_ms;
};
#pragma pack(pop)

struct ResPreset {
    LONG w;
    LONG h;
    int fps;
};

static const ResPreset kPresets[] = {
    { 720, 1280, 30 },  // Default portrait 9:16 @ 30 FPS
    { 720, 1280, 60 },  // Portrait 9:16 @ 60 FPS
    { 1080, 1920, 30 }, // Full HD portrait @ 30 FPS
    { 1080, 1920, 60 }, // Full HD portrait @ 60 FPS
    { 1280, 720, 30 },  // Landscape 16:9 @ 30 FPS
    { 1280, 720, 60 },  // Landscape 16:9 @ 60 FPS
    { 1920, 1080, 30 }, // Full HD landscape @ 30 FPS
    { 1920, 1080, 60 }, // Full HD landscape @ 60 FPS
};
static const int kPresetCount = (int)(sizeof(kPresets) / sizeof(kPresets[0]));

static HMODULE g_hModule = nullptr;
static LONG g_dllLocks = 0;

static void FillRgb24MediaType(AM_MEDIA_TYPE* mt, LONG w, LONG h, int fps) {
    memset(mt, 0, sizeof(*mt));
    mt->majortype = MEDIATYPE_Video;
    mt->subtype = MEDIASUBTYPE_RGB24;
    mt->bFixedSizeSamples = TRUE;
    mt->bTemporalCompression = FALSE;
    mt->lSampleSize = (ULONG)(w * h * 3);
    mt->formattype = FORMAT_VideoInfo;
    mt->cbFormat = sizeof(VIDEOINFOHEADER);
    VIDEOINFOHEADER* vih = (VIDEOINFOHEADER*)CoTaskMemAlloc(sizeof(VIDEOINFOHEADER));
    if (!vih) return;
    memset(vih, 0, sizeof(*vih));
    vih->rcSource.right = w;
    vih->rcSource.bottom = h;
    vih->rcTarget.right = w;
    vih->rcTarget.bottom = h;
    vih->AvgTimePerFrame = 10000000LL / (fps > 0 ? fps : 30);
    vih->dwBitRate = (DWORD)((uint64_t)w * (uint64_t)h * 24ULL * (uint64_t)(fps > 0 ? fps : 30));
    vih->bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    vih->bmiHeader.biWidth = w;
    vih->bmiHeader.biHeight = h; // Positive = bottom-up BGR24 (standard DirectShow RGB24)
    vih->bmiHeader.biPlanes = 1;
    vih->bmiHeader.biBitCount = 24;
    vih->bmiHeader.biCompression = BI_RGB;
    vih->bmiHeader.biSizeImage = (DWORD)(w * h * 3);
    mt->pbFormat = (BYTE*)vih;
}

static void FreeMediaTypeContents(AM_MEDIA_TYPE* mt) {
    if (mt->cbFormat != 0 && mt->pbFormat != nullptr) {
        CoTaskMemFree(mt->pbFormat);
        mt->cbFormat = 0;
        mt->pbFormat = nullptr;
    }
    if (mt->pUnk != nullptr) {
        mt->pUnk->Release();
        mt->pUnk = nullptr;
    }
}

static bool CopyMediaType(AM_MEDIA_TYPE* dst, const AM_MEDIA_TYPE* src) {
    *dst = *src;
    dst->pbFormat = nullptr;
    dst->cbFormat = 0;
    dst->pUnk = nullptr;
    if (src->cbFormat > 0 && src->pbFormat != nullptr) {
        dst->pbFormat = (BYTE*)CoTaskMemAlloc(src->cbFormat);
        if (!dst->pbFormat) return false;
        memcpy(dst->pbFormat, src->pbFormat, src->cbFormat);
        dst->cbFormat = src->cbFormat;
    }
    if (src->pUnk) {
        dst->pUnk = src->pUnk;
        dst->pUnk->AddRef();
    }
    return true;
}

class GDFilter;
class GDPin;

class GDEnumMediaTypes : public IEnumMediaTypes {
    LONG ref_;
    int idx_;
    AM_MEDIA_TYPE cur_;
    bool hasCur_;
public:
    GDEnumMediaTypes(const AM_MEDIA_TYPE* cur, bool hasCur, int start = 0)
        : ref_(1), idx_(start), hasCur_(hasCur) {
        memset(&cur_, 0, sizeof(cur_));
        if (hasCur_ && cur) CopyMediaType(&cur_, cur);
    }
    ~GDEnumMediaTypes() { FreeMediaTypeContents(&cur_); }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == IID_IUnknown || riid == IID_IEnumMediaTypes) { *ppv = this; AddRef(); return S_OK; }
        *ppv = nullptr; return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&ref_); }
    ULONG STDMETHODCALLTYPE Release() override {
        LONG r = InterlockedDecrement(&ref_);
        if (r == 0) delete this;
        return r;
    }
    HRESULT STDMETHODCALLTYPE Next(ULONG c, AM_MEDIA_TYPE** pp, ULONG* pcFetched) override {
        if (!pp) return E_POINTER;
        ULONG fetched = 0;
        while (fetched < c && idx_ < kPresetCount) {
            AM_MEDIA_TYPE* mt = (AM_MEDIA_TYPE*)CoTaskMemAlloc(sizeof(AM_MEDIA_TYPE));
            if (!mt) break;
            const ResPreset& p = kPresets[idx_];
            FillRgb24MediaType(mt, p.w, p.h, p.fps);
            pp[fetched++] = mt;
            idx_++;
        }
        if (pcFetched) *pcFetched = fetched;
        return (fetched == c) ? S_OK : S_FALSE;
    }
    HRESULT STDMETHODCALLTYPE Skip(ULONG c) override {
        idx_ += (int)c;
        return (idx_ <= kPresetCount) ? S_OK : S_FALSE;
    }
    HRESULT STDMETHODCALLTYPE Reset() override { idx_ = 0; return S_OK; }
    HRESULT STDMETHODCALLTYPE Clone(IEnumMediaTypes** pp) override {
        if (!pp) return E_POINTER;
        *pp = new GDEnumMediaTypes(&cur_, hasCur_, idx_);
        return S_OK;
    }
};

class GDEnumPins : public IEnumPins {
    LONG ref_;
    IPin* pin_;
    int idx_;
public:
    GDEnumPins(IPin* pin, int start = 0) : ref_(1), pin_(pin), idx_(start) {
        if (pin_) pin_->AddRef();
    }
    ~GDEnumPins() { if (pin_) pin_->Release(); }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == IID_IUnknown || riid == IID_IEnumPins) { *ppv = this; AddRef(); return S_OK; }
        *ppv = nullptr; return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&ref_); }
    ULONG STDMETHODCALLTYPE Release() override {
        LONG r = InterlockedDecrement(&ref_);
        if (r == 0) delete this;
        return r;
    }
    HRESULT STDMETHODCALLTYPE Next(ULONG c, IPin** pp, ULONG* pcFetched) override {
        if (!pp) return E_POINTER;
        ULONG fetched = 0;
        if (c > 0 && idx_ == 0 && pin_) {
            pp[0] = pin_;
            pin_->AddRef();
            fetched = 1;
            idx_ = 1;
        }
        if (pcFetched) *pcFetched = fetched;
        return (fetched == c) ? S_OK : S_FALSE;
    }
    HRESULT STDMETHODCALLTYPE Skip(ULONG c) override {
        idx_ += (int)c;
        return (idx_ <= 1) ? S_OK : S_FALSE;
    }
    HRESULT STDMETHODCALLTYPE Reset() override { idx_ = 0; return S_OK; }
    HRESULT STDMETHODCALLTYPE Clone(IEnumPins** pp) override {
        if (!pp) return E_POINTER;
        *pp = new GDEnumPins(pin_, idx_);
        return S_OK;
    }
};

class GDPin : public IPin, public IAMStreamConfig, public IKsPropertySet, public IQualityControl {
    friend class GDFilter;
    LONG ref_;
    GDFilter* filter_;
    CRITICAL_SECTION cs_;
    IPin* connected_;
    IMemInputPin* inputPin_;
    IMemAllocator* alloc_;
    AM_MEDIA_TYPE mt_;
    HANDLE thread_;
    HANDLE stopEvt_;
    REFERENCE_TIME streamStart_;
    HANDLE shm_;
    BYTE* shmView_;
    bool flushing_;
public:
    GDPin(GDFilter* filter)
        : ref_(1), filter_(filter), connected_(nullptr), inputPin_(nullptr), alloc_(nullptr),
          thread_(nullptr), stopEvt_(nullptr), streamStart_(0), shm_(nullptr), shmView_(nullptr),
          flushing_(false) {
        InitializeCriticalSection(&cs_);
        FillRgb24MediaType(&mt_, kPresets[0].w, kPresets[0].h, kPresets[0].fps);
        stopEvt_ = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    }
    ~GDPin() {
        StopStreaming();
        CloseShm();
        if (connected_) { connected_->Release(); connected_ = nullptr; }
        if (inputPin_) { inputPin_->Release(); inputPin_ = nullptr; }
        if (alloc_) { alloc_->Release(); alloc_ = nullptr; }
        FreeMediaTypeContents(&mt_);
        if (stopEvt_) CloseHandle(stopEvt_);
        DeleteCriticalSection(&cs_);
    }

    void OpenShmIfNeeded() {
        if (shmView_) return;
        shm_ = OpenFileMappingW(FILE_MAP_READ, FALSE, kShmName);
        if (shm_) {
            shmView_ = (BYTE*)MapViewOfFile(shm_, FILE_MAP_READ, 0, 0,
                sizeof(VCamSharedHeader) + kMaxPixelsBytes);
            if (!shmView_) {
                CloseHandle(shm_);
                shm_ = nullptr;
            }
        }
    }
    void CloseShm() {
        if (shmView_) { UnmapViewOfFile(shmView_); shmView_ = nullptr; }
        if (shm_) { CloseHandle(shm_); shm_ = nullptr; }
    }

    LONG CurrentW() const {
        if (mt_.pbFormat && mt_.cbFormat >= sizeof(VIDEOINFOHEADER))
            return ((VIDEOINFOHEADER*)mt_.pbFormat)->bmiHeader.biWidth;
        return 720;
    }
    LONG CurrentH() const {
        if (mt_.pbFormat && mt_.cbFormat >= sizeof(VIDEOINFOHEADER)) {
            LONG h = ((VIDEOINFOHEADER*)mt_.pbFormat)->bmiHeader.biHeight;
            return h < 0 ? -h : h;
        }
        return 1280;
    }
    int CurrentFps() const {
        if (mt_.pbFormat && mt_.cbFormat >= sizeof(VIDEOINFOHEADER)) {
            REFERENCE_TIME t = ((VIDEOINFOHEADER*)mt_.pbFormat)->AvgTimePerFrame;
            if (t > 0) return (int)(10000000LL / t);
        }
        return 30;
    }

    static bool IsValidMediaType(const AM_MEDIA_TYPE* pmt) {
        if (!pmt) return false;
        if (pmt->majortype != MEDIATYPE_Video || pmt->subtype != MEDIASUBTYPE_RGB24) return false;
        if (pmt->formattype != FORMAT_VideoInfo || !pmt->pbFormat || pmt->cbFormat < sizeof(VIDEOINFOHEADER)) return false;
        const VIDEOINFOHEADER* vih = (const VIDEOINFOHEADER*)pmt->pbFormat;
        LONG w = vih->bmiHeader.biWidth;
        LONG h = vih->bmiHeader.biHeight < 0 ? -vih->bmiHeader.biHeight : vih->bmiHeader.biHeight;
        if (w <= 0 || h <= 0 || (uint32_t)w > kMaxDim || (uint32_t)h > kMaxDim ||
            ((size_t)w * (size_t)h * 3u) > kMaxPixelsBytes) return false;
        if (vih->bmiHeader.biBitCount != 24) return false;
        return true;
    }

    static void FillChromaFallback(BYTE* dst, LONG w, LONG h) {
        // Default chroma green #00B140 -> BGR (0x40, 0xB1, 0x00)
        size_t px = (size_t)w * (size_t)h;
        for (size_t i = 0; i < px; i++) {
            dst[i * 3 + 0] = 0x40;
            dst[i * 3 + 1] = 0xB1;
            dst[i * 3 + 2] = 0x00;
        }
    }

    static void ScaleBilinearBgr24(const BYTE* src, int sw, int sh, BYTE* dst, int dw, int dh) {
        if (sw == dw && sh == dh) {
            memcpy(dst, src, (size_t)dw * (size_t)dh * 3u);
            return;
        }
        // Cover-fit center crop preserving aspect ratio with smooth bilinear sampling
        float srcAsp = (float)sw / (float)sh;
        float dstAsp = (float)dw / (float)dh;
        float cw = (float)sw, ch = (float)sh, ox = 0.0f, oy = 0.0f;
        if (srcAsp > dstAsp) {
            cw = (float)sh * dstAsp;
            ox = ((float)sw - cw) * 0.5f;
        } else {
            ch = (float)sw / dstAsp;
            oy = ((float)sh - ch) * 0.5f;
        }
        float maxSx = (float)(sw - 1);
        float maxSy = (float)(sh - 1);
        float scaleX = cw / (float)dw;
        float scaleY = ch / (float)dh;
        for (int y = 0; y < dh; y++) {
            float fy = oy + ((float)y + 0.5f) * scaleY - 0.5f;
            if (fy < 0.0f) fy = 0.0f;
            if (fy > maxSy) fy = maxSy;
            int y0 = (int)fy;
            int y1 = (y0 + 1 < sh) ? (y0 + 1) : y0;
            float wy = fy - (float)y0;
            const BYTE* row0 = src + (size_t)y0 * (size_t)sw * 3u;
            const BYTE* row1 = src + (size_t)y1 * (size_t)sw * 3u;
            BYTE* drow = dst + (size_t)y * (size_t)dw * 3u;
            for (int x = 0; x < dw; x++) {
                float fx = ox + ((float)x + 0.5f) * scaleX - 0.5f;
                if (fx < 0.0f) fx = 0.0f;
                if (fx > maxSx) fx = maxSx;
                int x0 = (int)fx;
                int x1 = (x0 + 1 < sw) ? (x0 + 1) : x0;
                float wx = fx - (float)x0;
                float iwx = 1.0f - wx;
                float iwy = 1.0f - wy;
                const BYTE* p00 = row0 + (size_t)x0 * 3u;
                const BYTE* p10 = row0 + (size_t)x1 * 3u;
                const BYTE* p01 = row1 + (size_t)x0 * 3u;
                const BYTE* p11 = row1 + (size_t)x1 * 3u;
                for (int c = 0; c < 3; c++) {
                    float top = (float)p00[c] * iwx + (float)p10[c] * wx;
                    float bot = (float)p01[c] * iwx + (float)p11[c] * wx;
                    int v = (int)(top * iwy + bot * wy + 0.5f);
                    drow[x * 3 + c] = (BYTE)(v < 0 ? 0 : (v > 255 ? 255 : v));
                }
            }
        }
    }

    static DWORD WINAPI StreamThreadProc(LPVOID param) {
        GDPin* self = (GDPin*)param;
        int fps = self->CurrentFps();
        if (fps < 15) fps = 30;
        LONG w = self->CurrentW();
        LONG h = self->CurrentH();
        REFERENCE_TIME rtStep = 10000000LL / fps;
        REFERENCE_TIME rt = 0;

        // 1ms timer resolution so 60 FPS sleeps (~16.6ms) do not stall at ~32 FPS!
        timeBeginPeriod(1);
        LARGE_INTEGER qpf, nextQpc, nowQpc;
        QueryPerformanceFrequency(&qpf);
        QueryPerformanceCounter(&nextQpc);
        LONGLONG stepQpc = qpf.QuadPart / fps;

        while (WaitForSingleObject(self->stopEvt_, 0) == WAIT_TIMEOUT) {
            IMediaSample* msample = nullptr;
            IMemAllocator* alloc = nullptr;
            IMemInputPin* input = nullptr;
            EnterCriticalSection(&self->cs_);
            alloc = self->alloc_;
            input = self->inputPin_;
            if (alloc) alloc->AddRef();
            if (input) input->AddRef();
            LeaveCriticalSection(&self->cs_);

            if (!alloc || !input) {
                if (alloc) alloc->Release();
                if (input) input->Release();
                break;
            }

            HRESULT hr = alloc->GetBuffer(&msample, nullptr, nullptr, 0);
            if (SUCCEEDED(hr) && msample) {
                BYTE* buf = nullptr;
                long bufLen = msample->GetSize();
                long need = w * h * 3;
                if (SUCCEEDED(msample->GetPointer(&buf)) && buf && bufLen >= need) {
                    self->OpenShmIfNeeded();
                    bool copied = false;
                    if (self->shmView_) {
                        const VCamSharedHeader* hdr = (const VCamSharedHeader*)self->shmView_;
                        ULONGLONG now = GetTickCount64();
                        if (hdr->magic == kShmMagic && hdr->version == kShmVersion &&
                            hdr->active == 1 && hdr->width > 0 && hdr->height > 0 &&
                            hdr->width <= kMaxDim && hdr->height <= kMaxDim &&
                            ((size_t)hdr->width * (size_t)hdr->height * 3u) <= kMaxPixelsBytes &&
                            (now - hdr->heartbeat_ms) < 2500ULL) {
                            const BYTE* px = self->shmView_ + sizeof(VCamSharedHeader);
                            ScaleBilinearBgr24(px, (int)hdr->width, (int)hdr->height, buf, (int)w, (int)h);
                            copied = true;
                        } else if (hdr->active == 0) {
                            // Keep alive with clean chroma frame so receiver doesn't hang
                        }
                    }
                    if (!copied) {
                        FillChromaFallback(buf, w, h);
                    }
                    msample->SetActualDataLength(need);
                    REFERENCE_TIME rtEnd = rt + rtStep;
                    msample->SetTime(&rt, &rtEnd);
                    msample->SetSyncPoint(TRUE);
                    rt = rtEnd;
                    input->Receive(msample);
                }
                msample->Release();
            }
            alloc->Release();
            input->Release();

            nextQpc.QuadPart += stepQpc;
            QueryPerformanceCounter(&nowQpc);
            LONGLONG remainTicks = nextQpc.QuadPart - nowQpc.QuadPart;
            if (remainTicks > 0) {
                DWORD waitMs = (DWORD)((remainTicks * 1000LL) / qpf.QuadPart);
                if (waitMs > 0) WaitForSingleObject(self->stopEvt_, waitMs);
            } else {
                nextQpc = nowQpc;
            }
        }
        timeEndPeriod(1);
        return 0;
    }

    HRESULT StartStreaming(REFERENCE_TIME tStart) {
        EnterCriticalSection(&cs_);
        streamStart_ = tStart;
        if (thread_) { LeaveCriticalSection(&cs_); return S_OK; }
        if (!connected_ || !inputPin_ || !alloc_) { LeaveCriticalSection(&cs_); return S_OK; }
        alloc_->Commit();
        ResetEvent(stopEvt_);
        thread_ = CreateThread(nullptr, 0, StreamThreadProc, this, 0, nullptr);
        LeaveCriticalSection(&cs_);
        return S_OK;
    }

    HRESULT StopStreaming() {
        HANDLE th = nullptr;
        EnterCriticalSection(&cs_);
        if (stopEvt_) SetEvent(stopEvt_);
        if (alloc_) alloc_->Decommit();
        th = thread_;
        thread_ = nullptr;
        LeaveCriticalSection(&cs_);
        if (th) {
            WaitForSingleObject(th, 2000);
            CloseHandle(th);
        }
        CloseShm();
        return S_OK;
    }

    // IUnknown
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == IID_IUnknown || riid == IID_IPin) { *ppv = (IPin*)this; AddRef(); return S_OK; }
        if (riid == IID_IAMStreamConfig) { *ppv = (IAMStreamConfig*)this; AddRef(); return S_OK; }
        if (riid == IID_IKsPropertySet) { *ppv = (IKsPropertySet*)this; AddRef(); return S_OK; }
        if (riid == IID_IQualityControl) { *ppv = (IQualityControl*)this; AddRef(); return S_OK; }
        *ppv = nullptr; return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&ref_); }
    ULONG STDMETHODCALLTYPE Release() override {
        LONG r = InterlockedDecrement(&ref_);
        if (r == 0) delete this;
        return r;
    }

    // IPin
    HRESULT STDMETHODCALLTYPE Connect(IPin* pReceivePin, const AM_MEDIA_TYPE* pmt) override {
        if (!pReceivePin) return E_POINTER;
        EnterCriticalSection(&cs_);
        if (connected_) { LeaveCriticalSection(&cs_); return VFW_E_ALREADY_CONNECTED; }

        AM_MEDIA_TYPE tryMt;
        memset(&tryMt, 0, sizeof(tryMt));
        if (pmt && IsValidMediaType(pmt)) {
            CopyMediaType(&tryMt, pmt);
        } else if (pmt) {
            LeaveCriticalSection(&cs_);
            return VFW_E_TYPE_NOT_ACCEPTED;
        } else {
            CopyMediaType(&tryMt, &mt_);
        }

        HRESULT hr = pReceivePin->ReceiveConnection(this, &tryMt);
        if (FAILED(hr)) {
            FreeMediaTypeContents(&tryMt);
            LeaveCriticalSection(&cs_);
            return hr;
        }

        IMemInputPin* inp = nullptr;
        hr = pReceivePin->QueryInterface(IID_IMemInputPin, (void**)&inp);
        if (FAILED(hr) || !inp) {
            pReceivePin->Disconnect();
            FreeMediaTypeContents(&tryMt);
            LeaveCriticalSection(&cs_);
            return VFW_E_NO_TRANSPORT;
        }

        IMemAllocator* alloc = nullptr;
        hr = inp->GetAllocator(&alloc);
        if (FAILED(hr) || !alloc) {
            hr = CoCreateInstance(CLSID_MemoryAllocator, nullptr, CLSCTX_INPROC_SERVER,
                IID_IMemAllocator, (void**)&alloc);
        }
        if (FAILED(hr) || !alloc) {
            inp->Release();
            pReceivePin->Disconnect();
            FreeMediaTypeContents(&tryMt);
            LeaveCriticalSection(&cs_);
            return hr;
        }

        VIDEOINFOHEADER* vih = (VIDEOINFOHEADER*)tryMt.pbFormat;
        LONG w = vih->bmiHeader.biWidth;
        LONG h = vih->bmiHeader.biHeight < 0 ? -vih->bmiHeader.biHeight : vih->bmiHeader.biHeight;
        ALLOCATOR_PROPERTIES req, actual;
        memset(&req, 0, sizeof(req));
        req.cBuffers = 2;
        req.cbBuffer = w * h * 3;
        req.cbAlign = 1;
        hr = alloc->SetProperties(&req, &actual);
        if (FAILED(hr) || actual.cbBuffer < req.cbBuffer) {
            alloc->Release();
            inp->Release();
            pReceivePin->Disconnect();
            FreeMediaTypeContents(&tryMt);
            LeaveCriticalSection(&cs_);
            return E_FAIL;
        }
        inp->NotifyAllocator(alloc, FALSE);

        FreeMediaTypeContents(&mt_);
        CopyMediaType(&mt_, &tryMt);
        FreeMediaTypeContents(&tryMt);

        connected_ = pReceivePin; connected_->AddRef();
        inputPin_ = inp;
        alloc_ = alloc;
        LeaveCriticalSection(&cs_);
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE ReceiveConnection(IPin*, const AM_MEDIA_TYPE*) override { return E_UNEXPECTED; }
    HRESULT STDMETHODCALLTYPE Disconnect() override {
        StopStreaming();
        EnterCriticalSection(&cs_);
        if (alloc_) { alloc_->Release(); alloc_ = nullptr; }
        if (inputPin_) { inputPin_->Release(); inputPin_ = nullptr; }
        if (connected_) { connected_->Release(); connected_ = nullptr; }
        LeaveCriticalSection(&cs_);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE ConnectedTo(IPin** pPin) override {
        if (!pPin) return E_POINTER;
        EnterCriticalSection(&cs_);
        if (!connected_) { *pPin = nullptr; LeaveCriticalSection(&cs_); return VFW_E_NOT_CONNECTED; }
        *pPin = connected_; connected_->AddRef();
        LeaveCriticalSection(&cs_);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE ConnectionMediaType(AM_MEDIA_TYPE* pmt) override {
        if (!pmt) return E_POINTER;
        EnterCriticalSection(&cs_);
        if (!connected_) { LeaveCriticalSection(&cs_); return VFW_E_NOT_CONNECTED; }
        CopyMediaType(pmt, &mt_);
        LeaveCriticalSection(&cs_);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE QueryPinInfo(PIN_INFO* pInfo) override;
    HRESULT STDMETHODCALLTYPE QueryDirection(PIN_DIRECTION* pPinDir) override {
        if (!pPinDir) return E_POINTER;
        *pPinDir = PINDIR_OUTPUT;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE QueryId(LPWSTR* Id) override {
        if (!Id) return E_POINTER;
        *Id = (LPWSTR)CoTaskMemAlloc(sizeof(L"Capture"));
        if (!*Id) return E_OUTOFMEMORY;
        wcscpy_s(*Id, 8, L"Capture");
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE QueryAccept(const AM_MEDIA_TYPE* pmt) override {
        return IsValidMediaType(pmt) ? S_OK : S_FALSE;
    }
    HRESULT STDMETHODCALLTYPE EnumMediaTypes(IEnumMediaTypes** ppEnum) override {
        if (!ppEnum) return E_POINTER;
        EnterCriticalSection(&cs_);
        *ppEnum = new GDEnumMediaTypes(&mt_, true);
        LeaveCriticalSection(&cs_);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE QueryInternalConnections(IPin**, ULONG*) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE EndOfStream() override { return E_UNEXPECTED; }
    HRESULT STDMETHODCALLTYPE BeginFlush() override { flushing_ = true; return S_OK; }
    HRESULT STDMETHODCALLTYPE EndFlush() override { flushing_ = false; return S_OK; }
    HRESULT STDMETHODCALLTYPE NewSegment(REFERENCE_TIME, REFERENCE_TIME, double) override { return S_OK; }

    // IAMStreamConfig
    HRESULT STDMETHODCALLTYPE SetFormat(AM_MEDIA_TYPE* pmt) override {
        if (!IsValidMediaType(pmt)) return VFW_E_INVALIDMEDIATYPE;
        EnterCriticalSection(&cs_);
        if (connected_) { LeaveCriticalSection(&cs_); return VFW_E_ALREADY_CONNECTED; }
        FreeMediaTypeContents(&mt_);
        CopyMediaType(&mt_, pmt);
        LeaveCriticalSection(&cs_);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetFormat(AM_MEDIA_TYPE** ppmt) override {
        if (!ppmt) return E_POINTER;
        *ppmt = (AM_MEDIA_TYPE*)CoTaskMemAlloc(sizeof(AM_MEDIA_TYPE));
        if (!*ppmt) return E_OUTOFMEMORY;
        EnterCriticalSection(&cs_);
        CopyMediaType(*ppmt, &mt_);
        LeaveCriticalSection(&cs_);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetNumberOfCapabilities(int* piCount, int* piSize) override {
        if (!piCount || !piSize) return E_POINTER;
        *piCount = kPresetCount;
        *piSize = sizeof(VIDEO_STREAM_CONFIG_CAPS);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetStreamCaps(int iIndex, AM_MEDIA_TYPE** ppmt, BYTE* pSCC) override {
        if (!ppmt || !pSCC) return E_POINTER;
        if (iIndex < 0 || iIndex >= kPresetCount) return S_FALSE;
        const ResPreset& p = kPresets[iIndex];
        *ppmt = (AM_MEDIA_TYPE*)CoTaskMemAlloc(sizeof(AM_MEDIA_TYPE));
        if (!*ppmt) return E_OUTOFMEMORY;
        FillRgb24MediaType(*ppmt, p.w, p.h, p.fps);

        VIDEO_STREAM_CONFIG_CAPS* scc = (VIDEO_STREAM_CONFIG_CAPS*)pSCC;
        memset(scc, 0, sizeof(*scc));
        scc->guid = FORMAT_VideoInfo;
        scc->InputSize.cx = p.w;
        scc->InputSize.cy = p.h;
        scc->MinCroppingSize = scc->InputSize;
        scc->MaxCroppingSize = scc->InputSize;
        scc->CropGranularityX = 1; scc->CropGranularityY = 1;
        scc->CropAlignX = 1; scc->CropAlignY = 1;
        scc->MinOutputSize = scc->InputSize;
        scc->MaxOutputSize = scc->InputSize;
        scc->OutputGranularityX = 1; scc->OutputGranularityY = 1;
        scc->StretchTapsX = 1; scc->StretchTapsY = 1;
        scc->ShrinkTapsX = 1; scc->ShrinkTapsY = 1;
        REFERENCE_TIME t = 10000000LL / p.fps;
        scc->MinFrameInterval = t;
        scc->MaxFrameInterval = t;
        uint64_t bps = (uint64_t)p.w * (uint64_t)p.h * 24ULL * (uint64_t)p.fps;
        scc->MinBitsPerSecond = (DWORD)(bps > 0xFFFFFFFFULL ? 0xFFFFFFFFULL : bps);
        scc->MaxBitsPerSecond = scc->MinBitsPerSecond;
        return S_OK;
    }

    // IKsPropertySet (PIN_CATEGORY_CAPTURE is required by OBS/Chromium/TikTok LIVE Studio!)
    HRESULT STDMETHODCALLTYPE Set(REFGUID, DWORD, LPVOID, DWORD, LPVOID, DWORD) override {
        return E_NOTIMPL;
    }
    HRESULT STDMETHODCALLTYPE Get(REFGUID guidPropSet, DWORD dwPropID, LPVOID, DWORD,
        LPVOID pPropData, DWORD cbPropData, DWORD* pcbReturned) override {
        if (guidPropSet != AMPROPSETID_Pin) return E_PROP_SET_UNSUPPORTED;
        if (dwPropID != AMPROPERTY_PIN_CATEGORY) return E_PROP_ID_UNSUPPORTED;
        if (pcbReturned) *pcbReturned = sizeof(GUID);
        if (!pPropData) return S_OK;
        if (cbPropData < sizeof(GUID)) return E_UNEXPECTED;
        *(GUID*)pPropData = PIN_CATEGORY_CAPTURE;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE QuerySupported(REFGUID guidPropSet, DWORD dwPropID, DWORD* pTypeSupport) override {
        if (guidPropSet != AMPROPSETID_Pin) return E_PROP_SET_UNSUPPORTED;
        if (dwPropID != AMPROPERTY_PIN_CATEGORY) return E_PROP_ID_UNSUPPORTED;
        if (pTypeSupport) *pTypeSupport = KSPROPERTY_SUPPORT_GET;
        return S_OK;
    }

    // IQualityControl
    HRESULT STDMETHODCALLTYPE Notify(IBaseFilter*, Quality) override { return S_OK; }
    HRESULT STDMETHODCALLTYPE SetSink(IQualityControl*) override { return S_OK; }
};

class GDFilter : public IBaseFilter, public IAMFilterMiscFlags {
    LONG ref_;
    FILTER_STATE state_;
    IFilterGraph* graph_;
    IReferenceClock* clock_;
    wchar_t name_[128];
    GDPin* pin_;
    CRITICAL_SECTION cs_;
public:
    GDFilter() : ref_(1), state_(State_Stopped), graph_(nullptr), clock_(nullptr) {
        InitializeCriticalSection(&cs_);
        wcscpy_s(name_, kFriendlyName);
        pin_ = new GDPin(this);
        InterlockedIncrement(&g_dllLocks);
    }
    ~GDFilter() {
        pin_->StopStreaming();
        pin_->Release();
        if (clock_) clock_->Release();
        DeleteCriticalSection(&cs_);
        InterlockedDecrement(&g_dllLocks);
    }

    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == IID_IUnknown || riid == IID_IPersist || riid == IID_IMediaFilter || riid == IID_IBaseFilter) {
            *ppv = (IBaseFilter*)this; AddRef(); return S_OK;
        }
        if (riid == IID_IAMFilterMiscFlags) {
            *ppv = (IAMFilterMiscFlags*)this; AddRef(); return S_OK;
        }
        *ppv = nullptr; return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&ref_); }
    ULONG STDMETHODCALLTYPE Release() override {
        LONG r = InterlockedDecrement(&ref_);
        if (r == 0) delete this;
        return r;
    }
    HRESULT STDMETHODCALLTYPE GetClassID(CLSID* pClsID) override {
        if (!pClsID) return E_POINTER;
        *pClsID = CLSID_GlenDongoVCam;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Stop() override {
        EnterCriticalSection(&cs_);
        state_ = State_Stopped;
        LeaveCriticalSection(&cs_);
        pin_->StopStreaming();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Pause() override {
        EnterCriticalSection(&cs_);
        state_ = State_Paused;
        LeaveCriticalSection(&cs_);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Run(REFERENCE_TIME tStart) override {
        EnterCriticalSection(&cs_);
        state_ = State_Running;
        LeaveCriticalSection(&cs_);
        return pin_->StartStreaming(tStart);
    }
    HRESULT STDMETHODCALLTYPE GetState(DWORD, FILTER_STATE* State) override {
        if (!State) return E_POINTER;
        *State = state_;
        return (state_ == State_Paused) ? VFW_S_CANT_CUE : S_OK;
    }
    HRESULT STDMETHODCALLTYPE SetSyncSource(IReferenceClock* pClock) override {
        EnterCriticalSection(&cs_);
        if (clock_) clock_->Release();
        clock_ = pClock;
        if (clock_) clock_->AddRef();
        LeaveCriticalSection(&cs_);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetSyncSource(IReferenceClock** pClock) override {
        if (!pClock) return E_POINTER;
        EnterCriticalSection(&cs_);
        *pClock = clock_;
        if (clock_) clock_->AddRef();
        LeaveCriticalSection(&cs_);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE EnumPins(IEnumPins** ppEnum) override {
        if (!ppEnum) return E_POINTER;
        *ppEnum = new GDEnumPins(pin_);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE FindPin(LPCWSTR Id, IPin** ppPin) override {
        if (!ppPin) return E_POINTER;
        if (Id && wcscmp(Id, L"Capture") == 0) {
            *ppPin = pin_; pin_->AddRef(); return S_OK;
        }
        *ppPin = nullptr; return VFW_E_NOT_FOUND;
    }
    HRESULT STDMETHODCALLTYPE QueryFilterInfo(FILTER_INFO* pInfo) override {
        if (!pInfo) return E_POINTER;
        wcscpy_s(pInfo->achName, name_);
        pInfo->pGraph = graph_;
        if (graph_) graph_->AddRef();
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE JoinFilterGraph(IFilterGraph* pGraph, LPCWSTR pName) override {
        EnterCriticalSection(&cs_);
        graph_ = pGraph;
        if (pName) wcscpy_s(name_, pName);
        LeaveCriticalSection(&cs_);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE QueryVendorInfo(LPWSTR* pVendorInfo) override {
        if (!pVendorInfo) return E_POINTER;
        *pVendorInfo = (LPWSTR)CoTaskMemAlloc(sizeof(L"Glen Dongo"));
        if (!*pVendorInfo) return E_OUTOFMEMORY;
        wcscpy_s(*pVendorInfo, 11, L"Glen Dongo");
        return S_OK;
    }
    ULONG STDMETHODCALLTYPE GetMiscFlags() override {
        return AM_FILTER_MISC_FLAGS_IS_SOURCE;
    }
};

HRESULT STDMETHODCALLTYPE GDPin::QueryPinInfo(PIN_INFO* pInfo) {
    if (!pInfo) return E_POINTER;
    pInfo->pFilter = filter_;
    if (filter_) filter_->AddRef();
    pInfo->dir = PINDIR_OUTPUT;
    wcscpy_s(pInfo->achName, L"Capture");
    return S_OK;
}

class GDClassFactory : public IClassFactory {
    LONG ref_;
public:
    GDClassFactory() : ref_(1) { InterlockedIncrement(&g_dllLocks); }
    ~GDClassFactory() { InterlockedDecrement(&g_dllLocks); }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == IID_IUnknown || riid == IID_IClassFactory) { *ppv = this; AddRef(); return S_OK; }
        *ppv = nullptr; return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&ref_); }
    ULONG STDMETHODCALLTYPE Release() override {
        LONG r = InterlockedDecrement(&ref_);
        if (r == 0) delete this;
        return r;
    }
    HRESULT STDMETHODCALLTYPE CreateInstance(IUnknown* pOuter, REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (pOuter) return CLASS_E_NOAGGREGATION;
        GDFilter* f = new (std::nothrow) GDFilter();
        if (!f) return E_OUTOFMEMORY;
        HRESULT hr = f->QueryInterface(riid, ppv);
        f->Release();
        return hr;
    }
    HRESULT STDMETHODCALLTYPE LockServer(BOOL fLock) override {
        if (fLock) InterlockedIncrement(&g_dllLocks);
        else InterlockedDecrement(&g_dllLocks);
        return S_OK;
    }
};

static bool SetRegStr(HKEY root, const wchar_t* sub, const wchar_t* valName, const wchar_t* data) {
    HKEY k = nullptr;
    if (RegCreateKeyExW(root, sub, 0, nullptr, 0, KEY_WRITE, nullptr, &k, nullptr) != ERROR_SUCCESS)
        return false;
    LONG r = RegSetValueExW(k, valName, 0, REG_SZ, (const BYTE*)data, (DWORD)((wcslen(data) + 1) * sizeof(wchar_t)));
    RegCloseKey(k);
    return r == ERROR_SUCCESS;
}

extern "C" {

BOOL WINAPI DllMain(HINSTANCE hInst, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_hModule = hInst;
        DisableThreadLibraryCalls(hInst);
    }
    return TRUE;
}

HRESULT STDAPICALLTYPE DllGetClassObject(REFCLSID rclsid, REFIID riid, LPVOID* ppv) {
    if (!ppv) return E_POINTER;
    if (rclsid != CLSID_GlenDongoVCam) return CLASS_E_CLASSNOTAVAILABLE;
    GDClassFactory* cf = new (std::nothrow) GDClassFactory();
    if (!cf) return E_OUTOFMEMORY;
    HRESULT hr = cf->QueryInterface(riid, ppv);
    cf->Release();
    return hr;
}

HRESULT STDAPICALLTYPE DllCanUnloadNow() {
    return (g_dllLocks == 0) ? S_OK : S_FALSE;
}

HRESULT STDAPICALLTYPE DllRegisterServer() {
    wchar_t dllPath[MAX_PATH] = {};
    if (!GetModuleFileNameW(g_hModule, dllPath, MAX_PATH)) return SELFREG_E_CLASS;

    wchar_t clsidKey[256], inprocKey[256];
    swprintf_s(clsidKey, L"CLSID\\%s", kClsidStr);
    swprintf_s(inprocKey, L"CLSID\\%s\\InprocServer32", kClsidStr);
    if (!SetRegStr(HKEY_CLASSES_ROOT, clsidKey, nullptr, kFriendlyName)) return E_ACCESSDENIED;
    if (!SetRegStr(HKEY_CLASSES_ROOT, inprocKey, nullptr, dllPath)) return E_ACCESSDENIED;
    if (!SetRegStr(HKEY_CLASSES_ROOT, inprocKey, L"ThreadingModel", L"Both")) return E_ACCESSDENIED;

    CoInitialize(nullptr);
    IFilterMapper2* mapper = nullptr;
    HRESULT hr = CoCreateInstance(CLSID_FilterMapper2, nullptr, CLSCTX_INPROC_SERVER,
        IID_IFilterMapper2, (void**)&mapper);
    if (SUCCEEDED(hr) && mapper) {
        const REGPINTYPES pinTypes = { &MEDIATYPE_Video, &MEDIASUBTYPE_RGB24 };
        const REGFILTERPINS2 pin = {
            REG_PINFLAG_B_OUTPUT, 1, 1, &pinTypes, 0, nullptr, &PIN_CATEGORY_CAPTURE
        };
        REGFILTER2 rf2;
        rf2.dwVersion = 2;
        rf2.dwMerit = MERIT_DO_NOT_USE;
        rf2.cPins2 = 1;
        rf2.rgPins2 = &pin;
        hr = mapper->RegisterFilter(CLSID_GlenDongoVCam, kFriendlyName, nullptr,
            &CLSID_VideoInputDeviceCategory, nullptr, &rf2);
        mapper->Release();
    }
    CoUninitialize();
    return SUCCEEDED(hr) ? S_OK : hr;
}

HRESULT STDAPICALLTYPE DllUnregisterServer() {
    CoInitialize(nullptr);
    IFilterMapper2* mapper = nullptr;
    if (SUCCEEDED(CoCreateInstance(CLSID_FilterMapper2, nullptr, CLSCTX_INPROC_SERVER,
        IID_IFilterMapper2, (void**)&mapper)) && mapper) {
        mapper->UnregisterFilter(&CLSID_VideoInputDeviceCategory, nullptr, CLSID_GlenDongoVCam);
        mapper->Release();
    }
    CoUninitialize();

    wchar_t inprocKey[256], clsidKey[256], instKey[256];
    swprintf_s(inprocKey, L"CLSID\\%s\\InprocServer32", kClsidStr);
    swprintf_s(clsidKey, L"CLSID\\%s", kClsidStr);
    swprintf_s(instKey, L"CLSID\\%s\\Instance\\%s", kCatStr, kClsidStr);
    RegDeleteKeyW(HKEY_CLASSES_ROOT, instKey);
    RegDeleteKeyW(HKEY_CLASSES_ROOT, inprocKey);
    RegDeleteKeyW(HKEY_CLASSES_ROOT, clsidKey);
    return S_OK;
}

} // extern "C"
