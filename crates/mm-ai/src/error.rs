//! Structured failures shared by the AI and MCP services.
//!
//! Codes match `electron/backend/common` callers and `RpcErrorCode`, so
//! `mm-app` can map a [`ServiceError`] onto an [`RpcErrorPayload`] without
//! inspecting module-private types.

use mm_core::{RpcErrorCode, RpcErrorPayload};
use mm_db::DatabaseError;
use mm_secrets::KeyringError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct ServiceError {
    pub code: RpcErrorCode,
    pub message: String,
}

impl ServiceError {
    pub fn new(code: RpcErrorCode, message: impl Into<String>) -> Self {
        let message = mm_secrets::redact_sensitive_text(&message.into());
        Self { code, message }
    }

    pub fn code(&self) -> RpcErrorCode {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn to_payload(&self) -> RpcErrorPayload {
        RpcErrorPayload::new(self.code, self.message.clone(), None)
    }
}

impl From<KeyringError> for ServiceError {
    fn from(error: KeyringError) -> Self {
        let payload = error.to_rpc_error();
        Self {
            code: payload.code,
            message: payload.message,
        }
    }
}

impl From<DatabaseError> for ServiceError {
    fn from(error: DatabaseError) -> Self {
        Self::new(error.to_rpc_code(), error.message)
    }
}

pub type ServiceResult<T> = Result<T, ServiceError>;
