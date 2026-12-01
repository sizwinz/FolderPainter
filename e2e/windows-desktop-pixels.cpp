#define UNICODE
#define _UNICODE
#define NOMINMAX
#include <windows.h>
#include <exdisp.h>
#include <shlobj.h>
#include <shlguid.h>
#include <shlwapi.h>
#include <wrl/client.h>
#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <vector>

using Microsoft::WRL::ComPtr;

static HRESULT desktop_view(ComPtr<IShellView>& view) {
    ComPtr<IShellWindows> windows;
    HRESULT result = CoCreateInstance(CLSID_ShellWindows, nullptr, CLSCTX_ALL, IID_PPV_ARGS(&windows));
    if (FAILED(result)) return result;
    VARIANT location{}, empty{};
    location.vt = VT_I4;
    location.lVal = CSIDL_DESKTOP;
    long hwnd = 0;
    ComPtr<IDispatch> dispatch;
    result = windows->FindWindowSW(&location, &empty, SWC_DESKTOP, &hwnd, SWFO_NEEDDISPATCH, &dispatch);
    if (FAILED(result) || !dispatch) return E_FAIL;
    ComPtr<IServiceProvider> services;
    ComPtr<IShellBrowser> browser;
    if (FAILED(dispatch.As(&services)) || FAILED(services->QueryService(SID_STopLevelBrowser, IID_PPV_ARGS(&browser)))) return E_FAIL;
    return browser->QueryActiveShellView(&view);
}

static bool icon_position(const ComPtr<IShellView>& view, const wchar_t* path, POINT& position, int& size) {
    ComPtr<IFolderView2> layout;
    ComPtr<IShellFolder> folder;
    ComPtr<IEnumIDList> entries;
    FOLDERVIEWMODE mode;
    if (FAILED(view.As(&layout)) || FAILED(layout->GetViewModeAndIconSize(&mode, &size)) || size <= 0 ||
        FAILED(layout->GetFolder(IID_PPV_ARGS(&folder))) || FAILED(layout->Items(SVGIO_ALLVIEW, IID_PPV_ARGS(&entries)))) return false;
    PITEMID_CHILD child = nullptr;
    while (entries->Next(1, &child, nullptr) == S_OK) {
        STRRET name{};
        wchar_t value[MAX_PATH];
        const bool found = SUCCEEDED(folder->GetDisplayNameOf(child, SHGDN_FORPARSING, &name)) &&
            SUCCEEDED(StrRetToBufW(&name, child, value, MAX_PATH)) && _wcsicmp(value, path) == 0 &&
            SUCCEEDED(layout->GetItemPosition(child, &position));
        CoTaskMemFree(child);
        if (found) return true;
    }
    return false;
}

static HWND desktop_icons() {
    HWND view = FindWindowExW(GetShellWindow(), nullptr, L"SHELLDLL_DefView", nullptr);
    for (HWND worker = nullptr; !view && (worker = FindWindowExW(nullptr, worker, L"WorkerW", nullptr));) {
        view = FindWindowExW(worker, nullptr, L"SHELLDLL_DefView", nullptr);
    }
    return view ? FindWindowExW(view, nullptr, L"SysListView32", nullptr) : nullptr;
}

static bool capture_icon(const wchar_t* output, POINT position, int size, unsigned color, int& matches) {
    HWND window = desktop_icons();
    RECT bounds{};
    if (!window || !GetClientRect(window, &bounds)) return false;
    const int left = std::max(0L, position.x - 6);
    const int top = std::max(0L, position.y - 6);
    const int width = std::min(bounds.right, position.x + size + 16) - left;
    const int height = std::min(bounds.bottom, position.y + size + 16) - top;
    if (width <= 0 || height <= 0) return false;

    BITMAPINFO bitmap{};
    bitmap.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bitmap.bmiHeader.biWidth = bounds.right;
    bitmap.bmiHeader.biHeight = -bounds.bottom;
    bitmap.bmiHeader.biPlanes = 1;
    bitmap.bmiHeader.biBitCount = 32;
    void* pixels = nullptr;
    HDC canvas = CreateCompatibleDC(nullptr);
    if (!canvas) return false;
    HBITMAP surface = CreateDIBSection(canvas, &bitmap, DIB_RGB_COLORS, &pixels, nullptr, 0);
    if (!surface) { DeleteDC(canvas); return false; }
    HGDIOBJ original = SelectObject(canvas, surface);
    const bool drawn = PrintWindow(window, canvas, PW_CLIENTONLY | PW_RENDERFULLCONTENT) != FALSE;
    std::vector<RGBQUAD> crop;
    matches = 0;
    if (drawn) {
        crop.reserve(width * height);
        const auto* screen = static_cast<const RGBQUAD*>(pixels);
        for (int y = top; y < top + height; ++y) {
            for (int x = left; x < left + width; ++x) {
                RGBQUAD pixel = screen[y * bounds.right + x];
                if (std::abs(int(pixel.rgbRed) - int(color >> 16 & 255)) <= 12 &&
                    std::abs(int(pixel.rgbGreen) - int(color >> 8 & 255)) <= 12 &&
                    std::abs(int(pixel.rgbBlue) - int(color & 255)) <= 12) ++matches;
                crop.push_back(pixel);
            }
        }
    }
    SelectObject(canvas, original);
    DeleteObject(surface);
    DeleteDC(canvas);
    if (!drawn) return false;

    bitmap.bmiHeader.biWidth = width;
    bitmap.bmiHeader.biHeight = -height;
    BITMAPFILEHEADER file_header{};
    file_header.bfType = 0x4d42;
    file_header.bfOffBits = sizeof(file_header) + sizeof(bitmap.bmiHeader);
    file_header.bfSize = file_header.bfOffBits + static_cast<DWORD>(crop.size() * sizeof(RGBQUAD));
    FILE* file = nullptr;
    if (_wfopen_s(&file, output, L"wb") || !file) return false;
    const bool saved = fwrite(&file_header, sizeof(file_header), 1, file) == 1 &&
        fwrite(&bitmap.bmiHeader, sizeof(bitmap.bmiHeader), 1, file) == 1 &&
        fwrite(crop.data(), sizeof(RGBQUAD), crop.size(), file) == crop.size();
    return fclose(file) == 0 && saved;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 4 && !(argc == 2 && wcscmp(argv[1], L"--refresh") == 0)) return 2;
    if (FAILED(CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED))) return 3;
    int result = 0;
    {
        ComPtr<IShellView> view;
        if (FAILED(desktop_view(view))) result = 4;
        else if (argc == 2) result = FAILED(view->Refresh()) ? 5 : 0;
        else {
            int size = 0, matches = 0;
            POINT position{};
            if (!icon_position(view, argv[1], position, size)) result = 6;
            else if (!capture_icon(argv[2], position, size, wcstoul(argv[3], nullptr, 16), matches)) result = 7;
            else printf("%d\n", matches);
        }
    }
    CoUninitialize();
    return result;
}
