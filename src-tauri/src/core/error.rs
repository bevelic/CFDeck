use serde::Serialize;

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub kind: &'static str,
    pub message: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after: Option<u64>,
}

impl AppError {
    pub const fn new(kind: &'static str, message: &'static str) -> Self {
        Self {
            kind,
            message,
            status: None,
            retry_after: None,
        }
    }

    pub fn http(status: u16, retry_after: Option<u64>) -> Self {
        let (kind, message) = match status {
            401 => ("auth", "The provider rejected the credential."),
            403 => ("permission", "The credential cannot access this resource."),
            404 => ("not_found", "The resource or operation was not found."),
            409 | 412 => ("conflict", "The resource changed or already exists."),
            429 => ("rate_limit", "The provider has limited these requests."),
            500..=599 => ("upstream", "The provider could not process the request."),
            _ => ("request", "The provider rejected this request."),
        };
        Self {
            kind,
            message,
            status: Some(status),
            retry_after,
        }
    }

    pub const fn internal() -> Self {
        Self::new("internal", "The local operation could not be completed.")
    }

    pub const fn locked() -> Self {
        Self::new("locked", "Open CFDeck and connect a service first.")
    }
}
