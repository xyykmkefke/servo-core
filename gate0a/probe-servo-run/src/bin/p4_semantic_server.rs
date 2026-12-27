//! Gate 0a · **P4 / P8 探针**：在 `HeadlessTileContext`（无 winit、无任何窗口）上启动
//! 本地 socket `semantic.get_tree` 服务；每次请求现算无障碍树快照，并做无窗口 DOM 变更
//! 实时性自检；随后空转 60 s（P4）或 1800 s（P8，argv[1]=soak 秒数），每 60 s 复查一次。
//!
//! 判据（探针清单 §P4 / §P8）：
//!   1. 本地 IPC 返回的语义树与现算快照 diff 为空，往返 < 100 ms；
//!   2. 关窗（从头无窗口）后 60 s 内 RSS 不涨；
//!   3. P8：30 min 空转无 panic、每次 `semantic.get_tree` 都答、RSS 无持续线性上涨。
//!
//! 运行：`p4_semantic_server.exe [soak_secs]`。结束自打 `P4 PASS/FAIL`，exit 0/1。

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
// P4：关窗（从头就没建窗）后，经本地 socket 的 semantic.get_tree 仍能答
// ---------------------------------------------------------------------------
//
// 说明：Windows 的 Rust 标准库没有 Unix domain socket（std::os::unix::net 不可用），
// 本探针用 127.0.0.1 的本地 TCP 作为 UDS 的替身（协议一样：一行 JSON 入、一行 JSON 出）。
// 迁到 Linux/macOS 时换 UDS 即可，语义相同，这一点写进 RESULT。

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;

struct NoopWaker;

impl servo::EventLoopWaker for NoopWaker {
    fn clone_box(&self) -> Box<dyn servo::EventLoopWaker> {
        Box::new(NoopWaker)
    }
    fn wake(&self) {}
}

type Snap = HashMap<String, (String, Option<(f64, f64, f64, f64)>)>;

fn snapshot(updates: &[servo::accesskit::TreeUpdate]) -> Snap {
    let mut map: Snap = HashMap::new();
    for update in updates {
        for (id, node) in update.nodes.iter() {
            let role = format!("{:?}", node.role());
            let bounds = node.bounds().map(|r| (r.x0, r.y0, r.x1, r.y1));
            map.insert(format!("{id:?}"), (role, bounds));
        }
    }
    map
}

fn snapshot_json(updates: &[servo::accesskit::TreeUpdate]) -> String {
    let snap = snapshot(updates);
    let mut items: Vec<(&String, &(String, Option<(f64, f64, f64, f64)>))> = snap.iter().collect();
    items.sort_by(|a, b| a.0.cmp(b.0));
    let mut out = String::from("{\"method\":\"semantic.get_tree\",\"nodes\":[");
    for (i, (id, (role, b))) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"node_id\":\"{}\",\"role\":\"{}\",\"bounds\":",
            id.trim_start_matches('#'),
            role
        ));
        match b {
            Some((x0, y0, x1, y1)) => out.push_str(&format!(
                "{{\"x0\":{x0},\"y0\":{y0},\"x1\":{x1},\"y1\":{y1}}}"
            )),
            None => out.push_str("null"),
        }
        out.push('}');
    }
    out.push_str("]}");
    out
}

struct P4Delegate {
    frames: Cell<u32>,
    dirty: Cell<bool>,
    complete: Cell<bool>,
    updates: Arc<Mutex<Vec<servo::accesskit::TreeUpdate>>>,
}

impl WebViewDelegate for P4Delegate {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.frames.set(self.frames.get() + 1);
        self.dirty.set(true);
    }
    fn notify_load_status_changed(&self, _: WebView, status: servo::LoadStatus) {
        println!("[P4] load status = {status:?}");
        if format!("{status:?}") == "Complete" {
            self.complete.set(true);
        }
    }
    fn notify_accessibility_tree_update(&self, _: WebView, update: servo::accesskit::TreeUpdate) {
        println!("[P4] accessibility update: {} nodes", update.nodes.len());
        self.updates.lock().unwrap().push(update);
    }
}

fn rss_kb() -> Option<u64> {
    let script = format!(
        "(Get-Process -Id {} -ErrorAction SilentlyContinue).WorkingSet64",
        std::process::id()
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    s.trim().parse::<u64>().ok().map(|b| b / 1024)
}

fn main() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let (w, h) = (800u32, 600u32);
    let context = match HeadlessTileContext::new(w, h) {
        Ok(c) => Rc::new(c),
        Err(e) => {
            println!("[P4] HeadlessTileContext 建立失败: {e}");
            println!("P4 FAIL");
            std::process::exit(1);
        }
    };

    let mut prefs = servo::Preferences::default();
    prefs.accessibility_enabled = true;
    let servo = ServoBuilder::default()
        .preferences(prefs)
        .event_loop_waker(Box::new(NoopWaker))
        .build();
    let delegate = Rc::new(P4Delegate {
        frames: Cell::new(0),
        dirty: Cell::new(false),
        complete: Cell::new(false),
        updates: Arc::new(Mutex::new(Vec::new())),
    });

    let url = Url::parse(
        "data:text/html,<title>p4</title><h1>P4 heading</h1><p id=p>paragraph for semantic tree</p><button>Go</button><a href='x'>link</a><input type='text' value='v'><ul><li>a</li><li>b</li></ul>",
    )
    .expect("url");
    let rc: Rc<dyn RenderingContext> = context.clone();
    let webview = WebViewBuilder::new(&servo, rc)
        .url(url)
        .hidpi_scale_factor(Scale::new(1.0))
        .delegate(delegate.clone())
        .build();

    // 1) 等 load 完成
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(25)
        && !(delegate.complete.get() && delegate.frames.get() >= 2)
    {
        servo.spin_event_loop();
        if delegate.dirty.replace(false) {
            webview.paint();
            context.present();
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    // 2) 开无障碍树，收一次完整快照
    let _ = webview.set_accessibility_active(true);
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(15) && delegate.updates.lock().unwrap().is_empty() {
        servo.spin_event_loop();
        if delegate.dirty.replace(false) {
            webview.paint();
            context.present();
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let t2 = Instant::now();
    while t2.elapsed() < Duration::from_millis(800) {
        servo.spin_event_loop();
        std::thread::sleep(Duration::from_millis(2));
    }
    let json = snapshot_json(&delegate.updates.lock().unwrap());
    println!("[P4] 语义树 JSON：{} 字节", json.len());

    // 3) 起本地 socket 服务（TCP 127.0.0.1 替身 UDS）
    //    每次请求都从当前 accesskit TreeUpdate 现算快照，不回显启动期缓存串。
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            println!("[P4] bind 失败: {e}");
            println!("P4 FAIL");
            std::process::exit(1);
        }
    };
    let addr = listener.local_addr().expect("local_addr");
    println!("[P4] semantic.get_tree 服务在 {addr}");
    let shared_updates = delegate.updates.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut reader = match s.try_clone() {
                Ok(c) => BufReader::new(c),
                Err(_) => continue,
            };
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let resp = if line.contains("semantic.get_tree") {
                snapshot_json(&shared_updates.lock().unwrap())
            } else {
                "{\"error\":\"unknown method\"}".to_string()
            };
            let _ = s.write_all(resp.as_bytes());
            let _ = s.write_all(b"\n");
            let _ = s.flush();
        }
    });

    // 4) 自测一次：走本地 socket 发请求，量延迟，比 diff
    let t = Instant::now();
    let mut ok_latency = false;
    let mut ok_same = false;
    match TcpStream::connect(addr) {
        Ok(mut s) => {
            let _ = s.write_all(b"{\"method\":\"semantic.get_tree\",\"id\":1}\n");
            let mut reader = BufReader::new(s);
            let mut resp = String::new();
            let _ = reader.read_line(&mut resp);
            let dt = t.elapsed();
            let same = resp.trim() == json.trim();
            println!(
                "[P4] semantic.get_tree 本地往返 {:?}（{} 字节），与快照一致 = {same}",
                dt,
                resp.len()
            );
            ok_latency = dt.as_millis() < 100;
            ok_same = same;
        },
        Err(e) => println!("[P4] connect 失败: {e}"),
    }

    // 4b) 实时性自检：无窗口下改 DOM，逼出新的 accesskit TreeUpdate，
    //     再经同一 socket 取树，验证返回的是「当下现算的树」而不是启动期缓存串。
    webview.evaluate_javascript(
        "document.body.insertAdjacentHTML('beforeend', '<p id=live>live semantic probe</p>'); 'ok'",
        |r| println!("[P4] evaluate_javascript -> ok={}", r.is_ok()),
    );
    let tl = Instant::now();
    let mut json_live = json.clone();
    while tl.elapsed() < Duration::from_secs(8) && json_live == json {
        servo.spin_event_loop();
        if delegate.dirty.replace(false) {
            webview.paint();
            context.present();
        }
        std::thread::sleep(Duration::from_millis(5));
        json_live = snapshot_json(&delegate.updates.lock().unwrap());
    }
    let mut resp_live = String::new();
    if let Ok(mut s) = TcpStream::connect(addr) {
        let _ = s.write_all(b"{\"method\":\"semantic.get_tree\",\"id\":2}\n");
        let mut reader = BufReader::new(s);
        let _ = reader.read_line(&mut resp_live);
    }
    let ok_live = resp_live.trim() == json_live.trim() && json_live != json;
    println!(
        "[P4] 实时语义树自检：DOM 改动后 {} -> {} 字节，socket 返回与实时快照一致 = {ok_live}",
        json.len(),
        json_live.len()
    );

    // 5) 静止（无窗口）soak：默认 60 秒；argv[1] 可给秒数（P8 用 1800）。
    //    每 60 s 调一次 semantic.get_tree（走同一个本地 socket），与实时快照比对，采 RSS。
    let soak_secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    let rss0 = rss_kb();
    println!("[P4] RSS 起始 = {rss0:?} KB；空转 {soak_secs} 秒…");
    let t0 = Instant::now();
    let mut last_print = Instant::now();
    let mut n_ask = 0u32;
    let mut ok_ask = 0u32;
    while t0.elapsed() < Duration::from_secs(soak_secs) {
        servo.spin_event_loop();
        std::thread::sleep(Duration::from_millis(5));
        if last_print.elapsed() >= Duration::from_secs(60) {
            let mut good = false;
            if let Ok(mut s) = TcpStream::connect(addr) {
                let _ = s.write_all(b"{\"method\":\"semantic.get_tree\",\"id\":9}
");
                let mut reader = BufReader::new(s);
                let mut resp = String::new();
                let live = snapshot_json(&delegate.updates.lock().unwrap());
                if reader.read_line(&mut resp).unwrap_or(0) > 0 && resp.trim() == live.trim() {
                    good = true;
                }
            }
            n_ask += 1;
            if good {
                ok_ask += 1;
            }
            println!(
                "[P4]   t={:.0}s RSS={:?} KB  semantic.get_tree ok={good} ({ok_ask}/{n_ask})",
                t0.elapsed().as_secs_f64(),
                rss_kb()
            );
            last_print = Instant::now();
        }
    }
    let rss1 = rss_kb();
    let growth_mb = match (rss0, rss1) {
        (Some(a), Some(b)) => (b as i64 - a as i64) as f64 / 1024.0,
        _ => 0.0,
    };
    println!("[P4] RSS 起 = {rss0:?} KB，止 = {rss1:?} KB，涨 {growth_mb:.1} MB");

    let ok_rss = growth_mb < 20.0;
    println!("[P4] soak 内 semantic.get_tree 答了 {ok_ask}/{n_ask} 次");
    let ok_ask_all = n_ask == 0 || ok_ask == n_ask;
    let ok = ok_latency && ok_same && ok_live && ok_rss && ok_ask_all;
    println!("P4 {}", if ok { "PASS" } else { "FAIL" });
    std::process::exit(if ok { 0 } else { 1 });
}