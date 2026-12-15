use super::*;

#[test]
fn construct_loads_media_in_free_camera_queues_it_otherwise() {
    assert_eq!(Media::load(false, true), Media::None);
    assert_eq!(Media::load(true, true), Media::Immediate);
    assert_eq!(Media::load(true, false), Media::Immediate);
    assert_eq!(Media::load(false, false), Media::Queued);
}

#[test]
fn destroy_queues_the_unload_or_unloads_in_free_camera_or_at_shutdown() {
    for free in [true, false] {
        for shutdown in [true, false] {
            assert_eq!(Media::unload(free, true, shutdown), Media::None);
            assert_eq!(
                Media::unload(free, false, shutdown),
                if free || shutdown { Media::Immediate } else { Media::Queued }
            );
        }
    }
}

#[test]
fn load_reads_the_player_only_after_a_good_first_read() {
    let mut saved = SavedGhost::default();
    let mut words = [12u32, 33].into_iter();
    saved
        .load(|slot| {
            *slot = words.next().ok_or(4)?;
            Ok::<(), i32>(())
        })
        .unwrap();
    assert_eq!(saved, SavedGhost { class: 12, player: 33 });
    let mut count = 0;
    assert_eq!(
        saved.load(|_| {
            count += 1;
            Err(4)
        }),
        Err(4)
    );
    assert_eq!(count, 1);
    let mut words = [19].into_iter();
    assert_eq!(
        saved.load(|slot| {
            *slot = words.next().ok_or(4)?;
            Ok(())
        }),
        Err(4)
    );
    assert_eq!(saved, SavedGhost { class: 19, player: 33 });
}

#[test]
fn save_writes_the_type_then_the_player() {
    let saved = SavedGhost { class: 12, player: 33 };
    let mut words = Vec::new();
    saved
        .save(|word| {
            words.push(word);
            Ok::<(), i32>(())
        })
        .unwrap();
    assert_eq!(words, [12, 33]);
    words.clear();
    assert_eq!(
        saved.save(|word| {
            words.push(word);
            Err(2)
        }),
        Err(2)
    );
    assert_eq!(words, [12]);
}

#[test]
fn the_checksum_takes_the_player_then_the_class() {
    let saved = SavedGhost { class: 12, player: 33 };
    assert_eq!(saved.checksum_lines("Tower"), ["The Ghost Unit Player Number was: 33", "The Object Type was Tower"]);
}
