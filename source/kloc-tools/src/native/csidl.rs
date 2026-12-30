//! Port of `Klocman.Native.CSIDL` (C# `Native/CSIDL.cs`).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Csidl {
    Appdata = 0x1a,
    CdburnArea = 0x3b,
    CommonAdmintools = 0x2f,
    CommonAppdata = 0x23,
    CommonDesktopdirectory = 0x19,
    CommonDocuments = 0x2e,
    CommonFavorites = 0x1f,
    CommonMusic = 0x35,
    CommonPictures = 0x36,
    CommonStartmenu = 0x16,
    CommonPrograms = 0x17,
    CommonStartup = 0x18,
    CommonTemplates = 0x2d,
    CommonVideo = 0x37,
    Cookies = 0x21,
    Desktopdirectory = 0x10,
    Favorites = 0x06,
    Fonts = 0x14,
    History = 0x22,
    LocalAppdata = 0x1c,
    Personal = 0x05,
    Mymusic = 0x0d,
    Mypictures = 0x27,
    Nethood = 0x13,
    Prinwhole = 0x1b,
    Profile = 0x28,
    ProgramFiles = 0x26,
    ProgramFilesCommon = 0x2b,
    Recent = 0x08,
    Sendto = 0x09,
    Startmenu = 0x0b,
    Programs = 0x02,
    Startup = 0x07,
    System = 0x25,
    Templates = 0x15,
    InternetCache = 0x20,
    Windows = 0x24,
}

impl Csidl {
    /// C# enum name, as `ToString()` would return.
    pub fn name(self) -> &'static str {
        match self {
            Csidl::Appdata => "CSIDL_APPDATA",
            Csidl::CdburnArea => "CSIDL_CDBURN_AREA",
            Csidl::CommonAdmintools => "CSIDL_COMMON_ADMINTOOLS",
            Csidl::CommonAppdata => "CSIDL_COMMON_APPDATA",
            Csidl::CommonDesktopdirectory => "CSIDL_COMMON_DESKTOPDIRECTORY",
            Csidl::CommonDocuments => "CSIDL_COMMON_DOCUMENTS",
            Csidl::CommonFavorites => "CSIDL_COMMON_FAVORITES",
            Csidl::CommonMusic => "CSIDL_COMMON_MUSIC",
            Csidl::CommonPictures => "CSIDL_COMMON_PICTURES",
            Csidl::CommonStartmenu => "CSIDL_COMMON_STARTMENU",
            Csidl::CommonPrograms => "CSIDL_COMMON_PROGRAMS",
            Csidl::CommonStartup => "CSIDL_COMMON_STARTUP",
            Csidl::CommonTemplates => "CSIDL_COMMON_TEMPLATES",
            Csidl::CommonVideo => "CSIDL_COMMON_VIDEO",
            Csidl::Cookies => "CSIDL_COOKIES",
            Csidl::Desktopdirectory => "CSIDL_DESKTOPDIRECTORY",
            Csidl::Favorites => "CSIDL_FAVORITES",
            Csidl::Fonts => "CSIDL_FONTS",
            Csidl::History => "CSIDL_HISTORY",
            Csidl::LocalAppdata => "CSIDL_LOCAL_APPDATA",
            Csidl::Personal => "CSIDL_PERSONAL",
            Csidl::Mymusic => "CSIDL_MYMUSIC",
            Csidl::Mypictures => "CSIDL_MYPICTURES",
            Csidl::Nethood => "CSIDL_NETHOOD",
            Csidl::Prinwhole => "CSIDL_PRINTHOOD",
            Csidl::Profile => "CSIDL_PROFILE",
            Csidl::ProgramFiles => "CSIDL_PROGRAM_FILES",
            Csidl::ProgramFilesCommon => "CSIDL_PROGRAM_FILES_COMMON",
            Csidl::Recent => "CSIDL_RECENT",
            Csidl::Sendto => "CSIDL_SENDTO",
            Csidl::Startmenu => "CSIDL_STARTMENU",
            Csidl::Programs => "CSIDL_PROGRAMS",
            Csidl::Startup => "CSIDL_STARTUP",
            Csidl::System => "CSIDL_SYSTEM",
            Csidl::Templates => "CSIDL_TEMPLATES",
            Csidl::InternetCache => "CSIDL_INTERNET_CACHE",
            Csidl::Windows => "CSIDL_WINDOWS",
        }
    }

    pub fn from_value(v: i32) -> Option<Self> {
        for c in Self::ALL {
            if *c as i32 == v {
                return Some(*c);
            }
        }
        None
    }

    pub const ALL: &'static [Csidl] = &[
        Csidl::Appdata,
        Csidl::CdburnArea,
        Csidl::CommonAdmintools,
        Csidl::CommonAppdata,
        Csidl::CommonDesktopdirectory,
        Csidl::CommonDocuments,
        Csidl::CommonFavorites,
        Csidl::CommonMusic,
        Csidl::CommonPictures,
        Csidl::CommonStartmenu,
        Csidl::CommonPrograms,
        Csidl::CommonStartup,
        Csidl::CommonTemplates,
        Csidl::CommonVideo,
        Csidl::Cookies,
        Csidl::Desktopdirectory,
        Csidl::Favorites,
        Csidl::Fonts,
        Csidl::History,
        Csidl::LocalAppdata,
        Csidl::Personal,
        Csidl::Mymusic,
        Csidl::Mypictures,
        Csidl::Nethood,
        Csidl::Prinwhole,
        Csidl::Profile,
        Csidl::ProgramFiles,
        Csidl::ProgramFilesCommon,
        Csidl::Recent,
        Csidl::Sendto,
        Csidl::Startmenu,
        Csidl::Programs,
        Csidl::Startup,
        Csidl::System,
        Csidl::Templates,
        Csidl::InternetCache,
        Csidl::Windows,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cs() {
        assert_eq!(Csidl::Windows as i32, 0x24);
        assert_eq!(Csidl::ProgramFiles as i32, 0x26);
        assert_eq!(Csidl::from_value(0x1a), Some(Csidl::Appdata));
        assert_eq!(Csidl::from_value(0x99), None);
        assert_eq!(Csidl::Prinwhole.name(), "CSIDL_PRINTHOOD");
    }
}
