//! P1 · 协议版本闸（成文 `对比V12.md:558-588`：版本不匹配 ⇒ **明确拒绝，不静默降级**）。
//!
//! 静默降级是这类系统的经典事故：老客户端连上来，服务端"尽力兼容"，两边各自以为自己理解对方。
//! 这里的规则只有一条：**版本不等就拒绝，并把两端版本都说出来**。

use crate::cap_transport::TransportError;

/// 本端实现的协议版本。改这个数字等于改握手语义 ⇒ 必须配 ADR（DNA 生长规则 1）。
pub const PROTOCOL_VERSION: u32 = 2;

/// 握手时的版本检查。不匹配 ⇒ 明确 Err（绝不"降级兼容"）。
pub fn check_protocol_version(peer: u32) -> Result<(), TransportError> {
    if peer == PROTOCOL_VERSION {
        return Ok(());
    }
    Err(TransportError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!(
            "protocol version mismatch: peer={peer} local={PROTOCOL_VERSION} (refused, no silent downgrade)"
        ),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_version_is_accepted() {
        assert!(check_protocol_version(PROTOCOL_VERSION).is_ok());
    }

    #[test]
    fn older_and_newer_are_both_refused_with_both_numbers_named() {
        for peer in [PROTOCOL_VERSION - 1, PROTOCOL_VERSION + 1] {
            let err = check_protocol_version(peer).unwrap_err().to_string();
            assert!(err.contains("protocol version mismatch"), "got: {err}");
            assert!(err.contains(&format!("peer={peer}")), "peer number must be named: {err}");
            assert!(err.contains(&format!("local={PROTOCOL_VERSION}")), "local number must be named: {err}");
            assert!(err.contains("no silent downgrade"), "policy must be stated: {err}");
        }
    }
}
