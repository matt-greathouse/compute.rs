use anyhow::{Context, Result, ensure};
use interprocess::local_socket::{Name, prelude::*};
use std::{
    io::{Read, Write},
    path::Path,
};
pub const NAME: &str = "com.mattgreathouse.compute";
pub const CHROME: &str = "chrome-extension://ghicaamdfhmmcdempaeedkbklkfjeapn/";
pub const GECKO: &str = "browser@compute.rs";
pub const MAX: usize = 1024 * 1024 - 1024;

pub fn endpoint(root: &Path) -> Result<Name<'static>> {
    let token = std::fs::read_to_string(root.join("browser.endpoint"))?;
    #[cfg(windows)]
    return Ok(
        format!("compute-browser-{}", uuid::Uuid::parse_str(&token)?)
            .to_ns_name::<interprocess::local_socket::GenericNamespaced>()?,
    );
    #[cfg(unix)]
    Ok(std::path::PathBuf::from(token)
        .to_fs_name::<interprocess::local_socket::GenericFilePath>()?)
}
pub fn read_frame(mut r: impl Read) -> Result<Vec<u8>> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    let n = u32::from_ne_bytes(b) as usize;
    ensure!((1..=MAX).contains(&n), "invalid native message length");
    let mut v = vec![0; n];
    r.read_exact(&mut v).context("incomplete browser message")?;
    Ok(v)
}
pub fn write_frame(mut w: impl Write, bytes: &[u8]) -> Result<()> {
    ensure!(
        (1..=MAX).contains(&bytes.len()),
        "invalid native message length"
    );
    w.write_all(&(bytes.len() as u32).to_ne_bytes())?;
    w.write_all(bytes)?;
    w.flush()?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_frames() {
        let mut b = vec![];
        write_frame(&mut b, b"hello").unwrap();
        assert_eq!(read_frame(b.as_slice()).unwrap(), b"hello");
        assert!(read_frame(&b[..7]).is_err());
        assert!(read_frame(u32::MAX.to_ne_bytes().as_slice()).is_err());
        assert!(read_frame([0; 4].as_slice()).is_err());
    }
}
