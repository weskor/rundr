use super::layout::*;

#[test]
fn the_detail_is_beside_the_list_from_the_breakpoint_and_under_it_below() {
    let table = [(0.0, Detail::Under), (480.0, Detail::Under), (1099.9, Detail::Under), (BESIDE_FROM, Detail::Beside), (1280.0, Detail::Beside), (3840.0, Detail::Beside)];
    for (width, want) in table {
        assert_eq!(detail_for(width), want, "a window {width} wide");
    }
}
