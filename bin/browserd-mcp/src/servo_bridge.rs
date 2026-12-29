//! `servo-bridge` 客户端：把 `navigate` / `semantic.get_tree` 接到真实 Servo 无窗口 WebView。
//!
//! 协议：子进程 stdin/stdout 行 JSON（见 `gate3/servo-bridge/src/main.rs`）。
//! 未配置 `BROWSERD_SERVO_BRIDGE` 时适配器走内置占位状态机（Windows 测试默认路径）。

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

pub struct ServoBridge {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl ServoBridge {
    pub fn spawn(program: &str) -> std::io::Result<Self> {
        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        Ok(Self {
            child,
            stdin,
            stdout,
            next_id: 0,
        })
    }

    pub fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let mut obj = serde_json::Map::new();
        obj.insert("id".to_string(), json!(self.next_id));
        obj.insert("method".to_string(), json!(method));
        if let Value::Object(map) = params {
            for (k, v) in map {
                obj.insert(k, v);
            }
        }
        let line = serde_json::to_string(&Value::Object(obj)).map_err(|e| e.to_string())?;
        writeln!(self.stdin, "{line}").map_err(|e| format!("bridge write failed: {e}"))?;
        self.stdin
            .flush()
            .map_err(|e| format!("bridge flush failed: {e}"))?;
        let v: Value = loop {
            let mut resp = String::new();
            let n = self
                .stdout
                .read_line(&mut resp)
                .map_err(|e| format!("bridge read failed: {e}"))?;
            if n == 0 {
                return Err("bridge closed stdout".to_string());
            }
            let trimmed = resp.trim();
            if trimmed.is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(trimmed) {
                Ok(v) => break v,
                Err(_) => {
                    eprintln!("[servo-bridge] non-json stdout: {trimmed}");
                    continue;
                }
            }
        };
        if v.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(v)
        } else {
            Err(v
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("bridge error")
                .to_string())
        }
    }

    pub fn navigate(&mut self, url: &str) -> Result<Value, String> {
        self.request("navigate", json!({ "url": url }))
    }

    pub fn semantic_tree(&mut self) -> Result<Value, String> {
        self.request("semantic.get_tree", json!({}))
    }

    pub fn evaluate(&mut self, script: &str) -> Result<Value, String> {
        self.request("evaluate", json!({ "script": script }))
    }

    pub fn wait(&mut self, ms: u64) -> Result<Value, String> {
        self.request("wait", json!({ "ms": ms }))
    }

    pub fn key(&mut self, key: &str, modifiers: &str) -> Result<Value, String> {
        self.request("key", json!({ "key": key, "modifiers": modifiers }))
    }

    pub fn screenshot(&mut self) -> Result<Value, String> {
        self.request("screenshot", json!({}))
    }

    pub fn history(&mut self, direction: &str, amount: u64) -> Result<Value, String> {
        self.request(
            "history",
            json!({ "direction": direction, "amount": amount }),
        )
    }

    pub fn mouse(&mut self, params: Value) -> Result<Value, String> {
        self.request("mouse", params)
    }

    pub fn type_text(&mut self, text: &str) -> Result<Value, String> {
        self.request("type", json!({ "text": text }))
    }

    pub fn scroll(&mut self, dx: f64, dy: f64, x: f64, y: f64) -> Result<Value, String> {
        self.request("scroll", json!({ "dx": dx, "dy": dy, "x": x, "y": y }))
    }

    pub fn select(&mut self, index: Option<u64>, label: Option<&str>) -> Result<Value, String> {
        let mut params = json!({});
        if let Some(i) = index {
            params["index"] = json!(i);
        }
        if let Some(l) = label {
            params["label"] = json!(l);
        }
        self.request("select", params)
    }
}

impl Drop for ServoBridge {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, "{}", json!({ "id": 0, "method": "shutdown" }));
        let _ = self.stdin.flush();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
