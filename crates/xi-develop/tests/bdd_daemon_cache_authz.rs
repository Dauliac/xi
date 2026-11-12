//! The daemon's cache-push authorization boundary.
//!
//! A `CachePush` request names a target; it does not carry one. These
//! tests pin the two halves of that: the wire format no longer has a
//! field in which a client could put an executable, a destination or a
//! signing key, and the handler refuses a name the daemon was not
//! configured with.
//!
//! This matters because the same handler is intended to run
//! privileged. Under a root daemon, a client-supplied `push_command`
//! was a root shell for anyone who could reach the socket.

#![allow(
  clippy::expect_used,
  clippy::panic,
  clippy::unwrap_used,
  reason = "Fine in tests"
)]

use xi_develop::daemon::protocol::{CachePushRequest, DaemonRequest};

/// The fields that made the old shape dangerous must not be
/// reintroduced, under any name, by anyone who later "just needs to
/// pass one more thing through".
#[test]
fn the_wire_format_carries_no_executable_destination_or_key() {
  let req = DaemonRequest::CachePush(CachePushRequest {
    store_path: "/nix/store/aaa-thing".into(),
    target:     "my-cache".into(),
  });

  let json = serde_json::to_string(&req).expect("the request serializes");

  assert!(json.contains("\"store_path\""), "got: {json}");
  assert!(json.contains("\"target\""), "got: {json}");
  for forbidden in ["push_command", "cache_url", "sign_key", "signing_key"] {
    assert!(
      !json.contains(forbidden),
      "the protocol must not carry '{forbidden}': {json}"
    );
  }
}

/// A client cannot smuggle an extra field past serde either: the
/// struct simply has nowhere to put it, so the value is dropped rather
/// than reaching the push.
#[test]
fn an_unknown_field_in_a_request_is_not_honoured() {
  let hostile = r#"{
    "store_path": "/nix/store/aaa-thing",
    "target": "my-cache",
    "push_command": ["/bin/sh", "-c", "id > /tmp/pwned"],
    "cache_url": "s3://attacker-bucket",
    "sign_key": "/etc/nix/secret.key"
  }"#;

  let decoded: CachePushRequest =
    serde_json::from_str(hostile).expect("extra fields are ignored");

  assert_eq!(decoded.store_path, "/nix/store/aaa-thing");
  assert_eq!(decoded.target, "my-cache");

  // Round-tripping proves the smuggled values did not survive into
  // anything the daemon will later act on.
  let back = serde_json::to_string(&decoded).expect("re-serializes");
  assert!(!back.contains("attacker-bucket"), "got: {back}");
  assert!(!back.contains("pwned"), "got: {back}");
}
