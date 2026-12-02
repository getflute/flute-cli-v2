mod support;

use std::collections::BTreeSet;
use support::checks;
use support::spec;
use support::surface::SURFACE;

/// Every request property and query parameter of every mapped operation is
/// reachable, fixed deliberately, or excluded with a reason. Endpoint
/// coverage cannot see this.
#[test]
fn every_request_field_is_exposed_fixed_or_excluded() {
    checks::every_request_field_is_accounted_for(&SURFACE);
}

/// The reverse: a row naming a field the spec does not have is stale.
#[test]
fn no_surface_row_names_a_field_that_does_not_exist() {
    checks::no_surface_row_is_stale(&SURFACE);
}

/// Every flag named here must appear in that command's `--help`.
#[test]
fn every_exposed_flag_appears_in_help() {
    checks::exposed_flags_appear_in_help(&SURFACE);
}

/// One client-side flag enum, and the field whose bundle enum it must
/// equal.
struct Vocabulary {
    /// The CLI type the row binds, for the failure message.
    name: &'static str,
    values: fn() -> BTreeSet<String>,
    operation_id: &'static str,
    /// The surface matrix's spelling: `?name` for a query parameter, a JSON
    /// pointer for a request-body field.
    field: &'static str,
}

/// The values a clap value-enum puts on the wire.
///
/// Read from the type's `Serialize` derive rather than restated here, so a
/// wrong rename and a variant spelt by its Rust name both reach this
/// comparison.
fn vocabulary<T: clap::ValueEnum + serde::Serialize>() -> BTreeSet<String> {
    T::value_variants()
        .iter()
        .map(flute_cli2::cli::common::wire)
        .collect()
}

/// Every flag enum the CLI sends, against the field it is sent as.
///
/// An enum used at several operations is bound once: the bundle declares one
/// component per vocabulary, so a second row would re-read the same enum.
/// `transactions share-receipt --share-by` has no row: it offers `sms` alone,
/// the one channel the API accepts there, out of the `NotificationDeliveryMethod`
/// enum that `payment_links::ShareChannel` binds.
static VOCABULARIES: &[Vocabulary] = &[
    Vocabulary {
        name: "transactions::SecCode",
        values: || vocabulary::<flute_cli2::groups::transactions::SecCode>(),
        operation_id: "flute-v2-post-transactions",
        field: "/transactionDetails/achData/secCode",
    },
    Vocabulary {
        name: "transactions::SourceType",
        values: || vocabulary::<flute_cli2::groups::transactions::SourceType>(),
        operation_id: "flute-v2-get-transactions",
        field: "?sourceType",
    },
    Vocabulary {
        name: "transactions::TransactionStatus",
        values: || vocabulary::<flute_cli2::groups::transactions::TransactionStatus>(),
        operation_id: "flute-v2-get-transactions",
        field: "?transactionStatus",
    },
    Vocabulary {
        name: "terminals::TerminalStatusFilter",
        values: || vocabulary::<flute_cli2::groups::terminals::TerminalStatusFilter>(),
        operation_id: "flute-v2-get-terminals",
        field: "?terminalStatus",
    },
    Vocabulary {
        name: "terminals::TerminalMode",
        values: || vocabulary::<flute_cli2::groups::terminals::TerminalMode>(),
        operation_id: "flute-v2-get-terminals",
        field: "?terminalMode",
    },
    Vocabulary {
        name: "terminals::ConnectionStatus",
        values: || vocabulary::<flute_cli2::groups::terminals::ConnectionStatus>(),
        operation_id: "flute-v2-get-terminals",
        field: "?connectionStatus",
    },
    Vocabulary {
        name: "pos::InitiationChannel",
        values: || vocabulary::<flute_cli2::groups::pos::InitiationChannel>(),
        operation_id: "flute-v2-post-pos-transactions",
        field: "/initiationChannel",
    },
    Vocabulary {
        name: "pos::ReadingMethod",
        values: || vocabulary::<flute_cli2::groups::pos::ReadingMethod>(),
        operation_id: "flute-v2-post-pos-transactions",
        field: "/readingMethod",
    },
    Vocabulary {
        name: "pos::PosTransactionStatus",
        values: || vocabulary::<flute_cli2::groups::pos::PosTransactionStatus>(),
        operation_id: "flute-v2-get-pos-transactions",
        field: "?posTransactionStatus",
    },
    Vocabulary {
        name: "payment_links::LinkType",
        values: || vocabulary::<flute_cli2::groups::payment_links::LinkType>(),
        operation_id: "flute-v2-post-payment-links",
        field: "/linkType",
    },
    Vocabulary {
        name: "payment_links::PaymentLinkStatus",
        values: || vocabulary::<flute_cli2::groups::payment_links::PaymentLinkStatus>(),
        operation_id: "flute-v2-patch-payment-links-paymentlinkid",
        field: "/paymentLinkStatus",
    },
    Vocabulary {
        name: "payment_links::ShareChannel",
        values: || vocabulary::<flute_cli2::groups::payment_links::ShareChannel>(),
        operation_id: "flute-v2-post-payment-links-paymentlinkid-share",
        field: "/shareBy",
    },
    Vocabulary {
        name: "payment_sessions::SessionMode",
        values: || vocabulary::<flute_cli2::groups::payment_sessions::SessionMode>(),
        operation_id: "flute-v2-post-payment-sessions-checkout",
        field: "/paymentSessionMode",
    },
    Vocabulary {
        name: "payment_sessions::CustomerHandling",
        values: || vocabulary::<flute_cli2::groups::payment_sessions::CustomerHandling>(),
        operation_id: "flute-v2-post-payment-sessions-checkout",
        field: "/customerHandling",
    },
    Vocabulary {
        name: "common::AccountType",
        values: || vocabulary::<flute_cli2::cli::common::AccountType>(),
        operation_id: "flute-v2-post-payment-methods-ach",
        field: "/accountType",
    },
    Vocabulary {
        name: "common::AccountHolderType",
        values: || vocabulary::<flute_cli2::cli::common::AccountHolderType>(),
        operation_id: "flute-v2-post-payment-methods-ach",
        field: "/accountHolderType",
    },
    Vocabulary {
        name: "common::CaptureMethod",
        values: || vocabulary::<flute_cli2::cli::common::CaptureMethod>(),
        operation_id: "flute-v2-post-pos-transactions",
        field: "/captureMethod",
    },
    Vocabulary {
        name: "common::PricingType",
        values: || vocabulary::<flute_cli2::cli::common::PricingType>(),
        operation_id: "flute-v2-post-transactions",
        field: "/pricingType",
    },
    Vocabulary {
        name: "common::TaxMode",
        values: || vocabulary::<flute_cli2::cli::common::TaxMode>(),
        operation_id: "flute-v2-post-transactions-calculate-amount",
        field: "/taxMode",
    },
    Vocabulary {
        name: "payment_links::LinkMode",
        values: || vocabulary::<flute_cli2::groups::payment_links::LinkMode>(),
        operation_id: "flute-v2-post-payment-links",
        field: "/mode",
    },
    Vocabulary {
        name: "settlements::BatchStatus",
        values: || vocabulary::<flute_cli2::groups::settlements::BatchStatus>(),
        operation_id: "flute-v2-get-settlements-batches",
        field: "?batchStatus",
    },
    Vocabulary {
        name: "merchants::MerchantStatus",
        values: || vocabulary::<flute_cli2::groups::merchants::MerchantStatus>(),
        operation_id: "flute-v2-get-partner-merchants",
        field: "?merchantStatus",
    },
    Vocabulary {
        name: "applications::ApplicationStatus",
        values: || vocabulary::<flute_cli2::groups::applications::ApplicationStatus>(),
        operation_id: "flute-v2-get-applications",
        field: "?applicationStatus",
    },
    Vocabulary {
        name: "applications::DeliveryMethod",
        values: || vocabulary::<flute_cli2::groups::applications::DeliveryMethod>(),
        operation_id: "flute-v2-post-applications",
        field: "/deliveryMethod",
    },
    Vocabulary {
        name: "users::UserType",
        values: || vocabulary::<flute_cli2::groups::users::UserType>(),
        operation_id: "flute-v2-get-users",
        field: "?userType",
    },
];

/// Every flag value the CLI can send is a value the bundle declares, and every
/// value the bundle declares is one the CLI can send.
///
/// Set equality in both directions, because the two misses are different and
/// both are silent: a renamed value leaves the CLI sending what the API now
/// rejects, and a new value leaves it unable to send one at all — on a filter,
/// an empty page rather than an error.
#[test]
fn every_wire_vocabulary_matches_the_bundle() {
    for v in VOCABULARIES {
        assert_eq!(
            (v.values)(),
            spec::request_enum(v.operation_id, v.field),
            "{} does not offer the values {} declares at {}",
            v.name,
            v.operation_id,
            v.field
        );
    }
}

/// The two `settlements list` filters the bundle does not declare where the
/// CLI sends them.
#[test]
fn the_settlements_filters_match_the_bundle_where_it_declares_them() {
    // The batch list reports the same values it filters on.
    assert_eq!(
        vocabulary::<flute_cli2::groups::settlements::BatchStatus>(),
        spec::response_enum("flute-v2-get-settlements-batches", "/items/[]/batchStatus"),
        "settlements::BatchStatus does not offer the values the batch list \
         reports"
    );

    // The reference declares `sortOrder` as a plain string and documents its
    // two values in prose only, so they are fixed here: `--asc` is a boolean
    // because the direction has exactly these two values.
    let sort_order = spec::request_param_schema("flute-v2-get-settlements-batches", "?sortOrder");
    assert_eq!(sort_order["type"], "string");
    assert!(
        sort_order.get("enum").is_none(),
        "the reference declares an enum for sortOrder; compare against it"
    );
    let args = flute_cli2::groups::settlements::ListBatchesArgs {
        asc: true,
        ..Default::default()
    };
    let query = flute_cli2::groups::settlements::build_list_batches_query(&args).unwrap();
    assert!(
        query.contains(&("sortOrder", "asc".to_string())),
        "--asc sends something other than the bundle's ascending value: {query:?}"
    );
}

/// The fixed values clap offers for `flag` on the command mapped to
/// `operation_id`; empty for a flag that takes free text.
fn offered_values(operation_id: &str, flag: &str) -> BTreeSet<String> {
    use clap::CommandFactory;
    let contract = support::contracts::CONTRACTS
        .iter()
        .find(|c| c.operation_id == operation_id)
        .unwrap_or_else(|| panic!("no contract row for {operation_id}"));
    let support::contracts::Mapping::Command(path) = &contract.mapping else {
        return BTreeSet::new();
    };
    let mut cmd = flute_cli2::cli::Cli::command();
    for word in path.split_whitespace() {
        cmd = cmd
            .find_subcommand(word)
            .unwrap_or_else(|| panic!("no subcommand {word} in {path}"))
            .clone();
    }
    let long = flag.trim_start_matches("--");
    cmd.get_arguments()
        .find(|a| a.get_long() == Some(long))
        .map(|a| {
            a.get_possible_values()
                .iter()
                .map(|v| v.get_name().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Every flag that offers a fixed set of values, at a field the bundle
/// declares as an enum, is bound by a `VOCABULARIES` row at that field or at
/// another field declaring the same values. An unbound one is a vocabulary
/// nothing compares, so a renamed or added value passes unnoticed.
/// `settlements list --status` is bound in its own test above.
#[test]
fn every_enum_flag_has_a_vocabulary_row() {
    let bound: Vec<BTreeSet<String>> = VOCABULARIES
        .iter()
        .map(|v| spec::request_enum(v.operation_id, v.field))
        .collect();
    let unbound: Vec<String> = SURFACE
        .iter()
        .filter_map(|f| match f.exposure {
            support::surface::Exposure::Flag(flags) => Some((f, flags)),
            _ => None,
        })
        .filter(|(f, _)| {
            !SUBSET_VOCABULARIES
                .iter()
                .any(|(op, field, _, _)| *op == f.operation_id && *field == f.field)
        })
        .filter(|(f, flags)| {
            flags
                .split('/')
                .any(|flag| !offered_values(f.operation_id, flag).is_empty())
        })
        .filter_map(|(f, _)| {
            let schema = spec::request_param_schema(f.operation_id, f.field);
            let values: BTreeSet<String> = schema["enum"]
                .as_array()?
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            (!bound.contains(&values)).then(|| format!("{} {}", f.operation_id, f.field))
        })
        .collect();
    assert!(unbound.is_empty(), "no VOCABULARIES row binds: {unbound:?}");
}

/// Flags that offer a deliberate subset of the enum their field declares,
/// with the reason. Each is held to the subset rule instead of equality.
const SUBSET_VOCABULARIES: &[(&str, &str, &str, &str)] = &[(
    "flute-v2-get-payment-methods",
    "?paymentMethodType",
    "--payment-method-type",
    "a stored payment method is a card or a bank account, never cash",
)];

#[test]
fn every_subset_vocabulary_is_a_subset_of_the_bundle() {
    for (operation_id, field, flag, reason) in SUBSET_VOCABULARIES {
        let offered = offered_values(operation_id, flag);
        let declared = spec::request_enum(operation_id, field);
        assert!(
            !offered.is_empty() && offered.is_subset(&declared),
            "{flag} offers {offered:?}, not a subset of {declared:?} ({reason})"
        );
    }
}

/// Every `--clear` value nulls a field the PATCH schema declares, and declares
/// nullable: a key the schema lacks is refused or ignored by the API, and the
/// default stays.
#[test]
fn every_clear_value_nulls_a_nullable_autofill_field() {
    use clap::ValueEnum;
    use flute_cli2::groups::settings::{Clearable, UpdateAutofillArgs, build_update_autofill_body};

    fn null_pointers(v: &serde_json::Value, at: String, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Null => out.push(at),
            serde_json::Value::Object(map) => {
                for (k, child) in map {
                    null_pointers(child, format!("{at}/{k}"), out);
                }
            }
            _ => {}
        }
    }

    for clear in Clearable::value_variants() {
        let args = UpdateAutofillArgs {
            clear: vec![*clear],
            ..Default::default()
        };
        let body = build_update_autofill_body(&args).unwrap();
        let mut nulls = Vec::new();
        null_pointers(&body, String::new(), &mut nulls);
        assert_eq!(nulls.len(), 1, "{clear:?} sent {body}");
        let schema =
            spec::request_param_schema("flute-v2-patch-settings-transaction-autofill", &nulls[0]);
        let nullable = schema["nullable"] == true
            || schema["type"]
                .as_array()
                .is_some_and(|t| t.contains(&serde_json::json!("null")));
        assert!(
            nullable,
            "{clear:?} nulls {}, which is not nullable",
            nulls[0]
        );
    }
}
