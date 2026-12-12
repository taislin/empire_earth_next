//! Model-backed settings shared by the LAN and Internet lobby screens.

use crate::prefsobj::EeWonPrefsFlag as Flag;

pub(crate) fn set(flag: Flag, checked: bool) {
    use crate::eesound::res_sound;
    use crate::resource::EeWonLobbyRes as R;
    use ee_won_core::sound::SoundCall as SC;
    crate::persistobj::game_num(crate::persistobj::EeWonPersistCall::ChangeFlag, flag as i64, i64::from(checked));
    match flag {
        Flag::LobbyMusic => {
            res_sound(R::LobbyGlobal_LobbyMusic_Sound, if checked { SC::Resume } else { SC::Stop }, 0);
        }
        Flag::LobbySoundEffects => {
            res_sound(R::LobbyGlobal_ButtonClick_Sound, SC::SetMuted, isize::from(!checked));
            if !checked {
                res_sound(R::LobbyGlobal_SierraLogon_Sound, SC::Stop, 0);
            }
        }
        _ => {}
    }
}

/// LobbyOptionsCtrl's `GetConnectionSpeed`: the speed value (5, 15, .., 55) of a combo box entry.
pub(crate) fn connection_speed(selection: i32) -> i32 {
    match selection {
        i32::MIN..=0 => 5,
        1 => 15,
        2 => 25,
        3 => 35,
        4 => 45,
        _ => 55,
    }
}

/// LobbyOptionsCtrl's `GetConnectionSpeedIndex`: the combo box entry of a saved speed.
pub(crate) fn connection_speed_index(speed: i32) -> i32 {
    let mut i = 1;
    while i < 6 {
        if connection_speed(i) > speed {
            break;
        }
        i += 1;
    }
    i - 1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_connection_speeds_and_their_entries() {
        let speeds: Vec<i32> = (-2..8).map(connection_speed).collect();
        assert_eq!(speeds, [5, 5, 5, 15, 25, 35, 45, 55, 55, 55]);
        assert_eq!(connection_speed_index(4), 0);
        assert_eq!(connection_speed_index(5), 0);
        assert_eq!(connection_speed_index(15), 1);
        assert_eq!(connection_speed_index(54), 4);
        assert_eq!(connection_speed_index(55), 5);
        assert_eq!(connection_speed_index(1000), 5);
    }
}
