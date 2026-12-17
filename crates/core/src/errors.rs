#[derive(Debug, thiserror::Error)]
pub enum ComputeError {
    #[error("{0}")]
    PermissionDenied(String),
    #[error("operation cancelled")]
    Cancelled,
    #[error("request expired")]
    Expired,
    #[error("desktop busy")]
    DesktopBusy,
    #[error("active desktop lease required")]
    LeaseRequired,
    #[error("invalid lease token")]
    InvalidLease,
    #[error("no active lease")]
    LeaseExpired,
    #[error("unknown method {0}")]
    UnknownMethod(String),
    #[error("{0}")]
    InvalidInput(String),
    #[error("route not found")]
    RouteNotFound,
    #[error("method not found")]
    RpcMethodNotFound,
}
impl ComputeError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::PermissionDenied(_) => "permission_denied",
            Self::Cancelled => "operation_cancelled",
            Self::Expired => "timeout",
            Self::DesktopBusy => "desktop_busy",
            Self::LeaseRequired | Self::InvalidLease | Self::LeaseExpired => "invalid_lease",
            Self::UnknownMethod(_) | Self::RpcMethodNotFound => "unknown_method",
            Self::InvalidInput(_) => "invalid_input",
            Self::RouteNotFound => "not_found",
        }
    }
}
