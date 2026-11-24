//! P1-D · 跨进程写序列化（成文 `对比V12.md:558-588`：多写入者串行化，`max+1` 竞态）。
//!
//! 判据：两进程/两客户端并发写同一条流 ⇒ 编号 **无重复、无跳号**。
//! 做法只有一种能成立：**取号与写入必须在同一个排他区间内**（这里用 `flock(LOCK_EX)`），
//! 否则"先读 max 再写"中间会被另一个写者插队——那不是理论风险，`naive_append` 就是它的复现件。

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// 一条 append-only 的编号流。
#[derive(Debug, Clone)]
pub struct SeqStream {
    path: PathBuf,
}

impl SeqStream {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 正确写法：排他锁内「读 max → 写 max+1 → 释放」。
    pub fn append(&self, kind: &str, data: serde_json::Value) -> std::io::Result<u64> {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(&self.path)?;
        let fd = std::os::unix::io::AsRawFd::as_raw_fd(&f);
        // 整个临界区都在锁里：这正是"跨进程"的保证点。
        if unsafe { libc::flock(fd, libc::LOCK_EX) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut text = String::new();
        f.seek(SeekFrom::Start(0))?;
        f.read_to_string(&mut text)?;
        let next = text
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .filter_map(|v| v.get("seq").and_then(|s| s.as_u64()))
            .max()
            .map(|m| m + 1)
            .unwrap_or(0);
        let line = serde_json::json!({"seq": next, "type": kind, "data": data});
        writeln!(f, "{line}")?;
        f.flush()?;
        unsafe { libc::flock(fd, libc::LOCK_UN) };
        Ok(next)
    }

    /// 反样本专用：**不加锁**的"先读 max 再写"——多写者下必然产生重复编号。
    /// 它不进生产路径，只用来证明判据能把这种实现抓红。
    pub fn naive_append(&self, kind: &str, data: serde_json::Value) -> std::io::Result<u64> {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(&self.path)?;
        let mut text = String::new();
        f.seek(SeekFrom::Start(0))?;
        f.read_to_string(&mut text)?;
        let next = text
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .filter_map(|v| v.get("seq").and_then(|s| s.as_u64()))
            .max()
            .map(|m| m + 1)
            .unwrap_or(0);
        // 竞态窗口：这里睡一下，模拟"另一个写者插队"的现实时序
        std::thread::sleep(std::time::Duration::from_millis(1));
        let line = serde_json::json!({"seq": next, "type": kind, "data": data});
        writeln!(f, "{line}")?;
        f.flush()?;
        Ok(next)
    }

    /// 反样本专用（第二件）：按**调用方给的编号**追加，不加锁。
    /// 用来把竞态做成确定性证据——两个写者都先读到同一个 max，再各自写 max+1。
    pub fn append_with_seq(&self, seq: u64, kind: &str, data: serde_json::Value) -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path)?;
        let line = serde_json::json!({"seq": seq, "type": kind, "data": data});
        writeln!(f, "{line}")?;
        f.flush()?;
        Ok(())
    }

    /// 读出全部编号（判据用：唯一 + 连续）。
    pub fn seqs(&self) -> std::io::Result<Vec<u64>> {
        let text = std::fs::read_to_string(&self.path)?;
        Ok(text
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .filter_map(|v| v.get("seq").and_then(|s| s.as_u64()))
            .collect())
    }
}

/// 判据本体：编号必须**唯一且从 0 连续到 n-1**（无重复、无跳号）。
pub fn numbering_is_sound(seqs: &[u64]) -> bool {
    let mut sorted = seqs.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted.len() == seqs.len() && sorted.iter().enumerate().all(|(i, s)| *s == i as u64)
}
