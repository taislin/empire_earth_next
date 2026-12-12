//! The records C++ classes derive from or embed (the data records pass, docs/progress/headers.md "How to add a
//! record"). Their C declarations, and those of the types they name, go to `include/rust/game/records.h`
//! (xtask split.rs), a header that declares no function, so a class header that includes only it is not rebuilt
//! by a change to a function. A record is listed here by a `pub use` of its definition, or defined here.

pub use crate::app::ambient::{EeAppAmbientCounts, EeAppAmbientFields, EeAppAmbientSoundFields};
pub use crate::app::camera::EeAppCameraFields;
pub use crate::app::settings::EeAppSettingsFields;
pub use crate::gamecpp::db_media::{
    EeGameAnimal, EeGameAnimalMembers, EeGameButton, EeGameButtonMembers, EeGameCliff, EeGameCliffMembers,
    EeGameTerrain, EeGameTerrainColor, EeGameTerrainMembers,
};
pub use crate::gamecpp::mrecord::EeGamecppMRecord;
pub use crate::gamecpp::persist_parts::EeGameSaveHeaderFields;
pub use crate::physics::{EePhysicsMembers, EePhysicsObject};
pub use crate::preload_media::{EeGameSound, EeGameSoundMembers};
pub use crate::rts::graphics::EeRtsGraphicsFields;
pub use crate::rts::minimap::EeRtsMiniMapFields;
pub use crate::rts::mouse::EeRtsMouseFields;
pub use crate::rts::physics::EeRtsPhysicsFields;
pub use crate::screens::form_managers::{EeScreensCampaignForm, EeScreensSciForm};
pub use crate::screens::game_actions::EeScreensGaFields;
pub use crate::screens::hud_direct::EeScreensFormCallObjects;
pub use crate::screens::hud_fields::{
    EeScreensManagerCallObjects, EeScreensSciFormFields, EeScreensStatusBoxCallObjects,
};
pub use crate::screens::main_form_fields::{
    EeScreensMainFormFields, EeScreensMainFormObjects, EeScreensMainGroupFields, EeScreensStatusBoxFields,
};
pub use crate::screens::ui_objects::{EeScreensUiManagerFields, EeScreensUserInterfaceFields};
