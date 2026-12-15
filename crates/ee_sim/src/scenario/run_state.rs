//! State owned by one scenario effect. Nested effects have separate transforms,
//! camera points, groups and pending unit lists.

// the record keeps the C++ member names
#![allow(non_snake_case)]

use std::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeTransformation};

use crate::units::group_obj::EeUnitsGroup;

/// The run's values (`EESMEffectRun`'s second base): the calamity's point, the camera move's end and start, the task
/// placement's point, the unit's transformation and the terrain's roll and pitch, the facing's transformation and
/// point, the ground's transformation, Create Units' location and transformation; the group, found units and held unit.
#[derive(Debug, PartialEq)]
pub struct EeScenarioRunState {
    pub mPoint: Ge3DPoint,
    pub mEnd: Ge3DPoint,
    pub mStart: Ge3DPoint,
    pub mPlace: Ge2DPoint,
    pub mTransformation: GeTransformation,
    pub mRoll: f32,
    pub mPitch: f32,
    pub mFace: GeTransformation,
    pub mGround: GeTransformation,
    pub mCreateLocation: Ge2DPoint,
    pub mCreateTransform: GeTransformation,
    /// Active group for the current task.
    pub mGroup: *mut EeUnitsGroup,
    /// The calamity's class.
    pub mCalamity: u64,
    /// The load goal may be reused from the target unit.
    pub mGoal: u64,
    pub mGroupGoal: u64,
    pub mUnitGoal: u64,
    /// the run's Rust lists (allocated lazily on first use)
    lists: Option<Box<EeScenarioRunLists>>,
}

/// The run's lists (were EESMEffectRun's std::vectors): the units Create Units made (their ids), the
/// load goal's units and the ones its transport refused
/// (`EEComplexUnit*`s).
#[derive(Debug, Default, PartialEq)]
pub struct EeScenarioRunLists {
    pub created: Vec<u32>,
    pub load: Vec<u64>,
    pub rejected: Vec<u64>,
    pub node_ids: Vec<i32>,
    pub calamities: Vec<i32>,
}

impl EeScenarioRunState {
    /// The run's lists, made at their first use.
    pub fn lists(&mut self) -> &mut EeScenarioRunLists {
        self.lists.get_or_insert_with(Box::default)
    }
}

impl Default for EeScenarioRunState {
    /// The C++ members' defaults: the points 0, the transformations the identity.
    fn default() -> Self {
        let i = GeTransformation::IDENTITY;
        let p = Ge3DPoint::default();
        EeScenarioRunState {
            mPoint: p,
            mEnd: p,
            mStart: p,
            mPlace: Ge2DPoint::default(),
            mTransformation: i,
            mRoll: 0.0,
            mPitch: 0.0,
            mFace: i,
            mGround: i,
            mCreateLocation: Ge2DPoint::default(),
            mCreateTransform: i,
            mGroup: std::ptr::null_mut(),
            mCalamity: 0,
            mGoal: 0,
            mGroupGoal: 0,
            mUnitGoal: 0,
            lists: None,
        }
    }
}

/// A new run's values (`EESMEffectRun`'s constructor).
pub fn ee_scenario_run_state_new() -> EeScenarioRunState {
    EeScenarioRunState::default()
}

/// Temporary values owned by one invocation of an effect.
pub struct EeScenarioRun {
    pub ctx: crate::scenario::entry::EeScenarioHostContext,
    pub state: EeScenarioRunState,
    pub text: crate::wide_text::WideText,
    pub wall_pieces: Vec<u64>,
}

impl EeScenarioRun {
    /// Creates a new effect run for `effect`.
    pub fn new(effect: *mut c_void) -> Self {
        Self {
            ctx: crate::scenario::entry::EeScenarioHostContext { effect, ..Default::default() },
            state: ee_scenario_run_state_new(),
            text: crate::wide_text::WideText::new(),
            wall_pieces: Vec::new(),
        }
    }
}

impl Drop for EeScenarioRun {
    fn drop(&mut self) {
        crate::scenario::elements::free_wide(&mut self.text);
    }
}

impl EeScenarioRunState {
    pub(super) fn reset_ground(&mut self) {
        self.mGround = GeTransformation::IDENTITY;
        for row in 0..3 {
            self.mGround.m[row][3] = self.mTransformation.m[row][3];
        }
    }
    pub(super) fn set_camera_point(&mut self, start: bool, point: Ge3DPoint) {
        if start {
            self.mStart = point;
        } else {
            self.mEnd = point;
        }
    }
}

#[test]
fn ground_copies_translation_only_and_preserves_float_bits() {
    let mut state = EeScenarioRunState::default();
    let x = f32::from_bits(0x7fc0_1234);
    state.mGround.m[0][0] = 5.0;
    state.mTransformation.m[0][0] = -2.0;
    state.mTransformation.m[0][3] = x;
    state.mTransformation.m[1][3] = -0.0;
    state.mTransformation.m[2][3] = 9.0;
    state.reset_ground();
    assert_eq!(state.mGround.m[0][0], 1.0);
    assert_eq!(state.mGround.m[0][3].to_bits(), x.to_bits());
    assert_eq!(state.mGround.m[1][3].to_bits(), (-0.0f32).to_bits());
    assert_eq!(state.mGround.m[2][3], 9.0);
    state.set_camera_point(true, Ge3DPoint { x: 1., y: 2., z: 3. });
    state.set_camera_point(false, Ge3DPoint { x: 4., y: 5., z: 6. });
    assert_eq!((state.mStart.z, state.mEnd.x), (3., 4.));
}
