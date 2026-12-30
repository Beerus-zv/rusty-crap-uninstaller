//! Port of `Klocman.IO.FileSize` (C# `IO/FileSize.cs`).

use crate::properties::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FileSize {
    size_in_kb: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeRange {
    None = 0,
    Kb,
    Mb,
    Gb,
    Tb,
}

impl FileSize {
    pub const EMPTY: FileSize = FileSize { size_in_kb: 0 };

    pub fn new(kilo_bytes: i64) -> Self {
        Self {
            size_in_kb: kilo_bytes,
        }
    }

    /// `SumFileSizes`: `FromKilobytes(sizes.Sum(x => x.GetKbSize()))`.
    /// C# `Enumerable.Sum(long)` wraps in checked context and throws on overflow;
    /// callers here get wrapping arithmetic to stay total.
    pub fn sum_file_sizes(sizes: &[FileSize]) -> FileSize {
        let mut sum: i64 = 0;
        for s in sizes {
            sum = sum.wrapping_add(s.get_kb_size(false));
        }
        FileSize::from_kilobytes(sum)
    }

    pub fn from_bytes(bytes: i64) -> FileSize {
        let bytes = if bytes < 0 { 0 } else { bytes };
        FileSize::new(bytes / 1024)
    }

    pub fn from_kilobytes(kilo_bytes: i64) -> FileSize {
        let k = if kilo_bytes < 0 { 0 } else { kilo_bytes };
        FileSize::new(k)
    }

    pub fn get_kb_size(&self, treat_empty_as_largest: bool) -> i64 {
        if treat_empty_as_largest && self.size_in_kb <= 0 {
            return i64::MAX;
        }
        self.size_in_kb
    }

    pub fn get_unit_name(&self) -> &'static str {
        Self::get_unit_name_of(self.size_in_kb)
    }

    pub fn get_unit_name_of(size_in_kb: i64) -> &'static str {
        let mut temp = size_in_kb;
        if temp <= 0 {
            return "";
        }
        if temp < 1000 {
            return FILE_SIZE_KB_LONG;
        }
        temp /= 1024;
        if temp < 1000 {
            return FILE_SIZE_MB_LONG;
        }
        temp /= 1024;
        if temp < 1000 {
            return FILE_SIZE_GB_LONG;
        }
        FILE_SIZE_TB_LONG
    }

    pub fn get_compact_size(&self) -> (f32, SizeRange) {
        if self.size_in_kb <= 0 {
            return (0.0, SizeRange::None);
        }
        let mut temp = self.size_in_kb as f64;
        if temp < 1024.0 {
            return (temp as f32, SizeRange::Kb);
        }
        temp /= 1024.0;
        if temp < 1024.0 {
            return (temp as f32, SizeRange::Mb);
        }
        temp /= 1024.0;
        if temp < 1024.0 {
            return (temp as f32, SizeRange::Gb);
        }
        temp /= 1024.0;
        (temp as f32, SizeRange::Tb)
    }

    /// C# `Math.Round(float, 2)` then `string.Format("{0} {1}", value, unit)`.
    fn round_to_two_digits(value: f32) -> f32 {
        // .NET Math.Round(float, int) goes through double, multiplies by 100,
        // rounds half-to-even, divides by 100, and casts back to float.
        let scaled = value as f64 * 100.0;
        let rounded = scaled.round_ties_even() / 100.0;
        rounded as f32
    }

    pub fn to_string_custom(&self, long_format: bool) -> String {
        let (value, range) = self.get_compact_size();
        if range == SizeRange::None || value <= 0.0 {
            return String::new();
        }
        // C# `string.Format("{0} {1}", ...)` formats the float with the current
        // culture, so the decimal separator comes from LOCALE_SDECIMAL.
        let number = format!("{}", Self::round_to_two_digits(value));
        let number = if number.contains('.') {
            number.replace('.', &crate::tools::windows_tools::get_decimal_separator())
        } else {
            number
        };
        format!("{} {}", number, Self::get_range_string(range, long_format))
    }

    fn get_range_string(range: SizeRange, long_string: bool) -> &'static str {
        match range {
            SizeRange::None => "",
            SizeRange::Tb => {
                if long_string {
                    FILE_SIZE_TB_LONG
                } else {
                    FILE_SIZE_TB_SHORT
                }
            }
            SizeRange::Gb => {
                if long_string {
                    FILE_SIZE_GB_LONG
                } else {
                    FILE_SIZE_GB_SHORT
                }
            }
            SizeRange::Mb => {
                if long_string {
                    FILE_SIZE_MB_LONG
                } else {
                    FILE_SIZE_MB_SHORT
                }
            }
            SizeRange::Kb => {
                if long_string {
                    FILE_SIZE_KB_LONG
                } else {
                    FILE_SIZE_KB_SHORT
                }
            }
        }
    }

    /// XML round-trip value: `WriteXml` writes `_sizeInKb` as text.
    pub fn size_in_kb_raw(&self) -> i64 {
        self.size_in_kb
    }

    pub fn from_xml_text(text: &str) -> Result<FileSize, std::num::ParseIntError> {
        text.parse::<i64>().map(FileSize::new)
    }

    /// `GetRoundedKbSize`: largest power of 1024 <= size, or 0 when empty.
    pub fn get_rounded_kb_size(&self) -> i64 {
        let mut size = self.size_in_kb;
        if size <= 0 {
            return 0;
        }
        let mut result: i64 = 1;
        while size >= 1024 {
            size /= 1024;
            result *= 1024;
        }
        result
    }
}

impl std::ops::Add for FileSize {
    type Output = FileSize;
    fn add(self, rhs: FileSize) -> FileSize {
        FileSize::new(self.size_in_kb.wrapping_add(rhs.size_in_kb))
    }
}

impl std::ops::Sub for FileSize {
    type Output = FileSize;
    fn sub(self, rhs: FileSize) -> FileSize {
        FileSize::new(self.size_in_kb.wrapping_sub(rhs.size_in_kb))
    }
}

impl std::fmt::Display for FileSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_string_custom(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construction_and_arithmetic() {
        assert_eq!(FileSize::from_bytes(2048), FileSize::new(2));
        assert_eq!(FileSize::from_bytes(-5), FileSize::new(0));
        assert_eq!(FileSize::from_kilobytes(-5), FileSize::new(0));
        assert_eq!(FileSize::new(5) + FileSize::new(7), FileSize::new(12));
        assert_eq!(FileSize::new(5) - FileSize::new(7), FileSize::new(-2));
        assert_eq!(FileSize::sum_file_sizes(&[FileSize::new(1), FileSize::new(2)]), FileSize::new(3));
        assert_eq!(FileSize::EMPTY, FileSize::new(0));
    }

    #[test]
    fn kb_size_largest_flag() {
        assert_eq!(FileSize::new(0).get_kb_size(true), i64::MAX);
        assert_eq!(FileSize::new(-3).get_kb_size(true), i64::MAX);
        assert_eq!(FileSize::new(10).get_kb_size(true), 10);
        assert_eq!(FileSize::new(0).get_kb_size(false), 0);
    }

    #[test]
    fn unit_names() {
        assert_eq!(FileSize::new(0).get_unit_name(), "");
        assert_eq!(FileSize::new(999).get_unit_name(), "Kilobytes");
        assert_eq!(FileSize::new(1000).get_unit_name(), "Megabytes");
        assert_eq!(FileSize::new(1024 * 1000 - 1).get_unit_name(), "Megabytes");
        assert_eq!(FileSize::new(1024 * 1000).get_unit_name(), "Gigabytes");
        assert_eq!(FileSize::new(1024 * 1024 * 1000).get_unit_name(), "Terabytes");
    }

    #[test]
    fn compact_and_display() {
        let (v, r) = FileSize::new(512).get_compact_size();
        assert_eq!((v, r), (512.0, SizeRange::Kb));
        assert_eq!(FileSize::new(512).to_string(), "512 KB");
        let (v, r) = FileSize::new(1024).get_compact_size();
        assert_eq!((v, r), (1.0, SizeRange::Mb));
        assert_eq!(FileSize::new(1024).to_string(), "1 MB");
        // 3251 KB = 3.1748... MB -> Math.Round(...,2) = 3.17; the decimal
        // separator follows the current culture like C# string.Format.
        let sep = crate::tools::windows_tools::get_decimal_separator();
        assert_eq!(
            FileSize::new(3251).to_string(),
            format!("3{sep}17 MB")
        );
        // exact half to even: 2.625 -> Math.Round(2.625,2) = 2.62 (banker's)
        assert_eq!(FileSize::new(2688).to_string(), format!("2{sep}62 MB")); // 2688/1024=2.625
        assert_eq!(
            FileSize::new(2688).to_string_custom(true),
            format!("2{sep}62 Megabytes")
        );
        assert_eq!(FileSize::new(0).to_string(), "");
        assert_eq!(FileSize::new(1024 * 1024).to_string(), "1 GB");
        assert_eq!(FileSize::new(1024 * 1024 * 1024).to_string(), "1 TB");
    }

    #[test]
    fn rounded() {
        assert_eq!(FileSize::new(0).get_rounded_kb_size(), 0);
        assert_eq!(FileSize::new(500).get_rounded_kb_size(), 1);
        assert_eq!(FileSize::new(1024).get_rounded_kb_size(), 1024);
        assert_eq!(FileSize::new(3000).get_rounded_kb_size(), 1024);
        assert_eq!(FileSize::new(1024 * 1024).get_rounded_kb_size(), 1024 * 1024);
    }

    #[test]
    fn xml_text_roundtrip() {
        let f = FileSize::new(12345);
        assert_eq!(f.size_in_kb_raw(), 12345);
        assert_eq!(FileSize::from_xml_text("12345").unwrap(), f);
        assert_eq!(FileSize::from_kilobytes(-1).size_in_kb_raw(), 0);
    }
}
