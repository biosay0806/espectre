// Win32 FFI + 绘制工具（纯手写，不依赖任何 crate）
#![allow(non_snake_case, non_camel_case_types, unused)]

use std::ffi::c_void;

pub type HWND = isize;
pub type HDC = isize;
pub type HINSTANCE = isize;
pub type HGDIOBJ = isize;
pub type HFONT = isize;
pub type HBRUSH = isize;
pub type HPEN = isize;
pub type HBITMAP = isize;
pub type HICON = isize;
pub type HCURSOR = isize;
pub type LRESULT = isize;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type COLORREF = u32;
pub type BOOL = i32;
pub type LPCWSTR = *const u16;

pub const WS_OVERLAPPED: u32 = 0x0000_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;

pub const CS_HREDRAW: u32 = 1;
pub const CS_VREDRAW: u32 = 2;

pub const WM_CREATE: u32 = 0x0001;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_APP: u32 = 0x8000;
pub const WM_REPAINT: u32 = WM_APP + 1;

pub const SRCCOPY: u32 = 0x00CC_0020;
pub const DIB_RGB_COLORS: u32 = 0;
pub const HALFTONE: i32 = 4;
pub const TRANSPARENT: i32 = 1;
pub const NULL_BRUSH: i32 = 5;
pub const DEFAULT_CHARSET: u32 = 1;
pub const CLEARTYPE_QUALITY: u32 = 5;
pub const DEFAULT_PITCH: u32 = 0;

pub const DT_LEFT: u32 = 0;
pub const DT_CENTER: u32 = 0x0001;
pub const DT_VCENTER: u32 = 0x0004;
pub const DT_SINGLELINE: u32 = 0x0020;
pub const DT_END_ELLIPSIS: u32 = 0x8000;
pub const DT_NOPREFIX: u32 = 0x0800;

pub const TME_LEAVE: u32 = 0x0000_0002;
pub const SW_SHOWNORMAL: i32 = 1;
pub const SM_CXSCREEN: i32 = 0;
pub const SM_CYSCREEN: i32 = 1;
pub const LOGPIXELSX: i32 = 88;

pub const IDI_APPLICATION: usize = 32512;
pub const IDC_ARROW: usize = 32512;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
}

pub type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cbSize: u32,
    pub style: u32,
    pub lpfnWndProc: Option<WNDPROC>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: LPCWSTR,
    pub lpszClassName: LPCWSTR,
    pub hIconSm: HICON,
}

#[repr(C)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: BOOL,
    pub rcPaint: RECT,
    pub fRestore: BOOL,
    pub fIncUpdate: BOOL,
    pub rgbReserved: [u8; 32],
}

#[repr(C)]
pub struct TRACKMOUSEEVENT {
    pub cbSize: u32,
    pub dwFlags: u32,
    pub hwndTrack: HWND,
    pub dwHoverTime: u32,
}

#[repr(C)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(
        dwExStyle: u32, lpClassName: LPCWSTR, lpWindowName: LPCWSTR, dwStyle: u32,
        x: i32, y: i32, nWidth: i32, nHeight: i32, hWndParent: HWND, hMenu: isize,
        hInstance: HINSTANCE, lpParam: *mut c_void,
    ) -> HWND;
    pub fn DefWindowProcW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn ShowWindow(hwnd: HWND, nCmdShow: i32) -> BOOL;
    pub fn UpdateWindow(hwnd: HWND) -> BOOL;
    pub fn GetMessageW(lpmsg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> BOOL;
    pub fn TranslateMessage(lpmsg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(lpmsg: *const MSG) -> LRESULT;
    pub fn PostMessageW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> BOOL;
    pub fn PostQuitMessage(code: i32);
    pub fn InvalidateRect(hwnd: HWND, lprc: *const RECT, erase: BOOL) -> BOOL;
    pub fn BeginPaint(hwnd: HWND, lp: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hwnd: HWND, lp: *const PAINTSTRUCT) -> BOOL;
    pub fn LoadCursorW(h: HINSTANCE, name: LPCWSTR) -> HCURSOR;
    pub fn LoadIconW(h: HINSTANCE, name: LPCWSTR) -> HICON;
    pub fn SetTimer(hwnd: HWND, id: usize, elapse: u32, f: *mut c_void) -> usize;
    pub fn KillTimer(hwnd: HWND, id: usize) -> BOOL;
    pub fn TrackMouseEvent(e: *mut TRACKMOUSEEVENT) -> BOOL;
    pub fn SetProcessDPIAware() -> BOOL;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn GetClientRect(hwnd: HWND, rc: *mut RECT) -> BOOL;
    pub fn AdjustWindowRectEx(rc: *mut RECT, style: u32, menu: BOOL, ex: u32) -> BOOL;
    pub fn GetDC(hwnd: HWND) -> HDC;
    pub fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
    pub fn MessageBoxW(hwnd: HWND, text: LPCWSTR, cap: LPCWSTR, typ: u32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn ShellExecuteW(hwnd: HWND, op: LPCWSTR, file: LPCWSTR, param: LPCWSTR, dir: LPCWSTR, show: i32) -> HINSTANCE;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn CreateCompatibleBitmap(hdc: HDC, w: i32, h: i32) -> HBITMAP;
    pub fn SelectObject(hdc: HDC, obj: HGDIOBJ) -> HGDIOBJ;
    pub fn BitBlt(hdc: HDC, x: i32, y: i32, w: i32, h: i32, src: HDC, sx: i32, sy: i32, rop: u32) -> BOOL;
    pub fn DeleteDC(hdc: HDC) -> BOOL;
    pub fn DeleteObject(obj: HGDIOBJ) -> BOOL;
    pub fn CreateSolidBrush(c: COLORREF) -> HBRUSH;
    pub fn CreatePen(style: i32, width: i32, c: COLORREF) -> HPEN;
    pub fn CreateFontW(
        cHeight: i32, cWidth: i32, cEscapement: i32, cOrientation: i32, cWeight: i32,
        bItalic: u32, bUnderline: u32, bStrikeOut: u32, iCharSet: u32, iOutPrecision: u32,
        iClipPrecision: u32, iQuality: u32, iPitchAndFamily: u32, pszFaceName: LPCWSTR,
    ) -> HFONT;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn SetTextColor(hdc: HDC, c: COLORREF) -> COLORREF;
    pub fn RoundRect(hdc: HDC, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> BOOL;
    pub fn Rectangle(hdc: HDC, l: i32, t: i32, r: i32, b: i32) -> BOOL;
    pub fn Ellipse(hdc: HDC, l: i32, t: i32, r: i32, b: i32) -> BOOL;
    pub fn GetStockObject(i: i32) -> HGDIOBJ;
    pub fn SetStretchBltMode(hdc: HDC, mode: i32) -> i32;
    pub fn SetBrushOrgEx(hdc: HDC, x: i32, y: i32, p: *mut POINT) -> BOOL;
    pub fn StretchDIBits(
        hdc: HDC, xd: i32, yd: i32, wd: i32, hd: i32, xs: i32, ys: i32, ws: i32, hs: i32,
        bits: *const c_void, bmi: *const c_void, usage: u32, rop: u32,
    ) -> i32;
    pub fn GetDeviceCaps(hdc: HDC, index: i32) -> i32;
}

// ---------- 小工具 ----------

pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn rc(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t, right: r, bottom: b }
}

/// 实心圆角矩形
pub unsafe fn fill_rrect(hdc: HDC, r: RECT, fill: COLORREF, border: COLORREF, radius: i32) {
    let br = CreateSolidBrush(fill);
    let pen = CreatePen(0, 1, border);
    let ob = SelectObject(hdc, br as HGDIOBJ);
    let op = SelectObject(hdc, pen as HGDIOBJ);
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
    DeleteObject(br as HGDIOBJ);
    DeleteObject(pen as HGDIOBJ);
}

/// 实心圆
pub unsafe fn fill_dot(hdc: HDC, cx: i32, cy: i32, rad: i32, color: COLORREF) {
    let br = CreateSolidBrush(color);
    let pen = CreatePen(0, 1, color);
    let ob = SelectObject(hdc, br as HGDIOBJ);
    let op = SelectObject(hdc, pen as HGDIOBJ);
    Ellipse(hdc, cx - rad, cy - rad, cx + rad, cy + rad);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
    DeleteObject(br as HGDIOBJ);
    DeleteObject(pen as HGDIOBJ);
}

/// 画一行文字（透明底）
pub unsafe fn draw_text(hdc: HDC, font: HFONT, s: &str, r: RECT, color: COLORREF, flags: u32) {
    let w = wide(s);
    SelectObject(hdc, font as HGDIOBJ);
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, color);
    let mut rr = r;
    DrawTextW(hdc, w.as_ptr(), -1, &mut rr, flags);
}

#[link(name = "user32")]
extern "system" {
    pub fn DrawTextW(hdc: HDC, text: LPCWSTR, len: i32, rc: *mut RECT, format: u32) -> i32;
}

/// 嵌入的 BMP：解析文件头并拉伸绘制
pub struct BgImage {
    pub bmi: *const BITMAPINFOHEADER,
    pub bits: *const c_void,
    pub w: i32,
    pub h: i32,
}

impl BgImage {
    pub fn from_bmp(data: &'static [u8]) -> Option<BgImage> {
        if data.len() < 54 || &data[0..2] != b"BM" {
            return None;
        }
        let off = u32::from_le_bytes([data[10], data[11], data[12], data[13]]) as usize;
        if off >= data.len() {
            return None;
        }
        let bmi = unsafe { data.as_ptr().add(14) as *const BITMAPINFOHEADER };
        let w = unsafe { (*bmi).biWidth };
        let h = unsafe { (*bmi).biHeight };
        Some(BgImage {
            bmi,
            bits: unsafe { data.as_ptr().add(off) as *const c_void },
            w,
            h: h.abs(),
        })
    }

    pub unsafe fn draw(&self, hdc: HDC, dst: RECT) {
        SetStretchBltMode(hdc, HALFTONE);
        SetBrushOrgEx(hdc, 0, 0, std::ptr::null_mut());
        StretchDIBits(
            hdc, dst.left, dst.top,
            dst.right - dst.left, dst.bottom - dst.top,
            0, 0, self.w, self.h,
            self.bits, self.bmi as *const c_void, DIB_RGB_COLORS, SRCCOPY,
        );
    }
}
