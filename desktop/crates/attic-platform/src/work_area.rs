//! The usable area of the primary monitor and the frame around a window's inner size.
//!
//! winit 0.30 reports the whole monitor and has no work-area API. Windows reads
//! `SPI_GETWORKAREA` and macOS reads `NSScreen.visibleFrame`; both are converted to physical
//! pixels here, in the unit winit uses for monitor sizes. Linux keeps the app's panel reserve.
//! The frame is what eframe leaves out of `inner_size`: the title bar and borders on Windows,
//! nothing on macOS, where the window uses full-size content with a hidden title bar.

/// The usable area of a monitor in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenSize {
    pub width: u32,
    pub height: u32,
}

/// The borders and title bar outside a window's inner size, in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameInsets {
    pub horizontal: u32,
    pub vertical: u32,
}

/// The usable area of the primary monitor, or `None` where the OS has no API for it.
pub fn work_area() -> Option<ScreenSize> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETWORKAREA, SystemParametersInfoW};

        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: pvparam points at a RECT for the lifetime of the call, as SPI_GETWORKAREA needs.
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, std::ptr::addr_of_mut!(rect).cast(), 0)
        };
        if ok == 0 {
            return None;
        }
        rect_size(rect.left, rect.top, rect.right, rect.bottom)
    }
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::NSScreen;

        let mtm = MainThreadMarker::new()?;
        let screen = NSScreen::mainScreen(mtm)?;
        let visible = screen.visibleFrame();
        scaled_size(
            visible.size.width,
            visible.size.height,
            screen.backingScaleFactor(),
        )
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

/// The title bar and borders outside eframe's inner size, in physical pixels.
pub fn window_frame() -> FrameInsets {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem};
        use windows_sys::Win32::UI::WindowsAndMessaging::WS_OVERLAPPEDWINDOW;

        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: the RECT lives until the call returns and the style is the one eframe uses.
        let ok = unsafe {
            AdjustWindowRectExForDpi(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0, GetDpiForSystem())
        };
        if ok == 0 {
            return FrameInsets::default();
        }
        rect_insets(rect.left, rect.top, rect.right, rect.bottom)
    }
    #[cfg(not(target_os = "windows"))]
    {
        FrameInsets::default()
    }
}

/// A Windows `RECT` is stored with top and left inside the window's frame, so its extent is the
/// usable size. Reject empty and inverted rectangles rather than returning zero-sized windows.
#[cfg(any(target_os = "windows", test))]
fn rect_size(left: i32, top: i32, right: i32, bottom: i32) -> Option<ScreenSize> {
    let width = right.saturating_sub(left);
    let height = bottom.saturating_sub(top);
    (width > 0 && height > 0).then_some(ScreenSize {
        width: width as u32,
        height: height as u32,
    })
}

/// `AdjustWindowRectExForDpi` writes a negative origin for the outer window. The difference
/// between each pair of edges is the space the frame takes out of the inner size.
#[cfg(any(target_os = "windows", test))]
fn rect_insets(left: i32, top: i32, right: i32, bottom: i32) -> FrameInsets {
    FrameInsets {
        horizontal: right.saturating_sub(left).max(0) as u32,
        vertical: bottom.saturating_sub(top).max(0) as u32,
    }
}

/// Converts AppKit's point rectangle into the physical pixels winit reports.
#[cfg(any(target_os = "macos", test))]
fn scaled_size(width: f64, height: f64, scale: f64) -> Option<ScreenSize> {
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let physical_width = width * scale;
    let physical_height = height * scale;
    if physical_width <= 0.0 || physical_height <= 0.0 {
        return None;
    }
    Some(ScreenSize {
        width: physical_width.round() as u32,
        height: physical_height.round() as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::{FrameInsets, ScreenSize, rect_insets, rect_size, scaled_size};

    #[test]
    fn a_windows_work_area_rect_is_its_extent() {
        assert_eq!(
            rect_size(0, 0, 1280, 672),
            Some(ScreenSize {
                width: 1280,
                height: 672
            })
        );
        assert_eq!(rect_size(0, 0, 0, 672), None);
        assert_eq!(rect_size(0, 0, 1280, 0), None);
    }

    #[test]
    fn a_window_frame_rect_gives_its_insets() {
        assert_eq!(
            rect_insets(-6, -31, 6, 6),
            FrameInsets {
                horizontal: 12,
                vertical: 37
            }
        );
    }

    #[test]
    fn appkit_points_convert_to_physical_pixels() {
        assert_eq!(
            scaled_size(1280.0, 720.0, 2.0),
            Some(ScreenSize {
                width: 2560,
                height: 1440
            })
        );
        assert_eq!(scaled_size(1280.0, 720.0, 0.0), None);
    }
}
