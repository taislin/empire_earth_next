use super::*;

fn row(id: i32, colour_type: i32) -> Terrain {
    Terrain { table: id as usize, id, colour_type }
}

#[test]
fn colour_set_uses_database_index_even_with_hidden_entries_and_unrelated_ids() {
    let tables = Tables {
        colours: vec![Colour { index: 0, table: 10, id: 12 }, Colour { index: 4, table: 11, id: 7 }],
        terrains: vec![row(0, 4), row(1, 7), row(2, -1), row(3, 1)],
    };
    assert_eq!(tables.colour_rows(), [1, 0, 0, 0]);
    assert!(Tables::default().colour_rows().is_empty());
}

#[test]
fn terrain_names_compare_without_case_and_keep_colour_data() {
    let rows = vec![(row(1, 4), 0), (row(2, 5), 1), (row(3, 6), 2)];
    let names: [&[u8]; 3] = [b"grass", b"Desert", b"GRASS"];
    let sorted = sorted_rows(rows, |id| Some(names[id as usize].to_vec()));
    assert_eq!(sorted, [row(2, 5), row(1, 4), row(3, 6)]);
}

#[test]
fn missing_second_name_reuses_first() {
    let rows = vec![(row(1, 4), 0), (row(2, 5), 1)];
    let sorted = sorted_rows(rows, |id| (id == 1).then(|| b"a".to_vec()));
    assert_eq!(sorted, [row(1, 4), row(2, 5)]);
}
