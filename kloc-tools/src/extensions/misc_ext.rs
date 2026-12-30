//! Port of `Klocman.Extensions.MiscExtensions` (C# `MiscExtensions.cs`).

/// `Guid.Empty.Equals(obj)`.
pub fn guid_is_empty(guid: &[u8; 16]) -> bool {
    *guid == [0u8; 16]
}

/// `Version.Equals(new Version(0,0,0,0)) || Version(0,0,0) || Version(0,0)`.
/// `None` represents `null` (returns true). The comparison is on the
/// `Build`/`Revision` -1 "unspecified" representation of .NET `Version`.
pub fn version_is_zero_or_null(version: Option<(i32, i32, i32, i32)>) -> bool {
    match version {
        None => true,
        Some((ma, mi, b, r)) => {
            ma == 0 && mi == 0 && (b == 0 || b == -1) && (r == 0 || r == -1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_empty() {
        assert!(guid_is_empty(&[0u8; 16]));
        let mut g = [0u8; 16];
        g[0] = 1;
        assert!(!guid_is_empty(&g));
    }

    #[test]
    fn version_zero() {
        assert!(version_is_zero_or_null(None));
        assert!(version_is_zero_or_null(Some((0, 0, 0, 0))));
        assert!(version_is_zero_or_null(Some((0, 0, 0, -1))));
        assert!(version_is_zero_or_null(Some((0, 0, -1, -1))));
        assert!(!version_is_zero_or_null(Some((1, 0, 0, 0))));
        assert!(!version_is_zero_or_null(Some((0, 1, 0, 0))));
    }
}
