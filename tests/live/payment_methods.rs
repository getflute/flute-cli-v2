//! Live scenarios for `payment-methods`. **Committed.**
//!
//! Every scenario that saves a card gives it its own expiry, and every one
//! that saves a bank account its own account number, here and in
//! `transactions.rs`. The sandbox answers an instrument it already holds with
//! the stored payment method's id, so two scenarios saving the same one in
//! parallel share one payment method, and one's delete removes the other's.

use crate::*;

/// A card is added, read back and removed, so no long-lived instrument is
/// assumed to exist.
#[test]
#[ignore = "live sandbox; opt in with --ignored"]
fn live_payment_method_add_card_get_delete() {
    account(Merchant);
    let added = json(&[
        "payment-methods",
        "add-card",
        "--card",
        "4111111111111111",
        "--cvv",
        "123",
        "--exp",
        "01/2033",
        "--name",
        "My Visa Card",
    ]);
    let id = added["data"]["paymentMethodId"]
        .as_str()
        .expect("add-card returned no paymentMethodId")
        .to_string();

    let fetched = json(&["payment-methods", "get", &id]);
    assert_eq!(fetched["data"]["paymentMethodId"], id);
    assert_eq!(fetched["data"]["paymentMethodType"], "Card");

    live_bin()
        .args(["payment-methods", "delete", &id, "--yes"])
        .assert()
        .success();
}

/// The ACH shape is where the unfamiliar required fields are, and its two
/// enums are case-sensitive on the wire.
#[test]
#[ignore = "live sandbox; opt in with --ignored"]
fn live_payment_method_add_ach_business() {
    account(Merchant);
    let added = json(&[
        "payment-methods",
        "add-ach",
        "--account",
        "123456781",
        "--routing",
        "021000021",
        "--account-type",
        "checking",
        "--account-holder-type",
        "business",
        "--tax-id",
        "12-3456789",
        "--company-name",
        "Analytical Engines",
        "--name",
        "Business Checking",
    ]);
    let id = added["data"]["paymentMethodId"]
        .as_str()
        .unwrap()
        .to_string();

    live_bin()
        .args(["payment-methods", "delete", &id, "--yes"])
        .assert()
        .success();
}

/// **The evidence for the enum-versus-example disagreement.**
///
/// `PaymentMethodResponseDto.paymentMethodType` declares exactly `Card`, `ACH` and `Cash`,
/// while the operation's own ACH response example says `ElectronicCheck`.
/// Both cannot be right, and this is the only thing that can say which.
#[test]
#[ignore = "live sandbox; opt in with --ignored"]
fn live_payment_method_type_matches_the_declared_enum() {
    account(Merchant);
    let added = json(&[
        "payment-methods",
        "add-ach",
        "--name",
        "flute2 live",
        "--account",
        "123456782",
        "--routing",
        "021000021",
        "--account-type",
        "checking",
        "--account-holder-type",
        "personal",
    ]);
    let id = added["data"]["paymentMethodId"]
        .as_str()
        .unwrap()
        .to_string();

    let fetched = json(&["payment-methods", "get", &id]);
    let observed = fetched["data"]["paymentMethodType"]
        .as_str()
        .unwrap_or_default();
    assert!(
        ["Card", "ACH", "Cash"].contains(&observed),
        "paymentMethodType was {observed:?}, which the declared enum does not contain. If \
         this is `ElectronicCheck`, the schema's enum is wrong rather than the \
         example, and every fixture asserting a declared value must change."
    );

    live_bin()
        .args(["payment-methods", "delete", &id, "--yes"])
        .assert()
        .success();
}

#[test]
#[ignore = "live sandbox; opt in with --ignored"]
fn live_payment_method_list_for_a_customer() {
    account(Merchant);
    let customer = json(&[
        "customers",
        "create",
        "--first-name",
        "Ada",
        "--last-name",
        "Lovelace",
    ]);
    let customer_id = customer["data"]["customerId"].as_str().unwrap().to_string();

    let added = json(&[
        "payment-methods",
        "add-card",
        "--name",
        "flute2 live",
        "--card",
        "4111111111111111",
        "--cvv",
        "123",
        "--exp",
        "02/2033",
        "--customer-id",
        &customer_id,
    ]);
    let id = added["data"]["paymentMethodId"]
        .as_str()
        .unwrap()
        .to_string();

    let listed = json(&["payment-methods", "list", "--customer-id", &customer_id]);
    let ids: Vec<&str> = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["paymentMethodId"].as_str())
        .collect();
    assert!(ids.contains(&id.as_str()), "{listed}");

    live_bin()
        .args(["customers", "delete", &customer_id, "--yes"])
        .assert()
        .success();
}

/// `update` answers 200 with no body, so the change is only visible on a
/// read back.
#[test]
#[ignore = "live sandbox; opt in with --ignored"]
fn live_payment_method_update_name() {
    account(Merchant);
    let added = json(&[
        "payment-methods",
        "add-card",
        "--card",
        "4111111111111111",
        "--cvv",
        "123",
        "--exp",
        "03/2033",
        "--name",
        "Before",
    ]);
    let id = added["data"]["paymentMethodId"]
        .as_str()
        .unwrap()
        .to_string();

    json(&["payment-methods", "update", &id, "--name", "After"]);
    let fetched = json(&["payment-methods", "get", &id]);
    assert_eq!(fetched["data"]["paymentMethodName"], "After");

    live_bin()
        .args(["payment-methods", "delete", &id, "--yes"])
        .assert()
        .success();
}

/// `set-default` takes a **required `customerId` query parameter** and
/// answers 204 with no body — both easy to miss, and both fail conformance
/// if missed.
#[test]
#[ignore = "live sandbox; opt in with --ignored"]
fn live_payment_method_set_default() {
    account(Merchant);
    let customer = json(&[
        "customers",
        "create",
        "--first-name",
        "Ada",
        "--last-name",
        "Lovelace",
    ]);
    let customer_id = customer["data"]["customerId"].as_str().unwrap().to_string();
    let added = json(&[
        "payment-methods",
        "add-card",
        "--name",
        "flute2 live",
        "--card",
        "4111111111111111",
        "--cvv",
        "123",
        "--exp",
        "04/2033",
        "--customer-id",
        &customer_id,
    ]);
    let id = added["data"]["paymentMethodId"]
        .as_str()
        .unwrap()
        .to_string();

    json(&[
        "payment-methods",
        "set-default",
        &id,
        "--customer-id",
        &customer_id,
    ]);
    let fetched = json(&["payment-methods", "get", &id]);
    assert_eq!(fetched["data"]["isDefault"], true);

    live_bin()
        .args(["customers", "delete", &customer_id, "--yes"])
        .assert()
        .success();
}

/// The idempotent-404 rule on a second delete.
#[test]
#[ignore = "live sandbox; opt in with --ignored"]
fn live_payment_method_delete_twice_is_still_success() {
    account(Merchant);
    let added = json(&[
        "payment-methods",
        "add-card",
        "--name",
        "flute2 live",
        "--card",
        "4111111111111111",
        "--cvv",
        "123",
        "--exp",
        "05/2033",
    ]);
    let id = added["data"]["paymentMethodId"]
        .as_str()
        .unwrap()
        .to_string();
    for _ in 0..2 {
        live_bin()
            .args(["payment-methods", "delete", &id, "--yes"])
            .assert()
            .success();
    }
}
