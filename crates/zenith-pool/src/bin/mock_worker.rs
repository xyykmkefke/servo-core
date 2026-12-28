//! mock-worker — 测试用内容子进程：阻塞等待被强杀。

fn main() {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}
