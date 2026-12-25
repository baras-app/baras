#[derive(Debug, Clone, Default, PartialEq)]
pub struct OperationTimerData {
    pub elapsed_secs: u64,
    pub is_running: bool,
    /// e.g. "Dxun"
    pub operation_name: Option<String>,
}
