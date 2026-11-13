//! `api-keys`: create, list, revoke, on the keys of the merchants a partner
//! account manages.
//!
//! Every verb needs a partner token: a merchant token is answered 403, even
//! one belonging to a merchant the partner manages.

use crate::Ctx;
use crate::api::ApiPath;
use crate::cli::common::{self, PaginationArgs};
use crate::cli::output::OutputFormat;
use crate::cli::render::{self, Cell, Column, Resource};
use anyhow::Result;
use reqwest::Method;
use serde_json::{Map, Value};

#[allow(clippy::large_enum_variant)]
#[derive(clap::Subcommand, Debug)]
pub enum ApiKeysCommand {
    /// Create an API key for a merchant the partner account manages
    /// (POST /v2/partner/api-keys).
    ///
    /// The response contains `clientSecret`, which is shown only once.
    /// Store it securely immediately after creation.
    Create {
        /// Merchant UUID (required).
        #[arg(long)]
        merchant_id: String,
        /// API key display name (required).
        #[arg(long = "name", value_name = "API_KEY_NAME")]
        api_key_name: String,
    },
    /// List the API keys of the merchants the partner account manages
    /// (GET /v2/partner/api-keys). Revoked keys are not listed.
    List(ListApiKeysArgs),
    /// Revoke a merchant API key (DELETE /v2/partner/api-keys/{clientId}).
    ///
    /// Requires `--yes` to prevent accidental revocation. 404 is treated as
    /// idempotent success (already revoked).
    Revoke {
        /// Client ID of the key to revoke (required).
        #[arg(long)]
        client_id: String,
        /// Confirm the revocation (required).
        #[arg(long)]
        yes: bool,
    },
}

#[derive(clap::Args, Debug, Default)]
pub struct ListApiKeysArgs {
    #[command(flatten)]
    pub pagination: PaginationArgs,
    /// List only this merchant's keys. Omit for every merchant's.
    #[arg(long, id = "key_list_merchant_id", value_name = "MERCHANT_ID")]
    pub merchant_id: Option<String>,
    /// Sort results by this field.
    #[arg(
        long,
        id = "key_sort_by",
        value_name = "SORT_BY",
        value_parser = ["apiKeyName", "createdOn", "lastUsedOn"]
    )]
    pub sort_by: Option<String>,
    /// Sort ascending. With neither `--asc` nor `--desc`, the server's default
    /// order applies.
    #[arg(long, id = "key_asc", conflicts_with = "key_desc")]
    pub asc: bool,
    /// Sort descending.
    #[arg(long, id = "key_desc")]
    pub desc: bool,
}

/// The `GET /v2/partner/api-keys` query, omitting every absent flag.
pub fn build_list_api_keys_query(args: &ListApiKeysArgs) -> Result<Vec<(&'static str, String)>> {
    args.pagination.validate()?;
    let mut query = args.pagination.query();
    query.extend(common::sort_order(args.asc, args.desc));
    common::push_str(&mut query, "sortBy", &args.sort_by);
    common::push_id(&mut query, "--merchant-id", "merchantId", &args.merchant_id)?;
    Ok(query)
}

/// Build the `CreateApiKeyRequestDto` body: both fields are required.
pub fn build_create_api_key_body(merchant_id: &str, api_key_name: &str) -> Result<Value> {
    if merchant_id.trim().is_empty() {
        anyhow::bail!("--merchant-id is required");
    }
    if api_key_name.trim().is_empty() {
        anyhow::bail!("--name is required: a key without one cannot be told from another");
    }
    Ok(Value::Object(Map::from_iter([
        (
            "merchantId".to_string(),
            Value::String(merchant_id.to_string()),
        ),
        (
            "apiKeyName".to_string(),
            Value::String(api_key_name.to_string()),
        ),
    ])))
}

/// The keys of the partner's merchants.
///
/// The group is `api-keys` and its envelope is `api_token`. The envelope name
/// is part of the output contract, and an agent branching on `object` would
/// see a change to it.
pub static API_KEY: Resource = Resource {
    object: "api_token",
    object_list: "api_token_list",
    id: "/clientId",
    detail: &[
        "/clientId",
        "/clientSecret",
        "/apiKeyName",
        "/merchantId",
        "/createdOn",
        "/lastUsedOn",
    ],
    columns: &[
        Column {
            header: "CLIENT ID",
            width: 36,
            cell: Cell::Path("/clientId"),
        },
        Column {
            header: "NAME",
            width: 28,
            cell: Cell::Path("/apiKeyName"),
        },
        Column {
            header: "MERCHANT",
            width: 36,
            cell: Cell::Path("/merchantId"),
        },
        Column {
            header: "LAST USED",
            width: 10,
            cell: Cell::Derived(|v| render::date_only(v, "/lastUsedOn")),
        },
    ],
    amounts: &[],
    yes_no: &[],
};

/// `create`'s table: the new key, its secret, and the warning that the secret
/// is not shown again.
fn created_key_table(data: &Value) -> String {
    let rows: Vec<(String, String)> = [
        "clientId",
        "clientSecret",
        "apiKeyName",
        "merchantId",
        "createdOn",
    ]
    .into_iter()
    .map(|key| {
        (
            key.to_string(),
            render::value_at(&API_KEY, data, &format!("/{key}")),
        )
    })
    .collect();
    format!(
        "{}\n\nNOTE: The clientSecret is shown ONLY ONCE. Store it securely.",
        render::labelled(&rows).join("\n")
    )
}

pub async fn dispatch(ctx: &Ctx, command: ApiKeysCommand) -> Result<()> {
    match command {
        ApiKeysCommand::Create {
            merchant_id,
            api_key_name,
        } => {
            let body = build_create_api_key_body(&merchant_id, &api_key_name)?;
            let resp = ctx
                .api
                .request(Method::POST, "/v2/partner/api-keys", &[], Some(body))
                .await?;
            let data = common::body_of(resp.body)?;
            match ctx.output {
                OutputFormat::Table => {
                    println!("{}", created_key_table(&data));
                    Ok(())
                }
                _ => render::one(ctx, &API_KEY, &data, resp.correlation_id),
            }
        }
        ApiKeysCommand::List(args) => {
            let query = build_list_api_keys_query(&args)?;
            common::list(
                ctx,
                &API_KEY,
                "/v2/partner/api-keys",
                &query,
                &args.pagination,
            )
            .await
        }
        ApiKeysCommand::Revoke { client_id, .. } => {
            common::delete(
                ctx,
                &API_KEY,
                ApiPath::from("/v2/partner/api-keys").id(&client_id)?,
                &client_id,
                "revoked",
                &format!("Revoked key {client_id}."),
                &format!("No key {client_id} was found; nothing was revoked."),
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_create_body_carries_both_required_fields_under_their_wire_names() {
        assert_eq!(
            build_create_api_key_body("m-1", "Production API Key").unwrap(),
            serde_json::json!({
                "merchantId": "m-1",
                "apiKeyName": "Production API Key"})
        );
    }

    #[test]
    fn both_required_fields_are_refused_when_blank() {
        assert!(build_create_api_key_body("", "Production API Key").is_err());
        assert!(build_create_api_key_body("m-1", "   ").is_err());
    }

    #[test]
    fn the_list_query_sends_each_flag_under_its_wire_name() {
        let args = ListApiKeysArgs {
            merchant_id: Some("m-1".into()),
            sort_by: Some("lastUsedOn".into()),
            desc: true,
            pagination: PaginationArgs {
                page_index: Some(2),
                page_size: Some(10),
                ..Default::default()
            },
            ..Default::default()
        };
        let query = build_list_api_keys_query(&args).unwrap();
        for pair in [
            ("pageIndex", "2"),
            ("pageSize", "10"),
            ("sortOrder", "desc"),
            ("sortBy", "lastUsedOn"),
            ("merchantId", "m-1"),
        ] {
            assert!(
                query.iter().any(|(k, v)| (*k, v.as_str()) == pair),
                "{pair:?} missing from {query:?}"
            );
        }
    }

    /// An empty merchant filter would list every merchant's keys, the
    /// opposite of what was asked.
    #[test]
    fn an_empty_merchant_filter_is_refused() {
        let args = ListApiKeysArgs {
            merchant_id: Some(String::new()),
            ..Default::default()
        };
        assert!(build_list_api_keys_query(&args).is_err());
    }

    #[test]
    fn no_flags_send_no_query() {
        assert!(
            build_list_api_keys_query(&ListApiKeysArgs::default())
                .unwrap()
                .is_empty()
        );
    }
}
