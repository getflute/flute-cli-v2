mod support;

use predicates::prelude::*;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

const CLIENT: &str = "aa98aa89-07ae-4a23-b441-48725f0386e6";
const MERCHANT: &str = "8db2ff47-b143-4adb-ab58-a11111111111";

#[tokio::test]
async fn api_key_create_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(&server, "flute-v2-post-partner-api-keys", "default").await;
    support::bin(&server)
        .args([
            "api-keys",
            "create",
            "--merchant-id",
            MERCHANT,
            "--name",
            "Production API Key",
        ])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn api_key_list_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(&server, "flute-v2-get-partner-api-keys", "every key").await;
    support::bin(&server)
        .args(["api-keys", "list"])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn api_key_list_filtered_and_paged_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-get-partner-api-keys",
        "filtered and paged",
    )
    .await;
    support::bin(&server)
        .args([
            "api-keys",
            "list",
            "--page-index",
            "0",
            "--page-size",
            "5",
            "--desc",
            "--sort-by",
            "lastUsedOn",
            "--merchant-id",
            MERCHANT,
        ])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

#[tokio::test]
async fn api_key_revoke_exchange_matches_the_contract() {
    let server = support::mock_with_token().await;
    let ex = support::mount(
        &server,
        "flute-v2-delete-partner-api-keys-clientid",
        "default",
    )
    .await;
    support::bin(&server)
        .args(["api-keys", "revoke", "--client-id", CLIENT, "--yes"])
        .assert()
        .success();
    support::assert_exchange_observed(&server, &ex).await;
}

/// The collection is `items`, not a transport wrapper, and its `pageInfo` is
/// reproduced as `page_info`.
#[tokio::test]
async fn the_list_reports_its_items_and_page_info() {
    let server = support::mock_with_token().await;
    support::mount(&server, "flute-v2-get-partner-api-keys", "every key").await;
    let out = support::bin(&server)
        .args(["--output", "json", "api-keys", "list"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["object"], "api_token_list");
    assert_eq!(v["data"].as_array().unwrap().len(), 1);
    assert_eq!(v["data"][0]["clientId"], CLIENT);
    assert_eq!(v["meta"]["page_info"]["totalItems"], 1, "{v}");
}

/// An empty merchant filter is refused, so it cannot return every key.
#[tokio::test]
async fn an_empty_merchant_filter_issues_no_request() {
    let server = support::mock_with_token().await;
    support::bin(&server)
        .args(["api-keys", "list", "--merchant-id", ""])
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
async fn api_key_revoke_without_yes_issues_no_request() {
    let server = support::mock_with_token().await;
    let out = support::bin(&server)
        .args(["api-keys", "revoke", "--client-id", CLIENT])
        .assert()
        .code(3)
        .get_output()
        .clone();
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim_end(),
        format!(
            "Error: revocation requires --yes to confirm \
             (e.g. `api-keys revoke --client-id {CLIENT} --yes`)"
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

/// The client id is a flag, so a bare id is a usage error rather than a key
/// revoked by accident.
#[tokio::test]
async fn api_key_revoke_refuses_a_positional_client_id() {
    let server = support::mock_with_token().await;
    support::bin(&server)
        .args(["api-keys", "revoke", CLIENT, "--yes"])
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

/// A key already gone is the outcome a revoke asks for: exit 0, `found: false`.
#[tokio::test]
async fn a_404_on_revoke_is_success() {
    let server = support::mock_with_token().await;
    Mock::given(method("DELETE"))
        .and(path(format!("/v2/partner/api-keys/{CLIENT}")))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(serde_json::json!({"Title": "Not found", "CorrelationId": "c-1"})),
        )
        .mount(&server)
        .await;
    let out = support::bin(&server)
        .args([
            "--output",
            "json",
            "api-keys",
            "revoke",
            "--client-id",
            CLIENT,
            "--yes",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["data"]["clientId"], CLIENT);
    assert_eq!(v["data"]["revoked"], false, "{v}");
    assert_eq!(v["data"]["found"], false, "{v}");
}

/// A merchant token answers 403 on this group; it keeps its message and exit 2.
#[tokio::test]
async fn a_403_on_list_is_an_authorisation_failure() {
    let server = support::mock_with_token().await;
    Mock::given(method("GET"))
        .and(path("/v2/partner/api-keys"))
        .respond_with(ResponseTemplate::new(403).set_body_json(serde_json::json!({
            "Title": "Merchant token is being used. Use a partner token instead.",
            "CorrelationId": "c-1"})))
        .mount(&server)
        .await;
    support::bin(&server)
        .args(["api-keys", "list"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("partner token"));
}

/// Both fields are required by schema, so clap enforces them and nothing is
/// sent without either.
#[tokio::test]
async fn create_without_both_required_fields_is_a_usage_error() {
    let server = support::mock_with_token().await;
    for args in [
        vec!["api-keys", "create", "--merchant-id", MERCHANT],
        vec!["api-keys", "create", "--name", "Production API Key"],
    ] {
        support::bin(&server).args(&args).assert().code(3);
    }
    assert!(
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .all(|r| r.url.path() == "/oauth2/token"),
    );
}

/// The secret is returned by this one operation and never again, so the table
/// says so under the rows of the created key.
#[tokio::test]
async fn create_table_warns_that_the_secret_is_shown_once() {
    let server = support::mock_with_token().await;
    support::mount(&server, "flute-v2-post-partner-api-keys", "default").await;
    let out = support::bin(&server)
        .args([
            "--output",
            "table",
            "api-keys",
            "create",
            "--merchant-id",
            MERCHANT,
            "--name",
            "Production API Key",
        ])
        .output()
        .unwrap();
    let table = String::from_utf8(out.stdout).unwrap();

    assert!(table.starts_with("clientId:"), "{table}");
    assert!(
        table.ends_with("\n\nNOTE: The clientSecret is shown ONLY ONCE. Store it securely.\n"),
        "{table}"
    );
    assert_eq!(table.lines().count(), 7, "{table}");
}

/// The envelope names are `api_token` for one and `api_token_list` for the
/// collection, shared with `flute`, though the group is `api-keys`. Renaming
/// them would be a change to the output contract the design does not
/// enumerate, and an agent branching on `object` would see it.
#[tokio::test]
async fn the_envelope_keeps_v1s_object_names() {
    let server = support::mock_with_token().await;
    support::mount(&server, "flute-v2-post-partner-api-keys", "default").await;
    support::bin(&server)
        .args([
            "--output",
            "json",
            "api-keys",
            "create",
            "--merchant-id",
            MERCHANT,
            "--name",
            "Production API Key",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"object\": \"api_token\""));
}

#[tokio::test]
async fn api_key_list_table_shows_the_name_and_both_ids() {
    let server = support::mock_with_token().await;
    support::mount(&server, "flute-v2-get-partner-api-keys", "every key").await;
    let out = support::bin(&server)
        .args(["--output", "table", "api-keys", "list"])
        .output()
        .unwrap();
    let table = String::from_utf8(out.stdout).unwrap();
    let header = table.lines().next().unwrap();

    assert!(header.starts_with("CLIENT ID"), "{table}");
    assert!(header.contains("NAME"), "{table}");
    // The merchant column is headed MERCHANT, not MERCHANT ID.
    assert!(
        header.contains("MERCHANT") && !header.contains("MERCHANT ID"),
        "{table}"
    );
    assert!(table.contains(CLIENT), "{table}");
    assert!(table.contains("Production API Key"), "{table}");
}

/// `create` returns the client secret once, and `quiet` prints only an
/// identifier, so a quiet create is refused before any request: the key would
/// be live with its secret discarded. Quiet is refused from each of the three
/// places the mode resolves from.
#[tokio::test]
async fn create_is_refused_under_quiet_output_from_every_source() {
    let server = support::mock_with_token().await;
    support::mount(&server, "flute-v2-post-partner-api-keys", "default").await;
    let create = [
        "api-keys",
        "create",
        "--merchant-id",
        MERCHANT,
        "--name",
        "Production API Key",
    ];
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".flute2")).unwrap();
    std::fs::write(
        home.path().join(".flute2").join("config.toml"),
        "output = \"quiet\"\n",
    )
    .unwrap();

    let mut from_flag = support::bin(&server);
    from_flag.arg("--output").arg("quiet").args(create);
    let mut from_env = support::bin(&server);
    from_env.env("FLUTE2_OUTPUT", "quiet").args(create);
    let mut from_config = support::bin(&server);
    from_config
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("USERPROFILE", home.path())
        .args(create);

    for mut command in [from_flag, from_env, from_config] {
        command
            .assert()
            .code(3)
            .stdout(predicate::str::is_empty())
            .stderr(predicate::str::contains("shown once"))
            .stderr(predicate::str::contains("--output quiet"));
    }
    assert!(
        server.received_requests().await.unwrap().is_empty(),
        "a refused create must send nothing, the token request included"
    );
}

/// A bodyless success has no resource to print, so the revoke confirms from
/// the id the caller supplied.
#[tokio::test]
async fn revoke_confirms_from_the_request() {
    let server = support::mock_with_token().await;
    support::mount(
        &server,
        "flute-v2-delete-partner-api-keys-clientid",
        "default",
    )
    .await;
    support::bin(&server)
        .args([
            "--output",
            "json",
            "api-keys",
            "revoke",
            "--client-id",
            CLIENT,
            "--yes",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"clientId\""))
        .stdout(predicate::str::contains("\"revoked\": true"));
}

/// A revoke answers with no body, so it says what it did in a sentence.
#[tokio::test]
async fn the_confirmation_line_is_a_sentence() {
    let server = support::mock_with_token().await;
    support::mount(
        &server,
        "flute-v2-delete-partner-api-keys-clientid",
        "default",
    )
    .await;
    support::bin(&server)
        .args(["api-keys", "revoke", "--client-id", CLIENT, "--yes"])
        .assert()
        .success()
        .stdout(format!("Revoked key {CLIENT}.\n"));
}

/// A collection field of the wrong type is a shape this CLI cannot read.
/// Reporting it as an account holding no keys would answer "none" to a
/// question nobody managed to ask.
#[tokio::test]
async fn a_wrong_typed_collection_field_is_a_decode_error() {
    let server = support::mock_with_token().await;
    Mock::given(method("GET"))
        .and(path("/v2/partner/api-keys"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"items": "wrong type"})),
        )
        .mount(&server)
        .await;

    let out = support::bin(&server)
        .args(["--output", "json", "api-keys", "list"])
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["kind"], "decode", "{v}");
}
