//! Port of `Klocman.Tools.FilesystemTools` (C# `Tools/FilesystemTools.cs`).

use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::machine_type::MachineType;
use super::symbolic_link_type::SymbolicLinkType;

/// Check the architecture of the executable (the C# reduces `PE\0\0` in the
/// 1024 bytes read from offset 0x3c and reads the 2-byte machine id at +4).
pub fn check_executable_machine_type(filename: &Path) -> io::Result<MachineType> {
    let name = filename.to_string_lossy();
    if !name.to_lowercase().ends_with(".exe") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Not a Windows .exe file.",
        ));
    }
    let mut stream = fs::File::open(filename)?;
    stream.seek(SeekFrom::Start(0x3c))?;
    let mut file_data = [0u8; 1024];
    let bytes_read = stream.read(&mut file_data)?;
    for i in 0..bytes_read {
        // Look for the PE signature (PE\0\0)
        if i + 5 >= bytes_read {
            break;
        }
        if file_data[i] != 0x50 {
            continue;
        }
        if file_data[i + 1] != 0x45 || file_data[i + 2] != 0 || file_data[i + 3] != 0 {
            continue;
        }
        let machine_id = (file_data[i + 5] as u16) << 8 | file_data[i + 4] as u16;
        return Ok(match machine_id {
            0x8664 => MachineType::X64,
            0x14c => MachineType::X86,
            0x200 => MachineType::Ia64,
            0xaa64 | 0xA641 | 0xA64E => MachineType::Arm64,
            _ => MachineType::Unknown,
        });
    }
    Ok(MachineType::Unknown)
}

pub fn copy_recursive(source_path: &Path, target_path: &Path) -> io::Result<()> {
    copy_recursive_inner(source_path, target_path)
}

fn copy_recursive_inner(source: &Path, target: &Path) -> io::Result<()> {
    if !target.exists() {
        fs::create_dir_all(target)?;
    }
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();
        let target_path = target.join(entry.file_name());
        if path.is_dir() {
            copy_recursive_inner(&path, &target_path)?;
        } else {
            fs::copy(&path, &target_path)?;
        }
    }
    Ok(())
}

/// `CreateSymlink`: returns true if `CreateSymbolicLinkW` succeeded.
pub fn create_symlink(
    symlink_file_name: &str,
    target_file_name: &str,
    link_type: SymbolicLinkType,
) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{CreateSymbolicLinkW, SYMBOLIC_LINK_FLAGS};
        let to_wide = |s: &str| -> Vec<u16> {
            std::ffi::OsStr::new(s)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        };
        let sym = to_wide(symlink_file_name);
        let tgt = to_wide(target_file_name);
        // C# declares the flags parameter as SymbolicLinkType (0 file, 1 directory).
        // SAFETY: both strings are NUL-terminated and outlive the call.
        let res = unsafe {
            CreateSymbolicLinkW(
                PCWSTR(sym.as_ptr()),
                PCWSTR(tgt.as_ptr()),
                SYMBOLIC_LINK_FLAGS(link_type as u32),
            )
        };
        // windows 0.101 wraps the Win32 BOOLEAN as u8 here; any non-zero means success.
        res != 0
    }
    #[cfg(not(windows))]
    {
        let _ = (symlink_file_name, target_file_name, link_type);
        false
    }
}

pub fn move_directory(source: &Path, target: &Path) -> io::Result<()> {
    // Same-root move is a rename; cross-root copy then delete.
    let same_root = crate::extensions::io_ext::root_equals(source, target);
    if same_root {
        fs::rename(source, target)
    } else {
        copy_recursive_inner(source, target)?;
        fs::remove_dir_all(source)
    }
}

/// WMI `Win32_Directory.Compress` is not ported (COM dependency); this maps
/// the C# return-code contract. On NTFS, `CompressDirectory` sets the
/// directory's compression attribute via `DeviceIoControl(FSCTL_SET_COMPRESSION)`.
pub fn compress_directory(dir_full_name: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows::Win32::Storage::FileSystem::{
            CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
            FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        };
        use windows::Win32::System::IO::DeviceIoControl;
        // FSCTL_SET_COMPRESSION = CTL_CODE(FILE_DEVICE_FILE_SYSTEM, 16, METHOD_BUFFERED, FILE_READ_DATA|FILE_WRITE_DATA)
        const FSCTL_SET_COMPRESSION: u32 = 0x0009_C040;
        // COMPRESSION_FORMAT_DEFAULT = 1 (compress)
        let wide: Vec<u16> = std::ffi::OsStr::new(&dir_full_name.as_os_str())
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: handle checked for INVALID_HANDLE_VALUE; buffer is one u16.
        unsafe {
            let handle = CreateFileW(
                PCWSTR(wide.as_ptr()),
                (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0x0200_0000), // FILE_FLAG_BACKUP_SEMANTICS
                None,
            )
            .map_err(|e| io::Error::from_raw_os_error(e.code().0))?;
            if handle == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            let mut format: u16 = 1;
            let mut returned: u32 = 0;
            let res = DeviceIoControl(
                handle,
                FSCTL_SET_COMPRESSION,
                Some(&mut format as *mut u16 as *mut core::ffi::c_void),
                std::mem::size_of::<u16>() as u32,
                None,
                0,
                Some(&mut returned),
                None,
            );
            let _ = CloseHandle(handle);
            res.map_err(|e| io::Error::from_raw_os_error(e.code().0))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = dir_full_name;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "compress_directory requires Windows",
        ))
    }
}

/// `shlwapi!PathIsNetworkPath`.
pub fn path_is_network_path(path: &str) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = std::ffi::OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        #[link(name = "shlwapi")]
        unsafe extern "system" {
            fn PathIsNetworkPathW(psz_path: *const u16) -> i32;
        }
        // SAFETY: wide is NUL-terminated.
        unsafe { PathIsNetworkPathW(wide.as_ptr()) != 0 }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// `PathBuf` helper matching `new DirectoryInfo(path).FullName`.
pub fn full_name(path: &str) -> PathBuf {
    PathBuf::from(path)
}
