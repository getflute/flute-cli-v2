//! `merchants`: the merchants a partner account manages.
//!
//! One read, and it needs a partner token: a merchant token is answered 403.

use crate::Ctx;
use crate::cli::common::{self, PaginationArgs};
use crate::cli::render::{Cell, Column, Resource};
use anyhow::Result;

#[derive(clap::Subcommand, Debug)]
pub enum MerchantsCommand {
    /// List the merchants the partner account manages
    /// (GET /v2/partner/merchants).
    List(ListMerchantsArgs),
}

/// The `merchantStatus` filter.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum, serde::Serialize)]
pub enum MerchantStatus {
    Active,
    Closed,
    Suspended,
}

#[derive(clap::Args, Debug, Default)]
pub struct ListMerchantsArgs {
    #[command(flatten)]
    pub pagination: PaginationArgs,
    /// Sort results by this field.
    #[arg(
        long,
        id = "merchant_sort_by",
        value_name = "SORT_BY",
        value_parser = [
            "contactFirstName",
            "contactLastName",
            "createdOn",
            "lastTransactionOn",
            "merchantCompanyName",
            "merchantStatus",
            "transactionCount30Days",
            "transactionVolume30Days",
        ]
    )]
    pub sort_by: Option<String>,
    /// Sort ascending. With neither `--asc` nor `--desc`, the server's default
    /// order applies.
    #[arg(long, id = "merchant_asc", conflicts_with = "merchant_desc")]
    pub asc: bool,
    /// Sort descending.
    #[arg(long, id = "merchant_desc")]
    pub desc: bool,
    /// Case-insensitive text matched against the company name, the main
    /// contact's name and email, and the merchant id.
    #[arg(long, id = "merchant_search", value_name = "SEARCH")]
    pub search: Option<String>,
    /// Filter by status: `active`, `closed` or `suspended`.
    #[arg(
        long = "status",
        value_enum,
        id = "merchant_status",
        value_name = "STATUS"
    )]
    pub merchant_status: Option<MerchantStatus>,
    /// Filter by merchant category code, e.g. `5411`.
    #[arg(long, value_name = "MCC_CODE")]
    pub mcc_code: Option<String>,
    /// Created at or after this ISO 8601 date-time; a date alone is the
    /// start of that day, and a value without an offset is UTC.
    #[arg(long, id = "merchant_created_from", value_name = "CREATED_FROM")]
    pub created_from: Option<String>,
    /// Created at or before this ISO 8601 date-time; a date alone covers that
    /// whole day.
    #[arg(long, id = "merchant_created_to", value_name = "CREATED_TO")]
    pub created_to: Option<String>,
    /// Latest transaction at or after this ISO 8601 date-time.
    #[arg(long, value_name = "LAST_TRANSACTION_FROM")]
    pub last_transaction_from: Option<String>,
    /// Latest transaction at or before this ISO 8601 date-time; a date alone
    /// covers that whole day.
    #[arg(long, value_name = "LAST_TRANSACTION_TO")]
    pub last_transaction_to: Option<String>,
}

/// The `GET /v2/partner/merchants` query, omitting every absent flag.
pub fn build_list_merchants_query(args: &ListMerchantsArgs) -> Result<Vec<(&'static str, String)>> {
    args.pagination.validate()?;
    let mut query = args.pagination.query();
    query.extend(common::sort_order(args.asc, args.desc));
    common::push_str(&mut query, "sortBy", &args.sort_by);
    common::push_str(&mut query, "search", &args.search);
    if let Some(v) = args.merchant_status {
        query.push(("merchantStatus", common::wire(v)));
    }
    common::push_id(&mut query, "--mcc-code", "mccCode", &args.mcc_code)?;
    common::push_str(&mut query, "createdFrom", &args.created_from);
    common::push_str(&mut query, "createdTo", &args.created_to);
    common::push_str(
        &mut query,
        "lastTransactionFrom",
        &args.last_transaction_from,
    );
    common::push_str(&mut query, "lastTransactionTo", &args.last_transaction_to);
    Ok(query)
}

/// A partner's merchant: who it is, then how it is trading.
pub static MERCHANT: Resource = Resource {
    object: "merchant",
    object_list: "merchant_list",
    id: "/merchantId",
    detail: &[
        "/merchantId",
        "/merchantCompanyName",
        "/merchantStatus",
        "/mccCode",
        "/contactFirstName",
        "/contactLastName",
        "/apiKeyCount",
        "/transactionCount30Days",
        "/transactionVolume30Days",
        "/lastTransactionOn",
    ],
    columns: &[
        Column {
            header: "ID",
            width: 36,
            cell: Cell::Path("/merchantId"),
        },
        Column {
            header: "COMPANY",
            width: 28,
            cell: Cell::Path("/merchantCompanyName"),
        },
        Column {
            header: "STATUS",
            width: 10,
            cell: Cell::Path("/merchantStatus"),
        },
        Column {
            header: "MCC",
            width: 6,
            cell: Cell::Path("/mccCode"),
        },
        Column {
            header: "KEYS",
            width: 5,
            cell: Cell::Path("/apiKeyCount"),
        },
    ],
    amounts: &["/transactionVolume30Days"],
    yes_no: &[],
};

pub async fn dispatch(ctx: &Ctx, command: MerchantsCommand) -> Result<()> {
    match command {
        MerchantsCommand::List(args) => {
            let query = build_list_merchants_query(&args)?;
            common::list(
                ctx,
                &MERCHANT,
                "/v2/partner/merchants",
                &query,
                &args.pagination,
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An MCC narrows the list to one category; dropped, the command would
    /// answer with every merchant, so a blank one is refused.
    #[test]
    fn a_blank_mcc_code_is_refused() {
        for blank in ["", "  "] {
            let args = ListMerchantsArgs {
                mcc_code: Some(blank.into()),
                ..Default::default()
            };
            let err = build_list_merchants_query(&args).unwrap_err().to_string();
            assert!(err.contains("--mcc-code"), "{err}");
        }
    }

    #[test]
    fn each_filter_is_sent_under_its_wire_name() {
        let args = ListMerchantsArgs {
            sort_by: Some("createdOn".into()),
            asc: true,
            search: Some("cafe".into()),
            merchant_status: Some(MerchantStatus::Suspended),
            mcc_code: Some("5411".into()),
            created_from: Some("2026-01-01".into()),
            created_to: Some("2026-02-01".into()),
            last_transaction_from: Some("2026-03-01".into()),
            last_transaction_to: Some("2026-04-01".into()),
            ..Default::default()
        };
        let query = build_list_merchants_query(&args).unwrap();
        for pair in [
            ("sortBy", "createdOn"),
            ("sortOrder", "asc"),
            ("search", "cafe"),
            ("merchantStatus", "Suspended"),
            ("mccCode", "5411"),
            ("createdFrom", "2026-01-01"),
            ("createdTo", "2026-02-01"),
            ("lastTransactionFrom", "2026-03-01"),
            ("lastTransactionTo", "2026-04-01"),
        ] {
            assert!(
                query.iter().any(|(k, v)| (*k, v.as_str()) == pair),
                "{pair:?} missing from {query:?}"
            );
        }
    }

    #[test]
    fn no_flags_send_no_query() {
        assert!(
            build_list_merchants_query(&ListMerchantsArgs::default())
                .unwrap()
                .is_empty()
        );
    }
}
