use super::*;

fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[test]
fn restrictions_own_the_routing_records_after_release() {
    use ee_won_net::routeop::{BadUser, EeWonRouteOp, RouteOp};
    let records = {
        let mut route = RouteOp::new(19);
        route.bad_users.push(BadUser {
            name: units("Ann"),
            won_id: 42,
            expiration: 120,
            comment: units("spam"),
            ..Default::default()
        });
        let op = EeWonRouteOp(route, 0, Default::default());
        route_bad_users(std::ptr::from_ref(&op).cast())
    };
    assert_eq!(records.len(), 1);
    let row = &records[0];
    assert_eq!(row.name, units("Ann"));
    assert_eq!(row.user_id, 42);
    assert_eq!(row.expiration, 120);
    assert_eq!(row.comment, units("spam"));
    assert!(route_bad_users(std::ptr::null()).is_empty());
}
