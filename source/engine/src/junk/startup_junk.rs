//! Port of `UninstallTools/Junk/Finders/Misc/StartupJunk.cs`.

use std::sync::Arc;

use app_model::entry::ApplicationUninstallerEntry;
use app_model::junk::containers::IJunkResult;
use app_model::junk::IJunkCreator;
use app_model::localisation;

use crate::junk::StartupJunkNode;
use crate::startup;

/// `StartupJunk`.
#[derive(Debug, Default)]
pub struct StartupJunk;

impl IJunkCreator for StartupJunk {
    fn setup(&self, _all_uninstallers: &[ApplicationUninstallerEntry]) {}

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let source: Arc<dyn IJunkCreator> = Arc::new(StartupJunk);
        target
            .startup_entries
            .iter()
            .filter(|x| startup::entry_still_exists(x))
            .map(|x| {
                Arc::new(StartupJunkNode::new(
                    x.clone(),
                    Some(target.clone()),
                    source.clone(),
                )) as Arc<dyn IJunkResult>
            })
            .collect()
    }

    fn category_name(&self) -> String {
        localisation::JUNK_STARTUP_GROUP_NAME.to_string()
    }
}
