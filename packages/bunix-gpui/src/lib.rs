//! C ABI over GPUI Fast (headless): open a window, press at a point, read back the frame.
//!
//! GPUI is single-threaded, so every call must come from the thread that called
//! `bunix_gpui_open`. A `press` calls the `on_press` function pointer synchronously;
//! the pointer must stay valid until `bunix_gpui_close`. Status codes: see the consts.

use std::cell::RefCell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use gpui::{
    AnyWindowHandle, AppContext, Context, HeadlessAppContext, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseUpEvent, ParentElement, PlatformInput, Point, Render, Size,
    Styled, Window, div, px, rgb,
};

pub const ABI_VERSION: u32 = 1;

pub const STATUS_OK: i32 = 0;
pub const STATUS_INVALID_ARGUMENT: i32 = 1;
/// No headless GPU renderer could be created (printed to stderr).
pub const STATUS_NO_RENDERER: i32 = 2;
/// GPUI returned an error (printed to stderr).
pub const STATUS_GPUI_ERROR: i32 = 3;
/// A Rust panic was caught before it could cross the FFI boundary.
pub const STATUS_PANIC: i32 = 4;

/// JavaScript press callback, called synchronously on the calling thread.
pub type PressCallback = unsafe extern "C" fn();

/// The view: a green pressable square at (16, 16) on a dark background, and a label below it.
struct Board {
    on_press: PressCallback,
}

impl Render for Board {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let on_press = self.on_press;
        div()
            .size_full()
            .bg(rgb(0x202020))
            .child(
                div()
                    .absolute()
                    .left(px(16.))
                    .top(px(16.))
                    .w(px(64.))
                    .h(px(64.))
                    .bg(rgb(0x00ff00))
                    .on_mouse_down(MouseButton::Left, move |_, _, _| {
                        // SAFETY: the caller of bunix_gpui_open guarantees the pointer is valid
                        // until bunix_gpui_close, and this runs on that same thread.
                        unsafe { on_press() }
                    }),
            )
            .child(
                div()
                    .absolute()
                    .left(px(16.))
                    .top(px(100.))
                    .text_size(px(24.))
                    .text_color(rgb(0xffffff))
                    .child("Press"),
            )
    }
}

/// One headless GPUI application with one window.
pub struct Session {
    app: HeadlessAppContext,
    window: AnyWindowHandle,
    width: u32,
    height: u32,
}

impl Session {
    fn open(width: u32, height: u32, on_press: PressCallback) -> Result<Self, (i32, String)> {
        // shortcut: the Linux platform's fallback font, as gpui-fast-linux uses; no font option yet.
        let text_system = Arc::new(gpui_wgpu::CosmicTextSystem::new("IBM Plex Sans"));
        // Create the GPU renderer before the window so "no renderer" is reported as its own status.
        let renderer = gpui_platform::current_headless_renderer()
            .map_err(|e| (STATUS_NO_RENDERER, format!("no headless renderer: {e:#}")))?
            .ok_or((
                STATUS_NO_RENDERER,
                "no headless renderer on this platform".to_string(),
            ))?;
        let renderer = RefCell::new(Some(renderer));
        let mut app = HeadlessAppContext::with_platform(text_system, Arc::new(()), move || {
            Ok(renderer.borrow_mut().take())
        });
        let size = Size {
            width: px(width as f32),
            height: px(height as f32),
        };
        let window = app
            .open_window(size, |_, cx| cx.new(|_| Board { on_press }))
            .map_err(|e| (STATUS_GPUI_ERROR, format!("open_window: {e:#}")))?;
        let window = window.into();
        // TestPlatform defaults to 2x scale; pin 1.0 so frame pixels match window width x height.
        app.simulate_window_scale_factor_change(window, 1.0);
        app.update_window(window, |_, window, cx| window.draw(cx).clear(cx))
            .map_err(|e| (STATUS_GPUI_ERROR, format!("first draw: {e:#}")))?;
        Ok(Self {
            app,
            window,
            width,
            height,
        })
    }

    fn press(&mut self, x: f32, y: f32) -> Result<(), String> {
        let position = Point::new(px(x), px(y));
        let window = self.window;
        self.app
            .update_window(window, |_, window, cx| {
                window.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position,
                        click_count: 1,
                        ..Default::default()
                    }),
                    cx,
                );
                window.dispatch_event(
                    PlatformInput::MouseUp(MouseUpEvent {
                        button: MouseButton::Left,
                        position,
                        click_count: 1,
                        ..Default::default()
                    }),
                    cx,
                );
            })
            .map_err(|e| format!("press: {e:#}"))
    }

    fn frame(&mut self) -> Result<Vec<u8>, String> {
        let image = self
            .app
            .update_window(self.window, |_, window, cx| {
                window.draw(cx).clear(cx);
                window.render_to_image()
            })
            .map_err(|e| format!("frame: {e:#}"))?
            .map_err(|e| format!("render_to_image: {e:#}"))?;
        if image.width() != self.width || image.height() != self.height {
            return Err(format!(
                "frame is {}x{}, window is {}x{}",
                image.width(),
                image.height(),
                self.width,
                self.height
            ));
        }
        Ok(image.into_raw())
    }
}

/// Runs `body`, converting a panic into `STATUS_PANIC` and an error message into stderr.
fn guard(body: impl FnOnce() -> Result<i32, (i32, String)>) -> i32 {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(status)) => status,
        Ok(Err((status, message))) => {
            eprintln!("bunix-gpui: {message}");
            status
        }
        Err(_) => {
            eprintln!("bunix-gpui: panic caught at the FFI boundary");
            STATUS_PANIC
        }
    }
}

/// Returns the ABI version, so a loader can refuse a mismatched library.
#[unsafe(no_mangle)]
pub extern "C" fn bunix_gpui_abi_version() -> u32 {
    ABI_VERSION
}

/// Opens a headless window of `width` x `height` pixels.
///
/// `on_press` is called synchronously by `bunix_gpui_press` when the green square is pressed.
/// On `STATUS_OK`, `*out_session` owns a session until `bunix_gpui_close`.
///
/// # Safety
/// `on_press` must be a valid function pointer (or null, which is rejected) that remains
/// valid until `bunix_gpui_close`. `out_session` must be valid for one pointer write.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bunix_gpui_open(
    width: u32,
    height: u32,
    on_press: Option<PressCallback>,
    out_session: *mut *mut c_void,
) -> i32 {
    guard(|| {
        let invalid = |m: &str| (STATUS_INVALID_ARGUMENT, m.to_string());
        if out_session.is_null() {
            return Err(invalid("out_session is null"));
        }
        let Some(on_press) = on_press else {
            return Err(invalid("on_press is null"));
        };
        if width == 0 || height == 0 {
            return Err(invalid("width and height must be non-zero"));
        }
        let session = Session::open(width, height, on_press)?;
        // SAFETY: out_session was checked for null and the caller guarantees it is writable.
        unsafe { *out_session = Box::into_raw(Box::new(session)).cast() };
        Ok(STATUS_OK)
    })
}

/// Sends a left-button press and release at (`x`, `y`) in window pixels.
///
/// # Safety
/// `session` must come from `bunix_gpui_open` and not be closed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bunix_gpui_press(session: *mut c_void, x: f32, y: f32) -> i32 {
    guard(|| {
        if !x.is_finite() || !y.is_finite() {
            return Err((
                STATUS_INVALID_ARGUMENT,
                "x and y must be finite".to_string(),
            ));
        }
        // SAFETY: the caller guarantees `session` is a live session from bunix_gpui_open.
        let session = unsafe { session.cast::<Session>().as_mut() }
            .ok_or((STATUS_INVALID_ARGUMENT, "session is null".to_string()))?;
        session
            .press(x, y)
            .map(|()| STATUS_OK)
            .map_err(|m| (STATUS_GPUI_ERROR, m))
    })
}

/// Renders the frame and returns `width * height * 4` RGBA8 bytes in `*out_ptr`/`*out_len`.
/// Free the buffer with `bunix_gpui_free`.
///
/// # Safety
/// `session` must come from `bunix_gpui_open`; `out_ptr` and `out_len` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bunix_gpui_frame(
    session: *mut c_void,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    guard(|| {
        if out_ptr.is_null() || out_len.is_null() {
            return Err((
                STATUS_INVALID_ARGUMENT,
                "output pointers are null".to_string(),
            ));
        }
        // SAFETY: the caller guarantees `session` is a live session from bunix_gpui_open.
        let session = unsafe { session.cast::<Session>().as_mut() }
            .ok_or((STATUS_INVALID_ARGUMENT, "session is null".to_string()))?;
        let pixels = session
            .frame()
            .map_err(|m| (STATUS_GPUI_ERROR, m))?
            .into_boxed_slice();
        let len = pixels.len();
        // SAFETY: both pointers were checked for null above.
        unsafe {
            *out_len = len;
            *out_ptr = Box::into_raw(pixels).cast::<u8>();
        }
        Ok(STATUS_OK)
    })
}

/// Frees a buffer returned by `bunix_gpui_frame`. `ptr` and `len` must be exactly what it returned.
///
/// # Safety
/// `ptr`/`len` must be a pair from `bunix_gpui_frame` that has not been freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bunix_gpui_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    // SAFETY: the caller passes the exact pointer and length from bunix_gpui_frame.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
}

/// Closes a session and its window. A null `session` is a no-op.
///
/// # Safety
/// `session` must come from `bunix_gpui_open` and must not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bunix_gpui_close(session: *mut c_void) -> i32 {
    if session.is_null() {
        return STATUS_OK;
    }
    guard(|| {
        // SAFETY: the caller passes a session from bunix_gpui_open that is closed exactly once.
        drop(unsafe { Box::from_raw(session.cast::<Session>()) });
        Ok(STATUS_OK)
    })
}
