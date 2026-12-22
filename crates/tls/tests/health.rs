use workshop_core::Status;

#[test]
fn ready() {
    assert_eq!(workshop_tls::health(), Status::Ready);
}
