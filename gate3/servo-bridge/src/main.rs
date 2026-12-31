//! Gate 3 · `servo-bridge`：真实 Servo 无窗口 WebView 桥（stdio 行 JSON 协议）。
//!
//! 供 `browserd-mcp` 在 Linux（WSL2）上把 `navigate` / `semantic.get_tree` 接到真实 Servo：
//! - 复用 `gate0a/probe-servo-run` 的 `HeadlessTileContext`（surfman Generic，无 winit 无窗口）；
//! - 每行一个 JSON 请求，每行一个 JSON 响应：
//!   - `{"id":1,"method":"navigate","url":"..."}` → `{ok, url, title, text, load_status}`
//!   - `{"id":2,"method":"semantic.get_tree"}` → `{ok, nodes:[{node_id, role, name, value, bounds}], count}`
//!   - `{"id":3,"method":"evaluate","script":"..."}` → `{ok, result}`
//!   - `{"id":4,"method":"wait","ms":500}` → `{ok, waited_ms}`
//!   - `{"id":5,"method":"key","key":"Enter","modifiers":"Control"}` → `{ok, key, modifiers}`
//!   - `{"id":6,"method":"screenshot"}` → `{ok, width, height, bytes, non_blank_pixels, png_base64}`
//!   - `{"id":7,"method":"history","direction":"back|forward|reload","amount":1}` → `{ok, url, title, load_status}`
//!   - `{"id":8,"method":"mouse","kind":"move|click|wheel","x":80,"y":40,"button":"left","delta_y":-600}` → `{ok, kind, x, y}`
//!   - `{"id":9,"method":"type","text":"hello"}` → `{ok, typed}`
//!   - `{"id":10,"method":"scroll","dx":0,"dy":600,"x":400,"y":300}` → `{ok, dx, dy}`
//!   - `{"id":11,"method":"select","index":1}` / `{"method":"select","label":"..."}` → `{ok, selected, options}`
//!   - `{"id":12,"method":"ping"}` / `{"id":13,"method":"shutdown"}`

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use dpi::PhysicalSize;
use euclid::Scale;
use gleam::gl;
use servo::{
    Code, DevicePoint, DeviceVector2D, EmbedderControl, EmbedderControlId, InputEvent, Key,
    KeyboardEvent, KeyState, Location, Modifiers, MouseButton, MouseButtonAction, MouseButtonEvent,
    MouseMoveEvent, NamedKey, RenderingContext, Scroll, SelectElementOptionOrOptgroup, ServoBuilder,
    WebView, WebViewBuilder, WebViewDelegate, WebViewPoint, WebViewVector, WheelDelta, WheelEvent,
    WheelMode,
};
use surfman::{
    Connection, ContextAttributeFlags, ContextAttributes, GLApi, GLVersion, SurfaceAccess,
    SurfaceType,
};
use url::Url;
use webrender_api::units::DeviceIntRect;

// ---------------------------------------------------------------------------
// HeadlessTileContext（与 gate0a/probe-servo-run 一致）
// ---------------------------------------------------------------------------

struct HeadlessTileContext {
    gleam_gl: Rc<dyn gl::Gl>,
    glow_gl: Arc<glow::Context>,
    device: RefCell<surfman::Device>,
    context: RefCell<surfman::Context>,
    size: Cell<PhysicalSize<u32>>,
}

fn s<T, E: std::fmt::Debug>(r: Result<T, E>) -> Result<T, String> {
    r.map_err(|e| format!("{e:?}"))
}

impl HeadlessTileContext {
    fn new(width: u32, height: u32) -> Result<Self, String> {
        let connection = s(Connection::new())?;
        let adapter = s(connection.create_low_power_adapter())?;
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
        s(device
            .bind_surface_to_context(&mut context, surface)
            .map_err(|(e, _)| e))?;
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
        if pixels.len() < w * h * 4 {
            return None;
        }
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
        let result = self.device.borrow().resize_bound_surface(
            &mut context,
            euclid::default::Size2D::new(size.width as i32, size.height as i32),
        );
        match result {
            Ok(()) => self.size.set(size),
            Err(e) => eprintln!("[servo-bridge] resize_bound_surface({size:?}) failed: {e:?}"),
        }
    }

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
// Delegate + 语义树快照
// ---------------------------------------------------------------------------

struct NoopWaker;

impl servo::EventLoopWaker for NoopWaker {
    fn clone_box(&self) -> Box<dyn servo::EventLoopWaker> {
        Box::new(NoopWaker)
    }
    fn wake(&self) {}
}

struct BridgeDelegate {
    frames: Cell<u32>,
    dirty: Cell<bool>,
    complete: Cell<bool>,
    saw_progress: Cell<bool>,
    status_seq: Cell<u64>,
    nav_gen: Cell<u64>,
    updates: Arc<Mutex<Vec<(u64, servo::accesskit::TreeUpdate)>>>,
    control: RefCell<Option<EmbedderControl>>,
}

impl WebViewDelegate for BridgeDelegate {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.frames.set(self.frames.get() + 1);
        self.dirty.set(true);
    }
    fn notify_load_status_changed(&self, _: WebView, status: servo::LoadStatus) {
        self.status_seq.set(self.status_seq.get() + 1);
        if format!("{status:?}") == "Complete" {
            self.complete.set(true);
        } else {
            self.saw_progress.set(true);
        }
    }
    fn notify_accessibility_tree_update(&self, _: WebView, update: servo::accesskit::TreeUpdate) {
        let gen = self.nav_gen.get();
        self.updates.lock().unwrap().push((gen, update));
    }
    fn show_embedder_control(&self, _: WebView, embedder_control: EmbedderControl) {
        *self.control.borrow_mut() = Some(embedder_control);
    }
    fn hide_embedder_control(&self, _: WebView, control_id: EmbedderControlId) {
        let mut slot = self.control.borrow_mut();
        if slot.as_ref().map(|c| c.id()) == Some(control_id) {
            *slot = None;
        }
    }
}

fn snapshot_nodes(updates: &[(u64, servo::accesskit::TreeUpdate)], gen: u64) -> Vec<serde_json::Value> {
    let mut map: HashMap<String, serde_json::Value> = HashMap::new();
    for (g, update) in updates {
        if *g != gen {
            continue;
        }
        for (id, node) in update.nodes.iter() {
            let raw_id = format!("{id:?}");
            let node_id = raw_id.trim_start_matches('#').to_string();
            let bounds = node.bounds().map(|r| {
                serde_json::json!({ "x0": r.x0, "y0": r.y0, "x1": r.x1, "y1": r.y1 })
            });
            map.insert(
                raw_id,
                serde_json::json!({
                    "node_id": node_id,
                    "role": format!("{:?}", node.role()),
                    "name": node.label().unwrap_or(""),
                    "value": node.value().unwrap_or(""),
                    "bounds": bounds,
                }),
            );
        }
    }
    let mut items: Vec<(String, serde_json::Value)> = map.into_iter().collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items.into_iter().map(|(_, v)| v).collect()
}

// ---------------------------------------------------------------------------
// 事件循环驱动
// ---------------------------------------------------------------------------

fn spin(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
) {
    servo.spin_event_loop();
    if delegate.dirty.replace(false) {
        webview.paint();
        context.present();
    }
}

fn handle_navigate(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
    req: &serde_json::Value,
    id: &serde_json::Value,
) -> serde_json::Value {
    let url_str = req.get("url").and_then(|u| u.as_str()).unwrap_or("");
    let Ok(url) = Url::parse(url_str) else {
        return serde_json::json!({ "id": id, "ok": false, "error": format!("invalid url: {url_str}") });
    };
    delegate.complete.set(false);
    delegate.saw_progress.set(false);
    let gen = delegate.nav_gen.get() + 1;
    delegate.nav_gen.set(gen);
    let frames0 = delegate.frames.get();
    let prev_url = webview.url().map(|u| u.to_string()).unwrap_or_default();
    delegate.updates.lock().unwrap().clear();
    let target = url.to_string();
    webview.load(url);
    let start = Instant::now();
    let mut timed_out = true;
    while start.elapsed() < Duration::from_secs(25) {
        spin(servo, webview, context, delegate);
        let cur = webview.url().map(|u| u.to_string()).unwrap_or_default();
        let url_changed = !cur.is_empty() && cur != prev_url;
        let new_frames = delegate.frames.get().saturating_sub(frames0);
        let webview_complete = format!("{:?}", webview.load_status()) == "Complete";
        if delegate.complete.get()
            && webview_complete
            && new_frames >= 2
            && (delegate.saw_progress.get() || url_changed || cur == target)
        {
            timed_out = false;
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(5)
        && !delegate.updates.lock().unwrap().iter().any(|(g, _)| *g == gen)
    {
        spin(servo, webview, context, delegate);
        std::thread::sleep(Duration::from_millis(2));
    }

    let text_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let slot2 = text_slot.clone();
    webview.evaluate_javascript(
        "document.body ? document.body.innerText : ''",
        move |r| {
            let s = match r {
                Ok(servo::JSValue::String(s)) => s,
                Ok(other) => format!("{other:?}"),
                Err(e) => format!("[js error] {e:?}"),
            };
            *slot2.lock().unwrap() = Some(s);
        },
    );
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(5) && text_slot.lock().unwrap().is_none() {
        spin(servo, webview, context, delegate);
        std::thread::sleep(Duration::from_millis(2));
    }
    let text = text_slot.lock().unwrap().clone().unwrap_or_default();
    let title = webview.page_title().unwrap_or_default();
    let final_url = webview.url().map(|u| u.to_string()).unwrap_or_default();
    let status = format!("{:?}", webview.load_status());
    serde_json::json!({
        "id": id,
        "ok": true,
        "url": final_url,
        "title": title,
        "text": text,
        "load_status": status,
        "complete": !timed_out,
        "timed_out": timed_out,
    })
}

fn handle_semantic(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
    id: &serde_json::Value,
) -> serde_json::Value {
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(200) {
        spin(servo, webview, context, delegate);
        std::thread::sleep(Duration::from_millis(2));
    }
    let gen = delegate.nav_gen.get();
    let complete = format!("{:?}", webview.load_status()) == "Complete";
    let nodes = if complete {
        snapshot_nodes(&delegate.updates.lock().unwrap(), gen)
    } else {
        Vec::new()
    };
    serde_json::json!({
        "id": id,
        "ok": true,
        "nodes": nodes,
        "count": nodes.len(),
        "complete": complete,
    })
}

fn handle_evaluate(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
    req: &serde_json::Value,
    id: &serde_json::Value,
) -> serde_json::Value {
    let script = req.get("script").and_then(|s| s.as_str()).unwrap_or("");
    let slot: Arc<Mutex<Option<Result<String, String>>>> = Arc::new(Mutex::new(None));
    let slot2 = slot.clone();
    webview.evaluate_javascript(script, move |r| {
        let v = match r {
            Ok(servo::JSValue::String(s)) => Ok(s),
            Ok(other) => Ok(format!("{other:?}")),
            Err(e) => Err(format!("{e:?}")),
        };
        *slot2.lock().unwrap() = Some(v);
    });
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(5) && slot.lock().unwrap().is_none() {
        spin(servo, webview, context, delegate);
        std::thread::sleep(Duration::from_millis(2));
    }
    let result = slot.lock().unwrap().clone();
    match result {
        Some(Ok(s)) => serde_json::json!({ "id": id, "ok": true, "result": s }),
        Some(Err(e)) => serde_json::json!({ "id": id, "ok": false, "error": format!("js error: {e}") }),
        None => serde_json::json!({ "id": id, "ok": false, "error": "js evaluation timed out" }),
    }
}

fn parse_modifiers(s: &str) -> Modifiers {
    let mut m = Modifiers::empty();
    for part in s.split('+') {
        match part.trim().to_ascii_lowercase().as_str() {
            "control" | "ctrl" => m |= Modifiers::CONTROL,
            "shift" => m |= Modifiers::SHIFT,
            "alt" | "option" => m |= Modifiers::ALT,
            "meta" | "cmd" | "command" | "super" => m |= Modifiers::META,
            _ => {},
        }
    }
    m
}

fn parse_key(name: &str) -> (Key, Code) {
    match name {
        "Enter" | "Return" => (Key::Named(NamedKey::Enter), Code::Enter),
        "Tab" => (Key::Named(NamedKey::Tab), Code::Tab),
        "Escape" | "Esc" => (Key::Named(NamedKey::Escape), Code::Escape),
        "Backspace" => (Key::Named(NamedKey::Backspace), Code::Backspace),
        "Delete" => (Key::Named(NamedKey::Delete), Code::Delete),
        "ArrowUp" => (Key::Named(NamedKey::ArrowUp), Code::ArrowUp),
        "ArrowDown" => (Key::Named(NamedKey::ArrowDown), Code::ArrowDown),
        "ArrowLeft" => (Key::Named(NamedKey::ArrowLeft), Code::ArrowLeft),
        "ArrowRight" => (Key::Named(NamedKey::ArrowRight), Code::ArrowRight),
        "Home" => (Key::Named(NamedKey::Home), Code::Home),
        "End" => (Key::Named(NamedKey::End), Code::End),
        "PageUp" => (Key::Named(NamedKey::PageUp), Code::PageUp),
        "PageDown" => (Key::Named(NamedKey::PageDown), Code::PageDown),
        "Space" | " " => (Key::Character(" ".to_string()), Code::Space),
        other => {
            let ch = other.chars().next().unwrap_or('a').to_ascii_lowercase();
            let code = match ch {
                'a' => Code::KeyA,
                'b' => Code::KeyB,
                'c' => Code::KeyC,
                'd' => Code::KeyD,
                'e' => Code::KeyE,
                'f' => Code::KeyF,
                'g' => Code::KeyG,
                'h' => Code::KeyH,
                'i' => Code::KeyI,
                'j' => Code::KeyJ,
                'k' => Code::KeyK,
                'l' => Code::KeyL,
                'm' => Code::KeyM,
                'n' => Code::KeyN,
                'o' => Code::KeyO,
                'p' => Code::KeyP,
                'q' => Code::KeyQ,
                'r' => Code::KeyR,
                's' => Code::KeyS,
                't' => Code::KeyT,
                'u' => Code::KeyU,
                'v' => Code::KeyV,
                'w' => Code::KeyW,
                'x' => Code::KeyX,
                'y' => Code::KeyY,
                'z' => Code::KeyZ,
                '0' => Code::Digit0,
                '1' => Code::Digit1,
                '2' => Code::Digit2,
                '3' => Code::Digit3,
                '4' => Code::Digit4,
                '5' => Code::Digit5,
                '6' => Code::Digit6,
                '7' => Code::Digit7,
                '8' => Code::Digit8,
                '9' => Code::Digit9,
                _ => Code::Unidentified,
            };
            (Key::Character(other.to_string()), code)
        },
    }
}

fn handle_key(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
    req: &serde_json::Value,
    id: &serde_json::Value,
) -> serde_json::Value {
    let key_name = req.get("key").and_then(|k| k.as_str()).unwrap_or("");
    if key_name.is_empty() {
        return serde_json::json!({ "id": id, "ok": false, "error": "key required" });
    }
    let mods = parse_modifiers(req.get("modifiers").and_then(|m| m.as_str()).unwrap_or(""));
    let (key, code) = parse_key(key_name);
    let down = KeyboardEvent::new_without_event(
        KeyState::Down,
        key.clone(),
        code,
        Location::Standard,
        mods,
        false,
        false,
    );
    webview.notify_input_event(InputEvent::Keyboard(down));
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(120) {
        spin(servo, webview, context, delegate);
        std::thread::sleep(Duration::from_millis(2));
    }
    let up = KeyboardEvent::new_without_event(
        KeyState::Up,
        key,
        code,
        Location::Standard,
        mods,
        false,
        false,
    );
    webview.notify_input_event(InputEvent::Keyboard(up));
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(120) {
        spin(servo, webview, context, delegate);
        std::thread::sleep(Duration::from_millis(2));
    }
    serde_json::json!({
        "id": id,
        "ok": true,
        "key": key_name,
        "modifiers": mods.bits(),
    })
}

fn handle_screenshot(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
    id: &serde_json::Value,
) -> serde_json::Value {
    let slot: Arc<Mutex<Option<Result<servo::RgbaImage, String>>>> = Arc::new(Mutex::new(None));
    let slot2 = slot.clone();
    webview.take_screenshot(None, move |r| {
        *slot2.lock().unwrap() = Some(r.map_err(|e| format!("{e:?}")));
    });
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) && slot.lock().unwrap().is_none() {
        spin(servo, webview, context, delegate);
        std::thread::sleep(Duration::from_millis(2));
    }
    let img = match slot.lock().unwrap().take() {
        Some(Ok(img)) => img,
        Some(Err(e)) => {
            return serde_json::json!({ "id": id, "ok": false, "error": format!("screenshot failed: {e}") });
        },
        None => {
            return serde_json::json!({ "id": id, "ok": false, "error": "screenshot timed out" });
        },
    };
    let (w, h) = img.dimensions();
    let mut png_bytes: Vec<u8> = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_bytes, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = match enc.write_header() {
            Ok(writer) => writer,
            Err(e) => {
                return serde_json::json!({ "id": id, "ok": false, "error": format!("png header: {e}") });
            },
        };
        if let Err(e) = writer.write_image_data(img.as_raw()) {
            return serde_json::json!({ "id": id, "ok": false, "error": format!("png data: {e}") });
        }
    }
    let non_blank = img
        .pixels()
        .filter(|p| p.0[3] > 0 && (p.0[0] > 0 || p.0[1] > 0 || p.0[2] > 0))
        .count();
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
    serde_json::json!({
        "id": id,
        "ok": true,
        "width": w,
        "height": h,
        "bytes": png_bytes.len(),
        "non_blank_pixels": non_blank,
        "total_pixels": (w as usize) * (h as usize),
        "png_base64": b64,
    })
}

fn spin_for(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
    ms: u64,
) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(ms) {
        spin(servo, webview, context, delegate);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn handle_history(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
    req: &serde_json::Value,
    id: &serde_json::Value,
) -> serde_json::Value {
    let direction = req.get("direction").and_then(|d| d.as_str()).unwrap_or("back");
    let amount = req.get("amount").and_then(|a| a.as_u64()).unwrap_or(1).max(1) as usize;
    delegate.complete.set(false);
    match direction {
        "back" => {
            webview.go_back(amount);
        },
        "forward" => {
            webview.go_forward(amount);
        },
        "reload" => {
            webview.reload();
        },
        other => {
            return serde_json::json!({ "id": id, "ok": false, "error": format!("unknown direction: {other}") });
        },
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15)
        && !(delegate.complete.get() && delegate.frames.get() >= 2)
    {
        spin(servo, webview, context, delegate);
        std::thread::sleep(Duration::from_millis(2));
    }
    spin_for(servo, webview, context, delegate, 150);
    let title = webview.page_title().unwrap_or_default();
    let url = webview.url().map(|u| u.to_string()).unwrap_or_default();
    let status = format!("{:?}", webview.load_status());
    serde_json::json!({
        "id": id,
        "ok": true,
        "direction": direction,
        "url": url,
        "title": title,
        "load_status": status,
    })
}

fn handle_mouse(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
    req: &serde_json::Value,
    id: &serde_json::Value,
) -> serde_json::Value {
    let kind = req.get("kind").and_then(|k| k.as_str()).unwrap_or("click");
    let x = req.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let y = req.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let point = WebViewPoint::Device(DevicePoint::new(x, y));
    match kind {
        "move" => {
            webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point)));
            spin_for(servo, webview, context, delegate, 120);
        },
        "click" => {
            let button = match req.get("button").and_then(|b| b.as_str()).unwrap_or("left") {
                "right" => MouseButton::Secondary,
                "middle" => MouseButton::Auxiliary,
                _ => MouseButton::Primary,
            };
            webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point)));
            spin_for(servo, webview, context, delegate, 60);
            webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                MouseButtonAction::Down,
                button,
                point,
            )));
            spin_for(servo, webview, context, delegate, 60);
            webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                MouseButtonAction::Up,
                button,
                point,
            )));
            spin_for(servo, webview, context, delegate, 200);
        },
        "wheel" => {
            let delta_y = req.get("delta_y").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let delta_x = req.get("delta_x").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let delta = WheelDelta {
                x: delta_x,
                y: delta_y,
                z: 0.0,
                mode: WheelMode::DeltaPixel,
            };
            webview.notify_input_event(InputEvent::Wheel(WheelEvent::new(
                delta,
                point,
                Modifiers::empty(),
            )));
            spin_for(servo, webview, context, delegate, 250);
        },
        other => {
            return serde_json::json!({ "id": id, "ok": false, "error": format!("unknown mouse kind: {other}") });
        },
    }
    serde_json::json!({ "id": id, "ok": true, "kind": kind, "x": x, "y": y })
}

fn handle_type(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
    req: &serde_json::Value,
    id: &serde_json::Value,
) -> serde_json::Value {
    let text = req.get("text").and_then(|t| t.as_str()).unwrap_or("");
    let mut typed = 0usize;
    for ch in text.chars() {
        let (key, code) = parse_key(&ch.to_string());
        let down = KeyboardEvent::new_without_event(
            KeyState::Down,
            key.clone(),
            code,
            Location::Standard,
            Modifiers::empty(),
            false,
            false,
        );
        webview.notify_input_event(InputEvent::Keyboard(down));
        spin_for(servo, webview, context, delegate, 25);
        let up = KeyboardEvent::new_without_event(
            KeyState::Up,
            key,
            code,
            Location::Standard,
            Modifiers::empty(),
            false,
            false,
        );
        webview.notify_input_event(InputEvent::Keyboard(up));
        spin_for(servo, webview, context, delegate, 25);
        typed += 1;
    }
    serde_json::json!({ "id": id, "ok": true, "typed": typed })
}

fn handle_scroll(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
    req: &serde_json::Value,
    id: &serde_json::Value,
) -> serde_json::Value {
    let dx = req.get("dx").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let dy = req.get("dy").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let x = req.get("x").and_then(|v| v.as_f64()).unwrap_or(400.0) as f32;
    let y = req.get("y").and_then(|v| v.as_f64()).unwrap_or(300.0) as f32;
    let point = WebViewPoint::Device(DevicePoint::new(x, y));
    webview.notify_scroll_event(
        Scroll::Delta(WebViewVector::Device(DeviceVector2D::new(dx, dy))),
        point,
    );
    spin_for(servo, webview, context, delegate, 250);
    serde_json::json!({ "id": id, "ok": true, "dx": dx, "dy": dy })
}

fn handle_select(
    servo: &servo::Servo,
    webview: &WebView,
    context: &Rc<HeadlessTileContext>,
    delegate: &Rc<BridgeDelegate>,
    req: &serde_json::Value,
    id: &serde_json::Value,
) -> serde_json::Value {
    spin_for(servo, webview, context, delegate, 100);
    let control = delegate.control.borrow_mut().take();
    let Some(control) = control else {
        return serde_json::json!({ "id": id, "ok": false, "error": "no embedder control pending" });
    };
    match control {
        EmbedderControl::SelectElement(mut sel) => {
            let options: Vec<serde_json::Value> = sel
                .options()
                .iter()
                .map(|o| match o {
                    SelectElementOptionOrOptgroup::Option(opt) => serde_json::json!({
                        "id": opt.id,
                        "label": opt.label,
                        "disabled": opt.is_disabled,
                    }),
                    SelectElementOptionOrOptgroup::Optgroup { label, options } => serde_json::json!({
                        "optgroup": label,
                        "options": options.iter().map(|opt| serde_json::json!({
                            "id": opt.id,
                            "label": opt.label,
                            "disabled": opt.is_disabled,
                        })).collect::<Vec<_>>(),
                    }),
                })
                .collect();
            let index = req.get("index").and_then(|v| v.as_u64()).map(|v| v as usize);
            let label = req.get("label").and_then(|v| v.as_str());
            let chosen = match (index, label) {
                (Some(i), _) => Some(i),
                (None, Some(l)) => sel.options().iter().position(|o| match o {
                    SelectElementOptionOrOptgroup::Option(opt) => opt.label == l,
                    SelectElementOptionOrOptgroup::Optgroup { label, .. } => label == l,
                }),
                (None, None) => None,
            };
            let Some(chosen) = chosen else {
                return serde_json::json!({
                    "id": id,
                    "ok": false,
                    "error": "option not found (pass index or label)",
                    "options": options,
                });
            };
            if chosen >= sel.options().len() {
                return serde_json::json!({
                    "id": id,
                    "ok": false,
                    "error": format!("index {chosen} out of range"),
                    "options": options,
                });
            }
            sel.select(vec![chosen]);
            sel.submit();
            spin_for(servo, webview, context, delegate, 150);
            serde_json::json!({
                "id": id,
                "ok": true,
                "selected": chosen,
                "options": options,
            })
        },
        other => {
            let kind = match &other {
                EmbedderControl::ColorPicker(_) => "color-picker",
                EmbedderControl::FilePicker(_) => "file-picker",
                EmbedderControl::InputMethod(_) => "input-method",
                EmbedderControl::SimpleDialog(_) => "simple-dialog",
                EmbedderControl::ContextMenu(_) => "context-menu",
                EmbedderControl::Tooltip(_) => "tooltip",
                EmbedderControl::SelectElement(_) => "select-element",
            };
            serde_json::json!({ "id": id, "ok": false, "error": format!("unsupported embedder control: {kind}") })
        },
    }
}

fn main() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    // 多进程模式：servo 会以 `<current_exe> --content-process <token>` 重新拉起本二进制作为内容进程
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--content-process") {
        if let Some(token) = args.get(pos + 1) {
            eprintln!(
                "[servo-bridge] content-process pid={} registry={:?}",
                std::process::id(),
                std::env::var("ZENITH_POOL_REGISTRY")
            );
            // zenith-pool 真实内容子进程注册表：每行 `<pid> <token>`
            if let Ok(reg) = std::env::var("ZENITH_POOL_REGISTRY") {
                if !reg.is_empty() {
                    if let Ok(mut f) = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&reg)
                    {
                        use std::io::Write;
                        let _ = writeln!(f, "{} {}", std::process::id(), token);
                    }
                }
            }
            servo::run_content_process(token.clone());
            return;
        }
    }
    let multiprocess = args.iter().any(|a| a == "--multiprocess")
        || std::env::var("SERVO_BRIDGE_MULTIPROCESS").map(|v| v == "1").unwrap_or(false);

    let (w, h) = (800u32, 600u32);
    let context = match HeadlessTileContext::new(w, h) {
        Ok(c) => Rc::new(c),
        Err(e) => {
            eprintln!("[servo-bridge] HeadlessTileContext failed: {e}");
            std::process::exit(1);
        }
    };

    let mut prefs = servo::Preferences::default();
    prefs.accessibility_enabled = true;
    if let Ok(v) = std::env::var("SERVO_BRIDGE_HISTORY_MAX") {
        if let Ok(n) = v.parse::<i64>() {
            prefs.session_history_max_length = n;
            eprintln!("[servo-bridge] session_history_max_length={n}");
        }
    }
    let mut opts = servo::Opts::default();
    opts.multiprocess = multiprocess;
    opts.hard_fail = false;
    let servo = ServoBuilder::default()
        .opts(opts)
        .preferences(prefs)
        .event_loop_waker(Box::new(NoopWaker))
        .build();
    let delegate = Rc::new(BridgeDelegate {
        frames: Cell::new(0),
        dirty: Cell::new(false),
        complete: Cell::new(false),
        saw_progress: Cell::new(false),
        status_seq: Cell::new(0),
        nav_gen: Cell::new(0),
        updates: Arc::new(Mutex::new(Vec::new())),
        control: RefCell::new(None),
    });

    let url = Url::parse("about:blank").expect("about:blank");
    let rc: Rc<dyn RenderingContext> = context.clone();
    let webview = WebViewBuilder::new(&servo, rc)
        .url(url)
        .hidpi_scale_factor(Scale::new(1.0))
        .delegate(delegate.clone())
        .build();

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) && !delegate.complete.get() {
        spin(&servo, &webview, &context, &delegate);
        std::thread::sleep(Duration::from_millis(2));
    }
    let _ = webview.set_accessibility_active(true);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(5)
        && !delegate
            .updates
            .lock()
            .unwrap()
            .iter()
            .any(|(g, _)| *g == delegate.nav_gen.get())
    {
        spin(&servo, &webview, &context, &delegate);
        std::thread::sleep(Duration::from_millis(2));
    }
    eprintln!(
        "[servo-bridge] ready (accessibility tree active, multiprocess={multiprocess})"
    );

    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let req: serde_json::Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let _ = writeln!(
                    stdout,
                    "{}",
                    serde_json::json!({ "id": null, "ok": false, "error": format!("bad json: {e}") })
                );
                let _ = stdout.flush();
                continue;
            }
        };
        let id = req.get("id").cloned().unwrap_or(serde_json::Value::Null);
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let resp = match method {
            "ping" => serde_json::json!({ "id": id, "ok": true, "pong": true }),
            "navigate" => handle_navigate(&servo, &webview, &context, &delegate, &req, &id),
            "semantic.get_tree" => handle_semantic(&servo, &webview, &context, &delegate, &id),
            "evaluate" => handle_evaluate(&servo, &webview, &context, &delegate, &req, &id),
            "key" => handle_key(&servo, &webview, &context, &delegate, &req, &id),
            "screenshot" => handle_screenshot(&servo, &webview, &context, &delegate, &id),
            "history" => handle_history(&servo, &webview, &context, &delegate, &req, &id),
            "mouse" => handle_mouse(&servo, &webview, &context, &delegate, &req, &id),
            "type" => handle_type(&servo, &webview, &context, &delegate, &req, &id),
            "scroll" => handle_scroll(&servo, &webview, &context, &delegate, &req, &id),
            "select" => handle_select(&servo, &webview, &context, &delegate, &req, &id),
            "wait" => {
                let ms = req
                    .get("ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1000)
                    .min(30000);
                let t = Instant::now();
                while t.elapsed() < Duration::from_millis(ms) {
                    spin(&servo, &webview, &context, &delegate);
                    std::thread::sleep(Duration::from_millis(2));
                }
                serde_json::json!({ "id": id, "ok": true, "waited_ms": ms })
            }
            "shutdown" => {
                let _ = writeln!(stdout, "{}", serde_json::json!({ "id": id, "ok": true }));
                let _ = stdout.flush();
                std::process::exit(0);
            }
            _ => serde_json::json!({ "id": id, "ok": false, "error": format!("unknown method: {method}") }),
        };
        let _ = writeln!(stdout, "{}", resp);
        let _ = stdout.flush();
    }
    std::process::exit(0);
}
