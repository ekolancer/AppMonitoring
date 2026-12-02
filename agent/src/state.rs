use serde::{Serialize, de::DeserializeOwned};
use std::os::unix::fs::OpenOptionsExt;
use std::{fs, io::Write, path::Path};

pub fn atomic_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let parent = path.parent().ok_or("state path invalid")?;
    let bytes = serde_json::to_vec(value).map_err(|_| "state serialization failed")?;
    let temp = parent.join(format!(".state-{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&temp)
            .map_err(|_| "state temp failed")?;
        f.write_all(&bytes)
            .and_then(|_| f.sync_all())
            .map_err(|_| "state write failed")?;
        fs::rename(&temp, path).map_err(|_| "state rename failed")?;
        fs::File::open(parent)
            .and_then(|f| f.sync_all())
            .map_err(|_| "state sync failed")?;
        Ok(())
    })();
    let _ = fs::remove_file(temp);
    result
}
pub fn read_json<T: DeserializeOwned>(path: &Path, max: u64) -> Result<Option<T>, String> {
    use std::io::Read;
    let mut f = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("state open failed".into()),
    };
    let m = f.metadata().map_err(|_| "state metadata failed")?;
    if !m.is_file() || m.len() > max {
        return Err("state invalid/too large".into());
    }
    let mut bytes = vec![];
    std::io::Read::by_ref(&mut f)
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "state read failed")?;
    if bytes.len() as u64 > max {
        return Err("state too large".into());
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| "state corrupt; operator recovery required".into())
}
