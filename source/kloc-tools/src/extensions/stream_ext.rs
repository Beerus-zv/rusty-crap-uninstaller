//! Port of `Klocman.Extensions.StreamExtensions` (C# `StreamExtensions.cs`).

use std::io::{self, Read, Write};

/// Alternative to `Stream.CopyTo` (2048-byte buffer). Returns total bytes copied.
pub fn copy_to<R: Read, W: Write>(source: &mut R, destination: &mut W) -> io::Result<u64> {
    let mut buffer = [0u8; 2048];
    let mut total: u64 = 0;
    loop {
        let bytes_read = source.read(&mut buffer)?;
        if bytes_read == 0 {
            break;
        }
        destination.write_all(&buffer[..bytes_read])?;
        total += bytes_read as u64;
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_all_bytes() {
        let data: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
        let mut src = &data[..];
        let mut dst = Vec::new();
        let n = copy_to(&mut src, &mut dst).unwrap();
        assert_eq!(n as usize, data.len());
        assert_eq!(dst, data);
    }

    #[test]
    fn empty_source() {
        let mut src = &b""[..];
        let mut dst = Vec::new();
        assert_eq!(copy_to(&mut src, &mut dst).unwrap(), 0);
        assert!(dst.is_empty());
    }
}
