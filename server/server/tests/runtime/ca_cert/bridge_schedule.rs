use bvc_server_lib::runtime::ca_cert::BridgeSchedule;

const CREATED_AT: i64 = 1_800_000_000;

#[test]
fn bridge_schedule_is_due_at_fifteen_days() {
    assert!(BridgeSchedule::is_due(CREATED_AT, CREATED_AT + 1_296_000));
}

#[test]
fn bridge_schedule_is_not_due_one_second_before() {
    assert!(!BridgeSchedule::is_due(CREATED_AT, CREATED_AT + 1_295_999));
}

#[test]
fn bridge_schedule_is_not_due_before_creation() {
    assert!(!BridgeSchedule::is_due(CREATED_AT, CREATED_AT - 86_400));
}
