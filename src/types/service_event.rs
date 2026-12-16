use std::fmt::Display;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use crate::types::ServiceType;

#[derive(PartialEq, Eq, Serialize, Deserialize, Clone, Debug)]
pub enum CheckStatus {
    Healthy,
    Degraded,
    Unhealthy,
    Unknown,
}
impl Display for CheckStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckStatus::Healthy => write!(f, "Healthy"),
            CheckStatus::Degraded => write!(f, "Degraded"),
            CheckStatus::Unhealthy => write!(f, "Unhealthy"),
            CheckStatus::Unknown => write!(f, "Unknown"),
        }
    }
}

#[derive(PartialEq, Eq, Serialize, Deserialize, Clone, Debug)]
pub struct DependencyEntry {
    pub name: String,
    pub status: CheckStatus,
    pub duration: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(PartialEq, Eq, Serialize, Deserialize, Clone, Debug)]
pub struct HealthCheckStatus {
    pub status: CheckStatus,
    pub status_message: String,
    pub response_time: u128,
    pub timestamp: DateTime<Utc>,
}
impl Default for HealthCheckStatus {
    fn default() -> Self {
        HealthCheckStatus{
            status: CheckStatus::Unknown,
            response_time: 0,
            status_message: "unknown".to_string(),
            timestamp: Utc::now()
        }
    }
}

#[derive(PartialEq, Eq, Serialize, Deserialize, Clone, Debug)]
pub struct ServiceHealthCheckInfo {
    pub name: String,
    pub service_type: ServiceType,
    pub url: String,
    pub interval_seconds: u64,
    pub latest_status: HealthCheckStatus,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<DependencyEntry>,
}

#[derive(PartialEq, Clone, Debug, Serialize, Deserialize)]
pub struct ResourceMetric {
    pub timestamp: i64,
    pub target_name: String,
    pub service_name: String,
    pub cpu_percent: f64,
    pub memory_bytes: u64,
    pub memory_limit_bytes: u64,
}

impl Default for ServiceHealthCheckInfo {
    fn default() -> Self {
        Self{
            name: "".to_string(),
            service_type: ServiceType::Http,
            interval_seconds: 60,
            url: "".to_string(),
            latest_status: HealthCheckStatus::default(),
            group: None,
            depends_on: Vec::new(),
            dependencies: Vec::new(),
        }
    }
}
