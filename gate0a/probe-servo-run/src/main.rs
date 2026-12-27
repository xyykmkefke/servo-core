/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Gate 0a · **A1 探针**：上游关窗钩子（`WindowRenderingContext::take_window()` → `set_window()`）。
//!
//! 在 Servo 0.9.0 自带的 `examples/winit_minimal.rs` 上加：
//!   加载 Complete → `read_to_image`（关窗前）→ `take_window()`（= 关窗，渲染目标没了）
//!   → 等 3 秒（数这期间收到几次 `notify_new_frame_ready`、`read_to_image` 还在不在）
//!   → `set_window(同窗口, 同尺寸)` → 等 1.5 秒 → `read_to_image`（重开后）→ 与关窗前 diff → 退出。
//!
//! 三条判据（探针清单 §A1）：
//!   1. `take_window()` 后不 panic，WebView 仍收到 `notify_new_frame_ready`；
//!   2. `take_window()` 后 `read_to_image()` 仍返回非空，或明确记录「不可读」；
//!   3. `set_window()` 后画面回来（非空、与关窗前 diff ≤ 0.5%）。

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use euclid::{Scale, Size2D};
use servo::{
    InputEvent, Modifiers, RenderingContext, Servo, ServoBuilder, WebView, WebViewBuilder,
    WheelDelta, WheelEvent, WheelMode, WindowRenderingContext,
};
use tracing::warn;
use url::Url;
use webrender_api::units::{DeviceIntPoint, DeviceIntRect, DevicePixel, DevicePoint};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{MouseScrollDelta, WindowEvent};
use winit::event_loop::EventLoop;
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::Window;

fn is_non_solid(image: &servo::RgbaImage) -> bool {
    let mut pixels = image.pixels();
    match pixels.next() {
        Some(first) => pixels.any(|p| p != first),
        None => false,
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("Failed to install crypto provider");

    let event_loop = EventLoop::with_user_event()
        .build()
        .expect("Failed to create EventLoop");
    let mut app = App::new(&event_loop);
    Ok(event_loop.run_app(&mut app)?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Loading,
    Loaded,
    TakenDown,
    Restored,
}

struct AppState {
    window: Window,
    servo: Servo,
    rendering_context: Rc<WindowRenderingContext>,
    webviews: RefCell<Vec<WebView>>,
    proxy: winit::event_loop::EventLoopProxy<WakerEvent>,
    phase: RefCell<Phase>,
    frames_since_phase: Cell<u32>,
    image_before: RefCell<Option<servo::RgbaImage>>,
}

impl AppState {
    fn full_rect(&self) -> DeviceIntRect {
        let size = self.window.inner_size();
        DeviceIntRect::new(
            DeviceIntPoint::new(0, 0),
            DeviceIntPoint::new(size.width as i32, size.height as i32),
        )
    }

    fn snapshot(&self, label: &str) -> Option<servo::RgbaImage> {
        let img = self.rendering_context.read_to_image(self.full_rect());
        match &img {
            Some(i) => println!("[A1] read_to_image({label}) -> Some({}x{})", i.width(), i.height()),
            None => println!("[A1] read_to_image({label}) -> None（不可读）"),
        }
        img
    }

    fn do_take_window(&self) {
        println!("[A1] phase = {:?} → take_window()", *self.phase.borrow());

        // 关窗前：先抓一张（判据 3 的基准）
        let before = self.snapshot("before take_window");
        let before_non_solid = before.as_ref().map(is_non_solid).unwrap_or(false);
        println!("[A1] before: non-solid = {before_non_solid}");
        *self.image_before.borrow_mut() = before;

        // 关窗：销毁窗口绑定的 surfman Surface，Context 还在
        let result = self.rendering_context.take_window();
        println!("[A1] take_window() -> {result:?}");

        *self.phase.borrow_mut() = Phase::TakenDown;
        self.frames_since_phase.set(0);

        // 判据 2：关窗后立刻再读一次
        let _ = self.snapshot("right after take_window");

        // 1 秒后：在「无窗」状态下改 DOM，逼出一帧（判据 1：关窗后仍能收到 notify_new_frame_ready）
        let proxy_m = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1000));
            let _ = proxy_m.send_event(WakerEvent::Mutate);
        });

        // 3 秒后重开
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(3000));
            let _ = proxy.send_event(WakerEvent::SetWindow);
        });
    }

    fn do_mutate(&self) {
        println!("[A1] mutate DOM (phase = {:?})", *self.phase.borrow());
        if let Some(webview) = self.webviews.borrow().last() {
            webview.evaluate_javascript(
                "document.body.insertAdjacentHTML('beforeend', '<p>mutated</p>'); 'ok'",
                |result| println!("[A1] evaluate_javascript -> ok={}", result.is_ok()),
            );
        }
    }

    fn do_set_window(&self) {
        println!(
            "[A1] phase = {:?} → set_window()（关窗期间收到 notify_new_frame_ready {} 次）",
            *self.phase.borrow(),
            self.frames_since_phase.get()
        );

        let window_handle = match self.window.window_handle() {
            Ok(h) => h,
            Err(e) => {
                println!("[A1] window_handle() 失败：{e:?}");
                println!("A1 FAIL");
                std::process::exit(1);
            }
        };
        let size = self.window.inner_size();
        let result = self.rendering_context.set_window(window_handle, size);
        println!("[A1] set_window(size={size:?}) -> {result:?}");

        if result.is_ok() {
            *self.phase.borrow_mut() = Phase::Restored;
            self.frames_since_phase.set(0);
        }

        let proxy_m = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(800));
            let _ = proxy_m.send_event(WakerEvent::Mutate);
        });

        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(2500));
            let _ = proxy.send_event(WakerEvent::Compare);
        });
    }

    fn do_compare(&self) {
        println!(
            "[A1] phase = {:?} → compare（重开后 notify_new_frame_ready {} 次）",
            *self.phase.borrow(),
            self.frames_since_phase.get()
        );

        let after = self.snapshot("after set_window");
        let before = self.image_before.borrow();

        let mut diff_channels = 0u64;
        let mut total_channels = 0u64;
        let mut verdict = false;
        if let (Some(b), Some(a)) = (before.as_ref(), after.as_ref()) {
            if b.dimensions() == a.dimensions() {
                let br = b.as_raw();
                let ar = a.as_raw();
                total_channels = br.len() as u64;
                for (x, y) in br.iter().zip(ar.iter()) {
                    if (*x as i32 - *y as i32).abs() > 32 {
                        diff_channels += 1;
                    }
                }
                let ratio = if total_channels > 0 {
                    diff_channels as f64 / total_channels as f64
                } else {
                    1.0
                };
                let non_solid = is_non_solid(a);
                println!(
                    "[A1] diff: {diff_channels}/{total_channels} 通道差>32 → {:.4}% ；after non-solid = {non_solid}",
                    ratio * 100.0
                );
                verdict = non_solid && ratio <= 0.005;
            } else {
                println!("[A1] 尺寸不一致：before={:?} after={:?}", b.dimensions(), a.dimensions());
            }
        } else {
            println!("[A1] before/after 有一边是 None，无法比较");
        }

        println!("A1 {}", if verdict { "PASS" } else { "FAIL" });
        std::process::exit(if verdict { 0 } else { 1 });
    }
}

impl ::servo::WebViewDelegate for AppState {
    fn notify_new_frame_ready(&self, _: WebView) {
        if *self.phase.borrow() == Phase::TakenDown {
            self.frames_since_phase.set(self.frames_since_phase.get() + 1);
        } else if *self.phase.borrow() == Phase::Restored {
            self.frames_since_phase.set(self.frames_since_phase.get() + 1);
        }
        self.window.request_redraw();
    }
    fn notify_load_status_changed(&self, webview: WebView, status: servo::LoadStatus) {
        println!("[probe] load status = {status:?}");
        if format!("{status:?}") == "Complete" && *self.phase.borrow() == Phase::Loading {
            *self.phase.borrow_mut() = Phase::Loaded;
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1500));
                let _ = proxy.send_event(WakerEvent::TakeWindow);
            });
            // 避免 unused 警告（webview 仅用于打印）
            let _ = webview.id();
        }
    }
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        println!("[probe] page title = {title:?}");
    }
    fn notify_crashed(&self, _: WebView, reason: String, _: Option<String>) {
        println!("[probe] CRASHED: {reason}");
    }
}

enum App {
    Initial(Waker),
    Running(Rc<AppState>),
}

impl App {
    fn new(event_loop: &EventLoop<WakerEvent>) -> Self {
        Self::Initial(Waker::new(event_loop))
    }
}

impl ApplicationHandler<WakerEvent> for App {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if let Self::Initial(waker) = self {
            let display_handle = event_loop
                .display_handle()
                .expect("Failed to get display handle");
            let window = event_loop
                .create_window(Window::default_attributes())
                .expect("Failed to create winit Window");
            let window_handle = window.window_handle().expect("Failed to get window handle");

            let rendering_context = Rc::new(
                WindowRenderingContext::new(display_handle, window_handle, window.inner_size())
                    .expect("Could not create RenderingContext for window."),
            );

            let _ = rendering_context.make_current();

            let servo = ServoBuilder::default()
                .event_loop_waker(Box::new(waker.clone()))
                .build();
            servo.setup_logging();

            let app_state = Rc::new(AppState {
                window,
                servo,
                rendering_context,
                webviews: Default::default(),
                proxy: waker.0.clone(),
                phase: RefCell::new(Phase::Loading),
                frames_since_phase: Cell::new(0),
                image_before: RefCell::new(None),
            });

            let url = Url::parse("data:text/html,<title>gate0a</title><h1>Gate0a probe A1</h1>")
                .expect("Guaranteed by argument");

            let webview =
                WebViewBuilder::new(&app_state.servo, app_state.rendering_context.clone())
                    .url(url)
                    .hidpi_scale_factor(Scale::new(app_state.window.scale_factor() as f32))
                    .delegate(app_state.clone())
                    .build();

            println!("[probe] webview created, id={:?}", webview.id());
            app_state.webviews.borrow_mut().push(webview);
            *self = Self::Running(app_state);
        }
    }

    fn user_event(&mut self, _event_loop: &winit::event_loop::ActiveEventLoop, event: WakerEvent) {
        if let Self::Running(state) = self {
            state.servo.spin_event_loop();
            match event {
                WakerEvent::TakeWindow => state.do_take_window(),
                WakerEvent::SetWindow => state.do_set_window(),
                WakerEvent::Compare => state.do_compare(),
                WakerEvent::Mutate => state.do_mutate(),
                WakerEvent::Wake => {}
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        if let Self::Running(state) = self {
            state.servo.spin_event_loop();
        }

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            },
            WindowEvent::RedrawRequested => {
                if let Self::Running(state) = self {
                    state.webviews.borrow().last().unwrap().paint();
                    state.rendering_context.present();
                }
            },
            WindowEvent::MouseWheel { delta, .. } => {
                if let Self::Running(state) = self {
                    if let Some(webview) = state.webviews.borrow().last() {
                        let (delta_x, delta_y, mode) = match delta {
                            MouseScrollDelta::LineDelta(dx, dy) => {
                                ((dx * 76.0) as f64, (dy * 76.0) as f64, WheelMode::DeltaLine)
                            },
                            MouseScrollDelta::PixelDelta(delta) => {
                                (delta.x, delta.y, WheelMode::DeltaPixel)
                            },
                        };

                        webview.notify_input_event(InputEvent::Wheel(WheelEvent::new(
                            WheelDelta {
                                x: delta_x,
                                y: delta_y,
                                z: 0.0,
                                mode,
                            },
                            DevicePoint::default().into(),
                            Modifiers::default(),
                        )));
                    }
                }
            },
            WindowEvent::Resized(new_size) => {
                if let Self::Running(state) = self {
                    if let Some(webview) = state.webviews.borrow().last() {
                        webview.resize(new_size);
                    }
                }
            },
            _ => (),
        }
    }
}

#[derive(Clone)]
struct Waker(winit::event_loop::EventLoopProxy<WakerEvent>);

#[derive(Debug, Clone)]
enum WakerEvent {
    Wake,
    TakeWindow,
    SetWindow,
    Compare,
    Mutate,
}

impl Waker {
    fn new(event_loop: &EventLoop<WakerEvent>) -> Self {
        Self(event_loop.create_proxy())
    }
}

impl servo::EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn servo::EventLoopWaker> {
        Box::new(Self(self.0.clone()))
    }

    fn wake(&self) {
        if let Err(error) = self.0.send_event(WakerEvent::Wake) {
            warn!(?error, "Failed to wake event loop");
        }
    }
}

pub fn winit_size_to_euclid_size<T>(size: PhysicalSize<T>) -> Size2D<T, DevicePixel> {
    Size2D::new(size.width, size.height)
}