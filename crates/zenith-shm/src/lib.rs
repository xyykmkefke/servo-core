//! zenith-shm — Gate 3：双缓冲 SHM 槽协议的主进程侧校验（契约三）。
//!
//! 协议级实现（不依赖 `memfd` / `rkyv`；真实 fork 探针见 `gate0b` B3/B4）：
//! - 子进程写 slot 后发 `SlotReady(slot, len, schema_hash, crc32)`；
//! - 主进程只从私有副本读取并校验长度上限、CRC32、`schema_hash`；
//! - 校验失败即丢弃该帧、记安全事件、不 panic；同一 Worker 连续 N 次失败触发强杀轮换；
//! - 主进程归还 `SlotRelease` 后子进程才可重新写入。

pub const MAX_FRAME_LEN: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    A,
    B,
}

impl Slot {
    fn idx(self) -> usize {
        match self {
            Slot::A => 0,
            Slot::B => 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotReady {
    pub slot: Slot,
    pub len: usize,
    pub schema_hash: u64,
    pub crc32: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    LengthExceeded { len: usize, max: usize },
    LengthMismatch { declared: usize, actual: usize },
    CrcMismatch { expected: u32, actual: u32 },
    SchemaMismatch { expected: u64, actual: u64 },
    SlotNotReady(Slot),
    SlotBusy(Slot),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecurityEvent {
    FrameDropped { slot: Slot, reason: String },
    WorkerKilled { consecutive_failures: u32 },
}

/// 双缓冲槽（模拟 `memfd` 两侧映射：`data` 为共享页，`released` 为写权令牌）。
pub struct SharedSlots {
    data: [Vec<u8>; 2],
    ready: [Option<SlotReady>; 2],
    released: [bool; 2],
}

impl Default for SharedSlots {
    fn default() -> Self {
        Self::new()
    }
}

impl SharedSlots {
    pub fn new() -> Self {
        Self {
            data: [Vec::new(), Vec::new()],
            ready: [None, None],
            released: [true, true],
        }
    }

    /// 子进程侧：写 slot 并标记 `SlotReady`。
    pub fn write_slot(&mut self, slot: Slot, payload: &[u8], schema_hash: u64) -> Result<SlotReady, FrameError> {
        let i = slot.idx();
        if !self.released[i] {
            return Err(FrameError::SlotBusy(slot));
        }
        self.data[i] = payload.to_vec();
        let ready = SlotReady {
            slot,
            len: payload.len(),
            schema_hash,
            crc32: crc32fast::hash(payload),
        };
        self.ready[i] = Some(ready.clone());
        self.released[i] = false;
        Ok(ready)
    }

    /// 子进程违约：在 `SlotReady` 之后继续改写同一物理页（模拟不可信对端）。
    pub fn tamper_slot(&mut self, slot: Slot, offset: usize, byte: u8) {
        let i = slot.idx();
        if let Some(b) = self.data[i].get_mut(offset) {
            *b = byte;
        }
    }

    /// 主进程侧：拷贝到私有堆并校验长度上限 / CRC32 / `schema_hash`。
    pub fn read_verified(&mut self, slot: Slot, expected_schema: u64) -> Result<Vec<u8>, FrameError> {
        let i = slot.idx();
        let Some(ready) = self.ready[i].clone() else {
            return Err(FrameError::SlotNotReady(slot));
        };
        if ready.len > MAX_FRAME_LEN {
            return Err(FrameError::LengthExceeded {
                len: ready.len,
                max: MAX_FRAME_LEN,
            });
        }
        // 主进程只从私有副本读取（模拟一次 memcpy 到私有堆 Vec<u8>）
        let copy = self.data[i].clone();
        if copy.len() != ready.len {
            return Err(FrameError::LengthMismatch {
                declared: ready.len,
                actual: copy.len(),
            });
        }
        let actual = crc32fast::hash(&copy);
        if actual != ready.crc32 {
            return Err(FrameError::CrcMismatch {
                expected: ready.crc32,
                actual,
            });
        }
        if ready.schema_hash != expected_schema {
            return Err(FrameError::SchemaMismatch {
                expected: expected_schema,
                actual: ready.schema_hash,
            });
        }
        Ok(copy)
    }

    /// 主进程侧：归还 slot（`SlotRelease`）。
    pub fn release(&mut self, slot: Slot) {
        let i = slot.idx();
        self.ready[i] = None;
        self.released[i] = true;
    }

    /// 子进程侧：是否可写（收到 `SlotRelease` 后恢复）。
    pub fn can_write(&self, slot: Slot) -> bool {
        self.released[slot.idx()]
    }
}

/// 主进程侧帧校验器：连续失败计数 + 安全事件 + 强杀信号。
pub struct FrameValidator {
    expected_schema: u64,
    kill_threshold: u32,
    consecutive_failures: u32,
    kill_pending: bool,
    events: Vec<SecurityEvent>,
}

impl FrameValidator {
    pub fn new(expected_schema: u64, kill_threshold: u32) -> Self {
        Self {
            expected_schema,
            kill_threshold: kill_threshold.max(1),
            consecutive_failures: 0,
            kill_pending: false,
            events: Vec::new(),
        }
    }

    pub fn accept(&mut self, slots: &mut SharedSlots, slot: Slot) -> Result<Vec<u8>, FrameError> {
        match slots.read_verified(slot, self.expected_schema) {
            Ok(frame) => {
                self.consecutive_failures = 0;
                slots.release(slot);
                Ok(frame)
            },
            Err(e) => {
                self.consecutive_failures += 1;
                self.events.push(SecurityEvent::FrameDropped {
                    slot,
                    reason: format!("{e:?}"),
                });
                slots.release(slot);
                if self.consecutive_failures >= self.kill_threshold {
                    self.events.push(SecurityEvent::WorkerKilled {
                        consecutive_failures: self.consecutive_failures,
                    });
                    self.consecutive_failures = 0;
                    self.kill_pending = true;
                }
                Err(e)
            },
        }
    }

    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    pub fn events(&self) -> &[SecurityEvent] {
        &self.events
    }

    /// 取走强杀信号（同一 Worker 连续 N 次校验失败 → 强杀并轮换）。
    pub fn take_kill_signal(&mut self) -> bool {
        std::mem::take(&mut self.kill_pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCHEMA: u64 = 0x5eed_0001;

    #[test]
    fn normal_frame_roundtrip() {
        let mut slots = SharedSlots::new();
        let mut v = FrameValidator::new(SCHEMA, 3);
        let payload = b"semantic tree frame";
        let ready = slots.write_slot(Slot::A, payload, SCHEMA).unwrap();
        assert_eq!(ready.len, payload.len());
        assert!(!slots.can_write(Slot::A));
        let frame = v.accept(&mut slots, Slot::A).unwrap();
        assert_eq!(frame, payload);
        assert!(slots.can_write(Slot::A));
        assert_eq!(v.consecutive_failures(), 0);
        assert!(v.events().is_empty());
        assert!(!v.take_kill_signal());
        // 未就绪的 slot
        assert_eq!(v.accept(&mut slots, Slot::B), Err(FrameError::SlotNotReady(Slot::B)));
    }

    #[test]
    fn tamper_after_ready_drops_frame_without_panic() {
        let mut slots = SharedSlots::new();
        let mut v = FrameValidator::new(SCHEMA, 3);
        slots.write_slot(Slot::A, b"trusted frame", SCHEMA).unwrap();
        // 违约子进程在 SlotReady 之后继续改写同一物理页
        slots.tamper_slot(Slot::A, 0, b'X');
        let err = v.accept(&mut slots, Slot::A).unwrap_err();
        assert!(matches!(err, FrameError::CrcMismatch { .. }), "{err:?}");
        assert_eq!(v.consecutive_failures(), 1);
        assert!(matches!(v.events()[0], SecurityEvent::FrameDropped { slot: Slot::A, .. }));
        assert!(slots.can_write(Slot::A), "slot must be released after drop");
        assert!(!v.take_kill_signal());
    }

    #[test]
    fn oversized_and_schema_mismatch_rejected() {
        let mut slots = SharedSlots::new();
        let mut v = FrameValidator::new(SCHEMA, 3);
        let big = vec![0u8; MAX_FRAME_LEN + 1];
        slots.write_slot(Slot::A, &big, SCHEMA).unwrap();
        let err = v.accept(&mut slots, Slot::A).unwrap_err();
        assert!(matches!(err, FrameError::LengthExceeded { .. }), "{err:?}");
        // schema 不匹配
        slots.write_slot(Slot::B, b"frame", SCHEMA + 1).unwrap();
        let err = v.accept(&mut slots, Slot::B).unwrap_err();
        assert!(matches!(err, FrameError::SchemaMismatch { .. }), "{err:?}");
        assert_eq!(v.consecutive_failures(), 2);
    }

    #[test]
    fn consecutive_failures_kill_worker_and_good_frame_resets() {
        let mut slots = SharedSlots::new();
        let mut v = FrameValidator::new(SCHEMA, 3);
        // 两次失败后一次正常帧 → 计数清零
        for _ in 0..2 {
            slots.write_slot(Slot::A, b"frame", SCHEMA).unwrap();
            slots.tamper_slot(Slot::A, 0, b'!');
            assert!(v.accept(&mut slots, Slot::A).is_err());
        }
        assert_eq!(v.consecutive_failures(), 2);
        slots.write_slot(Slot::A, b"good", SCHEMA).unwrap();
        assert_eq!(v.accept(&mut slots, Slot::A).unwrap(), b"good");
        assert_eq!(v.consecutive_failures(), 0);
        assert!(!v.take_kill_signal());

        // 连续 3 次失败 → 强杀信号
        for _ in 0..3 {
            slots.write_slot(Slot::A, b"frame", SCHEMA).unwrap();
            slots.tamper_slot(Slot::A, 0, b'!');
            assert!(v.accept(&mut slots, Slot::A).is_err());
        }
        assert!(v.take_kill_signal());
        assert!(!v.take_kill_signal(), "signal is consumed once");
        assert!(v
            .events()
            .iter()
            .any(|e| matches!(e, SecurityEvent::WorkerKilled { consecutive_failures: 3 })));
    }

    #[test]
    fn double_buffer_slot_busy_until_release() {
        let mut slots = SharedSlots::new();
        slots.write_slot(Slot::A, b"a", SCHEMA).unwrap();
        assert_eq!(slots.write_slot(Slot::A, b"a2", SCHEMA), Err(FrameError::SlotBusy(Slot::A)));
        // 另一个 slot 仍可写（双缓冲）
        slots.write_slot(Slot::B, b"b", SCHEMA).unwrap();
        slots.release(Slot::A);
        assert!(slots.can_write(Slot::A));
        assert!(slots.write_slot(Slot::A, b"a3", SCHEMA).is_ok());
    }
}
