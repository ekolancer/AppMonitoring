use crate::error::ApiError;
use axum::http::StatusCode;
use serde::Serialize;
use std::{ffi::CString, path::Path};

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Healthy,
    Warning,
    Critical,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Capacity {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub level: Level,
}
impl Capacity {
    fn new(total: u64, available: u64, used: u64) -> Option<Self> {
        if total == 0 || available > total {
            return None;
        }
        let level = if (available as u128) * 100 < (total as u128) * 10 {
            Level::Critical
        } else if (available as u128) * 100 < (total as u128) * 20 {
            Level::Warning
        } else {
            Level::Healthy
        };
        Some(Self {
            total_bytes: total,
            available_bytes: available,
            used_bytes: used,
            level,
        })
    }
    fn admit(self, reserve: u64) -> Result<(), ApiError> {
        if self.level == Level::Critical {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "STORAGE_CRITICAL",
                "Insufficient filesystem space for new work",
            ));
        }
        if reserve > 0
            && (self.available_bytes.saturating_sub(reserve) as u128) * 100
                < (self.total_bytes as u128) * 20
        {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "STORAGE_HEADROOM_REQUIRED",
                "Operation must preserve filesystem recovery headroom",
            ));
        }
        Ok(())
    }
}
pub fn probe(path: &Path) -> Result<Capacity, ApiError> {
    #[cfg(unix)]
    use std::os::unix::ffi::OsStrExt;
    let unavailable = || {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "STORAGE_CAPACITY_UNAVAILABLE",
            "Filesystem capacity is unavailable",
        )
    };
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|_| unavailable())?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // statvfs initializes the structure only when its return value is zero.
    if unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(unavailable());
    }
    let stat = unsafe { stat.assume_init() };
    let bytes = |blocks: u128| (blocks * (stat.f_frsize as u128)).min(u64::MAX as u128) as u64;
    Capacity::new(
        bytes(stat.f_blocks as u128),
        bytes(stat.f_bavail as u128),
        bytes(stat.f_blocks.saturating_sub(stat.f_bfree) as u128),
    )
    .ok_or_else(unavailable)
}
pub fn admit(path: &Path, reserve: u64) -> Result<(), ApiError> {
    probe(path)?.admit(reserve)
}
pub fn admit_workspace() -> Result<(), ApiError> {
    admit(Path::new("/"), 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thresholds_and_projected_headroom_have_exact_boundaries() {
        assert_eq!(Capacity::new(1000, 200, 800).unwrap().level, Level::Healthy);
        assert_eq!(Capacity::new(1000, 199, 801).unwrap().level, Level::Warning);
        assert_eq!(Capacity::new(1000, 100, 900).unwrap().level, Level::Warning);
        let critical = Capacity::new(1000, 99, 901).unwrap();
        assert_eq!(critical.level, Level::Critical);
        assert_eq!(critical.admit(0).unwrap_err().code, "STORAGE_CRITICAL");
        assert!(Capacity::new(1000, 300, 700).unwrap().admit(100).is_ok());
        assert_eq!(
            Capacity::new(1000, 300, 700)
                .unwrap()
                .admit(101)
                .unwrap_err()
                .code,
            "STORAGE_HEADROOM_REQUIRED"
        );
        assert!(Capacity::new(0, 0, 0).is_none());
        assert!(Capacity::new(100, 101, 0).is_none());
        assert!(
            Capacity::new(u64::MAX, u64::MAX, 0)
                .unwrap()
                .admit(u64::MAX)
                .is_err()
        );
    }
    #[test]
    fn actual_probe_fails_closed_for_missing_path() {
        assert_eq!(
            probe(Path::new("/appmon-storage-missing-fixture-6bce4219"))
                .unwrap_err()
                .code,
            "STORAGE_CAPACITY_UNAVAILABLE"
        );
        assert!(probe(Path::new("/")).is_ok());
    }
}
