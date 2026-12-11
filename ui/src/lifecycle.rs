//! **每条流的生命周期**（2026-12-11 · DS 提的根治方向）。
//!
//! 为什么不是"每处一个 bool"：正文、思考、工具是**三条流**，它们各自有"开/关"，
//! 而又共享"本轮是否已定稿"这个事实。散落的 bool 会让修法**不通用**
//! （正文守卫修好了，工具通道照样会重复）。
//!
//! 形态（可判）：
//! ```text
//! Idle ──open──▶ Open ──close──▶ Closed
//!   ▲                                │
//!   └────────── begin_turn ──────────┘
//! ```
//! 判据：流一旦 `Closed`，**该流的后续块一律丢弃**；**其他流不受影响**。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind { Thinking, Answer, Tool }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase { Idle, Open, Closed }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lifecycles { thinking: Phase, answer: Phase, tool: Phase }

impl Default for Lifecycles {
    fn default() -> Self {
        Self { thinking: Phase::Idle, answer: Phase::Idle, tool: Phase::Idle }
    }
}

impl Lifecycles {
    fn slot(&mut self, k: StreamKind) -> &mut Phase {
        match k {
            StreamKind::Thinking => &mut self.thinking,
            StreamKind::Answer => &mut self.answer,
            StreamKind::Tool => &mut self.tool,
        }
    }

    pub fn phase(&self, k: StreamKind) -> Phase {
        match k {
            StreamKind::Thinking => self.thinking,
            StreamKind::Answer => self.answer,
            StreamKind::Tool => self.tool,
        }
    }

    /// 该流**是否可以再收块**：`Closed` ⇒ 否。
    pub fn accepts(&self, k: StreamKind) -> bool { self.phase(k) != Phase::Closed }

    /// 收到该流的块 ⇒ 从 Idle 转 Open。
    pub fn open(&mut self, k: StreamKind) {
        if self.phase(k) == Phase::Idle { *self.slot(k) = Phase::Open; }
    }

    pub fn close(&mut self, k: StreamKind) { *self.slot(k) = Phase::Closed; }

    /// 本轮结束：**三流同时关闭**（共享"定稿"事实）。
    pub fn close_all(&mut self) {
        *self.slot(StreamKind::Thinking) = Phase::Closed;
        *self.slot(StreamKind::Answer) = Phase::Closed;
        *self.slot(StreamKind::Tool) = Phase::Closed;
    }

    /// **仍然开着的流**（DS 的"半开流"判据）：本轮结束后必须为空。
    /// 半开 = 用户以为还在进行，而实际已经结束（或反之）。
    pub fn open_streams(&self) -> Vec<StreamKind> {
        [StreamKind::Thinking, StreamKind::Answer, StreamKind::Tool]
            .into_iter()
            .filter(|k| self.phase(*k) == Phase::Open)
            .collect()
    }

    /// 新一轮：全部回到 Idle。
    pub fn begin_turn(&mut self) { *self = Self::default(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 判据（两向）：关闭某流后**该流**拒收；**其他流**照收。
    #[test]
    fn closing_one_stream_does_not_close_the_others() {
        let mut l = Lifecycles::default();
        assert!(l.accepts(StreamKind::Answer), "起始可收");
        l.close(StreamKind::Answer);
        assert!(!l.accepts(StreamKind::Answer), "关闭后必须拒收");
        assert!(l.accepts(StreamKind::Thinking), "其他流不受影响（否则修法不通用）");
        assert!(l.accepts(StreamKind::Tool));

        l.close_all();
        assert!(!l.accepts(StreamKind::Thinking) && !l.accepts(StreamKind::Tool));

        l.begin_turn();
        assert!(l.accepts(StreamKind::Answer) && l.phase(StreamKind::Answer) == Phase::Idle);
    }

    /// 判据：**本轮结束不得留下半开流**（`close_all` 之后必须为空）。
    #[test]
    fn a_finished_turn_leaves_no_stream_half_open() {
        let mut l = Lifecycles::default();
        l.open(StreamKind::Thinking);
        l.open(StreamKind::Tool);
        assert_eq!(l.open_streams().len(), 2, "开着的流必须被计到");
        l.close_all();
        assert!(l.open_streams().is_empty(), "定稿后不得有半开流");
    }
}
