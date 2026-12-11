//! **展示策略表**（2026-12-10 · 参照 DSH `presentation-policy.ts` 的结构，不照搬其样式）。
//!
//! 为什么是表而不是散落的 if：四档视图（紧凑/标准/详细/冗长）改变的是**四条能力**，
//! 而那四条能力将来会被渲染器、消息行、过程组分别读到。散落判断 ⇒ 档位一变要改 N 处；
//! 一张表 ⇒ 只改一行。
//!
//! **纪律**：渲染器只读字段，**不比较档位**（`ViewMode` 只在 `policy_for` 里出现）。
//! 判据在文件末尾：`no_renderer_compares_the_mode`。

/// 四档视图（DSH 同名的四档）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Compact,
    Standard,
    Detailed,
    Verbose,
}

/// 一条策略 = 四条能力的取值。**渲染器只读这四个字段。**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresentationPolicy {
    /// 一轮结束后把过程折起（否则常驻）。
    pub fold_completed_turns: bool,
    /// 过程组头：全部折叠 / 只有历史轮折叠 / 不折叠。
    pub step_grouping: StepGrouping,
    /// 组标题里显示"正在跑的"细节（命令、路径、思考片段）。
    pub live_process_detail: bool,
    /// 思考结束后，折叠行给**首行预览**（DSH `settledReasoningPreview`）。
    pub settled_reasoning_preview: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepGrouping {
    Collapsed,
    History,
    None,
}

impl Default for PresentationPolicy {
    fn default() -> Self {
        policy_for(ViewMode::Standard)
    }
}

/// **唯一的档位→能力映射**（加一档只改这里）。
pub const fn policy_for(mode: ViewMode) -> PresentationPolicy {
    match mode {
        ViewMode::Compact => PresentationPolicy {
            fold_completed_turns: true,
            step_grouping: StepGrouping::Collapsed,
            live_process_detail: false,
            settled_reasoning_preview: false,
        },
        ViewMode::Standard => PresentationPolicy {
            fold_completed_turns: true,
            step_grouping: StepGrouping::Collapsed,
            live_process_detail: true,
            settled_reasoning_preview: true,
        },
        ViewMode::Detailed => PresentationPolicy {
            fold_completed_turns: true,
            step_grouping: StepGrouping::History,
            live_process_detail: true,
            settled_reasoning_preview: true,
        },
        ViewMode::Verbose => PresentationPolicy {
            fold_completed_turns: false,
            step_grouping: StepGrouping::None,
            live_process_detail: false,
            settled_reasoning_preview: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 判据一：四档都在，且**每档取值与 DSH 对齐**（改表即改这里，但不能"改了没生效"）。
    #[test]
    fn the_table_matches_the_reference_semantics() {
        assert!(!policy_for(ViewMode::Compact).live_process_detail);
        assert!(policy_for(ViewMode::Standard).live_process_detail);
        assert!(policy_for(ViewMode::Standard).settled_reasoning_preview);
        assert_eq!(policy_for(ViewMode::Detailed).step_grouping, StepGrouping::History);
        assert!(!policy_for(ViewMode::Verbose).fold_completed_turns);
    }

    /// 判据二：**渲染器不比较档位**——除本文件外，`ViewMode::` 不得出现在 `ui/src` 里。
    /// 反样本：在别处写 `if mode == ViewMode::Compact` ⇒ 红。
    #[test]
    fn no_renderer_compares_the_mode() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = Vec::new();
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).expect("read src") {
                let p = e.expect("entry").path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().and_then(|x| x.to_str()) == Some("rs") {
                    if p.file_name().and_then(|x| x.to_str()) == Some("presentation.rs") {
                        continue;
                    }
                    let text = std::fs::read_to_string(&p).unwrap_or_default();
                    if text.contains("ViewMode::") {
                        offenders.push(p.display().to_string());
                    }
                }
            }
        }
        assert!(offenders.is_empty(), "渲染器比较了档位（应改读策略字段）：{offenders:?}");
    }
}
