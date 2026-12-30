//! zenith-pool — Gate 3：可轮换内容子进程池（预热备用池 + 强杀轮换 + `producer_epoch`/`GAP_MARKER`）。
//!
//! 契约四：主进程每次启动/轮换单调递增 `producer_epoch`；切换 epoch 前，为旧 epoch 的
//! 未消费区间补写 `GAP_MARKER`（`from_seq = last_seq + 1, to_seq = last_seq + 1`，保守标记
//! 至少丢失的下一条事件），再切换到新 epoch 的干净子进程。

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::{Map, Value};
use zenith_ipc::SpoolWriter;

#[derive(Clone, Debug)]
pub struct WorkerSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl WorkerSpec {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
        }
    }

    pub fn arg(mut self, a: impl Into<String>) -> Self {
        self.args.push(a.into());
        self
    }
}

pub struct Worker {
    pub id: u64,
    pub epoch: u64,
    pub last_seq: u64,
    child: Child,
    writer: SpoolWriter,
}

impl Worker {
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn try_wait(&mut self) -> io::Result<Option<std::process::ExitStatus>> {
        self.child.try_wait()
    }
}

pub struct WorkerPool {
    spec: WorkerSpec,
    spool_root: PathBuf,
    stream_id: String,
    spares: Vec<Worker>,
    active: Vec<Worker>,
    next_id: u64,
    epoch: u64,
    gaps: Vec<(u64, u64, u64)>,
    rotations: u32,
}

impl WorkerPool {
    pub fn new(
        spec: WorkerSpec,
        spares: usize,
        spool_root: &Path,
        stream_id: &str,
        initial_epoch: u64,
    ) -> io::Result<Self> {
        let mut pool = Self {
            spec,
            spool_root: spool_root.to_path_buf(),
            stream_id: stream_id.to_string(),
            spares: Vec::new(),
            active: Vec::new(),
            next_id: 1,
            epoch: initial_epoch,
            gaps: Vec::new(),
            rotations: 0,
        };
        for _ in 0..spares {
            let w = pool.spawn_worker(initial_epoch)?;
            pool.spares.push(w);
        }
        Ok(pool)
    }

    fn spawn_worker(&mut self, epoch: u64) -> io::Result<Worker> {
        let child = Command::new(&self.spec.program)
            .args(&self.spec.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let writer = SpoolWriter::new(&self.spool_root, &self.stream_id, epoch)?;
        let id = self.next_id;
        self.next_id += 1;
        Ok(Worker {
            id,
            epoch,
            last_seq: 0,
            child,
            writer,
        })
    }

    /// 从预热备用池取一个 Worker；备用池为空则现 spawn。返回 `(worker_id, epoch)`。
    pub fn acquire(&mut self) -> io::Result<(u64, u64)> {
        let worker = match self.spares.pop() {
            Some(w) => w,
            None => {
                let epoch = self.epoch;
                self.spawn_worker(epoch)?
            }
        };
        let out = (worker.id, worker.epoch);
        self.active.push(worker);
        Ok(out)
    }

    /// 通过指定 Worker 的 epoch 写入一条 Spool 事件，返回 `event_seq`。
    pub fn emit(
        &mut self,
        worker_id: u64,
        kind: &str,
        body: Map<String, Value>,
    ) -> io::Result<u64> {
        let w = self
            .active
            .iter_mut()
            .find(|w| w.id == worker_id)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("worker {worker_id} not active"),
                )
            })?;
        w.writer.append(kind, body)?;
        w.last_seq = w.writer.next_seq() - 1;
        Ok(w.last_seq)
    }

    /// 强杀指定 Worker 并轮换：为旧 epoch 未消费区间写 `GAP_MARKER`，递增 `producer_epoch`，
    /// 从备用池取干净子进程（或现 spawn）。返回 `(new_worker_id, new_epoch)`。
    pub fn kill_and_rotate(&mut self, worker_id: u64) -> io::Result<(u64, u64)> {
        let idx = self
            .active
            .iter()
            .position(|w| w.id == worker_id)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("worker {worker_id} not active"),
                )
            })?;
        let mut old = self.active.remove(idx);
        let _ = old.child.kill();
        let _ = old.child.wait();
        let lost_from = old.last_seq + 1;
        let lost_to = old.last_seq + 1;
        old.writer.append_gap(lost_from, lost_to)?;
        self.gaps.push((old.epoch, lost_from, lost_to));
        self.epoch += 1;
        let new_epoch = self.epoch;
        let worker = match self.spares.pop() {
            Some(mut w) => {
                // 备用 Worker 以新 epoch 重新打开 Spool 写入器
                w.epoch = new_epoch;
                w.last_seq = 0;
                w.writer = SpoolWriter::new(&self.spool_root, &self.stream_id, new_epoch)?;
                w
            }
            None => self.spawn_worker(new_epoch)?,
        };
        let out = (worker.id, worker.epoch);
        self.active.push(worker);
        self.rotations += 1;
        Ok(out)
    }

    /// 关闭指定 Worker（不写 GAP_MARKER，用于正常收尾）。
    pub fn close(&mut self, worker_id: u64) -> io::Result<()> {
        if let Some(idx) = self.active.iter().position(|w| w.id == worker_id) {
            let mut w = self.active.remove(idx);
            let _ = w.child.kill();
            let _ = w.child.wait();
        }
        Ok(())
    }

    /// 关闭所有子进程（含备用池）。
    pub fn shutdown(&mut self) {
        for mut w in self.active.drain(..).chain(self.spares.drain(..)) {
            let _ = w.child.kill();
            let _ = w.child.wait();
        }
    }

    pub fn active(&self) -> &[Worker] {
        &self.active
    }

    pub fn spare_count(&self) -> usize {
        self.spares.len()
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn gaps(&self) -> &[(u64, u64, u64)] {
        &self.gaps
    }

    pub fn rotations(&self) -> u32 {
        self.rotations
    }
}

impl Drop for WorkerPool {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 真实 Servo 内容子进程池：由 `ZENITH_POOL_REGISTRY` 注册表（每行 `<pid> <token>`）驱动。
///
/// 内容子进程启动时把自身 PID 追加到注册表；`kill_and_rotate` 强杀真实内容进程，
/// 为旧 epoch 写 `GAP_MARKER` 并递增 `producer_epoch`（servo constellation 在下次导航时
/// 重新拉起内容进程）。该池使用独立 Spool stream，不与 `WorkerPool` 的 mock-worker 混用。
pub struct RealContentPool {
    registry_path: PathBuf,
    spool_root: PathBuf,
    stream_id: String,
    epoch: u64,
    last_seq: u64,
    gaps: Vec<(u64, u64, u64)>,
    rotations: u32,
}

impl RealContentPool {
    pub fn new(
        registry_path: impl Into<PathBuf>,
        spool_root: &Path,
        stream_id: &str,
        initial_epoch: u64,
    ) -> Self {
        Self {
            registry_path: registry_path.into(),
            spool_root: spool_root.to_path_buf(),
            stream_id: stream_id.to_string(),
            epoch: initial_epoch,
            last_seq: 0,
            gaps: Vec::new(),
            rotations: 0,
        }
    }

    /// 读取注册表中的内容子进程 PID（去重、保持出现顺序）。
    pub fn discover(&self) -> io::Result<Vec<u32>> {
        let text = match std::fs::read_to_string(&self.registry_path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut pids = Vec::new();
        for line in text.lines() {
            if let Some(pid) = line
                .split_whitespace()
                .next()
                .and_then(|p| p.parse::<u32>().ok())
            {
                if !pids.contains(&pid) {
                    pids.push(pid);
                }
            }
        }
        Ok(pids)
    }

    /// 强杀指定真实内容进程并轮换：写 `GAP_MARKER`、递增 `producer_epoch`。
    /// 返回 `(old_epoch, new_epoch)`。
    pub fn kill_and_rotate(&mut self, pid: u32) -> io::Result<(u64, u64)> {
        #[cfg(windows)]
        let _ = Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        #[cfg(not(windows))]
        let _ = Command::new("kill")
            .args(["-9", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let old_epoch = self.epoch;
        let lost_from = self.last_seq + 1;
        let lost_to = self.last_seq + 1;
        let mut writer = SpoolWriter::new(&self.spool_root, &self.stream_id, old_epoch)?;
        writer.append_gap(lost_from, lost_to)?;
        self.gaps.push((old_epoch, lost_from, lost_to));
        self.epoch += 1;
        self.rotations += 1;
        Ok((old_epoch, self.epoch))
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn gaps(&self) -> &[(u64, u64, u64)] {
        &self.gaps
    }

    pub fn rotations(&self) -> u32 {
        self.rotations
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_dedupes_and_ignores_bad_lines() {
        let dir = std::env::temp_dir().join(format!("zenith_pool_reg_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let reg = dir.join("registry.txt");
        let pool = RealContentPool::new(&reg, &dir.join("spool"), "s", 7);
        assert!(pool.discover().unwrap().is_empty());
        std::fs::write(
            &reg,
            "123 tok
456 tok
123 tok
bad line

789
",
        )
        .unwrap();
        assert_eq!(pool.discover().unwrap(), vec![123, 456, 789]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kill_and_rotate_advances_epoch_and_records_gap() {
        let dir = std::env::temp_dir().join(format!("zenith_pool_gap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut pool = RealContentPool::new(dir.join("registry.txt"), &dir.join("spool"), "s", 3);
        assert_eq!(pool.kill_and_rotate(999_999).unwrap(), (3, 4));
        assert_eq!(pool.epoch(), 4);
        assert_eq!(pool.rotations(), 1);
        assert_eq!(pool.gaps(), &[(3, 1, 1)]);
        assert_eq!(pool.kill_and_rotate(999_999).unwrap(), (4, 5));
        assert_eq!(pool.gaps(), &[(3, 1, 1), (4, 1, 1)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn worker_pool_spawn_failure_and_empty_pool() {
        let dir = std::env::temp_dir().join(format!("zenith_pool_fail_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let spec = WorkerSpec::new("zenith-no-such-program-xyz");
        assert!(WorkerPool::new(spec, 1, &dir, "s", 1).is_err());
        let spec = WorkerSpec::new("zenith-no-such-program-xyz");
        let mut pool = WorkerPool::new(spec, 0, &dir, "s", 1).unwrap();
        assert_eq!(pool.spare_count(), 0);
        assert_eq!(pool.epoch(), 1);
        assert!(pool.active().is_empty());
        assert!(pool.acquire().is_err());
        assert!(pool.close(1).is_ok());
        assert!(pool.kill_and_rotate(1).is_err());
        pool.shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
