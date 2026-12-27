//! Gate 0a · **P2 探针**：`HeadlessTileContext`（自己实现的 `RenderingContext`，走 surfman Generic 离屏
//! surface，**完全不用 winit、没有任何窗口**）+ Servo `WebView` 出帧。
//!
//! 判据（探针清单 §P2）：
//!   1. `notify_new_frame_ready` ≥ 3 次；
//!   2. `read_to_image` 全幅截图非纯色；
//!   3. 无 panic。
//!
//! 运行：`p2_headless.exe`（本 crate 的第二个 bin）。结束自打 `P2 PASS/FAIL`，exit 0/1。

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dpi::PhysicalSize;
use euclid::Scale;
use gleam::gl;
use servo::{RenderingContext, ServoBuilder, WebView, WebViewBuilder, WebViewDelegate};
use surfman::{
    Connection, ContextAttributeFlags, ContextAttributes, GLApi, GLVersion, SurfaceAccess,
    SurfaceType,
};
use url::Url;
use webrender_api::units::{DeviceIntPoint, DeviceIntRect};

// ---------------------------------------------------------------------------
// HeadlessTileContext：无窗口的 RenderingContext（surfman Device/Context/Generic surface）
// ---------------------------------------------------------------------------

struct HeadlessTileContext {
    gleam_gl: Rc<dyn gl::Gl>,
    glow_gl: Arc<glow::Context>,
    device: RefCell<surfman::Device>,
    context: RefCell<surfman::Context>,
    size: Cell<PhysicalSize<u32>>,
}

/// surfman::Error 没有实现 std::error::Error，统一转 String。
fn s<T, E: std::fmt::Debug>(r: Result<T, E>) -> Result<T, String> {
    r.map_err(|e| format!("{e:?}"))
}

impl HeadlessTileContext {
    fn new(width: u32, height: u32) -> Result<Self, String> {
        let connection = s(Connection::new())?;
        // 本机实测（gate0a/probe-surfman/RESULT.md）：HighPerformance → NVIDIA 会在
        // DXLockObjectsNV 处让 surfman panic；LowPower → Intel 可用。
        let adapter = s(connection.create_low_power_adapter())?;
        println!("[P2] adapter = {adapter:?}");
        let device = s(connection.create_device(&adapter))?;
        let gl_api = connection.gl_api();

        let flags = ContextAttributeFlags::ALPHA
            | ContextAttributeFlags::DEPTH
            | ContextAttributeFlags::STENCIL;
        let version = match gl_api {
            GLApi::GLES => GLVersion { major: 3, minor: 0 },
            GLApi::GL => GLVersion { major: 3, minor: 2 },
        };
        let descriptor =
            s(device.create_context_descriptor(&ContextAttributes { flags, version }))?;
        let mut context = s(device.create_context(&descriptor, None))?;

        let surface = s(device.create_surface(
            &context,
            SurfaceAccess::GPUOnly,
            SurfaceType::Generic {
                size: euclid::default::Size2D::new(width as i32, height as i32),
            },
        ))?;
        s(device.bind_surface_to_context(&mut context, surface).map_err(|(e, _)| e))?;
        s(device.make_context_current(&context))?;

        let gleam_gl: Rc<dyn gl::Gl> = match gl_api {
            GLApi::GL => unsafe {
                gl::GlFns::load_with(|name| device.get_proc_address(&context, name))
            },
            GLApi::GLES => unsafe {
                gl::GlesFns::load_with(|name| device.get_proc_address(&context, name))
            },
        };
        let glow_gl = unsafe {
            glow::Context::from_loader_function(|name| device.get_proc_address(&context, name))
        };

        Ok(Self {
            gleam_gl,
            glow_gl: Arc::new(glow_gl),
            device: RefCell::new(device),
            context: RefCell::new(context),
            size: Cell::new(PhysicalSize::new(width, height)),
        })
    }

    fn current_framebuffer(&self) -> Option<u32> {
        let device = self.device.borrow();
        let context = self.context.borrow();
        device
            .context_surface_info(&context)
            .ok()
            .flatten()
            .and_then(|info| info.framebuffer_object)
            .map(|f| f.0.get())
    }
}

impl RenderingContext for HeadlessTileContext {
    fn prepare_for_rendering(&self) {
        let fb = self.current_framebuffer().unwrap_or(0);
        self.gleam_gl.bind_framebuffer(gl::FRAMEBUFFER, fb);
    }

    fn read_to_image(&self, source_rectangle: DeviceIntRect) -> Option<servo::RgbaImage> {
        let fb = self.current_framebuffer().unwrap_or(0);
        let gl = &self.gleam_gl;
        gl.bind_framebuffer(gl::FRAMEBUFFER, fb);
        gl.bind_vertex_array(0);

        let w = source_rectangle.width().max(0) as usize;
        let h = source_rectangle.height().max(0) as usize;
        if w == 0 || h == 0 {
            return None;
        }
        let mut pixels = gl.read_pixels(
            source_rectangle.min.x,
            source_rectangle.min.y,
            w as i32,
            h as i32,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
        );
        let gl_error = gl.get_error();
        if gl_error != gl::NO_ERROR {
            println!("[P2] GL error 0x{gl_error:x} after read_pixels");
        }
        if pixels.len() < w * h * 4 {
            return None;
        }

        // 纹理是上下颠倒的（照 servo-paint-api 的 Framebuffer::read_framebuffer_to_image）
        let stride = w * 4;
        for y in 0..h / 2 {
            let (top, bottom) = pixels.split_at_mut((h - y - 1) * stride);
            top[y * stride..(y + 1) * stride].swap_with_slice(&mut bottom[..stride]);
        }

        servo::RgbaImage::from_raw(w as u32, h as u32, pixels)
    }

    fn size(&self) -> PhysicalSize<u32> {
        self.size.get()
    }

    fn resize(&self, size: PhysicalSize<u32>) {
        let mut context = self.context.borrow_mut();
        let result = self
            .device
            .borrow()
            .resize_bound_surface(&mut context, euclid::default::Size2D::new(size.width as i32, size.height as i32));
        match result {
            Ok(()) => self.size.set(size),
            Err(e) => println!("[P2] resize_bound_surface({size:?}) 失败: {e:?}"),
        }
    }

    // 没有窗口可以呈现：present 是空操作
    fn present(&self) {}

    fn make_current(&self) -> Result<(), surfman::Error> {
        let device = self.device.borrow();
        let context = self.context.borrow();
        device.make_context_current(&context)
    }

    fn gleam_gl_api(&self) -> Rc<dyn gl::Gl> {
        self.gleam_gl.clone()
    }

    fn glow_gl_api(&self) -> Arc<glow::Context> {
        self.glow_gl.clone()
    }

    fn connection(&self) -> Option<Connection> {
        Some(self.device.borrow().connection())
    }

    fn adapter(&self) -> Option<surfman::Adapter> {
        Some(self.device.borrow().adapter())
    }
}

// ---------------------------------------------------------------------------
// 探针：无窗口下建 Servo + WebView，转圈到出帧，读回像素
// ---------------------------------------------------------------------------

struct NoopWaker;

impl servo::EventLoopWaker for NoopWaker {
    fn clone_box(&self) -> Box<dyn servo::EventLoopWaker> {
        Box::new(NoopWaker)
    }
    fn wake(&self) {}
}

struct P2Delegate {
    frames: Cell<u32>,
    dirty: Cell<bool>,
    complete: Cell<bool>,
}

impl WebViewDelegate for P2Delegate {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.frames.set(self.frames.get() + 1);
        self.dirty.set(true);
    }
    fn notify_load_status_changed(&self, _: WebView, status: servo::LoadStatus) {
        println!("[P2] load status = {status:?}");
        if format!("{status:?}") == "Complete" {
            self.complete.set(true);
        }
    }
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        println!("[P2] title = {title:?}");
    }
    fn notify_crashed(&self, _: WebView, reason: String, _: Option<String>) {
        println!("[P2] CRASHED: {reason}");
    }
}

fn main() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let (w, h) = (800u32, 600u32);
    let t0 = Instant::now();
    let context = match HeadlessTileContext::new(w, h) {
        Ok(c) => Rc::new(c),
        Err(e) => {
            println!("[P2] HeadlessTileContext 建立失败: {e}");
            println!("P2 FAIL");
            std::process::exit(1);
        }
    };
    println!("[P2] HeadlessTileContext 建好，耗时 {:?}", t0.elapsed());

    let servo = ServoBuilder::default()
        .event_loop_waker(Box::new(NoopWaker))
        .build();
    let delegate = Rc::new(P2Delegate {
        frames: Cell::new(0),
        dirty: Cell::new(false),
        complete: Cell::new(false),
    });

    let url = Url::parse("data:text/html,<title>p2</title><h1>P2 headless</h1><p>no window at all</p>")
        .expect("url");
    let rc: Rc<dyn RenderingContext> = context.clone();
    let webview = WebViewBuilder::new(&servo, rc)
        .url(url)
        .hidpi_scale_factor(Scale::new(1.0))
        .delegate(delegate.clone())
        .build();
    println!("[P2] webview created（没有 winit、没有窗口）");

    let start = Instant::now();
    let mut paints = 0u32;
    let mut mutated = false;
    while start.elapsed() < Duration::from_secs(25) {
        servo.spin_event_loop();
        if delegate.dirty.replace(false) {
            webview.paint();
            context.present();
            paints += 1;
        }
        // 静态 data: 页面加载完后不会再自己出帧；改一次 DOM 逼第 3 帧（与 A1 同法）
        if !mutated && delegate.complete.get() && delegate.frames.get() >= 2 {
            println!("[P2] 改 DOM 逼帧（frames 目前 {}）", delegate.frames.get());
            webview.evaluate_javascript(
                "document.body.insertAdjacentHTML('beforeend', '<p>p2 frame 3</p>'); 'ok'",
                |r| println!("[P2] evaluate_javascript -> ok={}", r.is_ok()),
            );
            mutated = true;
        }
        std::thread::sleep(Duration::from_millis(2));
        if delegate.frames.get() >= 3 && delegate.complete.get() && paints >= 1 {
            break;
        }
    }
    println!(
        "[P2] frames(notify_new_frame_ready) = {}, paint() calls = {}, load complete = {}",
        delegate.frames.get(),
        paints,
        delegate.complete.get()
    );

    let rect = DeviceIntRect::new(
        DeviceIntPoint::new(0, 0),
        DeviceIntPoint::new(w as i32, h as i32),
    );
    let image = context.read_to_image(rect);
    let mut ok = false;
    match &image {
        Some(img) => {
            let mut pixels = img.pixels();
            let first = pixels.next();
            let non_solid = match first {
                Some(f) => pixels.any(|p| p != f),
                None => false,
            };
            println!(
                "[P2] read_to_image -> Some({}x{}), non-solid = {non_solid}",
                img.width(),
                img.height()
            );
            ok = non_solid && delegate.frames.get() >= 3;
        },
        None => println!("[P2] read_to_image -> None"),
    }

    println!("P2 {}", if ok { "PASS" } else { "FAIL" });
    std::process::exit(if ok { 0 } else { 1 });
}