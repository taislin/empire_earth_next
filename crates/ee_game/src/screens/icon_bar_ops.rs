//! Commands and reads used by the HUD's unit icon bar.

use super::main_form::{EE_SCREENS_MF_SOUND_BUTTON1, EE_SCREENS_MF_SOUND_BUTTON2};
use crate::screens::game_cpp::Cpp;
use crate::screens::icon_bar::*;

/// Keep both click samples resident while the game form is open.
pub(crate) fn sounds(c: &mut impl Cpp, load: bool) {
    for id in [EE_SCREENS_MF_SOUND_BUTTON1, EE_SCREENS_MF_SOUND_BUTTON2] {
        let sound = c.sound_object(id as u32);
        if sound != 0 {
            if load {
                c.sound_load_media(sound);
            } else {
                c.sound_unload_media(sound);
            }
        }
    }
}

pub(crate) fn op(c: &mut impl Cpp, op: u32, a: i64, b: i64) -> Option<i64> {
    let handle = a as usize;
    Some(match op {
        EE_SCREENS_IB_OP_CLASS => {
            let transport = if c.ib_class_transport(handle) { EE_SCREENS_IB_CLASS_TRANSPORT } else { 0 };
            let air_base = if c.ib_class_air_base(handle) { EE_SCREENS_IB_CLASS_AIR_BASE } else { 0 };
            let bomber = if c.ib_class_paratrooper_bomber(handle) { EE_SCREENS_IB_CLASS_PARATROOPER_BOMBER } else { 0 };
            transport | air_base | bomber | c.ib_class_family(handle) << 8
        }
        EE_SCREENS_IB_OP_QUEUED_GOAL => c.ib_queued_goal(handle, b as u32 as u64) as i64,
        EE_SCREENS_IB_OP_NO_GOALS => (c.ib_goals_empty(handle) || c.ib_goal_front_none(handle)) as i64,
        // a: the ids (int32s), b: their count
        EE_SCREENS_IB_OP_SELECT_THESE => {
            let message = c.ib_select_these(handle, b as u64);
            c.ib_send(message);
            0
        }
        EE_SCREENS_IB_OP_SOUND => {
            c.mf_play_sound(if a == 0 { EE_SCREENS_MF_SOUND_BUTTON1 } else { EE_SCREENS_MF_SOUND_BUTTON2 });
            0
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn hud_plays_the_same_sounds_without_reading_control_slots() {
        let mut fake = Fake::default();
        for sound in [0, 1] {
            assert_eq!(op(&mut fake, EE_SCREENS_IB_OP_SOUND, sound, 0), Some(0));
        }
        assert_eq!(fake.calls(), "mf_play_sound(519)\nmf_play_sound(520)");
    }

    #[test]
    fn legacy_drawing_does_not_touch_icon_slots() {
        let mut fake = Fake::default();
        for cmd in [EE_SCREENS_IB_OP_ICON, EE_SCREENS_IB_OP_FRAME, EE_SCREENS_IB_OP_LINE, EE_SCREENS_IB_OP_RHOMBUS, 999]
        {
            assert_eq!(op(&mut fake, cmd, 9, 0), None);
        }
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn click_samples_follow_the_game_form_and_skip_missing_media() {
        let mut fake = Fake::default();
        fake.answer("sound_object", &[0, 7, 0, 7]);
        sounds(&mut fake, true);
        op(&mut fake, EE_SCREENS_IB_OP_SOUND, 1, 0);
        sounds(&mut fake, false);
        assert_eq!(fake.calls(), "sound_object(519)\nsound_object(520)\nsound_load_media(7)\nmf_play_sound(520)\nsound_object(519)\nsound_object(520)\nsound_unload_media(7)");
    }

    #[test]
    fn the_class_flags_and_family() {
        let mut fake = Fake::default();
        fake.answer("ib_class_air_base", &[1]).answer("ib_class_family", &[3]);
        let r = op(&mut fake, EE_SCREENS_IB_OP_CLASS, 5, 0);
        assert_eq!(r, Some(EE_SCREENS_IB_CLASS_AIR_BASE | 3 << 8));
    }

    #[test]
    fn no_goals_stops_at_an_empty_queue() {
        let mut fake = Fake::default();
        fake.answer("ib_goals_empty", &[1]);
        assert_eq!(op(&mut fake, EE_SCREENS_IB_OP_NO_GOALS, 5, 0), Some(1));
        assert_eq!(fake.calls(), "ib_goals_empty(5)");
    }
}
