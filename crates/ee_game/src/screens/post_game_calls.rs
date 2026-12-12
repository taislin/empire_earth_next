//! History and player records for the post-game summary, read through the game host.

use crate::screens::game_cpp::Cpp;
use crate::screens::post_game::{EeScreensPgsHistory, EeScreensPgsRecord, EE_SCREENS_TEXT_PGS_CAMPAIGN};

/// The original view reads the first NUL-terminated field of the requested text group.
pub(crate) fn history_text(c: &mut impl Cpp, which: u32, record: u32) -> Vec<u8> {
    use crate::screens::game_view::{EE_SCREENS_VIEW_TEXTS_RECORD, EE_SCREENS_VIEW_TEXTS_WORLD};
    let (group, arg) = if which == EE_SCREENS_TEXT_PGS_CAMPAIGN {
        (EE_SCREENS_VIEW_TEXTS_WORLD, 0)
    } else {
        (EE_SCREENS_VIEW_TEXTS_RECORD, record)
    };
    let mut text = crate::screens::game_view_calls::texts(c, group, arg);
    if let Some(end) = text.iter().position(|&b| b == 0) {
        text.truncate(end);
    }
    text
}

/// The series of the epochs (its points: the epochs reached) and the territory's, the one whose rises count.
const PR_SERIES_EPOCHS: u32 = 12;
const PR_SERIES_TERRITORY: u32 = 0x18;
const PR_SERIES_INCREASES: u32 = 0x0f;

/// `gWorld.mStatistics` as the summary reads it.
pub(crate) fn history<C: Cpp + ?Sized>(c: &mut C) -> EeScreensPgsHistory {
    let mut h = EeScreensPgsHistory {
        records: c.pgs_records(),
        start_time: c.pgs_start_time(),
        end_time: c.pgs_end_time(),
        current_record: c.pgs_current_record(),
        tile_count: c.pgs_tile_count(),
        victory_enabled: c.pgs_victory_enabled(),
        is_scenario: c.pgs_is_scenario(),
        is_campaign: c.pgs_is_campaign(),
        ..Default::default()
    };
    // (the record index as an unsigned long: a negative one is past the records)
    if (h.current_record as u32) < h.records {
        h.current_slot = c.pgs_current_slot();
    }
    for (i, level) in h.levels.iter_mut().enumerate() {
        *level = c.pgs_level(i as u32);
    }
    h
}

/// Record `index` of the statistics.
pub(crate) fn record<C: Cpp + ?Sized>(c: &mut C, index: u32) -> EeScreensPgsRecord {
    let mut r = EeScreensPgsRecord {
        colour: [c.pr_red(index), c.pr_green(index), c.pr_blue(index)],
        result: c.pr_result(index),
        team: c.pr_team(index),
        end_time: c.pr_end_time(index),
        ..Default::default()
    };
    for (k, resource) in r.resources.iter_mut().enumerate() {
        *resource = c.pr_resource(index, k as u32);
    }
    r.score = c.pr_score(index);
    r.economy_score = c.pr_economy_score(index);
    r.epoch_score = c.pr_epoch_score(index);
    r.military_score = c.pr_military_score(index);
    r.tech_score = c.pr_tech_score(index);
    r.slot = c.pr_slot(index);
    r.human = c.pr_human(index);
    for (j, value) in r.values.iter_mut().enumerate() {
        *value = c.pr_value(index, j as u32);
    }
    r.territory = c.pr_last_value(index, PR_SERIES_TERRITORY);
    r.increases = c.pr_increases(index, PR_SERIES_INCREASES);
    c.pr_series_load(index, PR_SERIES_EPOCHS);
    r.epoch_points = c.pr_series_count();
    r.epoch_second = if r.epoch_points > 1 { c.pr_series_value(1) } else { 0 };
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn post_game_reads_campaign_and_player_names_without_a_form() {
        use crate::screens::post_game::EE_SCREENS_TEXT_PGS_NAME;
        let mut f = Fake::default();
        f.text("gt_world_campaign_name", b"Roman")
            .answer("gt_record_count", &[2, 2])
            .text("gt_record_name", b"Ann\0unused");
        assert_eq!(history_text(&mut f, EE_SCREENS_TEXT_PGS_CAMPAIGN, 0), b"Roman");
        assert_eq!(history_text(&mut f, EE_SCREENS_TEXT_PGS_NAME, 1), b"Ann");
        assert!(history_text(&mut f, EE_SCREENS_TEXT_PGS_NAME, 2).is_empty());
        assert_eq!(
            f.calls(),
            "gt_world_campaign_name([])\ngt_record_count()\ngt_record_name(1, [])\ngt_record_count()"
        );
    }

    #[test]
    fn the_history_reads_the_current_slot_only_for_a_record_in_range() {
        let mut f = Fake::default();
        f.answer("pgs_records", &[3]).answer("pgs_current_record", &[2]).answer("pgs_current_slot", &[5]);
        f.answer("pgs_level", &[1, 2, 3, 4, 5]);
        let h = history(&mut f);
        assert_eq!((h.records, h.current_slot, h.levels), (3, 5, [1, 2, 3, 4, 5]));
        let mut f = Fake::default();
        f.answer("pgs_records", &[3]).answer("pgs_current_record", &[-1]);
        assert_eq!(history(&mut f).current_slot, 0);
        assert!(!f.calls().contains("pgs_current_slot"));
    }

    #[test]
    fn a_record_reads_every_value_and_the_epochs_second_point() {
        let mut f = Fake::default();
        f.answer("pr_result", &[1]).answer("pr_resource", &[7, 6]).answer("pr_value", &[9]);
        f.answer("pr_series_count", &[3]).answer("pr_series_value", &[4]);
        let r = record(&mut f, 2);
        assert_eq!(
            (r.result, r.resources[0], r.resources[1], r.values[0], r.epoch_points, r.epoch_second),
            (1, 7, 6, 9, 3, 4)
        );
        let calls = f.calls();
        assert!(calls.contains("pr_last_value(2, 24)\npr_increases(2, 15)\npr_series_load(2, 12)"));
        assert!(calls.ends_with("pr_series_count()\npr_series_value(1)"));
        let mut f = Fake::default();
        f.answer("pr_series_count", &[1]);
        assert_eq!(record(&mut f, 0).epoch_second, 0);
    }
}
