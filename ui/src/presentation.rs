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

/// 一条策略 = 一条能力的取值。**渲染器只读这个字段。**
///
/// **2026-12-13 删掉三条没有消费者的字段**（`step_grouping` / `live_process_detail` /
/// `settled_reasoning_preview`，连 `StepGrouping` 枚举一起）：它们在 `policy_for` 里被赋值，
/// 但**工作区里没有任何读点**（`grep` 除本文件外 0 处），文档与 ADR 也都没引用。
/// 本卷口径：**"配置在、解析在，就是没接"** 与空转同族；三问答（不改行为面 / 可逆 / 有能红判据）成立 ⇒ 删。
///
/// 规矩（写在这里，防复发）：**加一条档位能力，必须同时给出消费者**；
/// 只加字段不加读点，屏上不会变，只会让"档位"看起来比实际更能干。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresentationPolicy {
    /// 一轮结束后把过程折起（否则常驻）。**本字段有两向判据**
    /// （`ui/tests/verbose_mode_keeps_completed_turns_open.rs`）：折叠态下无可观测差别，
    /// 展开态下决定已完成轮折不折。
    pub fold_completed_turns: bool,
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
        },
        ViewMode::Standard => PresentationPolicy {
            fold_completed_turns: true,
        },
        ViewMode::Detailed => PresentationPolicy {
            fold_completed_turns: true,
        },
        ViewMode::Verbose => PresentationPolicy {
            fold_completed_turns: false,
        },
    }
}

/// 从环境读视图档位（缺省 `standard`；非法值 ⇒ 默认，并记 note）。
/// **档位是策略输入**，不是魔法值；调用方拿到 mode 后只经 `policy_for` 读能力。
pub fn view_mode_from_env() -> (ViewMode, Option<String>) {
    match std::env::var("CELLRIX_VIEW_MODE").ok().as_deref() {
        None => (ViewMode::Standard, None),
        Some("compact") => (ViewMode::Compact, None),
        Some("standard") => (ViewMode::Standard, None),
        Some("detailed") => (ViewMode::Detailed, None),
        Some("verbose") => (ViewMode::Verbose, None),
        Some(other) => (ViewMode::Standard, Some(format!("CELLRIX_VIEW_MODE={other} 非法 ⇒ standard"))),
    }
}

/// **布局量**（2026-12-10 · 禁魔法值）：全部有默认值，且**可外部覆盖**。
///
/// 为什么外置：`70%`、`12 行`、`1 行` 这些数不是"真理"，是**当下取舍**；
/// 写死在渲染代码里，调档就没有单一入口，也无法在配置层被审计。
/// **正文最小可读宽度**（列）。低于它的可用宽**不再继续缩小**，而是按它折行。
///
/// 为什么要有名字（2026-12-11）：这个 `8` 过去在四处各写一遍
/// （记录区正文、错误行、思考块、几何参照物）——四处必须**一起**改，而"一起改"只能靠人记住。
/// 现在它是唯一字面量；参照物与装配侧都读它，于是"两侧夹紧值相同"不再靠巧合。
/// 取 8 的理由：比任何 `TestBackend` 常用窄宽更小，且窄于此再缩只会把一行切成碎块。
pub const MIN_TEXT_WIDTH: u16 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutLimits {
    /// 对话主体最小宽度占比（百分比）。
    pub conversation_min_pct: u16,
    /// 过程展开时的最大行数（超出内部滚动）。
    pub process_max_rows: u16,
    /// 状态栏行数（读数区）。
    pub status_rows: u16,
    /// 折叠思考行摘要的最大字符数。
    pub think_summary_chars: u16,
    /// **展开时保留的思考全量上限**（字符）。默认 4000，给足冗余；
    /// 超过才截断，且截断**必须可察觉**（末尾加省略号）。"隐性化 ≠ 删除"：删的是更早的，
    /// 而完整轨迹仍在上游事件流里（可按 period 取回）。
    pub think_keep_chars: u16,
}

impl Default for LayoutLimits {
    fn default() -> Self {
        Self {
            conversation_min_pct: 70,
            process_max_rows: 12,
            status_rows: 2,
            think_summary_chars: 96,
            think_keep_chars: 4000,
        }
    }
}

impl LayoutLimits {
    /// **不可妥协的下限/上限**（2026-12-10）：这些不是"默认值"，是**硬约束**。
    ///
    /// 分辨标准（用户裁定）：
    /// - **可调**（按需）：具体数值（比例、行数、字数）——不同屏幕/习惯可以不同；
    /// - **不可妥协**（硬）：**读数不能消失、输入不能跑到上面、内容不能丢**——
    ///   这些一旦可变就会"牵一发动全身"（比如 `status_rows=0` 让读数消失，等于删功能）。
    ///
    /// 这里把可调值**夹进合法区间**，越界说明原因；**不是静默接受**。
    pub fn clamp(&self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        let mut l = *self;
        if l.status_rows < 1 {
            notes.push(format!("status_rows={} 低于硬下限 1（读数不可消失）⇒ 取 1", l.status_rows));
            l.status_rows = 1;
        }
        if l.conversation_min_pct < 10 {
            notes.push(format!("conversation_min_pct={} 低于硬下限 10 ⇒ 取 10", l.conversation_min_pct));
            l.conversation_min_pct = 10;
        }
        if l.conversation_min_pct > 90 {
            notes.push(format!("conversation_min_pct={} 高于硬上限 90 ⇒ 取 90", l.conversation_min_pct));
            l.conversation_min_pct = 90;
        }
        if l.process_max_rows < 1 {
            notes.push("process_max_rows < 1 ⇒ 取 1".to_string());
            l.process_max_rows = 1;
        }
        if l.think_summary_chars < 8 {
            notes.push("think_summary_chars < 8 ⇒ 取 8".to_string());
            l.think_summary_chars = 8;
        }
        (l, notes)
    }
}

/// 从环境读取覆盖（缺省/非法 ⇒ **回落默认**，并**不静默**：非法值会被调用方记录）。
/// 用环境而不是新增配置文件：**不新增面**；将来有配置文件时只需改这一处读取点。
pub fn layout_limits_from_env() -> (LayoutLimits, Vec<String>) {
    let d = LayoutLimits::default();
    let mut notes = Vec::new();
    let mut get = |key: &str, cur: u16| -> u16 {
        match std::env::var(key) {
            Ok(v) => match v.parse::<u16>() {
                Ok(n) if n > 0 => n,
                _ => {
                    notes.push(format!("{key}={v} 非法 ⇒ 用默认 {cur}"));
                    cur
                }
            },
            Err(_) => cur,
        }
    };
    let limits = LayoutLimits {
        conversation_min_pct: get("CELLRIX_CONV_MIN_PCT", d.conversation_min_pct).min(100),
        process_max_rows: get("CELLRIX_PROCESS_MAX_ROWS", d.process_max_rows),
        status_rows: get("CELLRIX_STATUS_ROWS", d.status_rows),
        think_summary_chars: get("CELLRIX_THINK_SUMMARY_CHARS", d.think_summary_chars),
        think_keep_chars: get("CELLRIX_THINK_KEEP_CHARS", d.think_keep_chars),
    };
    let (limits, clamp_notes) = limits.clamp();
    notes.extend(clamp_notes);
    (limits, notes)
}

/// **断点**（附录 Q）：按可用宽度分档，不按设备名。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Breakpoint { Wide, Medium, Narrow, Tiny }

/// 高度不足时进一步收紧（隐藏过程带）。
pub const MIN_HEIGHT_FOR_PROCESS: u16 = 15;

pub fn breakpoint(width: u16, height: u16) -> Breakpoint {
    if height < MIN_HEIGHT_FOR_PROCESS {
        return Breakpoint::Tiny;
    }
    match width {
        w if w >= 100 => Breakpoint::Wide,
        60..=99 => Breakpoint::Medium,
        40..=59 => Breakpoint::Narrow,
        _ => Breakpoint::Tiny,
    }
}

/// 该断点下**哪些 zone 不出现**（空 = 全出现）。返回的 id 必须被**计数**，不得静默消失。
pub fn hidden_zones(bp: Breakpoint) -> &'static [&'static str] {
    match bp {
        Breakpoint::Wide => &[],
        Breakpoint::Medium => &[],
        Breakpoint::Narrow => &["sidebar"],
        Breakpoint::Tiny => &["sidebar", "trajectory"],
    }
}

/// **实际隐藏的 zone**（2026-12-10 · 附录 P 硬约束 ⑥「可取回」）：
/// `force_all` = 用户显式要求"全都要" ⇒ **不隐藏任何区**（小屏也不隐藏）。
/// 这是"隐藏必须可取回"的**可执行形态**：隐藏是默认决策，取回是显式动作。
/// **按断点裁剪 manifest 的 grid**（2026-12-13 从 `app.rs` 搬来）：只去掉"该档不出现"的行，
/// 其它原样；`columns`（如 `sidebar` 在 `middle` 里）同样处理。
///
/// 为什么搬家：这条规则过去只活在 **TUI 的绘制路径**里 ⇒ 别的消费者（例如只读面的 `meta:` 读数）
/// 要么复制一份（第二实现），要么永远看不到断点效果。搬成 `presentation` 的纯函数后，
/// **TUI 与只读面用同一份**。
pub fn adapt_manifest(
    m: &cellrix_protocol::CapabilityManifest,
    hidden: &[&str],
) -> cellrix_protocol::CapabilityManifest {
    let mut out = m.clone();
    if hidden.is_empty() {
        return out;
    }
    if let Some(h) = out.layout_hints.as_mut() {
        if let Some(g) = h.grid.as_mut() {
            g.rows.retain(|r| !hidden.contains(&r.id.as_str()));
            // 嵌套列同样处理（sidebar 在 middle 的 columns 里）
            for row in g.rows.iter_mut() {
                row.columns.retain(|c| !hidden.contains(&c.id.as_str()));
            }
        }
    }
    out
}

pub fn effective_hidden(bp: Breakpoint, force_all: bool) -> &'static [&'static str] {
    if force_all {
        &[]
    } else {
        hidden_zones(bp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **进程级 env 的锁**（2026-12-13）：本模块 22 条用例**并行**跑，其中两条会 `std::env::set_var`。
    /// 今天它们改的键不重叠，但"不重叠"是靠人记的——一处新增就会变成竞态（`uds_test.rs` 就是这么炸的）。
    /// 规矩：**凡在测试里改 env，必须持同一把锁**；由 `transport/tests/env_mutating_tests_hold_a_lock.rs` 守
    /// （该判据已从 `*/tests/*.rs` 扩到 `*/src` 的测试模块）。
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// 判据一：四档都在，且**每档取值与参考语义对齐**（改表即改这里，但不能"改了没生效"）。
    ///
    /// **2026-12-13 收窄**：原先这里还断言 `live_process_detail` / `settled_reasoning_preview` /
    /// `step_grouping` 三条——那三条**没有任何消费者**（删前 `grep` 除本文件外 0 处）。
    /// 也就是说：这条"/判据"当时在守一张没人读的表（本卷口径："绿着守非生产对象，比不加更坏"）。
    /// 现在只剩**有消费者且有判据**的那一条能力；档位差异见
    /// `ui/tests/verbose_mode_keeps_completed_turns_open.rs`（含展开态/折叠态两向）。
    #[test]
    fn the_table_matches_the_reference_semantics() {
        assert!(policy_for(ViewMode::Compact).fold_completed_turns);
        assert!(policy_for(ViewMode::Standard).fold_completed_turns);
        assert!(policy_for(ViewMode::Detailed).fold_completed_turns);
        assert!(!policy_for(ViewMode::Verbose).fold_completed_turns, "verbose ⇒ 不折叠");
    }

    /// 判据：档位非法值回落默认**并说出来**；`verbose` 档不折叠。
    #[test]
    fn the_view_mode_is_read_from_configuration_not_hardcoded() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("CELLRIX_VIEW_MODE", "verbose");
        let (m, note) = view_mode_from_env();
        assert_eq!(m, ViewMode::Verbose);
        assert!(note.is_none());
        assert!(!policy_for(m).fold_completed_turns, "verbose ⇒ 不折叠");

        std::env::set_var("CELLRIX_VIEW_MODE", "nonsense");
        let (m2, note2) = view_mode_from_env();
        assert_eq!(m2, ViewMode::Standard, "非法 ⇒ 默认");
        assert!(note2.is_some(), "非法必须被记录（不静默）");
        std::env::remove_var("CELLRIX_VIEW_MODE");
    }

    /// 判据三：布局量**有默认值**，且非法环境值回落默认并**说出来**（不静默）。
    #[test]
    fn layout_limits_have_defaults_and_report_bad_overrides() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = LayoutLimits::default();
        assert_eq!(d.conversation_min_pct, 70, "默认值必须在代码里可见（禁魔法值 ⇒ 一处定义）");
        std::env::set_var("CELLRIX_CONV_MIN_PCT", "abc");
        let (l, notes) = layout_limits_from_env();
        assert_eq!(l.conversation_min_pct, d.conversation_min_pct, "非法值 ⇒ 回落默认");
        assert!(!notes.is_empty(), "回落必须被记录（不静默）");
        std::env::remove_var("CELLRIX_CONV_MIN_PCT");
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
                    let name = p.file_name().and_then(|x| x.to_str()).unwrap_or("");
                    if name == "presentation.rs" {
                        continue;
                    }
                    /* **测试夹具不算渲染器**：判据针对"渲染代码按档位分支"，
                     * 而测试要构造 App，必然写出档位字面量。跳过 `*_tests.rs`。 */
                    if name.ends_with("_tests.rs") {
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

/// **过程带的可视窗口**（2026-12-10 · 附录 M.5 第 1 条）：
/// 附属区有高度上限 ⇒ 长过程必须**内部滚动**，而不是被裁掉（"看得见却读不全"是本季反复的缺陷）。
///
/// 返回 `(start, end)`（左闭右开）。`offset` = 距底部的行数（0 = 贴底）。
/// 判据两向：贴底时窗口末尾 == 总行数；翻到顶部时 start == 0；offset 越界必被夹紧。
pub fn process_window(total: u16, offset: u16, height: u16) -> (u16, u16) {
    let h = height.max(1);
    if total <= h {
        return (0, total);
    }
    let max_offset = total - h;
    let off = offset.min(max_offset);
    let end = total - off;
    (end - h, end)
}

/// **状态栏降级**（2026-12-10 · 附录 O）：放不下就**移到第二行**，不静默截断。
/// **把一串读数装进 `rows` 行**（2026-12-11）：**只放整条**，放不下的**具名丢弃**。
///
/// 为什么需要：旧做法只处理"第 1 行放不下 ⇒ 移到第 2 行"，
/// 但当**第 2 行也放不下**时，最后由 `Paragraph` 硬裁 —— 终端上是**半个 token**
/// （实测 30 列：`[nodes:+2 -0] [zones:sidebar,t`）。半截标记比不显示更坏：
/// 它读起来像**另一个**区名。
///
/// 返回 `(每行截止下标, 丢弃条数)`；若丢弃 > 0，调用方在末行补一条 `[+N]`，
/// 并把该行**再让出**标记所需的宽度（本函数会为此回收整条）。
pub fn pack_rows(widths: &[u16], limit: u16, rows: usize) -> (Vec<usize>, usize) {
    let rows = rows.max(1);
    /* 先无保留地装一遍：不丢 ⇒ 直接返回（正常情况一个字都不动）。 */
    let (mut ends, mut dropped) = pack_with_last_reserve(widths, limit, rows, 0);
    if dropped == 0 {
        return (ends, dropped);
    }
    /* 要给 `[+N] ` 让位：**只在最后一行**预留，然后重装。丢弃数会变大 ⇒ 标记变宽 ⇒ 再重装，
     * 单调收敛（最多几轮；标记本身只有几个字符）。 */
    for _ in 0..8 {
        let need = format!("[+{dropped}] ").chars().count() as u16;
        let (e, d) = pack_with_last_reserve(widths, limit, rows, need);
        if d == dropped {
            return (e, d);
        }
        ends = e;
        dropped = d;
    }
    (ends, dropped)
}

/// **哪些读数必须活下来**（2026-12-11）：窄屏下宁可丢别的，也要保住这三类。
///
/// | 前缀 | 为什么必须活 |
/// |---|---|
/// | `[src:` | **我在跑哪条链**——本季两次假绿都源于把它读错 |
/// | `[layout:` / `[when:` | **故障类**（落空 / 条件已死）：丢了它等于把错误藏起来 |
/// | `[confirm:` / `[frame:` | **人确认落点**：操作回执，丢了用户不知道按键生效了 |
///
/// 其余（`[nodes:±]` 差分、`[zones:]` 断点、`[sidebar:hidden]`、`[nodes:hidden]`、`[think:]`、
/// `[session:]`、SENSORS）可丢——它们都能从别处重取，或被丢弃计数覆盖。
/// 必活类的**短标签**（`[cfg:1 bad] ` ⇒ `cfg`）：用于"哪一类没能活下来"的具名。
pub fn must_keep_family(text: &str) -> Option<&'static str> {
    let t = text.trim_start();
    for (prefix, label) in [
        ("[src:", "src"),
        ("[layout:", "layout"),
        ("[when:", "when"),
        ("[confirm:", "confirm"),
        ("[frame:", "frame"),
        ("[cfg:", "cfg"),
    ] {
        if t.starts_with(prefix) {
            return Some(label);
        }
    }
    None
}

pub fn is_must_keep(text: &str) -> bool {
    let t = text.trim_start();
    [
        "[src:",
        "[layout:",
        "[when:",
        "[confirm:",
        "[frame:",
        "[cfg:",
        "[action:",
        /* **未投影标记不是必活类**（2026-12-13 实测后修正）：把它们列进必活，会让
         * `lost:` 名单变长、把状态栏自己撑爆（实测 `[+11 lost:confirm,l`）。
         * 它们的可见性由 `[+N lost:…]` 兜底（丢了几类、丢的哪一类都会被点名），
         * 于是"窄屏优先丢谁"的既有次序不动。 */
    ]
        .iter()
        .any(|p| t.starts_with(p))
}

/// **按优先级装状态栏**：返回 `(每行保留的原始下标, 丢弃条数)`。
///
/// 顺序：先按**原顺序**整条装；装不下 ⇒ 只保 `is_must_keep` 的那些（其余全丢），
/// 并把末行让出 `[+N] ` 的宽度。**任何一行都不会出现半截标记**。
pub fn pack_status(
    widths: &[u16],
    texts: &[&str],
    limit: u16,
    rows: usize,
) -> (Vec<Vec<usize>>, usize, Vec<&'static str>) {
    let rows = rows.max(1);
    let expand = |ends: Vec<usize>| -> Vec<Vec<usize>> {
        let mut out = Vec::new();
        let mut from = 0usize;
        for e in ends {
            out.push((from..e).collect::<Vec<usize>>());
            from = e;
        }
        out
    };
    /* ① 全都装得下 ⇒ 一条不动（正常路径）。 */
    let (ends, dropped) = pack_with_last_reserve(widths, limit, rows, 0);
    if dropped == 0 {
        return (expand(ends), 0, Vec::new());
    }
    /* ② 装不下 ⇒ 只保必须活的；丢弃数 = 总数 − 真正留下的条数（含标记本身占的位）。 */
    let keep: Vec<usize> = (0..texts.len()).filter(|&i| is_must_keep(texts[i])).collect();
    let keep_w: Vec<u16> = keep.iter().map(|&i| widths[i]).collect();
    let reserve = format!("[+{}] ", texts.len()).chars().count() as u16;
    let (kends, keept_dropped) = pack_with_last_reserve(&keep_w, limit, rows, reserve);
    let mut out: Vec<Vec<usize>> = expand(kends)
        .into_iter()
        .map(|row| row.iter().map(|&j| keep[j]).collect())
        .collect();
    let kept_in_rows: usize = out.iter().map(|r| r.len()).sum();
    let _ = keept_dropped;
    let dropped_total = texts.len() - kept_in_rows;
    /* **哪一类必活没能活下来**（2026-12-11 真终端读数带出来的）：必活类之间也会互相挤，
     * 那时只报 `[+N]` 等于把"有故障没显示"藏进了一个数字里。这里把丢失的类标签带出去。 */
    let kept_set: std::collections::HashSet<usize> = out.iter().flatten().copied().collect();
    let mut lost: Vec<&'static str> = keep
        .iter()
        .filter(|i| !kept_set.contains(i))
        .filter_map(|&i| must_keep_family(texts[i]))
        .collect();
    lost.sort_unstable();
    lost.dedup();
    out.truncate(rows);
    (out, dropped_total, lost)
}

/// 贪心装行；**最后一行**的可写宽度减去 `reserve`（给 `[+N] ` 让位）。返回 (每行截止下标, 丢弃数)。
fn pack_with_last_reserve(
    widths: &[u16],
    limit: u16,
    rows: usize,
    reserve: u16,
) -> (Vec<usize>, usize) {
    let mut ends = Vec::with_capacity(rows);
    let mut i = 0usize;
    for r in 0..rows {
        let cap = if r + 1 == rows { limit.saturating_sub(reserve) } else { limit };
        let mut acc = 0u16;
        while i < widths.len() && acc.saturating_add(widths[i]) <= cap {
            acc += widths[i];
            i += 1;
        }
        ends.push(i);
    }
    (ends, widths.len().saturating_sub(i))
}

/// **滚动步进**（纯函数）：向上/向下各一行，**夹在 0..=max_offset**。
/// 键位层只知道"用户想往上/下"，夹紧由这里统一——否则每个调用点都要写一遍 clamp。
pub fn bump_scroll(current: u16, delta: i32, total: u16, height: u16) -> u16 {
    let max_off = total.saturating_sub(height.max(1));
    let next = current as i32 + delta;
    next.clamp(0, max_off as i32) as u16
}

#[cfg(test)]
mod pack_tests {
    use super::pack_rows;

    /// **只放整条**：宽 10、三条各 6 宽、两行 ⇒ 第 1 行放 1 条；第 2 行要让出 `[+2] `（5 宽），
    /// 放不下第 2 条 ⇒ **丢弃 2 条并具名**。关键：没有一行被切成半条。
    #[test]
    fn rows_hold_whole_items_and_name_what_was_dropped() {
        let (ends, dropped) = pack_rows(&[6, 6, 6], 10, 2);
        assert_eq!(ends, vec![1, 1], "第 1 行 1 条；第 2 行让位给标记，不再放正文条目");
        assert_eq!(dropped, 2, "放不下的必须被数出来（不静默、也不切半条）");
        assert!(format!("[+{dropped}] ").chars().count() as u16 <= 10, "标记本身必须放得下");
    }

    /// **为丢弃标记让位**：末行腾不出 `[+N] ` 的宽度 ⇒ 再回收一条（并**如实**加进丢弃数）。
    #[test]
    fn the_last_row_makes_room_for_the_dropped_marker() {
        /* 一行、宽 10、两条 6 宽：装得下 1 条，丢 1 条；`[+1] ` 要 5 宽，6+5>10
         * ⇒ 把那一条也回收 ⇒ 丢 2，标记 `[+2] ` 单独占这一行。 */
        let (ends, dropped) = pack_rows(&[6, 6], 10, 1);
        assert_eq!(dropped, 2, "末行腾不出标记宽度 ⇒ 该行整条回收，丢弃数如实加一");
        assert_eq!(ends[0], 0, "这一行不再放正文条目");
        assert!(format!("[+{dropped}] ").chars().count() as u16 <= 10, "回收后标记必须放得下");
    }

    /// **反样本：全放得下时一条都不丢**（否则这个打包器会把正常情况也裁掉）。
    #[test]
    fn nothing_is_dropped_when_everything_fits() {
        let (ends, dropped) = pack_rows(&[4, 4, 4], 40, 2);
        assert_eq!(dropped, 0);
        assert_eq!(ends, vec![3, 3], "一行就装完，第二行为空（截止下标停在末尾）");
    }
}

#[cfg(test)]
mod priority_tests {
    use super::{is_must_keep, pack_status};

    #[test]
    fn the_three_families_that_must_survive_are_named() {
        for keep in ["[src:live] ", "[layout:2 unbound] ", "[when:1 dead(f)] ", "[confirm:accept] ", "[frame:x] "] {
            assert!(is_must_keep(keep), "{keep} 必须算必须活的一类");
        }
        for drop in ["[nodes:+2 -0] ", "[zones:sidebar] ", "[sidebar:hidden ^B] ", "[nodes:hidden 2] ", "[think:9] ", " SENSORS: "] {
            assert!(!is_must_keep(drop), "{drop} 可丢");
        }
    }

    /// **窄屏：必须活的三类必须都在**；可丢的被记成 `[+N]`，且不切半条。
    #[test]
    fn narrow_keeps_the_must_survive_and_names_the_rest() {
        let texts = vec![
            "[nodes:+2 -0] ".to_string(),
            "[src:live] ".to_string(),
            "[zones:sidebar,trajectory] ".to_string(),
            "[layout:1 unbound] ".to_string(),
            " SENSORS: " .to_string(),
        ];
        let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
        let widths: Vec<u16> = texts.iter().map(|s| s.chars().count() as u16).collect();
        let (rows, dropped, _lost) = pack_status(&widths, &refs, 30, 2);
        let kept: Vec<&str> = rows.iter().flatten().map(|&i| refs[i]).collect();
        assert!(kept.contains(&"[src:live] "), "链身份必须活：{kept:?}");
        assert!(kept.contains(&"[layout:1 unbound] "), "故障必须活：{kept:?}");
        assert!(!kept.contains(&"[nodes:+2 -0] "), "可丢的应当被丢（否则本判据没意义）：{kept:?}");
        assert!(dropped >= 3, "丢弃数必须如实（含可丢的三条）：{dropped}");
    }

    /// **宽屏：一条都不丢**（打包器的优先级不得在正常情况生效）。
    #[test]
    fn wide_keeps_everything() {
        let texts: Vec<&str> = vec!["[src:live] ", "[nodes:+2 -0] ", "[layout:1 unbound] "];
        let refs: Vec<&str> = texts.clone();
        let widths = vec![11u16, 14, 20];
        let (rows, dropped, _lost) = pack_status(&widths, &refs, 120, 2);
        assert_eq!(dropped, 0);
        assert_eq!(rows.iter().flatten().count(), 3);
    }
}

#[cfg(test)]
mod must_keep_tests {
    use super::is_must_keep;

    /// **必活类清单本身要被钉住**（2026-12-11）：三族 + `[cfg:` 现在只写在注释里，
    /// 顺手删一族不会有任何东西红。这里两向：
    /// ① 声明的族**逐个**必须判为必活；② **近似但不等**的前缀必须判为可丢（族名是精确前缀，不是模糊匹配）。
    #[test]
    fn the_declared_families_are_the_ones_that_survive() {
        for fam in ["[src:", "[layout:", "[when:", "[confirm:", "[frame:", "[cfg:", "[action:"] {
            let sample = format!("{fam}x] ");
            assert!(is_must_keep(&sample), "{fam} 必须属必活类");
        }
        for near in [
            "[sr:", "[sou:", "[layou:", "[whe:", "[confir:", "[fram:", "[cf:", "[cfgx:",
            "[nodes:", "[zones:", "[sidebar:", "[think:", "[session:", " SENSORS:", "",
            /* **含"某族前缀"但不是以它开头** ⇒ 仍算可丢（族名是**前缀**，不是"出现在任意位置"）。 */
            "[x [src:]", "[x [cfg:]",
        ] {
            assert!(!is_must_keep(near), "{near:?} 不该算必活（族名前缀必须精确）");
        }
    }

    /// **结构判据**：`is_must_keep` 里的前缀字面量集合必须与本文档清单逐项相等。
    /// 多一族/少一族 ⇒ 红（否则"名单在注释里"，改了没人发现）。按**行**取窗，不对文本做字节切片。
    #[test]
    fn the_family_list_cannot_change_without_this_case_changing() {
        let src = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/presentation.rs"),
        )
        .expect("读 presentation.rs");
        let lines: Vec<&str> = src.lines().collect();
        let start = lines
            .iter()
            .position(|l| l.contains("pub fn is_must_keep"))
            .expect("is_must_keep 必须在");
        let block: String = lines.iter().skip(start).take(12).cloned().collect::<Vec<_>>().join("\n");
        let mut found: Vec<String> = Vec::new();
        for token in block.split('"') {
            let t = token.trim();
            if t.starts_with('[') && t.ends_with(':') {
                found.push(t.to_string());
            }
        }
        found.sort();
        let mut want = vec![
            /* 2026-12-12：新增 `[action:`（同构破口：能按但没 id / 没被声明）——属故障类，必须活。 */
            "[src:", "[layout:", "[when:", "[confirm:", "[frame:", "[cfg:", "[action:",
        ];
        want.sort();
        assert_eq!(
            found, want,
            "`is_must_keep` 的前缀集合变了——要么是故意扩/缩（那就同步改本用例与 I.22/I.26 的文档），\
             要么是手滑"
        );
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;

    /// 判据：**取回是显式动作**——`force_all` 在最小屏也把隐藏集合清空。
    #[test]
    fn forcing_all_zones_overrides_the_breakpoint() {
        let bp = breakpoint(30, 8);
        assert!(!effective_hidden(bp, false).is_empty(), "小屏默认隐藏");
        assert!(effective_hidden(bp, true).is_empty(), "显式取回 ⇒ 一个都不隐藏");
    }

    /// 判据：断点与隐藏集合成对出现；**任何断点下对话与输入都不得被隐藏**。
    #[test]
    fn the_breakpoints_never_hide_the_reading_or_the_input() {
        for (w, h) in [(200u16, 50u16), (80, 24), (50, 20), (30, 8)] {
            let bp = breakpoint(w, h);
            let hidden = hidden_zones(bp);
            assert!(!hidden.contains(&"conversation"), "{w}x{h} 隐藏了阅读区");
            assert!(!hidden.contains(&"chat"), "{w}x{h} 隐藏了输入区");
        }
        assert_eq!(hidden_zones(Breakpoint::Wide).len(), 0, "宽屏不隐藏任何区");
        assert!(hidden_zones(Breakpoint::Narrow).contains(&"sidebar"));
    }

    /// 判据：**硬约束不可被配置突破**（`status_rows=0` 不得让读数消失）。
    #[test]
    fn non_negotiable_limits_cannot_be_configured_away() {
        let bad = LayoutLimits { status_rows: 0, conversation_min_pct: 100, ..Default::default() };
        let (l, notes) = bad.clamp();
        assert_eq!(l.status_rows, 1, "读数不可消失（硬下限）");
        assert_eq!(l.conversation_min_pct, 90, "阅读区不得超过 90%（否则其它区被压没）");
        assert_eq!(notes.len(), 2, "越界必须逐条说明（不静默）");
    }

    /// 判据：展开上限**远大于**摘要上限（否则"展开"没有意义）。
    #[test]
    fn expanded_thinking_has_more_room_than_the_summary_needs() {
        let l = LayoutLimits::default();
        assert!(
            l.think_keep_chars >= l.think_summary_chars * 10,
            "展开上限 {}，摘要上限 {} ⇒ 展开必须有量级上的余量",
            l.think_keep_chars,
            l.think_summary_chars
        );
    }

    /// **判据 N.2-A 的结构性守卫**：策略表**不得**出现"按档位增删语义区"的字段。
    ///
    /// 现在它成立**不是因为写得对**，是因为**根本没有这个字段**——
    /// 所以这里守的是"将来也不许悄悄加"：一旦有人在策略里加了 `hide_zones` 之类，测试红，
    /// 逼一次显式评审（`zone` 集合不变是 VISION §二 的约束，不是样式偏好）。
    #[test]
    fn the_policy_table_cannot_add_or_remove_zones() {
        let src = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/presentation.rs"),
        )
        .expect("读 presentation.rs");
        let head: String = src.lines().take(120).collect::<Vec<_>>().join("\n");
        assert!(
            !head.contains("hide_zone") && !head.contains("zones:"),
            "策略表出现了'按档位增删 zone'的字段：这违反 N.2-A（语义区集合不因档位改变）"
        );
    }

    /* 2026-12-11：原 `split_spans_at_width` 的用例随函数一起删除 —— 它只处理"第 1 行放不下 ⇒ 挪第 2 行"，
     * 第 2 行再放不下就由 `Paragraph` 硬裁（半截 token）。`pack_rows` 取代它之后，
     * 全仓**没有**任何调用方 ⇒ 按"代码是负债"删掉，不留"看起来还在用"的死函数。 */

    /// 判据：向上+1、向下-1，且**两端夹紧**（不会越界、不会下溢）。
    #[test]
    fn scrolling_clamps_at_both_ends() {
        assert_eq!(bump_scroll(0, 1, 10, 4), 1, "向上 1 行");
        assert_eq!(bump_scroll(1, -1, 10, 4), 0, "向下到 0 即止");
        assert_eq!(bump_scroll(99, 1, 10, 4), 6, "超过上限 ⇒ 夹到 max_offset");
        assert_eq!(bump_scroll(0, -5, 10, 4), 0, "负数不得下溢");
    }

    /// 贴底 / 翻顶 / 越界夹紧，三向都可判。
    #[test]
    fn the_process_window_clamps_and_sticks_to_the_bottom() {
        assert_eq!(process_window(10, 0, 4), (6, 10), "贴底 ⇒ 显示最后 4 行");
        assert_eq!(process_window(10, 9, 4), (0, 4), "offset 越界 ⇒ 夹到顶，显示前 4 行");
        assert_eq!(process_window(3, 5, 4), (0, 3), "总行数不足 ⇒ 全显（不越界）");
        // 反样本：若忘了夹紧，offset 越界会把 end 减成负数（u16 下溢 ⇒ panic 或错值）
        assert_eq!(process_window(10, 6, 4), (0, 4), "正好翻到顶");
    }
}

#[cfg(test)]
mod lost_must_tests {
    use super::{must_keep_family, pack_status};

    /// **必活类之间也会互相挤**（2026-12-11 真终端读数：30 列 + 一个真故障 ⇒ 故障类被挤掉，
    /// 屏上只有一个 `[+N]`）。判据：丢失的**类**必须被具名报出。
    #[test]
    fn a_must_keep_that_gets_squeezed_out_is_named() {
        /* 三条必活（11 + 19 + 25 = 55）加上 reserve 刚好塞满 2×30 ⇒ 得再来一条才会挤。
         * 这正是真终端那次的情形：必须活**互相**竞争时才会丢，丢的是哪一类必须具名。 */
        let texts: Vec<&str> = vec![
            "anaphase ○ tuck ○ mind ○ ",
            "[src:live] ",
            "[layout:2 unbound] ",
            "[cfg:1 bad(STATUS_ROWS)] ",
            "[confirm:accept] ",
        ];
        let widths: Vec<u16> = texts.iter().map(|t| t.chars().count() as u16).collect();
        let (_rows, dropped, lost) = pack_status(&widths, &texts, 30, 2);
        assert!(dropped >= 1, "30 列放不下全部 ⇒ 必有丢弃");
        assert!(!lost.is_empty(), "被挤掉的必活类必须被具名：{lost:?}");
        /* **顺序即优先级**：后登记的必活类先被丢（本夹具里 `confirm` 在最后）。
         * 断言**具体是哪一族**——只断言"属于必活集合"的话，把标签写死成 `src` 的变异会漏过
         *（2026-12-11 实测：那条变异第一版确实报绿）。 */
        assert_eq!(lost, vec!["confirm"], "必须报出被挤掉的**那一族**，不是随便一个合法标签");
    }

    /// 反向：全都放得下 ⇒ 没有"丢失的必活类"（不许常驻这个信号）。
    #[test]
    fn nothing_is_reported_lost_when_everything_fits() {
        let texts: Vec<&str> = vec!["[src:live] ", "[cfg:1 bad(STATUS_ROWS)] "];
        let widths: Vec<u16> = texts.iter().map(|t| t.chars().count() as u16).collect();
        let (_rows, dropped, lost) = pack_status(&widths, &texts, 120, 2);
        assert_eq!(dropped, 0);
        assert!(lost.is_empty(), "没丢东西时不得报 lost：{lost:?}");
    }

    /// 短标签本身：每个必活族都能取到标签，非必活取不到。
    #[test]
    fn every_family_has_a_short_label() {
        for (sample, want) in [
            ("[src:live] ", Some("src")),
            ("[layout:1 unbound] ", Some("layout")),
            ("[when:1 dead(x)] ", Some("when")),
            ("[confirm:accept] ", Some("confirm")),
            ("[frame:x] ", Some("frame")),
            ("[cfg:1 bad] ", Some("cfg")),
            ("[nodes:+1 -0] ", None),
            (" SENSORS: ", None),
        ] {
            assert_eq!(must_keep_family(sample), want, "{sample}");
        }
    }
}

/* ── **投影是唯一事实源**（2026-12-13 封后门） ────────────────────────────────────
 *
 * 这三个函数是"从投影取事实"的**唯一入口**。绘制路径只许走它们，不许直读 `AppState` 的
 * `chat_history` / `last_response` / `thinking_tail`——那三个字段是**本地镜像**，
 * 而镜像一旦被画到屏上，TUI 与 WebUI 就不再同源（WebUI 只读投影 ⇒ 它什么都看不到）。
 *
 * `conversation` 现在已是协议事实（2026-12-16：可选 `ConversationView`；写方 = 记忆层，
 * 身体只原样运）。这里把它映射成本地 `ChatEntry` 供两面共读；`thinking` / `response`
 * 仍未被投影（它们是记忆内容，缺字段就保持"无"，不偷读本地镜像）。
 * `ts` 位置显示 `#seq`（锚，不是时钟）；`seq/role/text` 一一对应。
 *
 * 为什么写成函数而不是直接读：协议再加字段时只改这一处；判据也能盯住
 * "绘制路径有没有绕过这个入口"。
 */
pub fn conversation_from_projection(
    snap: Option<&cellrix_protocol::SemanticSnapshot>,
) -> Vec<crate::app::state::ChatEntry> {
    use crate::app::state::{ChatEntry, ChatWho};
    let Some(conv) = snap.and_then(|s| s.conversation()) else {
        return Vec::new();
    };
    conv.entries()
        .iter()
        .map(|e| {
            let who = match e.role() {
                cellrix_protocol::ChatRole::Driver => ChatWho::Driver,
                cellrix_protocol::ChatRole::Helix => ChatWho::Helix,
                cellrix_protocol::ChatRole::System => ChatWho::System,
                cellrix_protocol::ChatRole::Unknown => ChatWho::Unknown,
            };
            ChatEntry::new(who, format!("#{}", e.seq()), e.text())
        })
        .collect()
}

pub fn last_response_from_projection(
    _snap: Option<&cellrix_protocol::SemanticSnapshot>,
) -> Option<&'static str> {
    None
}

pub fn thinking_from_projection(_snap: Option<&cellrix_protocol::SemanticSnapshot>) -> &'static str {
    ""
}

/* ── **行动日志侧的两个入口**（2026-12-13 · 封后门 4/5） ─────────────────────────
 *
 * 内容性质是"身体做了什么"（行动日志，**不是**记忆），所以不踩红线；
 * 但同构要求不变：TUI 与 WebUI 只读同一份 `SemanticSnapshot`。
 * 今天快照里没有 `prove_track` / `error` 字段 ⇒ 这两个入口返回"无"，
 * 屏上以 `[prove:unprojected]` / `[error:unprojected]` 具名（与 chat 三态同规矩）。
 */
pub fn prove_track_from_projection(
    _snap: Option<&cellrix_protocol::SemanticSnapshot>,
) -> &'static crate::widgets::prove_track::ProveTrackViewState {
    static EMPTY: std::sync::OnceLock<crate::widgets::prove_track::ProveTrackViewState> =
        std::sync::OnceLock::new();
    EMPTY.get_or_init(Default::default)
}

pub fn error_from_projection(
    _snap: Option<&cellrix_protocol::SemanticSnapshot>,
) -> Option<&'static str> {
    None
}

#[cfg(test)]
mod conversation_projection_tests {
    use super::conversation_from_projection;
    use crate::app::state::ChatWho;

    #[test]
    fn projected_entries_keep_seq_role_text_and_absence_stays_empty() {
        let snap: cellrix_protocol::SemanticSnapshot = serde_json::from_value(serde_json::json!({
            "status": "active",
            "conversation": {
                "entries": [
                    {"seq": 1, "role": "driver", "text": "hi"},
                    {"seq": 2, "role": "helix", "text": "hello"},
                    {"seq": 3, "role": "system", "text": "note"},
                    {"seq": 4, "role": "something_new", "text": "?"}
                ],
                "as_of_seq": 4,
                "has_more": false
            }
        }))
        .unwrap();
        let entries = conversation_from_projection(Some(&snap));
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].who, ChatWho::Driver);
        assert_eq!(entries[0].ts, "#1");
        assert_eq!(entries[0].text(), "hi");
        assert_eq!(entries[1].who, ChatWho::Helix);
        assert_eq!(entries[2].who, ChatWho::System);
        assert_eq!(entries[3].who, ChatWho::Unknown);

        let absent: cellrix_protocol::SemanticSnapshot =
            serde_json::from_value(serde_json::json!({"status": "active"})).unwrap();
        assert!(conversation_from_projection(Some(&absent)).is_empty());
        assert!(conversation_from_projection(None).is_empty());
    }
}
