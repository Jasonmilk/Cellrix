//! The `bypass!()` macro itself (separate file so the counter module stays tiny).

/// Mark a direct state write that does not go through an intent entry point.
///
/// Usage — put it on the SAME statement as the write, so the static scan can
/// pair the two:
/// ```ignore
/// bypass!("renderer cache: derived, rebuilt every frame"); self.last_layout = Some(x);
/// ```
/// The reason string is required: it is the only thing that later tells P0d
/// whether this site can disappear or must be replaced by a writer.
#[macro_export]
macro_rules! bypass {
    ($reason:expr) => {{
        // Reason is compiled in, not allocated: a `&'static str`.
        let _: &'static str = $reason;
        let _ = $crate::bypass::record();
    }};
}
