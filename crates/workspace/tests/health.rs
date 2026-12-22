use workshop_core::Status;

#[test]
fn ready() {
    assert_eq!(workshop_workspace::health(), Status::Ready);
}
