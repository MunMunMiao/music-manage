//! State of on-demand settings probes.

/// State of an on-demand settings probe.
#[derive(Default)]
pub(super) enum Probe<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> From<Result<T, String>> for Probe<T> {
    fn from(result: Result<T, String>) -> Self {
        match result {
            Ok(value) => Self::Ready(value),
            Err(error) => Self::Failed(error),
        }
    }
}
