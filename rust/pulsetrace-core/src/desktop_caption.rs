//! Native DWM caption bar, system theme/accessibility observation, and frame capture.
use crate::desktop_security::wide;
use serde_json::{Value, json};
use std::{ffi::c_void, mem::size_of, path::Path, ptr};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWMWINDOWATTRIBUTE, DwmDefWindowProc, DwmExtendFrameIntoClientArea,
                DwmGetWindowAttribute, DwmSetWindowAttribute,
            },
            Gdi::{
                COLOR_WINDOW, COLOR_WINDOWFRAME, COLOR_WINDOWTEXT, ClientToScreen,
                CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetSysColor,
                GetWindowDC, InvalidateRect, ReleaseDC, SelectObject,
            },
            GdiPlus::*,
        },
        Storage::Xps::PrintWindow,
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::MARGINS,
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            WindowsAndMessaging::{
                GetClientRect, GetWindowRect, HTMAXBUTTON, SM_CYCAPTION, SM_CYSIZEFRAME,
                SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SendMessageW,
                SystemParametersInfoW, TITLEBARINFOEX, WA_INACTIVE, WM_ACTIVATE, WM_DPICHANGED,
                WM_GETTITLEBARINFOEX, WM_NCHITTEST, WM_SETTINGCHANGE, WM_THEMECHANGED,
            },
        },
    },
    core::{BOOL, GUID, PCWSTR, s, w},
};

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut c_void,
    cb_data: usize,
}

fn apply_win10_acrylic_fallback(hwnd: HWND, enable: bool, dark: bool) -> bool {
    type SetWcaFn = unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;
    // SAFETY: optional Windows 10 SetWindowCompositionAttribute lookup in already-loaded user32.dll.
    unsafe {
        let Result::Ok(user32) = GetModuleHandleW(w!("user32.dll")) else {
            return false;
        };
        let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else {
            return false;
        };
        let set_wca: SetWcaFn = std::mem::transmute(proc);
        if !enable {
            let mut policy = AccentPolicy {
                accent_state: 0, // ACCENT_DISABLED
                accent_flags: 0,
                gradient_color: 0,
                animation_id: 0,
            };
            let mut data = WindowCompositionAttribData {
                attrib: 19, // WCA_ACCENT_POLICY
                pv_data: (&mut policy as *mut AccentPolicy).cast(),
                cb_data: size_of::<AccentPolicy>(),
            };
            return set_wca(hwnd, &mut data).as_bool();
        }
        // Try Win10 1803+ Acrylic (4) first, then classic Win10 BlurBehind (3).
        for (state, flags, color) in [
            (4u32, 2u32, if dark { 0x9916_1412 } else { 0x99F8_F7F6 }),
            (3u32, 0u32, 0u32),
        ] {
            let mut policy = AccentPolicy {
                accent_state: state,
                accent_flags: flags,
                gradient_color: color,
                animation_id: 0,
            };
            let mut data = WindowCompositionAttribData {
                attrib: 19, // WCA_ACCENT_POLICY
                pv_data: (&mut policy as *mut AccentPolicy).cast(),
                cb_data: size_of::<AccentPolicy>(),
            };
            if set_wca(hwnd, &mut data).as_bool() {
                return true;
            }
        }
        false
    }
}
pub(crate) fn caption_point_for(hwnd: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    // SAFETY: live window handle.
    unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
        let dpi = GetDpiForWindow(hwnd);
        let x = r.left + ((110i64 * dpi as i64 + 48) / 96) as i32;
        let y = r.top
            + GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
            + GetSystemMetricsForDpi(SM_CYCAPTION, dpi) / 2;
        (x, y)
    }
}

pub(crate) fn maximize_point_for(hwnd: HWND) -> (i32, i32) {
    let mut buttons = RECT::default();
    let mut window = RECT::default();
    // SAFETY: live window handle and initialized RECT outputs.
    unsafe {
        let _ = GetWindowRect(hwnd, &mut window);
        if DwmGetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(5),
            (&mut buttons as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
        .is_ok()
            && buttons.right > buttons.left
        {
            let y = window.top + (buttons.top + buttons.bottom) / 2;
            let (mut left, mut right) = (-1, -1);
            for x in (window.left + buttons.left)..(window.left + buttons.right) {
                let lp = LPARAM(((y as u16 as u32) << 16 | (x as u16 as u32)) as isize);
                if SendMessageW(hwnd, WM_NCHITTEST, Some(WPARAM(0)), Some(lp)).0
                    == HTMAXBUTTON as isize
                {
                    if left < 0 {
                        left = x;
                    }
                    right = x;
                }
            }
            if left >= 0 {
                return ((left + right) / 2, y);
            }
        }
        let mut info = TITLEBARINFOEX {
            cbSize: size_of::<TITLEBARINFOEX>() as u32,
            ..Default::default()
        };
        SendMessageW(
            hwnd,
            WM_GETTITLEBARINFOEX,
            Some(WPARAM(0)),
            Some(LPARAM((&mut info as *mut TITLEBARINFOEX) as isize)),
        );
        let r = info.rgrect[3];
        ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
    }
}

pub(crate) struct CaptionBar {
    window: usize,
    dark: bool,
    active: bool,
    transparent: bool,
    glass_requested: bool,
    backdrop_glass: bool,
    backdrop_status: &'static str,
    win10_acrylic_applied: bool,
    reduced_motion: bool,
    high_contrast: bool,
    changed: bool,
    preferences_dirty: bool,
    setting: String,
    diagnostic: String,
}

impl Default for CaptionBar {
    fn default() -> Self {
        Self {
            window: 0,
            dark: true,
            active: true,
            transparent: true,
            glass_requested: false,
            backdrop_glass: false,
            backdrop_status: "off",
            win10_acrylic_applied: false,
            reduced_motion: false,
            high_contrast: false,
            changed: true,
            preferences_dirty: true,
            setting: String::new(),
            diagnostic: String::new(),
        }
    }
}

impl CaptionBar {
    fn hwnd(&self) -> HWND {
        HWND(self.window as *mut c_void)
    }

    pub(crate) fn is_glass(&self) -> bool {
        self.backdrop_glass
    }

    pub(crate) fn background(&self) -> u32 {
        if self.high_contrast {
            // SAFETY: read-only system color lookup.
            unsafe { GetSysColor(COLOR_WINDOW) }
        } else if self.dark {
            if self.active {
                rgb(17, 18, 20)
            } else {
                rgb(19, 20, 23)
            }
        } else {
            rgb(246, 247, 248)
        }
    }

    pub(crate) fn foreground(&self) -> u32 {
        if self.high_contrast {
            // SAFETY: read-only system color lookup.
            unsafe { GetSysColor(COLOR_WINDOWTEXT) }
        } else if self.dark {
            rgb(236, 238, 241)
        } else {
            rgb(24, 26, 31)
        }
    }

    pub(crate) fn create(&mut self, window: usize) {
        self.window = window;
        let margin = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 1,
            cyBottomHeight: 0,
        };
        // SAFETY: live top-level desktop window owned by caller.
        let _ = unsafe { DwmExtendFrameIntoClientArea(self.hwnd(), &margin) };
        self.theme("system");
        self.apply_attributes();
    }

    fn apply_attributes(&mut self) {
        if self.window == 0 {
            return;
        }
        let hwnd = self.hwnd();
        let dark = BOOL::from(self.dark && !self.high_contrast);
        let rounded: u32 = 2; // DWMWCP_ROUND
        let want_glass = self.glass_requested && self.transparent && !self.high_contrast;
        let fg = COLORREF(if self.high_contrast {
            // SAFETY: read-only system color lookup.
            unsafe { GetSysColor(COLOR_WINDOWTEXT) }
        } else if self.active {
            self.foreground()
        } else if self.dark {
            rgb(151, 177, 199)
        } else {
            rgb(98, 104, 129)
        });
        let border = COLORREF(if self.high_contrast {
            // SAFETY: read-only system color lookup.
            unsafe { GetSysColor(COLOR_WINDOWFRAME) }
        } else {
            0xFFFF_FFFE
        });
        let backdrop: u32 = if want_glass {
            3 // DWMSBT_TRANSIENTWINDOW (Desktop Acrylic blur behind window)
        } else if self.transparent && !self.high_contrast {
            2 // DWMSBT_MAINWINDOW
        } else {
            1 // DWMSBT_NONE
        };
        // SAFETY: standard DWM attributes with matching stack sizes on live window.
        let hr = unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(20),
                (&dark as *const BOOL).cast(),
                size_of::<BOOL>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(33),
                (&rounded as *const u32).cast(),
                size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(36),
                (&fg as *const COLORREF).cast(),
                size_of::<COLORREF>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(34),
                (&border as *const COLORREF).cast(),
                size_of::<COLORREF>() as u32,
            );
            DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(38),
                (&backdrop as *const u32).cast(),
                size_of::<u32>() as u32,
            )
        };
        let win11_acrylic = want_glass && hr.is_ok();
        let mut active_glass = win11_acrylic;
        if win11_acrylic {
            if self.win10_acrylic_applied {
                let _ = apply_win10_acrylic_fallback(hwnd, false, self.dark);
                self.win10_acrylic_applied = false;
            }
            self.backdrop_status = "win11_acrylic";
        } else if want_glass {
            // Windows 10 / 11 21H2 fallback without sheet-of-glass conflict.
            if apply_win10_acrylic_fallback(hwnd, true, self.dark) {
                self.win10_acrylic_applied = true;
                active_glass = true;
                self.backdrop_status = "win10_acrylic";
            } else {
                self.win10_acrylic_applied = false;
                self.backdrop_status = "unsupported";
            }
        } else {
            if self.win10_acrylic_applied {
                let _ = apply_win10_acrylic_fallback(hwnd, false, self.dark);
                self.win10_acrylic_applied = false;
            }
            self.backdrop_status = if self.glass_requested {
                "disabled_by_system"
            } else {
                "off"
            };
        }
        self.backdrop_glass = active_glass;
        // Extend full sheet-of-glass and clear caption color ONLY on Win11 native Acrylic
        // so Win10 never hits the black-client/sheet-of-glass conflict.
        let margin = if win11_acrylic {
            MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            }
        } else {
            MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 1,
                cyBottomHeight: 0,
            }
        };
        let bg = COLORREF(if win11_acrylic {
            0xFFFF_FFFE
        } else {
            self.background()
        });
        // SAFETY: updates DWM frame margins and caption color on live window.
        unsafe {
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margin);
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(35),
                (&bg as *const COLORREF).cast(),
                size_of::<COLORREF>() as u32,
            );
        }
        let code = match hr {
            Result::Ok(()) => 0u32,
            Err(e) => e.code().0 as u32,
        };
        self.diagnostic = format!(
            "Native DWM caption; round requested; glass={} ({}); backdrop HRESULT={code}",
            self.backdrop_glass, self.backdrop_status
        );
        self.changed = true;
        // SAFETY: live window handle.
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, true);
        }
    }

    pub(crate) fn theme(&mut self, setting: &str) {
        if self.setting == setting && !self.preferences_dirty {
            return;
        }
        self.preferences_dirty = false;
        let mut light = 1u32;
        let mut transparent = 1u32;
        let mut size = size_of::<u32>() as u32;
        let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        // SAFETY: read-only HKCU personalization DWORD queries.
        unsafe {
            let _ = RegGetValueW(
                HKEY_CURRENT_USER,
                key,
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some((&mut light as *mut u32).cast()),
                Some(&mut size),
            );
            size = size_of::<u32>() as u32;
            let _ = RegGetValueW(
                HKEY_CURRENT_USER,
                key,
                w!("EnableTransparency"),
                RRF_RT_REG_DWORD,
                None,
                Some((&mut transparent as *mut u32).cast()),
                Some(&mut size),
            );
        }
        let mut contrast = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        let mut animation = BOOL(1);
        // SAFETY: read-only accessibility/animation queries with initialized structs.
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                size_of::<HIGHCONTRASTW>() as u32,
                Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
                Default::default(),
            );
            let _ = SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&mut animation as *mut BOOL).cast()),
                Default::default(),
            );
        }
        let dark = matches!(setting, "dark" | "glass") || (setting == "system" && light == 0);
        let hc = (contrast.dwFlags & HCF_HIGHCONTRASTON).0 != 0;
        let glass = transparent != 0 && !hc;
        let glass_requested = matches!(setting, "glass" | "glass-light");
        let motion = !animation.as_bool();
        if self.setting == setting
            && self.dark == dark
            && self.transparent == glass
            && self.glass_requested == glass_requested
            && self.reduced_motion == motion
            && self.high_contrast == hc
        {
            return;
        }
        self.setting = setting.to_owned();
        self.dark = dark;
        self.transparent = glass;
        self.glass_requested = glass_requested;
        self.reduced_motion = motion;
        self.high_contrast = hc;
        self.apply_attributes();
    }

    pub(crate) fn message(&mut self, msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
        if self.window == 0 {
            return None;
        }
        if msg == WM_ACTIVATE {
            self.active = (wparam as u32 & 0xFFFF) != WA_INACTIVE;
            self.apply_attributes();
        }
        if msg == WM_SETTINGCHANGE || msg == WM_THEMECHANGED {
            self.preferences_dirty = true;
            let setting = self.setting.clone();
            self.theme(&setting);
        }
        if msg == WM_DPICHANGED {
            self.apply_attributes();
        }
        if msg == WM_NCHITTEST {
            let mut hit = LRESULT(0);
            // SAFETY: forwards WM_NCHITTEST to DWM on live window.
            if unsafe {
                DwmDefWindowProc(self.hwnd(), msg, WPARAM(wparam), LPARAM(lparam), &mut hit)
            }
            .as_bool()
            {
                return Some(hit.0);
            }
        }
        None
    }

    pub(crate) fn caption_point(&self) -> (i32, i32) {
        caption_point_for(self.hwnd())
    }

    pub(crate) fn maximize_point(&self) -> (i32, i32) {
        maximize_point_for(self.hwnd())
    }

    pub(crate) fn consume_changed(&mut self) -> bool {
        let v = self.changed;
        self.changed = false;
        v
    }

    pub(crate) fn state(&self) -> Value {
        json!({
            "transparency": self.transparent,
            "glass": self.backdrop_glass,
            "backdrop_status": self.backdrop_status,
            "reduced_motion": self.reduced_motion,
            "active": self.active,
            "dark": self.dark,
            "background": self.background(),
            "foreground": self.foreground(),
            "diagnostic": self.diagnostic,
        })
    }

    pub(crate) fn capture_frame(&self, page: &Path, output: &Path) -> bool {
        let mut token = 0usize;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        // SAFETY: GDI+ startup/shutdown pair; all GDI+ objects disposed before shutdown.
        if unsafe { GdiplusStartup(&mut token, &input, ptr::null_mut()) } != Ok {
            return false;
        }
        let ok = (|| -> bool {
            let hwnd = self.hwnd();
            let (mut outer, mut client) = (RECT::default(), RECT::default());
            let mut origin = POINT::default();
            // SAFETY: GDI window/DC/bitmap lifecycle scoped and released unconditionally.
            unsafe {
                let _ = GetWindowRect(hwnd, &mut outer);
                let _ = GetClientRect(hwnd, &mut client);
                let _ = ClientToScreen(hwnd, &mut origin);
                let dc = GetWindowDC(Some(hwnd));
                if dc.is_invalid() {
                    return false;
                }
                let memory = CreateCompatibleDC(Some(dc));
                let bitmap =
                    CreateCompatibleBitmap(dc, outer.right - outer.left, outer.bottom - outer.top);
                let old = SelectObject(memory, bitmap.into());
                let printed = PrintWindow(
                    hwnd,
                    memory,
                    windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS(2),
                )
                .as_bool();
                SelectObject(memory, old);
                let _ = DeleteDC(memory);
                ReleaseDC(Some(hwnd), dc);
                let mut saved = false;
                if printed {
                    let mut native_bmp = ptr::null_mut();
                    let mut web_bmp = ptr::null_mut();
                    let w_page = wide(page.as_os_str());
                    let w_out = wide(output.as_os_str());
                    if GdipCreateBitmapFromHBITMAP(bitmap, Default::default(), &mut native_bmp)
                        == Ok
                        && !native_bmp.is_null()
                    {
                        if GdipCreateBitmapFromFile(PCWSTR(w_page.as_ptr()), &mut web_bmp) == Ok
                            && !web_bmp.is_null()
                        {
                            let mut gfx = ptr::null_mut();
                            let (mut w, mut h) = (0u32, 0u32);
                            let _ = GdipGetImageWidth(web_bmp.cast(), &mut w);
                            let _ = GdipGetImageHeight(web_bmp.cast(), &mut h);
                            if GdipGetImageGraphicsContext(native_bmp.cast(), &mut gfx) == Ok
                                && !gfx.is_null()
                            {
                                let drawn = GdipDrawImageRectI(
                                    gfx,
                                    web_bmp.cast(),
                                    origin.x - outer.left,
                                    origin.y - outer.top,
                                    w as i32,
                                    h as i32,
                                ) == Ok;
                                let _ = GdipDeleteGraphics(gfx);
                                if drawn {
                                    let png =
                                        GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
                                    saved = GdipSaveImageToFile(
                                        native_bmp.cast(),
                                        PCWSTR(w_out.as_ptr()),
                                        &png,
                                        ptr::null(),
                                    ) == Ok;
                                }
                            }
                            let _ = GdipDisposeImage(web_bmp.cast());
                        }
                        let _ = GdipDisposeImage(native_bmp.cast());
                    }
                }
                let _ = DeleteObject(bitmap.into());
                saved
            }
        })();
        // SAFETY: matches GdiplusStartup above.
        unsafe {
            GdiplusShutdown(token);
        }
        ok
    }
}
