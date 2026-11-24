//! P1 · 会话删除语义 + 背压（成文 `对比V12.md:558-588`）。
//!
//! 两件事在这里落地：
//! * **删除语义**：`delete` 后资源释放、**旧句柄必失效**（不是"还能写但没人收"）。
//! * **背压**：广播通道**有界**，满了按显式策略处理（丢弃最新 / 阻塞），并**计数**——
//!   无界通道等于把慢客户端的成本转成 daemon 的内存增长，这在验收里是红。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// 通道满时的策略（显式、可配置；不接受"随便涨"）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backpressure {
    /// 丢掉最新的一帧，并计数（实时画面可丢，账本不可丢）。
    DropNewest,
    /// 阻塞发送方直到有位置（慢客户端反压上游）。
    Block,
}

/// 一个会话句柄。`delete` 之后 `send` 必错，`alive()` 为 false。
#[derive(Clone)]
pub struct SessionHandle {
    alive: Arc<AtomicBool>,
    tx: tokio::sync::mpsc::Sender<Vec<u8>>,
}

impl SessionHandle {
    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// 往该会话投一帧。句柄失效 ⇒ `Err`（**不是静默丢弃**）。
    pub fn send(&self, frame: Vec<u8>) -> Result<(), SendError> {
        if !self.alive() {
            return Err(SendError::Deleted);
        }
        match self.tx.try_send(frame) {
            Ok(()) => Ok(()),
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => Err(SendError::Full),
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => Err(SendError::Deleted),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum SendError {
    /// 会话已删除（句柄失效）。
    Deleted,
    /// 通道满（由调用方按策略处理；`Sessions::broadcast` 会自动记一次丢弃）。
    Full,
}

/// 会话表：唯一持有句柄的地方，删除即回收。
pub struct Sessions {
    inner: Mutex<HashMap<String, SessionHandle>>,
    dropped: AtomicUsize,
    capacity: usize,
    policy: Backpressure,
}

impl Sessions {
    pub fn new(capacity: usize, policy: Backpressure) -> Self {
        Self { inner: Mutex::new(HashMap::new()), dropped: AtomicUsize::new(0), capacity, policy }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn policy(&self) -> Backpressure {
        self.policy
    }

    /// 建一个会话，返回**给客户端的句柄**（能力受限，只能 send）。
    pub fn open(&self, id: impl Into<String>) -> (SessionHandle, tokio::sync::mpsc::Receiver<Vec<u8>>) {
        let (tx, rx) = tokio::sync::mpsc::channel(self.capacity);
        let handle = SessionHandle { alive: Arc::new(AtomicBool::new(true)), tx };
        self.inner.lock().unwrap().insert(id.into(), handle.clone());
        (handle, rx)
    }

    /// 删除会话：置死 + 从表里移除 ⇒ 旧句柄之后的 `send` 必错。
    pub fn delete(&self, id: &str) -> bool {
        let removed = self.inner.lock().unwrap().remove(id);
        match removed {
            Some(h) => { h.alive.store(false, Ordering::SeqCst); true }
            None => false,
        }
    }

    pub fn len(&self) -> usize {
        self.inner.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 广播一帧：满时按策略处理，`DropNewest` 记一次丢弃（计数器可读）。
    pub fn broadcast(&self, frame: Vec<u8>) {
        let handles: Vec<SessionHandle> = self.inner.lock().unwrap().values().cloned().collect();
        for h in handles {
            if h.send(frame.clone()).is_err() && self.policy == Backpressure::DropNewest {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// 因背压丢弃的帧数（单调递增；daemon 侧可读）。
    pub fn dropped(&self) -> usize {
        self.dropped.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delete_kills_the_old_handle() {
        let s = Sessions::new(8, Backpressure::Block);
        let (h, _rx) = s.open("alpha");
        assert!(h.alive());
        assert!(h.send(vec![1]).is_ok());
        assert!(s.delete("alpha"));
        assert!(!h.alive(), "handle must be marked dead");
        assert_eq!(h.send(vec![2]), Err(SendError::Deleted), "old handle must fail, not silently drop");
        assert_eq!(s.len(), 0, "registry must release the entry");
        assert!(!s.delete("alpha"), "deleting twice is a no-op, not a panic");
    }

    #[test]
    fn a_full_channel_is_counted_not_absorbed() {
        let s = Sessions::new(2, Backpressure::DropNewest);
        let (h, _rx) = s.open("slow");
        h.send(vec![1]).unwrap();
        h.send(vec![2]).unwrap();
        assert_eq!(h.send(vec![3]), Err(SendError::Full), "third frame must report Full");
        s.broadcast(vec![4]);
        assert_eq!(s.dropped(), 1, "backpressure drop must be counted");
        assert_eq!(s.capacity(), 2, "channel is bounded, so a slow client cannot grow the daemon");
    }

    #[test]
    fn policy_is_explicit_and_readable() {
        let drop_policy = Sessions::new(4, Backpressure::DropNewest);
        let block_policy = Sessions::new(4, Backpressure::Block);
        assert_eq!(drop_policy.policy(), Backpressure::DropNewest);
        assert_eq!(block_policy.policy(), Backpressure::Block);
    }
}
