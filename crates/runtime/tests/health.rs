use workshop_core::Status;

#[test]
fn ready() {
    assert_eq!(workshop_runtime::health(), Status::Ready);
}
