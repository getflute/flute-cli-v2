//! `payment-sessions`: create, get, cancel.
//!
//! A session is created as a Flute Checkout session, on a page Flute hosts,
//! or as a Flute Elements session, for a page the merchant builds; `--type`
//! picks the route. Checkout refuses `SaveMethod`, so a save-method session
//! with no `--type` is an Elements session. The two request schemas declare **nothing** required, and
//! their `baseAmount` carries three mutually exclusive rules that live only in the
//! description: greater than zero for a paying session, exactly zero for a
//! vault-only one, and null for a flexible-amount session whose amount is set
//! at checkout. OpenAPI cannot express any of the three, so they are enforced
//! here — the alternative is a round trip that returns the same answer with a
//! worse message.
//!
//! `cancel` is the one destructive verb in the API that is neither a delete
//! nor a revoke, and it is not idempotent: a repeat is a 409 and an unknown id
//! is a 404, exit 4.

use crate::Ctx;
use crate::api::ApiPath;
use crate::cli::common::{self, TaxMode};
use crate::cli::money::{self, parse_amount, parse_tax_rate, to_amount_number};
use crate::cli::render::{self, Cell, Column, Resource};
use anyhow::Result;
use reqwest::Method;
use rust_decimal::Decimal;
use serde_json::{Map, Value};

/// What the session is for.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, clap::ValueEnum, serde::Serialize)]
pub enum SessionMode {
    /// Take a payment (default).
    #[default]
    Payment,
    /// Store a payment method and take nothing.
    SaveMethod,
    /// Take a payment and store the payment method.
    PaymentAndSave,
}

impl SessionMode {
    /// Whether this mode takes money, which is what decides the amount rule.
    fn charges(self) -> bool {
        matches!(self, Self::Payment | Self::PaymentAndSave)
    }
}

/// Who builds the payment page, which is what picks the create route.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum SessionType {
    /// Flute hosts the page; the response carries its `checkoutUrl`.
    Checkout,
    /// The merchant builds the page with the Flute Elements SDK.
    Elements,
}

impl SessionType {
    pub fn route(self) -> &'static str {
        match self {
            Self::Checkout => "/v2/payment-sessions/checkout",
            Self::Elements => "/v2/payment-sessions/elements",
        }
    }
}

/// What happens to the payer's details once the session completes.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum, serde::Serialize)]
pub enum CustomerHandling {
    CreateCustomer,
    TokenOnly,
}

#[allow(clippy::large_enum_variant)]
#[derive(clap::Subcommand, Debug)]
pub enum PaymentSessionsCommand {
    /// Create a new payment session (POST /v2/payment-sessions/checkout, or
    /// /v2/payment-sessions/elements with `--type elements` or
    /// `--mode save-method`).
    Create(CreatePaymentSessionArgs),
    /// Fetch a single payment session by ID
    /// (GET /v2/payment-sessions/{paymentSessionId}).
    Get {
        /// Payment session UUID to retrieve (positional).
        payment_session_id: String,
    },
    /// Cancel a payment session
    /// (POST /v2/payment-sessions/{paymentSessionId}/cancel).
    ///
    /// Requires `--yes` to prevent accidental cancellation.
    Cancel {
        /// Payment session UUID to cancel (positional).
        payment_session_id: String,
        /// Confirm the cancellation (required).
        #[arg(long)]
        yes: bool,
        #[command(flatten)]
        idempotency: crate::cli::common::IdempotencyArgs,
    },
}

#[derive(clap::Args, Debug, Default)]
pub struct CreatePaymentSessionArgs {
    /// Session type: `checkout`, a page Flute hosts, or `elements`, a page
    /// built with the Flute Elements SDK. Defaults to `elements` for
    /// `--mode save-method`, which checkout refuses, and to `checkout`
    /// otherwise.
    #[arg(long = "type", value_enum, value_name = "TYPE")]
    pub session_type: Option<SessionType>,
    /// Session mode: `payment` (default), `save-method` or
    /// `payment-and-save`.
    #[arg(long, value_enum)]
    pub mode: Option<SessionMode>,
    /// Amount to charge. Plain decimal, e.g. `100.00`. Omit for a session the
    /// payer fills in at checkout; a `save-method` session needs no flag.
    #[arg(long = "amount", value_parser = parse_amount,
          id = "session_amount", value_name = "AMOUNT",
          allow_negative_numbers = true)]
    pub amount: Option<Decimal>,
    /// Tip amount added to the amount charged.
    #[arg(long, value_parser = parse_amount,
          id = "session_tip_amount", value_name = "TIP_AMOUNT",
          allow_negative_numbers = true)]
    pub tip_amount: Option<Decimal>,
    /// Customer UUID to link the session to.
    #[arg(long, id = "session_customer_id", value_name = "CUSTOMER_ID")]
    pub customer_id: Option<String>,
    /// What to keep once the session completes: `create-customer` or
    /// `token-only`.
    #[arg(long, value_enum)]
    pub customer_handling: Option<CustomerHandling>,
    /// Merchant-assigned reference ID, part of the duplicate-check key.
    #[arg(long, id = "session_reference_id", value_name = "REFERENCE_ID")]
    pub reference_id: Option<String>,
    /// Where to send the payer after a successful payment. Checkout only.
    #[arg(long)]
    pub return_url: Option<String>,
    /// Bypass address verification. Only meaningful on a paying session.
    #[arg(long)]
    pub skip_address_verification: bool,
    /// Display name shown on the checkout page. Checkout only.
    #[arg(long)]
    pub page_name: Option<String>,
    /// UTC expiry (ISO 8601, ending in `Z`), e.g. `2030-09-15T00:00:00Z`.
    /// Omit for a session that never expires.
    #[arg(long, value_parser = crate::groups::payment_links::parse_utc_expiry)]
    pub expires_at: Option<String>,
    /// Arbitrary `key=value` pair to attach, handed back on the read. Repeat
    /// the flag for several pairs.
    #[arg(long = "metadata", value_name = "KEY=VALUE")]
    pub metadata: Vec<String>,
    /// Accept card payments. With neither `--card-enabled` nor
    /// `--ach-enabled`, nor a processor id for either, the session offers
    /// every payment method the account has an active processor for.
    #[arg(long = "card-enabled", id = "session_card_enabled")]
    pub card_enabled: bool,
    /// Charge card payments through this processor.
    #[arg(
        long = "card-processor-id",
        id = "session_card_processor_id",
        value_name = "CARD_PROCESSOR_ID"
    )]
    pub card_processor_id: Option<String>,
    /// Accept ACH payments. With neither `--card-enabled` nor
    /// `--ach-enabled`, nor a processor id for either, the session offers
    /// every payment method the account has an active processor for.
    #[arg(long = "ach-enabled", id = "session_ach_enabled")]
    pub ach_enabled: bool,
    /// Charge ACH payments through this processor.
    #[arg(
        long = "ach-processor-id",
        id = "session_ach_processor_id",
        value_name = "ACH_PROCESSOR_ID"
    )]
    pub ach_processor_id: Option<String>,
    /// Tax as a plain amount, e.g. `1.00`. The API requires `--tax-mode` with
    /// exactly one of `--tax-rate` or `--tax-amount`.
    #[arg(long, id = "session_tax_amount", value_parser = parse_amount,
          value_name = "TAX_AMOUNT", allow_negative_numbers = true)]
    pub tax_amount: Option<Decimal>,
    /// Tax as a percentage, e.g. `8.5` for 8.5%. The API requires `--tax-mode`
    /// with exactly one of `--tax-rate` or `--tax-amount`.
    #[arg(long, id = "session_tax_rate", value_parser = parse_tax_rate,
          value_name = "TAX_RATE", allow_negative_numbers = true)]
    pub tax_rate: Option<Decimal>,
    /// Whether the tax is added to the amount (`exclusive`) or included in it
    /// (`inclusive`). Sent with exactly one of `--tax-rate` or `--tax-amount`.
    #[arg(long, id = "session_tax_mode", value_enum, value_name = "TAX_MODE")]
    pub tax_mode: Option<TaxMode>,
    /// Ask for faster ACH processing. Requires `--ach-enabled`, and the
    /// merchant's ACH settings must allow it.
    #[arg(
        long = "ach-faster-processing",
        id = "session_ach_faster_processing",
        requires = "session_ach_enabled"
    )]
    pub ach_faster_processing: bool,
    #[command(flatten)]
    pub idempotency: crate::cli::common::IdempotencyArgs,
}

/// The amount rules the description carries and the schema cannot.
///
/// Each refusal spends no round trip on an answer the CLI could already give,
/// and each names the alternative — a zero and an absent amount mean
/// different things here, which is exactly the pair a caller confuses.
fn resolved_amount(args: &CreatePaymentSessionArgs) -> Result<Option<Decimal>> {
    let mode = args.mode.unwrap_or_default();
    match (mode.charges(), args.amount) {
        (true, Some(v)) if v <= Decimal::ZERO => anyhow::bail!(
            "a {} session must charge more than zero. Omit --amount entirely for \
             a session the payer fills in at checkout.",
            common::wire(mode)
        ),
        (false, Some(v)) if v != Decimal::ZERO => anyhow::bail!(
            "a save-method session stores a payment method and charges nothing, \
             so its amount must be zero (got {v})"
        ),
        // A vault-only session's amount is zero rather than absent: absent is
        // documented as a flexible amount, which a session that takes no
        // payment cannot have.
        (false, None) => Ok(Some(Decimal::ZERO)),
        (_, other) => Ok(other),
    }
}

/// The session type `--type` names, or the one `--mode` implies without it.
///
/// Checkout answers `SaveMethod` with a 400 naming Elements as the way to
/// save a payment method, so a save-method session defaults to Elements and an
/// explicit `--type checkout` is refused here.
pub fn resolved_type(args: &CreatePaymentSessionArgs) -> Result<SessionType> {
    let save = args.mode == Some(SessionMode::SaveMethod);
    match args.session_type {
        Some(SessionType::Checkout) if save => anyhow::bail!(
            "a checkout session cannot save a payment method; use --type elements \
             with --mode save-method, or omit --type"
        ),
        Some(t) => Ok(t),
        None if save => Ok(SessionType::Elements),
        None => Ok(SessionType::Checkout),
    }
}

/// Build the `CreateCheckoutSessionRequestDto` or
/// `CreateElementsSessionRequestDto` body, as [`resolved_type`] names.
pub fn build_create_payment_session_body(args: &CreatePaymentSessionArgs) -> Result<Value> {
    let session_type = resolved_type(args)?;
    let mut body = Map::new();
    if let Some(mode) = args.mode {
        body.insert("paymentSessionMode".into(), serde_json::json!(mode));
    }
    if let Some(v) = resolved_amount(args)? {
        body.insert("baseAmount".into(), to_amount_number(v)?);
    }
    if let Some(v) = args.tip_amount {
        if !args.mode.unwrap_or_default().charges() {
            anyhow::bail!("a save-method session charges nothing, so it takes no --tip-amount");
        }
        if v <= Decimal::ZERO {
            anyhow::bail!("--tip-amount must be greater than zero");
        }
        body.insert("tipAmount".into(), to_amount_number(v)?);
    }
    if let Some(v) = args.customer_handling {
        body.insert("customerHandling".into(), serde_json::json!(v));
    }
    // A bare switch cannot distinguish "not passed" from "passed false", so
    // only the true case is sent and the server's default governs otherwise.
    if args.skip_address_verification {
        body.insert("skipAddressVerification".into(), Value::Bool(true));
    }
    common::put_str(&mut body, "customerId", &args.customer_id);
    common::put_str(&mut body, "referenceId", &args.reference_id);
    common::put_str(&mut body, "returnUrl", &args.return_url);
    common::put_str(&mut body, "pageName", &args.page_name);
    common::put_str(&mut body, "expiresOn", &args.expires_at);

    common::put_metadata(&mut body, &args.metadata)?;

    let mut methods = common::payment_methods(
        (
            common::offered(args.card_enabled, &args.card_processor_id),
            &args.card_processor_id,
        ),
        (
            common::offered(args.ach_enabled, &args.ach_processor_id),
            &args.ach_processor_id,
        ),
    )?;
    if args.ach_faster_processing {
        common::set_ach_faster_processing(&mut methods, true);
    }
    if !methods.is_empty() {
        body.insert("paymentMethods".into(), Value::Object(methods));
    }
    common::put_tax(&mut body, args.tax_amount, args.tax_rate, args.tax_mode)?;
    if !args.mode.unwrap_or_default().charges() {
        refuse_checkout_flags(args)?;
    }
    if session_type == SessionType::Elements {
        refuse_hosted_page_flags(args)?;
    }
    Ok(Value::Object(body))
}

/// An Elements session's page is the merchant's own, and the API refuses the
/// fields that configure a hosted one with a 400.
fn refuse_hosted_page_flags(args: &CreatePaymentSessionArgs) -> Result<()> {
    let given: Vec<&str> = [
        ("--return-url", common::given(&args.return_url).is_some()),
        ("--page-name", common::given(&args.page_name).is_some()),
    ]
    .into_iter()
    .filter_map(|(flag, given)| given.then_some(flag))
    .collect();
    if !given.is_empty() {
        anyhow::bail!(
            "an elements session has no hosted page, so it takes no {}",
            given.join(", ")
        );
    }
    Ok(())
}

/// A save-method session has no checkout page, and the API refuses every
/// field that configures one — the payment methods, the page's name, its
/// expiry, the return URL, the metadata, the tax and faster ACH processing — with
/// a 400.
fn refuse_checkout_flags(args: &CreatePaymentSessionArgs) -> Result<()> {
    let set = |v: &Option<String>| common::given(v).is_some();
    let given: Vec<&str> = [
        ("--card-enabled", args.card_enabled),
        ("--card-processor-id", set(&args.card_processor_id)),
        ("--ach-enabled", args.ach_enabled),
        ("--ach-processor-id", set(&args.ach_processor_id)),
        ("--return-url", set(&args.return_url)),
        ("--page-name", set(&args.page_name)),
        ("--expires-at", set(&args.expires_at)),
        ("--metadata", !args.metadata.is_empty()),
        ("--tax-amount", args.tax_amount.is_some()),
        ("--tax-rate", args.tax_rate.is_some()),
        ("--tax-mode", args.tax_mode.is_some()),
        ("--ach-faster-processing", args.ach_faster_processing),
    ]
    .into_iter()
    .filter_map(|(flag, given)| given.then_some(flag))
    .collect();
    if !given.is_empty() {
        anyhow::bail!(
            "a save-method session has no checkout page, so it takes no {}",
            given.join(", ")
        );
    }
    Ok(())
}

/// What a payment session is worth saying: what it is for, then what it
/// carries, then what it became.
pub static PAYMENT_SESSION: Resource = Resource {
    object: "payment_session",
    object_list: "payment_session_list",
    id: "/paymentSessionId",
    detail: &[
        "/paymentSessionId",
        "/paymentSessionType",
        "/paymentSessionStatus",
        "/paymentSessionMode",
        "/baseAmount",
        "/currencyCode",
        "/referenceId",
        "/checkoutUrl",
        "/expiresOn",
        "/paymentSessionResult/linkedTransaction/transactionId",
        "/paymentSessionResult/linkedTransaction/transactionStatus",
        "/paymentSessionResult/paymentMethod/paymentMethodId",
    ],
    // No list endpoint, so these columns are never reached today. They name
    // what a collection of sessions would be worth showing if one arrives.
    columns: &[
        Column {
            header: "ID",
            width: 36,
            cell: Cell::Path("/paymentSessionId"),
        },
        Column {
            header: "STATUS",
            width: 12,
            cell: Cell::Path("/paymentSessionStatus"),
        },
        Column {
            header: "MODE",
            width: 16,
            cell: Cell::Path("/paymentSessionMode"),
        },
    ],
    amounts: &["/baseAmount", "/tipAmount", "/taxAmount"],
    yes_no: &[],
};

pub async fn dispatch(ctx: &Ctx, command: PaymentSessionsCommand) -> Result<()> {
    match command {
        PaymentSessionsCommand::Create(args) => {
            let body = build_create_payment_session_body(&args)?;
            money::note_fractional_rates(&[("--tax-rate", args.tax_rate)]);
            let resp = ctx
                .api
                .request_keyed(
                    Method::POST,
                    resolved_type(&args)?.route(),
                    Some(body),
                    args.idempotency.key()?,
                )
                .await?;
            render::one(
                ctx,
                &PAYMENT_SESSION,
                &common::body_of(resp.body)?,
                resp.correlation_id,
            )
        }
        PaymentSessionsCommand::Get { payment_session_id } => {
            let resp = ctx
                .api
                .request(
                    Method::GET,
                    ApiPath::from("/v2/payment-sessions").id(&payment_session_id)?,
                    &[],
                    None,
                )
                .await?;
            render::one(
                ctx,
                &PAYMENT_SESSION,
                &common::body_of(resp.body)?,
                resp.correlation_id,
            )
        }
        PaymentSessionsCommand::Cancel {
            payment_session_id,
            idempotency,
            ..
        } => {
            // A cancelled session still exists and refuses a repeat with a 409,
            // so a 404 is an id the server never had: plain not-found.
            let resp = ctx
                .api
                .request_keyed(
                    Method::POST,
                    ApiPath::from("/v2/payment-sessions")
                        .id(&payment_session_id)?
                        .seg("cancel"),
                    None,
                    idempotency.key()?,
                )
                .await?;
            render::confirmed(
                ctx,
                &PAYMENT_SESSION,
                &payment_session_id,
                "cancelled",
                &format!("Cancelled payment session {payment_session_id}."),
                resp.correlation_id,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A blank hosted-page flag sends nothing, so neither an elements session
    /// nor a save-method session refuses it.
    #[test]
    fn a_blank_hosted_page_flag_is_not_refused() {
        for (session_type, mode) in [
            (Some(SessionType::Elements), None),
            (None, Some(SessionMode::SaveMethod)),
        ] {
            let args = CreatePaymentSessionArgs {
                session_type,
                mode,
                return_url: Some(String::new()),
                page_name: Some("  ".into()),
                ..Default::default()
            };
            let body = build_create_payment_session_body(&args).unwrap();
            assert!(body.get("returnUrl").is_none(), "{body}");
            assert!(body.get("pageName").is_none(), "{body}");
        }
    }
    use crate::cli::common::metadata_pair;

    /// Nothing is required, and an absent amount is a flexible-amount
    /// session — so no flags at all is a legal request.
    #[test]
    fn a_create_with_no_flags_is_an_empty_body() {
        let body = build_create_payment_session_body(&CreatePaymentSessionArgs::default()).unwrap();
        assert_eq!(body, serde_json::json!({}));
    }

    /// An empty processor id is a value that went missing, such as an unset
    /// shell variable, and sending the method without it would route payments
    /// through the account's default processor instead of the one named.
    #[test]
    fn an_empty_processor_id_is_refused() {
        for (flag, args) in [
            (
                "--card-processor-id",
                CreatePaymentSessionArgs {
                    card_enabled: true,
                    card_processor_id: Some(String::new()),
                    ..Default::default()
                },
            ),
            (
                "--ach-processor-id",
                CreatePaymentSessionArgs {
                    ach_processor_id: Some(String::new()),
                    ..Default::default()
                },
            ),
        ] {
            let err = build_create_payment_session_body(&args)
                .unwrap_err()
                .to_string();
            assert!(err.contains(flag), "{flag}: {err}");
        }
    }

    #[test]
    fn every_create_flag_reaches_the_body_under_its_wire_name() {
        let args = CreatePaymentSessionArgs {
            session_type: Some(SessionType::Checkout),
            mode: Some(SessionMode::PaymentAndSave),
            amount: Some("25.00".parse().unwrap()),
            tip_amount: Some("14.50".parse().unwrap()),
            customer_id: Some("cus-1".into()),
            customer_handling: Some(CustomerHandling::TokenOnly),
            reference_id: Some("ORDER-10001".into()),
            return_url: Some("https://example.com/done".into()),
            skip_address_verification: true,
            page_name: Some("Checkout".into()),
            expires_at: Some("2027-02-19T20:24:52.934Z".into()),
            metadata: vec!["orderId=9921".into()],
            card_enabled: true,
            card_processor_id: Some("pp-card".into()),
            ach_enabled: true,
            ach_processor_id: Some("pp-ach".into()),
            tax_rate: Some("8.5".parse().unwrap()),
            tax_amount: None,
            tax_mode: Some(TaxMode::Exclusive),
            ach_faster_processing: true,
            idempotency: Default::default(),
        };
        let body = build_create_payment_session_body(&args).unwrap();
        assert_eq!(body["taxRate"].to_string(), "8.5");
        assert_eq!(body["taxMode"], "Exclusive");
        assert!(body.get("taxAmount").is_none());
        assert_eq!(body["paymentMethods"]["ach"]["fasterProcessing"], true);
        assert_eq!(body["paymentMethods"]["ach"]["enabled"], true);
        assert_eq!(body["paymentSessionMode"], "PaymentAndSave");
        assert_eq!(body["baseAmount"].to_string(), "25.00");
        assert_eq!(body["tipAmount"].to_string(), "14.50");
        assert_eq!(body["customerId"], "cus-1");
        assert_eq!(body["customerHandling"], "TokenOnly");
        assert_eq!(body["referenceId"], "ORDER-10001");
        assert_eq!(body["returnUrl"], "https://example.com/done");
        assert_eq!(body["skipAddressVerification"], true);
        assert_eq!(body["pageName"], "Checkout");
        assert_eq!(body["expiresOn"], "2027-02-19T20:24:52.934Z");
        assert_eq!(body["metadata"]["orderId"], "9921");
        assert_eq!(body["paymentMethods"]["card"]["processorId"], "pp-card");
        assert_eq!(body["paymentMethods"]["ach"]["processorId"], "pp-ach");
    }

    /// The schema requires a supplied tip to be greater than zero, so a zero
    /// tip is refused before the wire rather than spent on a 400.
    #[test]
    fn a_zero_tip_is_refused() {
        let args = CreatePaymentSessionArgs {
            amount: Some("25.00".parse().unwrap()),
            tip_amount: Some(Decimal::ZERO),
            ..Default::default()
        };
        let err = build_create_payment_session_body(&args)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("--tip-amount must be greater than zero"),
            "{err}"
        );
    }

    /// A vault-only session's amount is **zero and present**, because absent
    /// is documented as a flexible amount and a session that charges nothing
    /// cannot have one.
    #[test]
    fn a_vault_only_session_sends_a_zero_amount_rather_than_none() {
        let args = CreatePaymentSessionArgs {
            mode: Some(SessionMode::SaveMethod),
            ..Default::default()
        };
        let body = build_create_payment_session_body(&args).unwrap();
        assert_eq!(body["paymentSessionMode"], "SaveMethod");
        assert_eq!(body["baseAmount"].to_string(), "0");
    }

    /// And a vault-only session with money on it is a contradiction.
    #[test]
    fn a_vault_only_session_refuses_a_nonzero_amount() {
        let args = CreatePaymentSessionArgs {
            mode: Some(SessionMode::SaveMethod),
            amount: Some("25.00".parse().unwrap()),
            ..Default::default()
        };
        let err = build_create_payment_session_body(&args)
            .unwrap_err()
            .to_string();
        assert!(err.contains("save-method"), "{err}");
    }

    /// A tip is money too, so a vault-only session refuses one.
    #[test]
    fn a_vault_only_session_refuses_a_tip() {
        let args = CreatePaymentSessionArgs {
            mode: Some(SessionMode::SaveMethod),
            tip_amount: Some("5.00".parse().unwrap()),
            ..Default::default()
        };
        let err = build_create_payment_session_body(&args)
            .unwrap_err()
            .to_string();
        assert!(err.contains("--tip-amount"), "{err}");
    }

    /// The API refuses every checkout-page field on a save-method session,
    /// so each is refused here and named by its flag.
    #[test]
    fn a_vault_only_session_refuses_every_checkout_flag() {
        let s = |v: &str| Some(v.to_string());
        for (flag, args) in [
            (
                "--card-enabled",
                CreatePaymentSessionArgs {
                    card_enabled: true,
                    ..Default::default()
                },
            ),
            (
                "--card-processor-id",
                CreatePaymentSessionArgs {
                    card_processor_id: s("pp"),
                    ..Default::default()
                },
            ),
            (
                "--ach-enabled",
                CreatePaymentSessionArgs {
                    ach_enabled: true,
                    ..Default::default()
                },
            ),
            (
                "--ach-processor-id",
                CreatePaymentSessionArgs {
                    ach_processor_id: s("pp"),
                    ..Default::default()
                },
            ),
            (
                "--return-url",
                CreatePaymentSessionArgs {
                    return_url: s("https://example.com"),
                    ..Default::default()
                },
            ),
            (
                "--page-name",
                CreatePaymentSessionArgs {
                    page_name: s("P"),
                    ..Default::default()
                },
            ),
            (
                "--expires-at",
                CreatePaymentSessionArgs {
                    expires_at: s("2027-01-01T00:00:00Z"),
                    ..Default::default()
                },
            ),
            (
                "--metadata",
                CreatePaymentSessionArgs {
                    metadata: vec!["a=b".into()],
                    ..Default::default()
                },
            ),
            (
                "--tax-rate",
                CreatePaymentSessionArgs {
                    tax_rate: Some("5".parse().unwrap()),
                    ..Default::default()
                },
            ),
            (
                "--tax-amount",
                CreatePaymentSessionArgs {
                    tax_amount: Some("1.00".parse().unwrap()),
                    ..Default::default()
                },
            ),
            (
                "--tax-mode",
                CreatePaymentSessionArgs {
                    tax_mode: Some(TaxMode::Inclusive),
                    ..Default::default()
                },
            ),
            (
                "--ach-faster-processing",
                CreatePaymentSessionArgs {
                    ach_faster_processing: true,
                    ..Default::default()
                },
            ),
        ] {
            let args = CreatePaymentSessionArgs {
                mode: Some(SessionMode::SaveMethod),
                ..args
            };
            let err = build_create_payment_session_body(&args)
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("save-method") && err.contains(flag),
                "{flag}: {err}"
            );
        }
    }

    /// The fields a save-method session does take still reach the body.
    #[test]
    fn a_vault_only_session_keeps_the_fields_it_takes() {
        let args = CreatePaymentSessionArgs {
            mode: Some(SessionMode::SaveMethod),
            customer_id: Some("cus-1".into()),
            customer_handling: Some(CustomerHandling::CreateCustomer),
            reference_id: Some("ORDER-1".into()),
            skip_address_verification: true,
            ..Default::default()
        };
        let body = build_create_payment_session_body(&args).unwrap();
        assert_eq!(body["customerId"], "cus-1");
        assert_eq!(body["referenceId"], "ORDER-1");
    }

    /// A paying session's zero is the other half of the same rule, and the
    /// message names the flexible alternative because that is what the caller
    /// probably meant.
    #[test]
    fn a_paying_session_refuses_a_zero_amount_and_names_the_alternative() {
        for mode in [
            None,
            Some(SessionMode::Payment),
            Some(SessionMode::PaymentAndSave),
        ] {
            let args = CreatePaymentSessionArgs {
                mode,
                amount: Some(Decimal::ZERO),
                ..Default::default()
            };
            let err = build_create_payment_session_body(&args)
                .unwrap_err()
                .to_string();
            assert!(err.contains("Omit --amount"), "{mode:?}: {err}");
        }
    }

    /// An absent amount on a paying session is a flexible-amount session, so
    /// the key is absent rather than zero.
    #[test]
    fn a_paying_session_with_no_amount_omits_the_key() {
        let args = CreatePaymentSessionArgs {
            mode: Some(SessionMode::Payment),
            ..Default::default()
        };
        let body = build_create_payment_session_body(&args).unwrap();
        assert!(body.get("baseAmount").is_none(), "{body}");
    }

    /// Only the first `=` separates a metadata pair: a query string or a URL
    /// as a value is ordinary rather than exotic.
    #[test]
    fn metadata_splits_on_the_first_equals_only() {
        assert_eq!(
            metadata_pair("query=a=b&c=d").unwrap(),
            ("query".to_string(), "a=b&c=d".to_string())
        );
        assert_eq!(
            metadata_pair("empty=").unwrap(),
            ("empty".to_string(), String::new())
        );
    }

    #[test]
    fn metadata_needs_a_key_and_a_separator() {
        assert!(metadata_pair("orderId").is_err());
        assert!(metadata_pair("=9921").is_err());
    }

    #[test]
    fn repeated_metadata_flags_become_one_object() {
        let args = CreatePaymentSessionArgs {
            metadata: vec!["a=1".into(), "b=2".into()],
            ..Default::default()
        };
        let body = build_create_payment_session_body(&args).unwrap();
        assert_eq!(body["metadata"]["a"], "1");
        assert_eq!(body["metadata"]["b"], "2");
        assert_eq!(body["metadata"].as_object().unwrap().len(), 2);
    }

    /// A processor id implies its method, as on a payment link.
    #[test]
    fn a_processor_id_alone_enables_its_method() {
        let args = CreatePaymentSessionArgs {
            ach_processor_id: Some("pp-ach".into()),
            ..Default::default()
        };
        let body = build_create_payment_session_body(&args).unwrap();
        assert_eq!(body["paymentMethods"]["ach"]["enabled"], true);
        assert!(body["paymentMethods"].get("card").is_none(), "{body}");
    }

    /// Absent is absent, never null.
    #[test]
    fn absent_flags_are_omitted_rather_than_nulled() {
        let body = build_create_payment_session_body(&CreatePaymentSessionArgs::default()).unwrap();
        for key in [
            "paymentSessionMode",
            "baseAmount",
            "tipAmount",
            "customerId",
            "customerHandling",
            "referenceId",
            "returnUrl",
            "skipAddressVerification",
            "pageName",
            "expiresOn",
            "metadata",
            "paymentMethods",
        ] {
            assert!(body.get(key).is_none(), "{key} should be absent");
        }
    }

    /// Each session type is created at its own route.
    #[test]
    fn each_type_names_its_own_route() {
        assert_eq!(
            SessionType::Checkout.route(),
            "/v2/payment-sessions/checkout"
        );
        assert_eq!(
            SessionType::Elements.route(),
            "/v2/payment-sessions/elements"
        );
    }

    /// Checkout refuses `SaveMethod`: without `--type` a save-method session
    /// is an Elements session, and `--type checkout` with it is refused.
    #[test]
    fn a_save_method_session_defaults_to_elements_and_refuses_checkout() {
        let typed = |session_type, mode| {
            resolved_type(&CreatePaymentSessionArgs {
                session_type,
                mode,
                ..Default::default()
            })
        };
        use SessionMode::*;
        use SessionType::*;
        assert_eq!(typed(None, None).unwrap(), Checkout);
        assert_eq!(typed(None, Some(Payment)).unwrap(), Checkout);
        assert_eq!(typed(None, Some(PaymentAndSave)).unwrap(), Checkout);
        assert_eq!(typed(None, Some(SaveMethod)).unwrap(), Elements);
        assert_eq!(typed(Some(Elements), Some(SaveMethod)).unwrap(), Elements);
        assert_eq!(typed(Some(Checkout), Some(Payment)).unwrap(), Checkout);
        let err = typed(Some(Checkout), Some(SaveMethod))
            .unwrap_err()
            .to_string();
        assert!(err.contains("--type elements"), "{err}");
    }

    /// An Elements session has no hosted page, and the API refuses the
    /// fields that configure one, so each is refused here and named.
    #[test]
    fn an_elements_session_refuses_the_hosted_page_flags() {
        for (flag, args) in [
            (
                "--return-url",
                CreatePaymentSessionArgs {
                    return_url: Some("https://example.com".into()),
                    ..Default::default()
                },
            ),
            (
                "--page-name",
                CreatePaymentSessionArgs {
                    page_name: Some("P".into()),
                    ..Default::default()
                },
            ),
        ] {
            let args = CreatePaymentSessionArgs {
                session_type: Some(SessionType::Elements),
                ..args
            };
            let err = build_create_payment_session_body(&args)
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("elements") && err.contains(flag),
                "{flag}: {err}"
            );
        }
    }
}
