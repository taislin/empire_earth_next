//! Player effects recurse through the host for each resource to preserve capture order.

use crate::scenario::host::{Host, ScenarioRead};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerChange {
    SetAttribute(u32, i32, i32),
    Resource(usize, i32),
    ShareBonus(i32),
    /// A saved game replays this population cap through a copy of the current effect.
    PendingPopulation(u32, u32),
    Difficulty(i32),
    Variable(usize, u32),
    Tribute(usize, u32),
    AddTribute(i32, i32, i32),
    StatisticAdd(i32, i32),
    StatisticSet(i32, i32),
    MiningLimit(i32),
}

/// The value modes (`kSMValueMode*`).
const MODE_EXACTLY: i32 = 0;
const MODE_DECREASE: i32 = 2;

/// The tribute attributes (21..30): the `mTributes` index, the direction (0 sent, 1 received), the resource.
fn tribute(attribute: u32) -> (i64, i64, i64) {
    let k = (attribute - 21) as i64;
    let direction = k % 2;
    // food, wood, stone, gold, iron
    let resource = 2 + k / 2;
    (direction * 5 + resource - 2, direction, resource)
}

/// `EESMEffect::SetPlayerAttribute(player, attribute, mode, amount)`.
pub fn set_player_attribute<H: Host>(h: &mut H, player: i32, attribute: u32, mode: i32, amount: i32) {
    let mut a = amount;
    if mode == MODE_DECREASE {
        a = a.wrapping_neg();
    }
    let p = player;
    if h.read(ScenarioRead::PlayerExists(p)) == 0 {
        return;
    }
    let exact = mode == MODE_EXACTLY;
    // a field set to the amount, or raised by it (wrapping as the C++ `long`)
    let level = |old: i32| if exact { a } else { old.wrapping_add(a) };
    match attribute {
        0 => {
            let resource = h.read(ScenarioRead::Random(2, 6));
            h.change_player(player, PlayerChange::SetAttribute(resource as u32, mode, amount));
        }
        1 => {
            for resource in 2_i32..7 {
                h.change_player(player, PlayerChange::SetAttribute(resource as u32, mode, amount));
            }
        }
        2..=6 => {
            // stone, gold, wood, food, iron (kResource*)
            let index = [4, 5, 3, 2, 6][(attribute - 2) as usize];
            let old = h.read(ScenarioRead::Resource(p, index)) as i32;
            h.change_player(player, PlayerChange::Resource(index as usize, level(old)));
        }
        7 | 9 => {}
        8 => {
            let world = h.read(ScenarioRead::WorldPopulationLimit) as i32;
            let limit = if exact {
                a.wrapping_sub(world)
            } else {
                (h.read(ScenarioRead::ShareBonus(p)) as i32).wrapping_add(a)
            };
            h.change_player(player, PlayerChange::ShareBonus(limit));
            let id = h.read(ScenarioRead::PlayerId(p)) as u32;
            let world = h.read(ScenarioRead::WorldPopulationLimit) as i32;
            h.change_player(
                player,
                PlayerChange::PendingPopulation(id.wrapping_add(6), world.wrapping_add(limit) as u32),
            );
        }
        10 => {
            let difficulty = h.read(ScenarioRead::ComputerDifficulty(p));
            if difficulty >= 0 {
                let mut v = if exact { a } else { a.wrapping_add(difficulty as u32 as i32) };
                if v >= 3 {
                    v = 2;
                }
                if !exact && v < 0 {
                    v = 0;
                }
                h.change_player(player, PlayerChange::Difficulty(v));
            }
        }
        11..=20 => {
            let index = (attribute - 11) as i32;
            let old = h.read(ScenarioRead::Variable(p, index)) as u32;
            let new = if exact { a as u32 } else { old.wrapping_add(a as u32) };
            h.change_player(player, PlayerChange::Variable(index as usize, new));
        }
        21..=30 => {
            let (index, direction, resource) = tribute(attribute);
            if exact {
                let old = h.read(ScenarioRead::Tribute(p, index as i32)) as u32 as i32;
                let series = if direction == 0 { 0x11 } else { 0x12 };
                h.change_player(player, PlayerChange::StatisticAdd(series, a.wrapping_sub(old)));
                h.change_player(player, PlayerChange::Tribute(index as usize, a as u32));
            } else {
                h.change_player(player, PlayerChange::AddTribute(direction as i32, resource as i32, a));
            }
        }
        _ => {
            if attribute.wrapping_sub(30) < 31 {
                let series = attribute.wrapping_sub(30) as i32;
                h.change_player(
                    player,
                    if exact { PlayerChange::StatisticSet(series, a) } else { PlayerChange::StatisticAdd(series, a) },
                );
            } else if attribute == 61 {
                let old = h.read(ScenarioRead::MiningLimit(p)) as i32;
                h.change_player(player, PlayerChange::MiningLimit(level(old)));
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::scenario::host::Host;
    use std::fmt::Write as _;

    /// The driver's stand-in world (golden_player_attribute.txt, gen_pa_driver.py): player slot 3 (none, a human,
    /// a computer at difficulty 1), the world's population limit 200, a random stream `a + seq % (b - a + 1)`.
    struct Mock {
        exists: bool,
        computer: Option<u32>,
        resources: [i32; 7],
        share: i32,
        variables: [u32; 10],
        tributes: [u32; 10],
        mining: i32,
        seq: u32,
        log: String,
    }

    impl Mock {
        fn new(kind: u32) -> Self {
            Mock {
                exists: kind > 0,
                computer: (kind == 2).then_some(1),
                resources: std::array::from_fn(|i| 1000 + 10 * i as i32),
                share: 5,
                variables: std::array::from_fn(|i| 100 + i as u32),
                tributes: std::array::from_fn(|i| 200 + i as u32),
                mining: 7,
                seq: 0,
                log: String::new(),
            }
        }
        /// The driver's dump (32-bit `%ld` / `%lu`).
        fn dump(&mut self) {
            self.log.push_str(" |");
            for r in self.resources {
                write!(self.log, " {}", r).unwrap();
            }
            write!(self.log, " sb={}", self.share).unwrap();
            if let Some(d) = self.computer {
                write!(self.log, " d={}", d).unwrap();
            }
            self.log.push_str(" v=");
            for v in self.variables {
                write!(self.log, "{},", v).unwrap();
            }
            self.log.push_str(" t=");
            for t in self.tributes {
                write!(self.log, "{},", t).unwrap();
            }
            write!(self.log, " m={}", self.mining).unwrap();
        }
    }

    impl Host for Mock {
        fn read(&mut self, op: ScenarioRead) -> i64 {
            match op {
                ScenarioRead::PlayerExists(a) => (self.exists && a == 3) as i64,
                ScenarioRead::Random(a, b) => {
                    let v = a as i64 + (self.seq % (b - a + 1) as u32) as i64;
                    self.seq += 1;
                    write!(self.log, " Random({a},{b})={v}").unwrap();
                    v
                }
                ScenarioRead::Resource(_a, b) => self.resources[b as usize] as i64,
                ScenarioRead::ComputerDifficulty(_a) => self.computer.map_or(-1, |d| d as i64),
                ScenarioRead::Variable(_a, b) => self.variables[b as usize] as i64,
                ScenarioRead::Tribute(_a, b) => self.tributes[b as usize] as i64,
                ScenarioRead::MiningLimit(_a) => self.mining as i64,
                ScenarioRead::ShareBonus(_a) => self.share as i64,
                ScenarioRead::WorldPopulationLimit => 200,
                ScenarioRead::PlayerId(_a) => 3,
                _ => panic!("read {op:?}"),
            }
        }
        fn change_player(&mut self, player: i32, change: PlayerChange) {
            match change {
                PlayerChange::SetAttribute(b, c, d) => {
                    write!(self.log, " R({},{},{},{})", player, b, c, d).unwrap();
                    set_player_attribute(self, player, b, c, d);
                }
                PlayerChange::Resource(b, c) => self.resources[b] = c,
                PlayerChange::ShareBonus(b) => self.share = b,
                PlayerChange::PendingPopulation(b, c) => write!(self.log, " Pending({},0,{})", b, c).unwrap(),
                PlayerChange::Difficulty(b) => self.computer = Some(b as u32),
                PlayerChange::Variable(b, c) => self.variables[b] = c,
                PlayerChange::Tribute(b, c) => self.tributes[b] = c,
                PlayerChange::AddTribute(b, c, d) => {
                    let i = (b * 5 + c - 2) as usize;
                    self.tributes[i] = self.tributes[i].wrapping_add(d as u32);
                    write!(self.log, " AddTribute({},{},{})", b, c, d).unwrap();
                }
                PlayerChange::StatisticAdd(b, c) => write!(self.log, " StatAdd({},{})", b, c).unwrap(),
                PlayerChange::StatisticSet(b, c) => write!(self.log, " StatSet({},{})", b, c).unwrap(),
                PlayerChange::MiningLimit(b) => self.mining = b,
            }
        }
    }

    /// Every line of the original's driver (3 player kinds x 73 attributes x 4 modes x 9 amounts) again: the same
    /// calls in order and the same numbers after. Where `long` is 64 bits the amounts at the 32-bit limits wrap
    /// differently (as the C++ there): those lines are compared on Windows only.
    #[test]
    fn golden_matches_the_original_body() {
        let golden = include_str!("golden_player_attribute.txt");
        let mut n = 0;
        for line in golden.lines() {
            let (head, want) = line.split_once(':').unwrap();
            let v: Vec<i64> = head.split(' ').map(|x| x.parse().unwrap()).collect();
            let (kind, attribute, mode, amount) = (v[0] as u32, v[1] as u32, v[2] as i32, v[3]);
            if cfg!(not(windows)) && (amount == 2_147_483_647 || amount == -2_147_483_648) {
                continue;
            }
            let mut m = Mock::new(kind);
            set_player_attribute(&mut m, 3, attribute, mode, amount as i32);
            m.dump();
            assert_eq!(m.log, want, "{head}");
            n += 1;
        }
        assert!(n >= 6000, "{n}");
    }
}
