//! P0c · the bypass counter (`docs/Cellrix-里程碑与验收标准-对比V12.md:433-452`).
//!
//! Old code may still write state directly instead of going through an intent
//! entry point. That direct write is DEBT, not a style issue: it is the surface
//! that P0d must later collapse to one writer per field. The ratchet works like
//! this:
//!
//! * every *new* direct-write site must call `bypass!()`, which increments
//!   [`BYPASS_COUNT`] and says why in code (`cargo`-visible, cheap, no IO);
//! * the *stock* of direct writes is frozen in `docs/bypass-baseline.json` and
//!   checked by `tools/p0c_ratchet_check.js` — it may only shrink;
//! * instrumented sites and grepped sites must agree, or the check is red
//!   (a mismatch means some write point escaped both detectors).
//!
//! The counter is a plain atomic: no allocation, no lock, safe on the hot path
//! (DNA ① 「热路径无堆分配」).

use std::sync::atomic::{AtomicUsize, Ordering};

/// Number of runtime bypasses taken in this process. Zero until a `bypass!()`
/// site executes; the *stock* of such sites is what the ratchet freezes.
pub static BYPASS_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Read the counter (the only reader; CI prints it, tests assert on it).
pub fn count() -> usize {
    BYPASS_COUNT.load(Ordering::Relaxed)
}

/// Record one bypass. Public because the macro expands at the call site's crate.
pub fn record() -> usize {
    BYPASS_COUNT.fetch_add(1, Ordering::Relaxed) + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_increments_and_count_reads_back() {
        let before = count();
        let after = record();
        assert_eq!(after, before + 1, "record() must return the post-increment value");
        assert_eq!(count(), after, "count() must observe the increment");
    }
}
