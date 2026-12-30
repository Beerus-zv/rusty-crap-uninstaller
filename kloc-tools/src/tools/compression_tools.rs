//! Port of `Klocman.Tools.CompressionTools` (C# `Tools/CompressionTools.cs`).
//!
//! gzip via `flate2` (`GzEncoder`, default compression, matching .NET
//! `GZipStream` default), brotli via `brotli` at quality 11
//! (`CompressionLevel.Optimal` in .NET).

use std::io::{Read, Write};

use flate2::write::{GzEncoder, GzDecoder};
use flate2::Compression;

/// `CompressionTools.ZipString` — UTF-8 bytes -> gzip stream.
pub fn zip_string(s: &str) -> std::io::Result<Vec<u8>> {
    let bytes = s.as_bytes();
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes)?;
    encoder.finish()
}

/// `CompressionTools.UnzipString` — gunzip -> UTF-8 string (lossy on invalid
/// sequences: .NET `Encoding.UTF8.GetString` substitutes U+FFFD).
pub fn unzip_string(bytes: &[u8]) -> std::io::Result<String> {
    let mut decoder = GzDecoder::new(Vec::new());
    decoder.write_all(bytes)?;
    let decompressed = decoder.finish()?;
    Ok(String::from_utf8_lossy(&decompressed).into_owned())
}

/// `CompressionTools.BrotliDecompress`.
pub fn brotli_decompress(compressed_data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut decompressor = brotli::Decompressor::new(compressed_data, 4096);
    let mut out = Vec::new();
    decompressor.read_to_end(&mut out)?;
    Ok(out)
}

/// `CompressionTools.BrotliCompress(string)` — UTF-8 input then compress.
pub fn brotli_compress_string(input: &str) -> std::io::Result<Vec<u8>> {
    brotli_compress(input.as_bytes())
}

/// `CompressionTools.BrotliCompress(byte[])` — quality 11, window 22
/// (.NET `BrotliStream(..., CompressionLevel.Optimal)`).
pub fn brotli_compress(data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut writer = brotli::CompressorWriter::new(&mut out, 4096, 11, 22);
        writer.write_all(data)?;
        writer.flush()?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gzip_roundtrip() {
        let zipped = zip_string("hello world — привет").unwrap();
        assert!(zipped.len() > 2);
        assert_eq!(unzip_string(&zipped).unwrap(), "hello world — привет");
        assert!(unzip_string(b"not gzip").is_err());
    }

    #[test]
    fn brotli_roundtrip() {
        let text = "brotli payload 0123456789";
        let compressed = brotli_compress_string(text).unwrap();
        let back = brotli_decompress(&compressed).unwrap();
        assert_eq!(String::from_utf8(back).unwrap(), text);
        assert!(brotli_decompress(b"garbage").is_err());
    }
}
