//! Gate 1 · G5：Rust 正式 Spool 写入器（对齐 `browse-graph/docs/spool-format.md`）。
//!
//! 段文件 `<spool>/<stream_id>/<first_event_seq,10位补零>.jsonl`；一行一个 Envelope：
//! `{"stream_id","producer_epoch","event_seq","kind","crc32","body"}`，
//! `crc32` 为 `body` 规范序列化（键排序、无空格、UTF-8 原样）的 CRC-32(IEEE) 小写 8 位十六进制。

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::desensitize::SpoolDisposition;

pub fn canonical_body(body: &Map<String, Value>) -> Vec<u8> {
    // serde_json::Map 默认按 BTreeMap 排序，与 Python json.dumps(sort_keys=True) 一致。
    serde_json::to_vec(&Value::Object(body.clone())).expect("serialize canonical body")
}

pub fn crc32_hex(body: &Map<String, Value>) -> String {
    format!("{:08x}", crc32fast::hash(&canonical_body(body)))
}

pub struct SpoolWriter {
    root: PathBuf,
    stream_id: String,
    producer_epoch: u64,
    next_seq: u64,
}

impl SpoolWriter {
    pub fn new(
        root: impl AsRef<Path>,
        stream_id: impl Into<String>,
        producer_epoch: u64,
    ) -> io::Result<Self> {
        let root = root.as_ref().to_path_buf();
        let stream_id = stream_id.into();
        fs::create_dir_all(root.join(&stream_id))?;
        Ok(Self {
            root,
            stream_id,
            producer_epoch,
            next_seq: 1,
        })
    }

    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }

    pub fn append(&mut self, kind: &str, body: Map<String, Value>) -> io::Result<PathBuf> {
        let seq = self.next_seq;
        self.next_seq += 1;
        let crc = crc32_hex(&body);
        let mut env = Map::new();
        env.insert("stream_id".into(), Value::String(self.stream_id.clone()));
        env.insert("producer_epoch".into(), Value::from(self.producer_epoch));
        env.insert("event_seq".into(), Value::from(seq));
        env.insert("kind".into(), Value::String(kind.to_string()));
        env.insert("crc32".into(), Value::String(crc));
        env.insert("body".into(), Value::Object(body));
        let line = serde_json::to_string(&Value::Object(env)).expect("serialize envelope");

        let seg = self
            .root
            .join(&self.stream_id)
            .join(format!("{seq:010}.jsonl"));
        let mut f = OpenOptions::new().create(true).append(true).open(&seg)?;
        f.write_all(line.as_bytes())?;
        f.write_all(b"\n")?;
        f.flush()?;
        f.sync_all()?;
        Ok(seg)
    }

    /// 契约四 FIFO 紧急回收后，在流头写 gap_marker（绝不静默丢事件）。
    pub fn append_gap(&mut self, from_seq: u64, to_seq: u64) -> io::Result<PathBuf> {
        let mut body = Map::new();
        body.insert("from_seq".into(), Value::from(from_seq));
        body.insert("to_seq".into(), Value::from(to_seq));
        self.append("gap_marker", body)
    }

    pub fn append_disposition(&mut self, disp: SpoolDisposition) -> io::Result<PathBuf> {
        let mut body = Map::new();
        match disp {
            SpoolDisposition::Visit {
                node_id,
                url,
                title,
                text,
                semantic_hash,
                parent,
                edge_type,
                actor,
                lease_epoch,
            } => {
                body.insert("node_id".into(), Value::String(node_id));
                body.insert("url".into(), Value::String(url));
                body.insert("title".into(), Value::String(title));
                body.insert("text".into(), Value::String(text));
                if let Some(h) = semantic_hash {
                    body.insert("semantic_hash".into(), Value::String(h));
                }
                if let Some(p) = parent {
                    body.insert("parent".into(), Value::String(p));
                    body.insert("edge_type".into(), Value::String(edge_type));
                }
                body.insert("actor".into(), Value::String(actor));
                body.insert("lease_epoch".into(), Value::from(lease_epoch));
                self.append("visit", body)
            }
            SpoolDisposition::Redacted { node_id, parent } => {
                body.insert("node_id".into(), Value::String(node_id));
                if let Some(p) = parent {
                    body.insert("parent".into(), Value::String(p));
                    body.insert("edge_type".into(), Value::String("LINK_CLICK".into()));
                }
                self.append("redacted", body)
            }
            SpoolDisposition::MetadataOnly {
                node_id,
                url,
                parent,
            } => {
                body.insert("node_id".into(), Value::String(node_id));
                body.insert("url".into(), Value::String(url));
                if let Some(p) = parent {
                    body.insert("parent".into(), Value::String(p));
                    body.insert("edge_type".into(), Value::String("LINK_CLICK".into()));
                }
                self.append("visit", body)
            }
        }
    }

    /// 读取 ack 水位（browse-graph 写），用于按 `(producer_epoch, event_seq)` 比较。
    pub fn read_ack(root: impl AsRef<Path>, stream_id: &str) -> Option<(u64, u64)> {
        let p = root.as_ref().join("ack").join(format!("{stream_id}.ack"));
        let s = fs::read_to_string(p).ok()?;
        let v: Value = serde_json::from_str(s.trim()).ok()?;
        Some((
            v.get("producer_epoch")?.as_u64()?,
            v.get("event_seq")?.as_u64()?,
        ))
    }
}

/// 为真实 Servo 语义树输出构造 visit 事件体（供 G5 与 emit_spool 对齐）。
#[allow(clippy::too_many_arguments)]
pub fn visit_body_from_semantic(
    node_id: &str,
    url: &str,
    title: &str,
    text: &str,
    semantic_hash: &str,
    parent: Option<&str>,
    actor: &str,
    lease_epoch: u64,
) -> Map<String, Value> {
    let mut body = Map::new();
    body.insert("node_id".into(), Value::String(node_id.to_string()));
    body.insert("url".into(), Value::String(url.to_string()));
    body.insert("title".into(), Value::String(title.to_string()));
    body.insert("text".into(), Value::String(text.to_string()));
    body.insert(
        "semantic_hash".into(),
        Value::String(semantic_hash.to_string()),
    );
    if let Some(p) = parent {
        body.insert("parent".into(), Value::String(p.to_string()));
        body.insert("edge_type".into(), Value::String("LINK_CLICK".into()));
    }
    body.insert("actor".into(), Value::String(actor.to_string()));
    body.insert("lease_epoch".into(), Value::from(lease_epoch));
    body
}

/// 打开一个已存在的段文件（仅测试/审计用）。
pub fn open_file(path: &Path) -> io::Result<File> {
    File::open(path)
}
