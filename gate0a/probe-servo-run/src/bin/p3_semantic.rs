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
// P3：语义树最小 —— 用上游无障碍树（set_accessibility_active(true) + accesskit TreeUpdate）
// ---------------------------------------------------------------------------

use std::collections::HashMap;

struct NoopWaker;

impl servo::EventLoopWaker for NoopWaker {
    fn clone_box(&self) -> Box<dyn servo::EventLoopWaker> {
        Box::new(NoopWaker)
    }
    fn wake(&self) {}
}

type Snap = HashMap<String, (String, Option<(f64, f64, f64, f64)>)>;

/// 只取「文档树」：每次激活都会先发一棵 2 节点的 WebView 根树（NodeId(0)=ScrollView，
/// bounds=整视口），随后才发文档树（进程级 LAST_ID 分配 NodeId）。首次激活时文档树
/// NodeId 从 0 起，与根树 NodeId(0/1) 撞号；若把两棵树混进同一 HashMap，文档节点会
/// 覆盖根树节点，重激活后 LAST_ID 递增不再撞号，就凭空多出一个 ScrollView。
/// 按 tree_id 分组、取节点数最多的那棵树，即可消除探针侧的键碰撞。
fn document_snapshot(updates: &[servo::accesskit::TreeUpdate]) -> Snap {
    use std::collections::BTreeMap;
    let mut per_tree: BTreeMap<String, (usize, Snap)> = BTreeMap::new();
    for update in updates {
        let tk = format!("{:?}", update.tree_id);
        let entry = per_tree.entry(tk).or_insert_with(|| (0, HashMap::new()));
        entry.0 += update.nodes.len();
        for (id, node) in update.nodes.iter() {
            let role = format!("{:?}", node.role());
            let bounds = node.bounds().map(|r| (r.x0, r.y0, r.x1, r.y1));
            entry.1.insert(format!("{id:?}"), (role, bounds));
        }
    }
    let trees: Vec<(String, usize, usize)> = per_tree
        .iter()
        .map(|(tk, (n, m))| (tk.clone(), *n, m.values().filter(|(_, b)| b.is_some()).count()))
        .collect();
    println!("[P3] tree 分组 (tree_id, 节点数, 有 bounds) = {trees:?}");
    per_tree
        .into_iter()
        .max_by_key(|(_, (count, _))| *count)
        .map(|(_, (_, snap))| snap)
        .unwrap_or_default()
}

struct P3Delegate {
    frames: Cell<u32>,
    dirty: Cell<bool>,
    complete: Cell<bool>,
    updates: RefCell<Vec<servo::accesskit::TreeUpdate>>,
}

impl WebViewDelegate for P3Delegate {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.frames.set(self.frames.get() + 1);
        self.dirty.set(true);
    }
    fn notify_load_status_changed(&self, _: WebView, status: servo::LoadStatus) {
        println!("[P3] load status = {status:?}");
        if format!("{status:?}") == "Complete" {
            self.complete.set(true);
        }
    }
    fn notify_accessibility_tree_update(&self, _: WebView, update: servo::accesskit::TreeUpdate) {
        println!("[P3] accessibility update: {} nodes", update.nodes.len());
        self.updates.borrow_mut().push(update);
    }
}

fn main() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let (w, h) = (800u32, 600u32);
    let context = match HeadlessTileContext::new(w, h) {
        Ok(c) => Rc::new(c),
        Err(e) => {
            println!("[P3] HeadlessTileContext 建立失败: {e}");
            println!("P3 FAIL");
            std::process::exit(1);
        }
    };
    // 全局 pref 门控：accessibility_enabled 默认 false，不开这个 set_accessibility_active(true) 会返回 None
    let mut prefs = servo::Preferences::default();
    prefs.accessibility_enabled = true;
    let servo = ServoBuilder::default()
        .preferences(prefs)
        .event_loop_waker(Box::new(NoopWaker))
        .build();
    let delegate = Rc::new(P3Delegate {
        frames: Cell::new(0),
        dirty: Cell::new(false),
        complete: Cell::new(false),
        updates: RefCell::new(Vec::new()),
    });

    let url = Url::parse(
        "data:text/html,<title>p3</title><h1>P3 heading</h1><p id=para>some paragraph text</p><button>Click me</button><a href='x'>a link</a><input type='text' value='hi'><ul><li>one</li><li>two</li></ul>",
    )
    .expect("url");
    let rc: Rc<dyn RenderingContext> = context.clone();
    let webview = WebViewBuilder::new(&servo, rc)
        .url(url)
        .hidpi_scale_factor(Scale::new(1.0))
        .delegate(delegate.clone())
        .build();
    println!("[P3] webview created（无窗口）");

    // 1) 等到 load Complete
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(25) && !(delegate.complete.get() && delegate.frames.get() >= 2) {
        servo.spin_event_loop();
        if delegate.dirty.replace(false) {
            webview.paint();
            context.present();
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    // 2) DOM 元素数（JS）
    let dom_count: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let dc = dom_count.clone();
    webview.evaluate_javascript("document.querySelectorAll('*').length", move |r| {
        *dc.borrow_mut() = Some(format!("{r:?}"));
    });

    // 3) 打开无障碍树
    let tree_id = webview.set_accessibility_active(true);
    println!("[P3] set_accessibility_active(true) -> {tree_id:?}");

    let wait_updates = |servo: &servo::Servo, delegate: &Rc<P3Delegate>, context: &Rc<HeadlessTileContext>, webview: &WebView| {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(15) && delegate.updates.borrow().is_empty() {
            servo.spin_event_loop();
            if delegate.dirty.replace(false) {
                webview.paint();
                context.present();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        // 再多转一会儿，收回后续的分片更新
        let t2 = Instant::now();
        while t2.elapsed() < Duration::from_millis(600) {
            servo.spin_event_loop();
            std::thread::sleep(Duration::from_millis(2));
        }
    };

    wait_updates(&servo, &delegate, &context, &webview);
    println!("[P3] DOM count(js) = {:?}", dom_count.borrow());
    let snap1 = document_snapshot(&delegate.updates.borrow());
    let with_bounds1 = snap1.values().filter(|(_, b)| b.is_some()).count();
    println!("[P3] snapshot1: {} 个 node，其中有 bounds 的 {} 个", snap1.len(), with_bounds1);
    let mut roles: Vec<&String> = snap1.values().map(|(r, _)| r).collect();
    roles.sort();
    roles.dedup();
    println!("[P3] 出现过的 role: {roles:?}");

    // 4) 关→开，拿第二份快照，比对
    let _ = webview.set_accessibility_active(false);
    for _ in 0..100 { servo.spin_event_loop(); std::thread::sleep(Duration::from_millis(2)); }
    delegate.updates.borrow_mut().clear();
    let _ = webview.set_accessibility_active(true);
    wait_updates(&servo, &delegate, &context, &webview);
    let snap2 = document_snapshot(&delegate.updates.borrow());
    println!("[P3] snapshot2: {} 个 node", snap2.len());

    // 两次激活会换 TreeId / NodeId（且多出 2 个无 bounds 的节点），
    // 所以按「有 bounds 的 (role, bounds) 多重集」比对。
    let with_bounds2 = snap2.values().filter(|(_, b)| b.is_some()).count();
    println!("[P3] snapshot2 里含 bounds 的 = {with_bounds2}");
    let mut set1: Vec<String> = snap1.values().filter(|(_, b)| b.is_some()).map(|v| format!("{v:?}")).collect();
    let mut set2: Vec<String> = snap2.values().filter(|(_, b)| b.is_some()).map(|v| format!("{v:?}")).collect();
    set1.sort();
    set2.sort();
    let same = set1 == set2;
    println!("[P3] 两次快照（按有 bounds 的 role+bounds 多重集）一致 = {same}（{} vs {}）", set1.len(), set2.len());
    if !same {
        for x in &set2 {
            if !set1.contains(x) { println!("[P3]   + only in snap2: {x}"); }
        }
        for x in &set1 {
            if !set2.contains(x) { println!("[P3]   - only in snap1: {x}"); }
        }
    }

    let dom_n: usize = dom_count
        .borrow()
        .as_deref()
        .and_then(|s| {
            let a = s.find("Number(")? + 7;
            let b = s[a..].find(')')?;
            s[a..a + b].parse::<f64>().ok().map(|x| x as usize)
        })
        .unwrap_or(0);
    let coverage = dom_n > 0 && with_bounds1 * 10 >= dom_n * 9;
    println!("[P3] DOM 元素数 = {dom_n}，有 bounds 节点覆盖率 ≥ 90% = {coverage}（{with_bounds1}/{dom_n}）");
    let ok = coverage && same;
    println!("P3 {}", if ok { "PASS" } else { "FAIL" });
    std::process::exit(if ok { 0 } else { 1 });
}
