//! Gate 0a · P1 探针（surfman 层，不含 Servo）
//!
//! 问：**不创建任何 OS 窗口（不用 winit、不建 HWND），能不能建立 `surfman::Device` +
//! `Context` + 离屏 `Surface`，清屏后读回正确像素？**
//! 再问：把 Surface 解绑并销毁（模拟关窗），Context 是否仍活着；再建一个 Surface 还能不能被
//! 同一 Context 接受并继续渲染（模拟重开窗口）？
//!
//! 通过 → 打印 `P1 PASS`。任一失败 → `P1 FAIL`，退出码 1。
//!
//! 依赖（与 Servo 0.9.0 同源）：surfman 0.14、gl 0.14（Servo 内部用 gleam，同一套 proc address）。
//! 不做的事：不含 Servo、不含 WebRender、不含 SHM —— 那属于 Gate 0b。

use std::time::Instant;

use euclid::default::Size2D;
use surfman::{Connection, ContextAttributeFlags, ContextAttributes, GLVersion, SurfaceAccess, SurfaceType};

// surfman 要求：没有这个宏，NVIDIA/AMD 的 GPU 选择符号找不到（应用可能选错显卡）。
surfman::declare_surfman!();

type R<T> = Result<T, String>;

/// surfman::Error 没有实现 std::error::Error，这里统一转成 String。
trait S<T> {
    fn s(self) -> Result<T, String>;
}
impl<T, E: std::fmt::Debug> S<T> for Result<T, E> {
    fn s(self) -> Result<T, String> {
        self.map_err(|e| format!("{e:?}"))
    }
}

const W: i32 = 1024;
const H: i32 = 1024;

struct Report {
    items: Vec<(&'static str, bool, String)>,
}

impl Report {
    fn new() -> Self {
        Report { items: Vec::new() }
    }
    fn add(&mut self, name: &'static str, ok: bool, note: impl Into<String>) {
        let note = note.into();
        println!("[{}] {} — {}", if ok { "PASS" } else { "FAIL" }, name, note);
        self.items.push((name, ok, note));
    }
    fn all_ok(&self) -> bool {
        self.items.iter().all(|(_, ok, _)| *ok)
    }
}

fn main() {
    let mut r = Report::new();
    let which = std::env::args().nth(1).unwrap_or_else(|| "default".to_string());
    println!("adapter choice = {which}");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut r, &which)));
    match result {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            println!("[FAIL] 未捕获错误 — {e}");
            r.add("uncaught", false, e.clone());
        }
        Err(p) => {
            let msg = p
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "panic".to_string());
            println!("[FAIL] surfman panic — {msg}");
            r.add("panic", false, msg);
        }
    }
    let ok = r.all_ok();
    println!();
    println!("P1 {} (adapter={which})", if ok { "PASS" } else { "FAIL" });
    std::process::exit(if ok { 0 } else { 1 });
}

fn run(r: &mut Report, which: &str) -> R<()> {
    // ---------- P1a：无窗口建 Device + Context + 离屏 Surface ----------
    let t0 = Instant::now();
    let connection = Connection::new().s()?;
    let adapter = match which {
        "high" => connection.create_hardware_adapter().s()?,
        "low" => connection.create_low_power_adapter().s()?,
        "software" => connection.create_software_adapter().s()?,
        _ => connection.create_adapter().s()?,
    };
    println!("· adapter = {adapter:?}");
    let device = connection.create_device(&adapter).s()?;
    let gl_api = connection.gl_api();

    let flags = ContextAttributeFlags::ALPHA
        | ContextAttributeFlags::DEPTH
        | ContextAttributeFlags::STENCIL;
    let version = match gl_api {
        surfman::GLApi::GLES => GLVersion { major: 3, minor: 0 },
        surfman::GLApi::GL => GLVersion { major: 3, minor: 2 },
    };
    let desc = device.create_context_descriptor(&ContextAttributes { flags, version }).s()?;
    let mut context = device.create_context(&desc, None).s()?;
    println!(
        "· surfman connection/adapter/device/context 建立耗时 {:.1} ms（gl_api={:?}，GL {}.{}）",
        t0.elapsed().as_secs_f64() * 1000.0,
        gl_api,
        version.major,
        version.minor
    );

    let t1 = Instant::now();
    let surface = device.create_surface(
        &context,
        SurfaceAccess::GPUOnly,
        SurfaceType::Generic {
            size: Size2D::new(W, H),
        },
    ).s()?;
    device
        .bind_surface_to_context(&mut context, surface)
        .map_err(|(e, _)| e).s()?;
    device.make_context_current(&context).s()?;
    r.add(
        "P1a 无窗口建离屏 Surface + 绑定 + make_current",
        true,
        format!("Generic {W}x{H}，{:.1} ms", t1.elapsed().as_secs_f64() * 1000.0),
    );

    // ---------- P1b：加载 GL 函数、读回身份 ----------
    gl::load_with(|name| device.get_proc_address(&context, name));
    let gl_version = gl_get_string(gl::VERSION);
    let gl_renderer = gl_get_string(gl::RENDERER);
    r.add(
        "P1b GL 入口已装（get_proc_address）",
        !gl_version.is_empty() && !gl_renderer.is_empty(),
        format!("GL_VERSION={gl_version:?} GL_RENDERER={gl_renderer:?}"),
    );

    // ---------- P1c：清屏 + ReadPixels 验证颜色 ----------
    let fb = device
        .context_surface_info(&context).s()?
        .and_then(|i| i.framebuffer_object)
        .map(|f| f.0.get())
        .unwrap_or(0);
    let px = clear_and_read(fb, 0.25, 0.5, 0.75, 1.0);
    let expect = [64u8, 128, 191, 255];
    let ok = px.iter().zip(expect.iter()).all(|(a, b)| (*a as i32 - *b as i32).abs() <= 2);
    r.add(
        "P1c 离屏 Surface 渲染 + 读回像素",
        ok,
        format!("framebuffer={fb} readback={px:?} expect≈{expect:?}"),
    );

    // ---------- P1d：resize 已绑定的离屏 Surface ----------
    let t2 = Instant::now();
    let resized = device.resize_bound_surface(&mut context, Size2D::new(512, 512));
    let ok = resized.is_ok();
    if ok {
        let fb2 = device
            .context_surface_info(&context).s()?
            .and_then(|i| i.framebuffer_object)
            .map(|f| f.0.get())
            .unwrap_or(0);
        let px = clear_and_read(fb2, 1.0, 0.0, 0.0, 1.0);
        let ok2 = px[0] >= 250 && px[1] <= 2 && px[2] <= 2;
        r.add(
            "P1d resize_bound_surface(512x512) 后仍可渲染",
            ok2,
            format!("readback={px:?}，{:.1} ms", t2.elapsed().as_secs_f64() * 1000.0),
        );
    } else {
        r.add(
            "P1d resize_bound_surface(512x512) 后仍可渲染",
            false,
            format!("{:?}", resized.err()),
        );
    }

    // ---------- P1e：解绑+销毁 Surface（= 关窗），Context 仍在；再建 Surface（= 重开）还能渲染 ----------
    let mut surface = device
        .unbind_surface_from_context(&mut context).s()?
        .ok_or("unbind 返回 None（没有已绑定的 Surface）").s()?;
    device.destroy_surface(&mut context, &mut surface).s()?;
    let after_destroy = device.context_surface_info(&context).s()?;
    r.add(
        "P1e unbind + destroy 后 Context 仍可用（无已绑 Surface）",
        after_destroy.is_none(),
        format!("context_surface_info = {}", if after_destroy.is_none() { "None" } else { "Some" }),
    );

    let t3 = Instant::now();
    let surface2 = device.create_surface(
        &context,
        SurfaceAccess::GPUOnly,
        SurfaceType::Generic {
            size: Size2D::new(W, H),
        },
    ).s()?;
    device
        .bind_surface_to_context(&mut context, surface2)
        .map_err(|(e, _)| e).s()?;
    device.make_context_current(&context).s()?;
    let fb3 = device
        .context_surface_info(&context).s()?
        .and_then(|i| i.framebuffer_object)
        .map(|f| f.0.get())
        .unwrap_or(0);
    let px = clear_and_read(fb3, 0.0, 1.0, 0.0, 1.0);
    let ok = px[1] >= 250 && px[0] <= 2;
    r.add(
        "P1f 重开（再建 Surface、同 Context）后渲染正常",
        ok,
        format!("readback={px:?}，重开 {:.1} ms", t3.elapsed().as_secs_f64() * 1000.0),
    );

    // ---------- P1g：正常收尾（先解绑销毁 Surface，再销毁 Context） ----------
    let mut s = device
        .unbind_surface_from_context(&mut context).s()?
        .ok_or("收尾时没有已绑定的 Surface".to_string()).s()?;
    device.destroy_surface(&mut context, &mut s).s()?;
    device.destroy_context(&mut context).s()?;
    r.add("P1g 收尾：unbind → destroy_surface → destroy_context（无 panic）", true, "ok");

    Ok(())
}

fn gl_get_string(name: gl::types::GLenum) -> String {
    unsafe {
        let p = gl::GetString(name);
        if p.is_null() {
            return String::new();
        }
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf8_lossy(std::slice::from_raw_parts(p, len)).into_owned()
    }
}

fn clear_and_read(fb: u32, cr: f32, cg: f32, cb: f32, ca: f32) -> [u8; 4] {
    let mut px = [0u8; 4];
    unsafe {
        gl::BindFramebuffer(gl::FRAMEBUFFER, fb);
        gl::Viewport(0, 0, W, H);
        gl::ClearColor(cr, cg, cb, ca);
        gl::Clear(gl::COLOR_BUFFER_BIT);
        gl::Finish();
        gl::ReadPixels(
            0,
            0,
            1,
            1,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            px.as_mut_ptr() as *mut std::ffi::c_void,
        );
        gl::Finish();
    }
    px
}