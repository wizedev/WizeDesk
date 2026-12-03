use hbb_common::{bail, log, ResultType};
use std::{io, mem, ptr, ptr::NonNull, slice};
use tao::{platform::windows::WindowExtWindows, window::Window};
use tiny_skia::PixmapMut;
use winapi::{
    shared::windef::{HBITMAP, HDC, HGDIOBJ, HWND, POINT, SIZE},
    um::{
        wingdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
            AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
            DIB_RGB_COLORS, HGDI_ERROR,
        },
        winuser::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, UpdateLayeredWindow,
            GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
            SW_HIDE, ULW_ALPHA, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_EX_TRANSPARENT,
        },
    },
};

pub(super) struct LayeredSurface {
    window: Window,
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: NonNull<u8>,
    len: usize,
    position: POINT,
    size: SIZE,
    visible: bool,
}

impl LayeredSurface {
    pub(super) fn new(window: Window, x: i32, y: i32, w: u32, h: u32) -> ResultType<Self> {
        let hwnd = window.hwnd() as HWND;
        let required =
            (WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT) as isize;
        unsafe {
            let style =
                (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & !(WS_EX_APPWINDOW as isize)) | required;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
            if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & required != required {
                return Err(io::Error::last_os_error().into());
            }
        }
        let dc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
        if dc.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let mut surface = Self {
            window,
            dc,
            bitmap: ptr::null_mut(),
            previous: ptr::null_mut(),
            pixels: NonNull::dangling(),
            len: 0,
            position: POINT { x, y },
            size: SIZE { cx: 0, cy: 0 },
            visible: false,
        };
        surface.set_geometry(x, y, w, h)?;
        Ok(surface)
    }

    pub(super) fn set_geometry(&mut self, x: i32, y: i32, w: u32, h: u32) -> ResultType<()> {
        let (cx, cy) = (i32::try_from(w)?, i32::try_from(h)?);
        if self.size.cx == cx && self.size.cy == cy && self.len != 0 {
            self.position = POINT { x, y };
            return Ok(());
        }
        let Some(len) = (w as usize)
            .checked_mul(h as usize)
            .and_then(|len| len.checked_mul(4))
            .filter(|&len| len > 0 && len <= isize::MAX as usize)
        else {
            bail!("Invalid whiteboard dimensions: {w}x{h}");
        };

        let mut info: BITMAPINFO = unsafe { mem::zeroed() };
        info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = cx;
        info.bmiHeader.biHeight = -cy;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;

        unsafe {
            let mut pixels = ptr::null_mut();
            let bitmap = CreateDIBSection(
                self.dc,
                &info,
                DIB_RGB_COLORS,
                &mut pixels,
                ptr::null_mut(),
                0,
            );
            let Some(pixels) = NonNull::new(pixels.cast::<u8>()).filter(|_| !bitmap.is_null())
            else {
                let err = io::Error::last_os_error();
                if !bitmap.is_null() {
                    DeleteObject(bitmap.cast());
                }
                return Err(err.into());
            };
            let previous = SelectObject(self.dc, bitmap.cast());
            if previous.is_null() || previous == HGDI_ERROR {
                let err = io::Error::last_os_error();
                DeleteObject(bitmap.cast());
                return Err(err.into());
            }
            if self.bitmap.is_null() {
                self.previous = previous;
            } else {
                DeleteObject(self.bitmap.cast());
            }
            self.bitmap = bitmap;
            self.pixels = pixels;
            self.len = len;
            self.position = POINT { x, y };
            self.size = SIZE { cx, cy };
        }
        Ok(())
    }

    pub(super) fn pixmap(&mut self) -> Option<PixmapMut<'_>> {
        // GDI's top-down BGRA DIB shares its storage with the premultiplied tiny-skia renderer.
        let pixels = unsafe { slice::from_raw_parts_mut(self.pixels.as_ptr(), self.len) };
        PixmapMut::from_bytes(pixels, self.size.cx as u32, self.size.cy as u32)
    }

    pub(super) fn present(&mut self) -> io::Result<()> {
        let hwnd = self.window.hwnd() as HWND;
        let mut source = POINT { x: 0, y: 0 };
        let mut blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA,
        };
        unsafe {
            if UpdateLayeredWindow(
                hwnd,
                ptr::null_mut(),
                &mut self.position,
                &mut self.size,
                self.dc,
                &mut source,
                0,
                &mut blend,
                ULW_ALPHA,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            if !self.visible {
                if SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                ) == 0
                {
                    return Err(io::Error::last_os_error());
                }
                self.visible = true;
                log::debug!("WIZEREMOTE_POINTER_OVERLAY_PRESENT");
            }
        }
        Ok(())
    }

    pub(super) fn hide(&mut self) {
        if self.visible {
            unsafe { ShowWindow(self.window.hwnd() as HWND, SW_HIDE) };
            self.visible = false;
        }
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.bitmap.is_null() {
                SelectObject(self.dc, self.previous);
                DeleteObject(self.bitmap.cast());
            }
            DeleteDC(self.dc);
        }
    }
}
