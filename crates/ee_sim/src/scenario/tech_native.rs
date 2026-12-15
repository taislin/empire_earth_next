//! Scenario technology prerequisites, evaluated from the active player's records.
use crate::tech::nodes::ScenarioPrerequisite;
use crate::units::{player::PlayerQuery, player_units::Roster};

#[cfg(not(test))]
pub(super) fn technology_available_in(
    scene: super::world_views::ScenarioContext<'_>,
    player: i32,
    technology: i32,
) -> bool {
    (0..17).contains(&player)
        && scene.inspect_or_global(|w| {
            let handle = scene.player(player as usize).unwrap_or_else(|| Roster::Slot(player as usize).resolve(w));
            ScenarioPrerequisite(technology).read(w, handle)
        })
}

#[cfg(test)]
pub(super) fn technology_available(player: i32, technology: i32) -> bool {
    (0..17).contains(&player) && ScenarioPrerequisite(technology).query(Roster::Slot(player as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_ignores_research_only_after_checking_the_prerequisite() {
        let mut world = crate::World::new();
        let slot = crate::ids::PlayerId::new(1).unwrap();
        let mut player = Box::new(crate::world::Player::new());
        let s = world.tech_mut();
        let tree = s.new_tree();
        player.objects.mTechnologies = Some(tree);
        let epoch = s.new_node(true);
        s.tree_fields_mut(tree).epochs_mut().push(epoch);
        let data = s.new_data();
        s.data_mut(data).unwrap().fields.mID = 0;
        s.fields_mut(epoch).mData = Some(data);
        s.fields_mut(epoch).mTree = Some(tree);
        world.set_player(slot, player);
        let handle = world.player_handle(slot);
        for makes_unit in [false, true] {
            world.tech_mut().data_mut(data).unwrap().fields.mMakesUnit = makes_unit;
            for researched in [false, true] {
                world.tech_mut().fields_mut(epoch).mIsResearched = researched;
                for allowed in [false, true] {
                    world.tech_mut().fields_mut(epoch).mIsAvailable = allowed;
                    let available = ScenarioPrerequisite(0).read(&world, handle);
                    assert_eq!(available, (makes_unit || researched) && allowed);
                    assert_eq!(world.tech().fields(epoch).mIsResearched, researched);
                }
            }
        }
        assert!(!ScenarioPrerequisite(1001).read(&world, handle));
    }

    #[test]
    fn missing_player_has_no_tree() {
        assert!(!technology_available(-1, 4));
    }
}
