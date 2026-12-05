//! Energy modes: discrete (lowest), reactive, continuous.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnergyMode {
    /// Zero heartbeat, only redraw on events. For remote sessions or low-power.
    Discrete,
    /// 150ms fade transitions on focus changes.
    Reactive,
    /// 60fps animations (GPU-accelerated terminal).
    Continuous,
}

impl EnergyMode {
    /// Auto-detect based on environment (simplified heuristic).
    pub fn detect() -> Self {
        if std::env::var("CELLRIX_AESTHETIC").ok().as_deref() == Some("discrete") {
            return EnergyMode::Discrete;
        }
        // Check for SSH or low-color term.
        if std::env::var("TERM").unwrap_or_default().contains("256") {
            EnergyMode::Reactive
        } else {
            EnergyMode::Discrete
        }
    }

    /// 帧间隔（**命名 + 理由**）：`16ms` ≈ 60fps（连续档）；`150ms` = 反应档（有变化才动）。
    /// 两者都是"体验档位"的一部分，改这里等价于改手感 ⇒ 必须有名字，不许散落成字面量。
    pub const FRAME_MS_CONTINUOUS: u64 = 16;
    pub const FRAME_MS_REACTIVE: u64 = 150;

    pub fn frame_interval(&self) -> Option<Duration> {
        match self {
            EnergyMode::Discrete => None,
            EnergyMode::Reactive => Some(Duration::from_millis(Self::FRAME_MS_REACTIVE)),
            EnergyMode::Continuous => Some(Duration::from_millis(Self::FRAME_MS_CONTINUOUS)),
        }
    }

    pub fn should_animate_transitions(&self) -> bool {
        matches!(self, EnergyMode::Reactive | EnergyMode::Continuous)
    }
}
