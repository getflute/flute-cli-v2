//! Live scenarios for `api-keys`. **Committed.**
//!
//! **Live coverage here is constrained by what it can destroy.** A revoke can
//! take away the credentials the rest of the suite is authenticating with, so
//! every scenario revokes only a key it created in the same test, and none of
//! them touches the key the partner account authenticates with.
//!
//! Every scenario runs as the partner: the `api-keys` endpoints need a
//! partner token, and merchant credentials cannot pass them.

use crate::*;

/// The whole lifecycle against a key this test brought into existence.
#[test]
#[ignore = "live sandbox; opt in with --ignored"]
fn live_api_key_create_list_revoke() {
    account(Partner);
    let created = json(&[
        "api-keys",
        "create",
        "--merchant-id",
        &merchant_id(),
        "--name",
        "flute2 live scratch key",
    ]);
    assert_eq!(created["object"], "api_token");
    let client_id = created["data"]["clientId"]
        .as_str()
        .expect("create returned no clientId")
        .to_string();
    assert!(
        created["data"]["clientSecret"].is_string(),
        "the secret is returned once, on creation, and this is that once: {}",
        created["data"]
    );
    assert_ne!(
        client_id,
        crate::client_id(),
        "the API returned the authenticating key as a newly created one"
    );

    let listed = json(&["api-keys", "list", "--merchant-id", &merchant_id()]);
    assert_eq!(listed["object"], "api_token_list");
    let keys = listed["data"].as_array().cloned().unwrap_or_default();
    assert!(
        keys.iter().any(|k| k["clientId"] == client_id.as_str()),
        "the key just created is not in the list"
    );
    assert!(
        keys.iter().all(|k| k.get("clientSecret").is_none()),
        "the list handed back a client secret; it is documented as returned \
         only on creation"
    );

    live_bin()
        .args(["api-keys", "revoke", "--client-id", &client_id, "--yes"])
        .assert()
        .success();
}

/// A second revoke of the same key answers 404, which a revoke maps to success.
#[test]
#[ignore = "live sandbox; opt in with --ignored"]
fn live_api_key_revoke_twice_is_still_success() {
    account(Partner);
    let created = json(&[
        "api-keys",
        "create",
        "--merchant-id",
        &merchant_id(),
        "--name",
        "flute2 live scratch key",
    ]);
    let client_id = created["data"]["clientId"].as_str().unwrap().to_string();
    for _ in 0..2 {
        live_bin()
            .args(["api-keys", "revoke", "--client-id", &client_id, "--yes"])
            .assert()
            .success();
    }
}

/// The unfiltered read, which is the only variant that sends no query at all.
#[test]
#[ignore = "live sandbox; opt in with --ignored"]
fn live_api_key_list_without_a_merchant_filter() {
    account(Partner);
    let listed = json(&["api-keys", "list"]);
    assert_eq!(listed["object"], "api_token_list");
    assert!(listed["data"].is_array(), "{listed}");
    assert!(
        listed["meta"]["page_info"].is_object(),
        "this endpoint is paginated, so meta carries page_info: {listed}"
    );
}
