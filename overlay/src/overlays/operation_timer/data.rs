//! What the service sends to the operation timer overlay

/// Data sent from the service layer to the operation timer overlay
#[derive(Debug, Clone, Default)]
pub struct OperationTimerData {
    /// Total elapsed seconds for the operation run
    pub elapsed_secs: u64,
    /// Whether the timer is currently running
    pub is_running: bool,
    /// Name of the current operation (e.g., "Dxun"), if known
    pub operation_name: Option<String>,
}
