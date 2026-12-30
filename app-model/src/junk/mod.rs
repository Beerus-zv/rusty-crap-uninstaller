//! Port of `UninstallTools/Junk/*` data model: confidence, containers and the
//! junk creator interface. Concrete creators and the manager live in `engine`.

pub mod confidence;
pub mod containers;

use std::fmt::Debug;
use std::sync::Arc;

use crate::entry::ApplicationUninstallerEntry;
use containers::IJunkResult;

/// `IJunkCreator`.
pub trait IJunkCreator: Debug + Send + Sync {
    /// `Setup(ICollection<ApplicationUninstallerEntry>)`.
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]);
    /// `FindJunk(ApplicationUninstallerEntry)`. The target is shared so junk
    /// results can keep a reference to the same entry instance (grouping in
    /// `JunkManager.RemoveDuplicates` relies on reference identity).
    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>>;
    /// `CategoryName`.
    fn category_name(&self) -> String;
}
