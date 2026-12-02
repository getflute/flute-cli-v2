mod support;

use predicates::prelude::*;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, ResponseTemplate};

const PM: &str = "6e22f0f3-f3ed-407c-a46f-ec9cffde5d5b";
const ACH_PM: &str = "6bbfbe3e-04dd-41cd-82bf-1466e0159007";
const CUS: &str = "588f57a5-fe6a-4844-851e-e98914e81980";

#[tokio::test]
async fn payment_method_list_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-get-payment-methods",
        "first page, server defaults",
    )
    .await;
    support::bin(&server)
        .args(["payment-methods", "list"])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn payment_method_list_filtered_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-get-payment-methods",
        "filtered by customer",
    )
    .await;
    support::bin(&server)
        .args([
            "payment-methods",
            "list",
            "--search",
            "visa",
            "--customer-id",
            CUS,
        ])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn payment_method_get_card_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-get-payment-methods-paymentmethodid",
        "card",
    )
    .await;
    support::bin(&server)
        .args(["payment-methods", "get", PM])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn payment_method_get_ach_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-get-payment-methods-paymentmethodid",
        "ach",
    )
    .await;
    support::bin(&server)
        .args(["payment-methods", "get", ACH_PM])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn payment_method_add_card_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-post-payment-methods-card",
        "required only",
    )
    .await;
    support::bin(&server)
        .args([
            "payment-methods",
            "add-card",
            "--card",
            "4111111111111111",
            "--cvv",
            "123",
            "--exp",
            "12/2033",
            "--name",
            "My Visa Card",
        ])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn payment_method_add_card_full_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-post-payment-methods-card",
        "linked to a customer and named",
    )
    .await;
    support::bin(&server)
        .args([
            "payment-methods",
            "add-card",
            "--card",
            "4111111111111111",
            "--cvv",
            "123",
            "--exp",
            "12/2033",
            "--customer-id",
            CUS,
            "--name",
            "My Visa Card",
        ])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn payment_method_add_ach_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-post-payment-methods-ach",
        "required only",
    )
    .await;
    support::bin(&server)
        .args([
            "payment-methods",
            "add-ach",
            "--account",
            "123456789",
            "--routing",
            "021000021",
            "--account-holder-type",
            "personal",
            "--account-type",
            "checking",
            "--name",
            "Personal Checking",
        ])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

/// The same bytes with `--account-type` left out: the flag carries the
/// default the API's required `accountType` needs.
#[tokio::test]
async fn add_ach_without_an_account_type_sends_checking() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-post-payment-methods-ach",
        "required only",
    )
    .await;
    support::bin(&server)
        .args([
            "payment-methods",
            "add-ach",
            "--account",
            "123456789",
            "--routing",
            "021000021",
            "--account-holder-type",
            "personal",
            "--name",
            "Personal Checking",
        ])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn payment_method_add_ach_business_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-post-payment-methods-ach",
        "business account, fully specified",
    )
    .await;
    support::bin(&server)
        .args([
            "payment-methods",
            "add-ach",
            "--account",
            "123456789",
            "--routing",
            "021000021",
            "--account-holder-type",
            "business",
            "--account-type",
            "savings",
            "--tax-id",
            "123456789",
            "--customer-id",
            CUS,
            "--name",
            "Business Savings",
            "--company-name",
            "Analytical Engines",
        ])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn payment_method_update_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-patch-payment-methods-paymentmethodid",
        "rename",
    )
    .await;
    support::bin(&server)
        .args(["payment-methods", "update", PM, "--name", "After"])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn payment_method_delete_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-delete-payment-methods-paymentmethodid",
        "default",
    )
    .await;
    support::bin(&server)
        .args(["payment-methods", "delete", PM, "--yes"])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn payment_method_set_default_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-post-payment-methods-paymentmethodid-set-default",
        "default",
    )
    .await;
    support::bin(&server)
        .args(["payment-methods", "set-default", PM, "--customer-id", CUS])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

/// The required query parameter is enforced by clap, so nothing is sent.
#[tokio::test]
async fn set_default_without_a_customer_id_is_a_usage_error() {
    let server = support::mock_with_token().await;
    support::bin(&server)
        .args(["payment-methods", "set-default", PM])
        .assert()
        .code(3);
    assert!(
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .all(|r| r.url.path() == "/oauth2/token"),
    );
}

/// Destructive, so it is refused client-side with no request issued.
#[tokio::test]
async fn payment_method_delete_without_yes_issues_no_request() {
    let server = support::mock_with_token().await;
    let out = support::bin(&server)
        .args(["payment-methods", "delete", PM])
        .assert()
        .code(3)
        .get_output()
        .clone();
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim_end(),
        format!(
            "Error: deletion requires --yes to confirm \
             (e.g. `payment-methods delete {PM} --yes`)"
        )
    );
    assert!(
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .all(|r| r.url.path() == "/oauth2/token"),
        "a refused destructive command must not reach the API"
    );
}

#[tokio::test]
async fn payment_method_delete_on_a_missing_instrument_exits_zero() {
    let server = support::mock_with_token().await;
    Mock::given(method("DELETE"))
        .and(path(format!("/v2/payment-methods/{PM}")))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(serde_json::json!({"Title": "Not found", "CorrelationId": "c-1"})),
        )
        .mount(&server)
        .await;
    let out = support::bin(&server)
        .args(["--output", "json", "payment-methods", "delete", PM, "--yes"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["data"]["paymentMethodId"], PM);
    assert_eq!(v["data"]["deleted"], false, "{v}");
    assert_eq!(v["data"]["found"], false, "{v}");
}

/// The card and ACH shapes have different masks in different containers, so
/// one column has to reach both.
#[tokio::test]
async fn list_table_shows_the_masked_number_for_either_instrument() {
    let server = support::mock_with_token().await;
    Mock::given(method("GET"))
        .and(path("/v2/payment-methods"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "items": [
                {"paymentMethodId": "pm_card", "paymentMethodType": "Card", "isDefault": true,
                 "cardDetails": {"maskedCardNumber": "************1111",
                          "expirationMonth": 1, "expirationYear": 2033}},
                {"paymentMethodId": "pm_ach", "paymentMethodType": "ACH", "isDefault": false,
                 "achDetails": {"maskedAccountNumber": "****6789"}}],
            "pageInfo": {"hasMore": false}})))
        .mount(&server)
        .await;

    support::bin(&server)
        .args(["--output", "table", "payment-methods", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("PAN/ACCT"))
        .stdout(predicate::str::contains("************1111"))
        .stdout(predicate::str::contains("****6789"))
        // The expiry renders as MM/YYYY, zero-padded.
        .stdout(predicate::str::contains("01/2033"))
        .stdout(predicate::str::contains("yes"))
        .stdout(predicate::str::contains("no"));
}

/// The two ACH enums are case-sensitive on the wire, and a lowercase
/// near-miss is not something an `additionalProperties: false` schema
/// forgives.
#[tokio::test]
async fn ach_enums_reach_the_wire_capitalised() {
    let server = support::mock_with_token().await;
    Mock::given(method("POST"))
        .and(path("/v2/payment-methods/ach"))
        .and(body_json(serde_json::json!({
            "paymentMethodName": "Savings",
            "accountRoutingNumber": "021000021",
            "accountNumber": "123456789",
            "accountHolderType": "Business",
            "accountType": "Savings",
            "taxId": "12-3456789",
            "companyName": "Acme"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
        .mount(&server)
        .await;

    support::bin(&server)
        .args([
            "payment-methods",
            "add-ach",
            "--account",
            "123456789",
            "--routing",
            "021000021",
            "--account-holder-type",
            "business",
            "--account-type",
            "savings",
            "--tax-id",
            "12-3456789",
            "--company-name",
            "Acme",
            "--name",
            "Savings",
        ])
        .assert()
        .success();
}

/// `taxId` is required when `accountHolderType` is `Business`, a rule only
/// its description carries, so a business account without `--tax-id` is
/// refused before the wire.
#[tokio::test]
async fn a_business_ach_account_without_a_tax_id_is_refused_before_the_wire() {
    let server = support::mock_with_token().await;
    support::bin(&server)
        .args([
            "payment-methods",
            "add-ach",
            "--account",
            "123456789",
            "--routing",
            "021000021",
            "--account-holder-type",
            "business",
            "--company-name",
            "Analytical Engines",
            "--name",
            "Business Checking",
        ])
        .assert()
        .code(3)
        .stderr(predicate::str::contains("--tax-id"));
    assert!(
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .all(|r| r.url.path() == "/oauth2/token"),
    );
}

/// The security code and the label are required by the schema, so a card
/// without either is a usage error and nothing is sent.
#[tokio::test]
async fn add_card_without_a_security_code_or_name_is_a_usage_error() {
    let server = support::mock_with_token().await;
    for missing in ["--cvv", "--name"] {
        let mut args = vec![
            "payment-methods",
            "add-card",
            "--card",
            "4111111111111111",
            "--exp",
            "12/2033",
        ];
        if missing != "--cvv" {
            args.extend(["--cvv", "123"]);
        }
        if missing != "--name" {
            args.extend(["--name", "Label"]);
        }
        support::bin(&server)
            .args(&args)
            .assert()
            .code(3)
            .stderr(predicate::str::contains(missing));
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

/// Each bodyless write says what it did, in a sentence naming the instrument.
#[tokio::test]
async fn the_confirmation_lines_are_sentences() {
    let server = support::mock_with_token().await;
    support::mount(
        &server,
        "flute-v2-patch-payment-methods-paymentmethodid",
        "rename",
    )
    .await;
    support::mount(
        &server,
        "flute-v2-delete-payment-methods-paymentmethodid",
        "default",
    )
    .await;
    support::mount(
        &server,
        "flute-v2-post-payment-methods-paymentmethodid-set-default",
        "default",
    )
    .await;

    support::bin(&server)
        .args(["payment-methods", "update", PM, "--name", "After"])
        .assert()
        .success()
        .stdout(format!("Updated payment method {PM}.\n"));

    support::bin(&server)
        .args(["payment-methods", "set-default", PM, "--customer-id", CUS])
        .assert()
        .success()
        .stdout(format!("Set payment method {PM} as default.\n"));

    support::bin(&server)
        .args(["payment-methods", "delete", PM, "--yes"])
        .assert()
        .success()
        .stdout(format!("Deleted payment method {PM}.\n"));
}

/// A payment method read as the sandbox answers for it: both containers
/// present, the one that does not apply null.
fn read_back(kind: &str) -> serde_json::Value {
    let card = serde_json::json!({
        "maskedCardNumber": "411111******1111", "cardTokenType": "Local",
        "expirationMonth": 12, "expirationYear": 30});
    let ach = serde_json::json!({
        "accountHolderType": "Personal", "maskedAccountNumber": "****9012",
        "accountType": "Checking", "companyName": null,
        "accountRoutingNumber": "021000021", "taxId": null});
    let (card, ach) = match kind {
        "Card" => (card, serde_json::Value::Null),
        _ => (serde_json::Value::Null, ach),
    };
    serde_json::json!({
        "achDetails": ach, "cardDetails": card, "createdOn": "2026-09-16T18:57:50.022644Z",
        "customerId": CUS, "isDefault": false, "paymentMethodName": "qa-doc",
        "paymentMethodId": PM, "paymentMethodType": kind})
}

async fn get_table(kind: &str) -> String {
    let server = support::mock_with_token().await;
    Mock::given(method("GET"))
        .and(path(format!("/v2/payment-methods/{PM}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(read_back(kind)))
        .mount(&server)
        .await;
    let out = support::bin(&server)
        .args(["--output", "table", "payment-methods", "get", PM])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    String::from_utf8(out).unwrap()
}

/// A card's read carries a null `achDetails`, and the table reports none of it.
#[tokio::test]
async fn a_card_s_table_shows_no_bank_account_rows() {
    let out = get_table("Card").await;
    assert!(out.contains("cardDetails.maskedCardNumber:"), "{out}");
    assert!(!out.contains("achDetails"), "{out}");
}

/// One expiry row in the EXP column's spelling, rather than a month row and
/// a year row.
#[tokio::test]
async fn a_card_s_table_shows_the_expiry_on_one_row() {
    let out = get_table("Card").await;
    assert_eq!(
        out,
        format!(
            "paymentMethodId:              {PM}\n\
             paymentMethodType:            Card\n\
             paymentMethodName:            qa-doc\n\
             cardDetails.maskedCardNumber: 411111******1111\n\
             cardDetails.expiry:           12/30\n\
             isDefault:                    no\n\
             customerId:                   {CUS}\n"
        )
    );
}

/// An ACH read carries a null `cardDetails`, and the table reports none of it.
#[tokio::test]
async fn a_bank_account_s_table_shows_no_card_rows() {
    let out = get_table("ACH").await;
    assert!(out.contains("achDetails.maskedAccountNumber:"), "{out}");
    assert!(!out.contains("cardDetails"), "{out}");
}

/// The table is the only view the instrument picks: JSON keeps the null
/// container the API sent.
#[tokio::test]
async fn a_card_s_json_keeps_the_null_ach_container() {
    let server = support::mock_with_token().await;
    Mock::given(method("GET"))
        .and(path(format!("/v2/payment-methods/{PM}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(read_back("Card")))
        .mount(&server)
        .await;
    let out = support::bin(&server)
        .args(["--output", "json", "payment-methods", "get", PM])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let env: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(env["data"]["achDetails"], serde_json::Value::Null);
    assert_eq!(env["data"]["cardDetails"]["expirationMonth"], 12);
}

/// A delete that finds nothing says so in the verb `customers delete` uses.
#[tokio::test]
async fn a_delete_that_finds_nothing_says_nothing_was_deleted() {
    let server = support::mock_with_token().await;
    Mock::given(method("DELETE"))
        .and(path(format!("/v2/payment-methods/{PM}")))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(serde_json::json!({"Title": "Not found", "CorrelationId": "c-1"})),
        )
        .mount(&server)
        .await;
    support::bin(&server)
        .args(["payment-methods", "delete", PM, "--yes"])
        .assert()
        .success()
        .stdout(format!(
            "No payment method {PM} was found; nothing was deleted.\n"
        ));
}
