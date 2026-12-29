//! zenith-shm — Gate 3：双缓冲 SHM 槽协议的主进程侧校验（契约三）。
//!
//! - 子进程写 slot 后发 `SlotReady(slot, len, schema_hash, crc32)`；
//! - 主进程只从私有副本读取并校验长度上限、CRC32、`schema_hash`；
//! - 校验失败即丢弃该帧、记安全事件、不 panic；同一 Worker 连续 N 次失败触发强杀轮换；
//! - 主进程归还 `SlotRelease` 后子进程才可重新写入；
//! - Linux 上槽位由真实 `memfd_create` + 两次 `mmap(MAP_SHARED)` 双映射承载（子进程映射 /
//!   主进程映射共享同一物理页），非 Linux 平台回退到堆缓冲；
//! - 帧体可用 `rkyv` 归档（`SemanticFrame`），主进程侧先校验 CRC/长度/schema，再经
//!   `rkyv::access` 校验归档结构后反序列化，归档损坏返回 `ArchiveInvalid` 而不 panic。

use std::fmt;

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
    ArchiveInvalid { reason: String },
    SlotNotReady(Slot),
    SlotBusy(Slot),
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for FrameError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecurityEvent {
    FrameDropped { slot: Slot, reason: String },
    WorkerKilled { consecutive_failures: u32 },
}

// ---------------------------------------------------------------------------
// Linux 真实 memfd + 双映射
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
mod memfd {
    use std::ffi::{c_char, c_int, c_uint, c_void, CString};
    use std::io;
    use std::ptr;

    const PROT_READ: c_int = 1;
    const PROT_WRITE: c_int = 2;
    const MAP_SHARED: c_int = 1;
    const MFD_CLOEXEC: c_uint = 1;

    extern "C" {
        fn memfd_create(name: *const c_char, flags: c_uint) -> c_int;
        fn ftruncate(fd: c_int, length: i64) -> c_int;
        fn mmap(
            addr: *mut c_void,
            length: usize,
            prot: c_int,
            flags: c_int,
            fd: c_int,
            offset: i64,
        ) -> *mut c_void;
        fn munmap(addr: *mut c_void, length: usize) -> c_int;
        fn close(fd: c_int) -> c_int;
    }

    /// 一块 `memfd` 共享页 + 两次 `mmap(MAP_SHARED)` 映射：
    /// `child` 模拟子进程写映射，`parent` 模拟主进程读映射，二者指向同一物理页。
    pub struct MemfdRegion {
        fd: c_int,
        len: usize,
        child: *mut u8,
        parent: *mut u8,
    }

    // 单进程内使用，访问由 `SharedSlots` 的 `&mut self` 串行化。
    unsafe impl Send for MemfdRegion {}

    impl MemfdRegion {
        pub fn new(name: &str, len: usize) -> io::Result<Self> {
            let cname = CString::new(name)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid memfd name"))?;
            let fd = unsafe { memfd_create(cname.as_ptr(), MFD_CLOEXEC) };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            if unsafe { ftruncate(fd, len as i64) } != 0 {
                let err = io::Error::last_os_error();
                unsafe { close(fd) };
                return Err(err);
            }
            let child = unsafe {
                mmap(
                    ptr::null_mut(),
                    len,
                    PROT_READ | PROT_WRITE,
                    MAP_SHARED,
                    fd,
                    0,
                )
            };
            if child == (-1isize) as *mut c_void {
                let err = io::Error::last_os_error();
                unsafe { close(fd) };
                return Err(err);
            }
            let parent = unsafe {
                mmap(
                    ptr::null_mut(),
                    len,
                    PROT_READ | PROT_WRITE,
                    MAP_SHARED,
                    fd,
                    0,
                )
            };
            if parent == (-1isize) as *mut c_void {
                let err = io::Error::last_os_error();
                unsafe {
                    munmap(child, len);
                    close(fd);
                }
                return Err(err);
            }
            Ok(Self {
                fd,
                len,
                child: child as *mut u8,
                parent: parent as *mut u8,
            })
        }

        #[cfg(test)]
        pub fn len(&self) -> usize {
            self.len
        }

        #[cfg(test)]
        pub fn fd(&self) -> c_int {
            self.fd
        }

        /// 子进程侧映射写入（`SlotReady` 之前）。
        pub fn child_write(&self, offset: usize, bytes: &[u8]) -> bool {
            if offset + bytes.len() > self.len {
                return false;
            }
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), self.child.add(offset), bytes.len());
            }
            true
        }

        /// 子进程违约：`SlotReady` 之后继续改写同一物理页。
        pub fn child_tamper(&self, offset: usize, byte: u8) -> bool {
            if offset >= self.len {
                return false;
            }
            unsafe {
                *self.child.add(offset) = byte;
            }
            true
        }

        /// 主进程侧映射读取（拷贝到私有堆）。
        pub fn parent_read(&self, len: usize) -> Vec<u8> {
            let n = len.min(self.len);
            let mut out = vec![0u8; n];
            unsafe {
                ptr::copy_nonoverlapping(self.parent, out.as_mut_ptr(), n);
            }
            out
        }
    }

    impl Drop for MemfdRegion {
        fn drop(&mut self) {
            unsafe {
                munmap(self.child as *mut c_void, self.len);
                munmap(self.parent as *mut c_void, self.len);
                close(self.fd);
            }
        }
    }
}

enum SlotBacking {
    Heap(Vec<u8>),
    #[cfg(target_os = "linux")]
    Memfd(memfd::MemfdRegion),
}

impl SlotBacking {
    fn new(name: &str) -> Self {
        #[cfg(target_os = "linux")]
        {
            if let Ok(region) = memfd::MemfdRegion::new(name, MAX_FRAME_LEN) {
                return SlotBacking::Memfd(region);
            }
        }
        let _ = name;
        SlotBacking::Heap(Vec::new())
    }

    fn write(&mut self, payload: &[u8]) {
        match self {
            SlotBacking::Heap(v) => *v = payload.to_vec(),
            #[cfg(target_os = "linux")]
            SlotBacking::Memfd(r) => {
                let _ = r.child_write(0, payload);
            }
        }
    }

    fn tamper(&mut self, offset: usize, byte: u8) {
        match self {
            SlotBacking::Heap(v) => {
                if let Some(b) = v.get_mut(offset) {
                    *b = byte;
                }
            }
            #[cfg(target_os = "linux")]
            SlotBacking::Memfd(r) => {
                let _ = r.child_tamper(offset, byte);
            }
        }
    }

    fn copy_out(&self, len: usize) -> Vec<u8> {
        #[cfg(not(target_os = "linux"))]
        let _ = len;
        match self {
            SlotBacking::Heap(v) => v.clone(),
            #[cfg(target_os = "linux")]
            SlotBacking::Memfd(r) => r.parent_read(len),
        }
    }

    fn is_memfd(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            matches!(self, SlotBacking::Memfd(_))
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }
}

/// 双缓冲槽：Linux 上为真实 `memfd` 双映射，其它平台为堆缓冲。
pub struct SharedSlots {
    data: [SlotBacking; 2],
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
            data: [
                SlotBacking::new("zenith-shm-slot-a"),
                SlotBacking::new("zenith-shm-slot-b"),
            ],
            ready: [None, None],
            released: [true, true],
        }
    }

    /// 两个槽是否都由真实 `memfd` 双映射承载（Linux 上应为 true）。
    pub fn is_memfd_backed(&self) -> bool {
        self.data.iter().all(|d| d.is_memfd())
    }

    /// 子进程侧：写 slot 并标记 `SlotReady`。
    pub fn write_slot(
        &mut self,
        slot: Slot,
        payload: &[u8],
        schema_hash: u64,
    ) -> Result<SlotReady, FrameError> {
        let i = slot.idx();
        if !self.released[i] {
            return Err(FrameError::SlotBusy(slot));
        }
        self.data[i].write(payload);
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
        self.data[slot.idx()].tamper(offset, byte);
    }

    /// 主进程侧：拷贝到私有堆并校验长度上限 / CRC32 / `schema_hash`。
    pub fn read_verified(
        &mut self,
        slot: Slot,
        expected_schema: u64,
    ) -> Result<Vec<u8>, FrameError> {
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
        // 主进程只从私有副本读取（memcpy 到私有堆 Vec<u8>）
        let copy = self.data[i].copy_out(ready.len);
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

    /// 子进程侧：`rkyv` 归档一帧语义树并写入 slot。
    pub fn write_frame(
        &mut self,
        slot: Slot,
        frame: &SemanticFrame,
    ) -> Result<SlotReady, FrameError> {
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(frame).map_err(|e| {
            FrameError::ArchiveInvalid {
                reason: format!("serialize failed: {e}"),
            }
        })?;
        self.write_slot(slot, bytes.as_slice(), frame.schema)
    }

    /// 主进程侧：校验 CRC/长度/schema 后经 `rkyv::access` 校验归档结构并反序列化。
    pub fn read_frame_verified(
        &mut self,
        slot: Slot,
        expected_schema: u64,
    ) -> Result<SemanticFrame, FrameError> {
        let bytes = self.read_verified(slot, expected_schema)?;
        let archived =
            rkyv::access::<ArchivedSemanticFrame, rkyv::rancor::Error>(&bytes).map_err(|e| {
                FrameError::ArchiveInvalid {
                    reason: format!("archive validation failed: {e}"),
                }
            })?;
        rkyv::deserialize::<SemanticFrame, rkyv::rancor::Error>(archived).map_err(|e| {
            FrameError::ArchiveInvalid {
                reason: format!("deserialize failed: {e}"),
            }
        })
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

/// 语义树帧（`rkyv` 归档体）。
#[derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct SemanticFrame {
    pub schema: u64,
    pub seq: u64,
    pub body: String,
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

    fn record_failure(&mut self, slot: Slot, e: &FrameError) {
        self.consecutive_failures += 1;
        self.events.push(SecurityEvent::FrameDropped {
            slot,
            reason: format!("{e:?}"),
        });
        if self.consecutive_failures >= self.kill_threshold {
            self.events.push(SecurityEvent::WorkerKilled {
                consecutive_failures: self.consecutive_failures,
            });
            self.consecutive_failures = 0;
            self.kill_pending = true;
        }
    }

    pub fn accept(&mut self, slots: &mut SharedSlots, slot: Slot) -> Result<Vec<u8>, FrameError> {
        match slots.read_verified(slot, self.expected_schema) {
            Ok(frame) => {
                self.consecutive_failures = 0;
                slots.release(slot);
                Ok(frame)
            }
            Err(e) => {
                self.record_failure(slot, &e);
                slots.release(slot);
                Err(e)
            }
        }
    }

    /// 校验并反序列化 `rkyv` 语义树帧；失败路径与 `accept` 一致（丢帧 + 计数 + 强杀信号）。
    pub fn accept_frame(
        &mut self,
        slots: &mut SharedSlots,
        slot: Slot,
    ) -> Result<SemanticFrame, FrameError> {
        match slots.read_frame_verified(slot, self.expected_schema) {
            Ok(frame) => {
                self.consecutive_failures = 0;
                slots.release(slot);
                Ok(frame)
            }
            Err(e) => {
                self.record_failure(slot, &e);
                slots.release(slot);
                Err(e)
            }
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
        assert_eq!(
            v.accept(&mut slots, Slot::B),
            Err(FrameError::SlotNotReady(Slot::B))
        );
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
        assert!(matches!(
            v.events()[0],
            SecurityEvent::FrameDropped { slot: Slot::A, .. }
        ));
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
        assert!(v.events().iter().any(|e| matches!(
            e,
            SecurityEvent::WorkerKilled {
                consecutive_failures: 3
            }
        )));
    }

    #[test]
    fn double_buffer_slot_busy_until_release() {
        let mut slots = SharedSlots::new();
        slots.write_slot(Slot::A, b"a", SCHEMA).unwrap();
        assert_eq!(
            slots.write_slot(Slot::A, b"a2", SCHEMA),
            Err(FrameError::SlotBusy(Slot::A))
        );
        // 另一个 slot 仍可写（双缓冲）
        slots.write_slot(Slot::B, b"b", SCHEMA).unwrap();
        slots.release(Slot::A);
        assert!(slots.can_write(Slot::A));
        assert!(slots.write_slot(Slot::A, b"a3", SCHEMA).is_ok());
    }

    #[test]
    fn rkyv_frame_roundtrip_and_archive_validation() {
        let mut slots = SharedSlots::new();
        let mut v = FrameValidator::new(SCHEMA, 3);
        let frame = SemanticFrame {
            schema: SCHEMA,
            seq: 7,
            body: "语义树 body：Servo 渲染管线".to_string(),
        };
        slots.write_frame(Slot::A, &frame).unwrap();
        let got = v.accept_frame(&mut slots, Slot::A).unwrap();
        assert_eq!(got, frame);
        assert_eq!(v.consecutive_failures(), 0);

        // CRC 通过但归档结构损坏 → ArchiveInvalid，不 panic
        slots
            .write_slot(Slot::B, b"not-an-rkyv-archive", SCHEMA)
            .unwrap();
        let err = v.accept_frame(&mut slots, Slot::B).unwrap_err();
        assert!(matches!(err, FrameError::ArchiveInvalid { .. }), "{err:?}");
        assert_eq!(v.consecutive_failures(), 1);
        assert!(slots.can_write(Slot::B));

        // 连续 3 次归档损坏 → 强杀信号
        for _ in 0..2 {
            slots.write_slot(Slot::B, b"garbage", SCHEMA).unwrap();
            assert!(matches!(
                v.accept_frame(&mut slots, Slot::B),
                Err(FrameError::ArchiveInvalid { .. })
            ));
        }
        assert!(v.take_kill_signal());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn memfd_backing_uses_real_double_mapping() {
        let mut slots = SharedSlots::new();
        assert!(
            slots.is_memfd_backed(),
            "Linux must use real memfd double mapping"
        );
        // 子进程映射写入 → 主进程映射直接可见（同一物理页）
        match &mut slots.data[0] {
            SlotBacking::Memfd(region) => {
                assert!(region.fd() >= 0);
                assert_eq!(region.len(), MAX_FRAME_LEN);
                assert!(region.child_write(0, b"shared-page"));
                assert_eq!(&region.parent_read(11), b"shared-page");
                // 违约改写同一物理页 → 主进程映射读到被篡改内容
                assert!(region.child_tamper(0, b'X'));
                assert_eq!(&region.parent_read(11), b"Xhared-page");
            }
            _ => panic!("expected memfd backing on Linux"),
        }
        // 协议层：篡改后 CRC 失败并丢帧
        let mut v = FrameValidator::new(SCHEMA, 3);
        slots.write_slot(Slot::A, b"trusted frame", SCHEMA).unwrap();
        slots.tamper_slot(Slot::A, 0, b'X');
        let err = v.accept(&mut slots, Slot::A).unwrap_err();
        assert!(matches!(err, FrameError::CrcMismatch { .. }), "{err:?}");
        assert!(slots.can_write(Slot::A));
        // 释放后可重新写入并正常校验
        slots.write_slot(Slot::A, b"fresh frame", SCHEMA).unwrap();
        assert_eq!(v.accept(&mut slots, Slot::A).unwrap(), b"fresh frame");
    }
}
