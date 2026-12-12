//! Rotate placement ghosts or selected editor units.
use crate::screens::game_cpp::Cpp;

/// `EEShellRotate`: the ghosts or the editor's selected units that can turn, turned to `angle`.
pub(crate) fn rotate<C: Cpp + ?Sized>(c: &mut C, angle: f32) {
    if c.sh_ghost_count() > 0 {
        c.sh_ghosts_enter();
        for i in 0..c.sh_ghost_count() {
            if !c.sh_ghost_turns(i) {
                continue;
            }
            c.sh_tr_from_ghost(i);
            c.sh_tr_orient(angle);
            c.sh_tr_to_ghost(i);
        }
        c.sh_ghosts_leave();
        return;
    }
    for i in 0..c.sh_editor_selected_count() {
        let unit = c.sh_editor_selected(i);
        if !c.sh_unit_has_complex(unit) || !c.sh_unit_turns(unit) {
            continue;
        }
        c.sh_tr_from_unit(unit);
        c.sh_tr_orient(angle);
        c.sh_tr_to_unit(unit);
    }
}

#[cfg(test)]
#[path = "shell_calls_tests.rs"]
mod tests;
