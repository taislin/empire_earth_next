//! AI commands use game messages or an immediate stance update. Keep values on the stack so a Lua
//! budget error never skips a destructor.

use crate::message_ids::EEMessageID;

/// Issue the same synchronous messages used by human players. Lua bindings
/// use a fresh stateless executor per call, without keeping a game borrow.
pub trait CommandExecutor {
    /// Diplomacy applies directly without borrowing a human network slot.
    fn set_diplomacy(&self, order: crate::units::player_diplomacy::WorldStance);
    fn execute(
        &self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        message: &Message,
        slot: u8,
        shared: &crate::world::game_hooks::SharedWorld,
    );
}

/// The slot id a computer player answers to while its order runs.
pub(super) const BORROWED_SLOT: u8 = 0xfd;

/// GetPlayerBySlot picks the first match, even when a later player borrowed the slot.
pub(super) fn owns_slot(me: u64, mut players: impl Iterator<Item = (u64, u8)>) -> bool {
    players.find(|&(_, slot)| slot == BORROWED_SLOT).is_some_and(|(player, _)| player == me)
}

/// How an AI binding supplies the sender of an ordinary network message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Execution {
    /// Borrow the slot, verify it resolves to the issuer, then clear the selection.
    Selection,
    /// Dispatch without changing a player's slot.
    AsIs,
    /// Borrow the slot without an ownership check.
    Borrowed,
    /// Verify the borrowed slot and leave the selection intact.
    BorrowedChecked,
}

/// Save only the slot and installed player index across the message.
/// The player's active group can change while the message executes.
pub(super) struct CommandSlot<'t> {
    /// Only checked orders have to resolve their sender in the published roster.
    pub roster: Option<crate::world::WorldView<'t>>,
    pub player: u64,
    pub mode: Execution,
}

pub(super) struct RestoreSlot {
    saved: Option<(crate::ids::PlayerId, u8)>,
    selection: Option<u64>,
}

impl CommandSlot<'_> {
    pub(super) fn borrow_in(self, world: &mut crate::World) -> (RestoreSlot, bool) {
        let saved = world.player_id_of_addr(self.player as usize).and_then(|id| {
            let p = world.player_mut(id)?;
            Some((id, std::mem::replace(&mut p.rts.mSlot, BORROWED_SLOT)))
        });
        let selection = (self.mode == Execution::Selection).then_some(self.player);
        let accepted = self.mode == Execution::Borrowed
            || self.roster.is_some_and(|header| {
                owns_slot(
                    self.player,
                    (1..header.num_players()).filter_map(|i| header.player(i as usize)).map(|p| (p.handle(), p.slot())),
                )
            });
        (RestoreSlot { saved, selection }, accepted)
    }
}

impl RestoreSlot {
    pub(super) fn restore_in(
        self,
        world: &mut crate::World,
    ) -> Option<crate::units::player_objects::SelectedGroupHandle> {
        if let Some((id, slot)) = self.saved {
            if let Some(p) = world.player_mut(id) {
                p.rts.mSlot = slot;
            }
        }
        Some(world.player_by_handle(self.selection?)?.objects.mActiveGroup)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    I(i64),
    F(f32),
    P(f32, f32),
}

#[derive(Clone, Copy, Debug)]
pub struct Message {
    pub(super) mode: Execution,
    pub kind: u8,
    count: usize,
    values: [Value; 8],
}
impl Message {
    pub fn values(&self) -> &[Value] {
        &self.values[..self.count]
    }
}

pub(super) fn message(id: EEMessageID, mode: Execution, values: &[Value]) -> Message {
    let mut args = [Value::I(0); 8];
    args[..values.len()].copy_from_slice(values);
    let kind = id as u8;
    Message { kind, mode, count: values.len(), values: args }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_restores_slot_and_refreshes_selection_only_for_selection_mode() {
        let mut world = crate::World::new();
        let mut p = Box::new(crate::world::Player::new());
        p.rts.mSlot = 5;
        let player = p.as_handle();
        let id = crate::ids::PlayerId::new(1).unwrap();
        world.set_player(id, p);
        let (restore, allowed) = CommandSlot { roster: None, player, mode: Execution::Borrowed }.borrow_in(&mut world);
        assert!(allowed);
        assert_eq!(world.player(id).unwrap().rts.mSlot, BORROWED_SLOT);
        assert!(restore.restore_in(&mut world).is_none());
        assert_eq!(world.player(id).unwrap().rts.mSlot, 5);
        let restore = RestoreSlot { saved: Some((id, 5)), selection: Some(player) };
        world.player_mut(id).unwrap().objects.mActiveGroup =
            crate::units::player_objects::SelectedGroupHandle::from_raw(14);
        assert_eq!(restore.restore_in(&mut world).unwrap().raw(), 14);
    }

    #[test]
    fn ai_commands_keep_the_original_wire_ids() {
        let kinds = [
            EEMessageID::kMessagePathTo,
            EEMessageID::kMessageAttackUnit,
            EEMessageID::kMessageAttackGround,
            EEMessageID::kMessageGatherResource,
            EEMessageID::kMessageBuildUnit,
            EEMessageID::kMessageRepairUnit,
            EEMessageID::kMessageLoadGarrison,
            EEMessageID::kMessageLoadTransport,
            EEMessageID::kMessageUnloadTransport,
            EEMessageID::kMessageResearchTechnology,
            EEMessageID::kMessageSetUnitBehavior,
            EEMessageID::kMessageStopActiveGroup,
            EEMessageID::kMessageExplore,
            EEMessageID::kMessageKillUnit,
            EEMessageID::kMessageHealUnit,
            EEMessageID::kMessageSetRallyGoal,
            EEMessageID::kMessageRemoveTechnology,
            EEMessageID::kMessageChangeFormation,
            EEMessageID::kMessagePackUnpack,
            EEMessageID::kMessageDropoffResource,
            EEMessageID::kMessageReplantFarms,
            EEMessageID::kMessageSmartFarmers,
            EEMessageID::kMessageCastCalamity,
            EEMessageID::kMessageAddPatrolPoint,
            EEMessageID::kMessageLockUnlock,
            EEMessageID::kMessageBuildWall,
            EEMessageID::kMessageImproveUnit,
            EEMessageID::kMessageHackANewUnit,
            EEMessageID::kMessageBuildGate,
            EEMessageID::kMessageExchangeResources,
        ];
        assert_eq!(
            kinds.map(|kind| message(kind, Execution::Selection, &[]).kind),
            [
                0x4d, 0x4c, 0x9f, 0x51, 0x56, 0x57, 0x7b, 0x67, 0x68, 0x52, 0x9e, 0x8a, 0x79, 0x5c, 0x92, 0x66, 0x53,
                0x78, 0xab, 0x61, 0x81, 0x8f, 0x75, 0x72, 0x8c, 0x59, 0x77, 0x6b, 0x86, 0xae
            ]
        );
    }

    #[test]
    fn borrowed_slot_must_resolve_to_the_issuing_player() {
        let players = [(4, 2), (7, BORROWED_SLOT), (8, BORROWED_SLOT)];
        assert!(owns_slot(7, players.into_iter()));
        assert!(!owns_slot(8, players.into_iter()));
        assert!(!owns_slot(4, players[..1].iter().copied()));
    }

    #[test]
    fn execution_mode_is_local_to_the_sender_not_part_of_the_wire_record() {
        let args = [Value::I(2), Value::I(1), Value::I(0)];
        for mode in [Execution::AsIs, Execution::Borrowed, Execution::BorrowedChecked, Execution::Selection] {
            let order = message(EEMessageID::kMessageExchangeResources, mode, &args);
            assert_eq!(order.mode, mode);
            assert_eq!(order.kind, 0xae);
            assert_eq!(order.values(), args);
        }
    }

    #[test]
    fn typed_arguments_keep_order_and_only_requested_values() {
        let args = [Value::P(1.5, -2.0), Value::I(-1), Value::F(0.25)];
        let cmd = message(EEMessageID::kMessageAttackGround, Execution::Borrowed, &args);
        assert_eq!(cmd.mode, Execution::Borrowed);
        assert_eq!(cmd.kind, 0x9f);
        assert_eq!(cmd.values(), &args);
        let empty = message(EEMessageID::kMessageStopActiveGroup, Execution::Selection, &[]);
        assert!(empty.values().is_empty());
        assert_eq!(empty.kind, 0x8a);
    }
}
