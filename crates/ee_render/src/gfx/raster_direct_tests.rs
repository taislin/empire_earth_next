use super::*;

#[test]
fn a_built_scroll_moves_one_coordinate_and_its_restore_puts_it_back() {
    let id = with_built(|b| b.create(ModelCounts { polygons: 1, vertices: 3, sub_models: 0 }, "scroll", false));
    let m = EeGfxModel::Built(id);
    let uvs = |b: &mut BuiltModels| b.view(id).unwrap().uvs;
    scroll_v(m, 0.5);
    assert_eq!(with_built(uvs), vec![[0.0, 0.5]; 3]);
    // a shift keeps nothing
    scroll(m, TexAxis::U, 1.0, false);
    assert_eq!(with_built(uvs), vec![[1.0, 0.5]; 3]);
    restore_v(m);
    assert_eq!(with_built(uvs), vec![[1.0, 0.0]; 3]);
    dereference_built(id);
}
