//! Arguments shared by more than one group.
//!
//! Pagination is written once here and reused by every later `list`, so the
//! 0-based index, the 1–100 bound and the omit-when-absent rule cannot drift
//! between groups.

use crate::api::{ApiClient, ApiError};
use crate::cli::money::{PatchNumber, to_amount_number};
use crate::cli::render::{self, Resource};
use anyhow::Result;
use rust_decimal::Decimal;
use serde_json::{Map, Value};

#[derive(clap::Args, Debug, Default, Clone)]
pub struct PaginationArgs {
    /// Page number to fetch. Zero-based, at most 100000.
    #[arg(long, id = "page_index", value_name = "PAGE_INDEX",
          value_parser = clap::value_parser!(u32).range(..=100_000))]
    pub page_index: Option<u32>,
    /// Maximum results per page (1-100). Omit it to use the server's default.
    #[arg(long, id = "page_size", value_name = "PAGE_SIZE")]
    pub page_size: Option<u32>,
    /// Fetch every page until the collection is exhausted.
    #[arg(long, id = "all")]
    pub all: bool,
}

/// The `Idempotency-Key` header, on the writes whose operation declares it.
#[derive(clap::Args, Debug, Default, Clone)]
pub struct IdempotencyArgs {
    /// Send this key as `Idempotency-Key`: a retry with the same key and
    /// arguments returns the first result instead of repeating the operation.
    #[arg(long, id = "idempotency_key", value_name = "KEY")]
    pub idempotency_key: Option<String>,
}

impl IdempotencyArgs {
    /// The key to send, or `None` for no header.
    ///
    /// An empty key is a value that went missing, such as an unset shell
    /// variable. A key outside printable ASCII is refused as well: a control
    /// character or a non-ASCII byte would otherwise fail as a transport error
    /// with nothing sent, and a tab is refused with them, so the rule is
    /// printable ASCII alone.
    pub fn key(&self) -> Result<Option<&str>> {
        if let Some(key) = &self.idempotency_key {
            reject_empty_id("--idempotency-key", key)?;
            if !key.bytes().all(|b| (b' '..=b'~').contains(&b)) {
                anyhow::bail!(
                    "--idempotency-key must be printable ASCII; this one cannot be sent as a header"
                );
            }
        }
        Ok(self.idempotency_key.as_deref())
    }
}

/// Whether a flag's value is blank: empty after trimming.
///
/// A blank value is one that went missing, such as an unset shell variable,
/// and counts as not given at every call site. What a call site then does
/// follows from the kind of field: a create-body field or a free-text filter
/// drops it, a resource identifier or a field the API will not clear refuses
/// it, and a merge-patch field clears.
pub fn blank(value: &str) -> bool {
    value.trim().is_empty()
}

/// The value when it is given: present and not [`blank`].
pub fn given(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|v| !blank(v))
}

/// A blank value clears a field; `None` leaves it alone.
///
/// On a merge-patch update an explicit null is the removal and an absent key
/// is "leave this as it is", so the two cases a flag can be in map onto both.
/// A `create` has nothing to remove and keeps omitting its blanks.
pub fn patch_string(value: &Option<String>) -> Option<Value> {
    value.as_ref().map(|v| {
        if blank(v) {
            Value::Null
        } else {
            Value::String(v.clone())
        }
    })
}

/// The numeric counterpart: an empty value clears, `None` leaves it alone.
///
/// `to_amount_number` decides how a set value is spelt, so the caller passes it
/// in rather than this choosing between an amount and a rate.
pub fn patch_number<E: Into<anyhow::Error>>(
    value: Option<PatchNumber>,
    set: impl Fn(Decimal) -> std::result::Result<Value, E>,
) -> Result<Option<Value>> {
    match value {
        None => Ok(None),
        Some(PatchNumber::Clear) => Ok(Some(Value::Null)),
        Some(PatchNumber::Set(d)) => set(d).map(Some).map_err(Into::into),
    }
}

/// Refuse a blank value for a field the API will not clear.
///
/// These map to non-nullable columns, so the API answers `cannot be cleared`.
/// Refusing here spends no round trip on a rejection the CLI can see coming.
pub fn reject_unclearable(flag: &str, value: Option<&str>) -> Result<()> {
    if value.is_some_and(blank) {
        anyhow::bail!("--{flag} cannot be cleared; pass a value.");
    }
    Ok(())
}

/// Refuse a processor id that is empty after trimming. It is a value that went missing, such
/// as an unset shell variable, and a request sent without it runs through the
/// account's default processor instead of the one named.
pub fn reject_empty_processor_id(flag: &str, value: Option<&str>) -> Result<()> {
    if value.is_some_and(blank) {
        anyhow::bail!(
            "{flag} needs a value. `flute2 settings payment-config` lists the \
             processors configured for this account."
        );
    }
    Ok(())
}

/// Refuse an identifier sent in a query parameter or a body when it is empty
/// after trimming. `ApiPath::id` holds a path identifier to the same rule. An
/// empty query filter filters nothing, and an empty body field names no
/// resource, so either request would act on something the caller did not name.
pub fn reject_empty_id(name: &str, value: &str) -> Result<()> {
    if blank(value) {
        anyhow::bail!("{name} needs a value; this one is empty");
    }
    Ok(())
}

/// The bound the parameter schema declares. Refusing it here spends no round
/// trip on a 400 the CLI could see coming.
const PAGE_SIZE: std::ops::RangeInclusive<u32> = 1..=100;

impl PaginationArgs {
    pub fn validate(&self) -> Result<()> {
        if let Some(size) = self.page_size {
            if !PAGE_SIZE.contains(&size) {
                anyhow::bail!(
                    "--page-size must be between {} and {} (got {size})",
                    PAGE_SIZE.start(),
                    PAGE_SIZE.end()
                );
            }
        }
        if self.all && self.page_index.is_some() {
            anyhow::bail!(
                "--all walks the whole collection, so --page-index contradicts it. \
                 Drop one."
            );
        }
        Ok(())
    }

    /// The wire pairs, omitting an absent flag entirely.
    ///
    /// `--all` contributes none: the walk positions every page and carries the
    /// batch size itself, so a pair sent from here would arrive twice.
    pub fn query(&self) -> Vec<(&'static str, String)> {
        if self.all {
            return Vec::new();
        }
        let mut out = Vec::new();
        if let Some(index) = self.page_index {
            out.push(("pageIndex", index.to_string()));
        }
        if let Some(size) = self.page_size {
            out.push(("pageSize", size.to_string()));
        }
        out
    }
}

/// Insert a string field when it is [`given`].
pub fn put_str(map: &mut Map<String, Value>, key: &str, value: &Option<String>) {
    if let Some(v) = given(value) {
        map.insert(key.to_string(), Value::String(v.to_string()));
    }
}

/// Insert a merge-patch string field: set, cleared by an empty value, or left
/// out when absent. See [`patch_string`].
pub fn put_patch(map: &mut Map<String, Value>, key: &str, value: &Option<String>) {
    if let Some(v) = patch_string(value) {
        map.insert(key.to_string(), v);
    }
}

/// Push a query pair when it is [`given`].
pub fn push_str(
    query: &mut Vec<(&'static str, String)>,
    key: &'static str,
    value: &Option<String>,
) {
    if let Some(v) = given(value) {
        query.push((key, v.to_string()));
    }
}

/// Push a query filter whose value names a resource, refusing an empty one
/// by its flag: dropped, it would answer with the unfiltered collection.
pub fn push_id(
    query: &mut Vec<(&'static str, String)>,
    flag: &str,
    key: &'static str,
    value: &Option<String>,
) -> Result<()> {
    if let Some(v) = value {
        reject_empty_id(flag, v)?;
        query.push((key, v.clone()));
    }
    Ok(())
}

/// Parse one `--metadata` value into a key and a value.
///
/// Only the **first** `=` separates them: metadata is arbitrary, and a query
/// string or a URL as a value is ordinary rather than exotic.
pub fn metadata_pair(raw: &str) -> Result<(String, String)> {
    let Some((key, value)) = raw.split_once('=') else {
        anyhow::bail!("--metadata takes key=value pairs; '{raw}' has no '='");
    };
    let key = key.trim();
    if key.is_empty() {
        anyhow::bail!("--metadata '{raw}' has an empty key");
    }
    Ok((key.to_string(), value.to_string()))
}

/// Whether the tax is added to the amount or already inside it.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum, serde::Serialize)]
pub enum TaxMode {
    Exclusive,
    Inclusive,
}

/// The `metadata` object from every `--metadata` value.
pub fn metadata_map(raw: &[String]) -> Result<Map<String, Value>> {
    raw.iter()
        .map(|r| metadata_pair(r).map(|(k, v)| (k, Value::String(v))))
        .collect()
}

/// Put `metadata` on a create body when any `--metadata` was given.
pub fn put_metadata(body: &mut Map<String, Value>, raw: &[String]) -> Result<()> {
    let metadata = metadata_map(raw)?;
    if !metadata.is_empty() {
        body.insert("metadata".into(), Value::Object(metadata));
    }
    Ok(())
}

/// Put the tax fields a payment link or session create was given. The
/// pairing — `taxMode` with exactly one of the other two — is the API's to
/// enforce.
pub fn put_tax(
    body: &mut Map<String, Value>,
    amount: Option<Decimal>,
    rate: Option<Decimal>,
    mode: Option<TaxMode>,
) -> Result<()> {
    if let Some(v) = amount {
        body.insert("taxAmount".into(), to_amount_number(v)?);
    }
    if let Some(v) = rate {
        body.insert("taxRate".into(), to_amount_number(v)?);
    }
    if let Some(v) = mode {
        body.insert("taxMode".into(), serde_json::json!(v));
    }
    Ok(())
}

/// Set `paymentMethods.ach.fasterProcessing`, adding the `ach` object when
/// no other flag has named it.
pub fn set_ach_faster_processing(methods: &mut Map<String, Value>, faster: bool) {
    if let Value::Object(ach) = methods
        .entry("ach")
        .or_insert_with(|| Value::Object(Map::new()))
    {
        ach.insert("fasterProcessing".into(), Value::Bool(faster));
    }
}

/// The `paymentMethods` object from the card and ACH `(enabled, processor id)`
/// pairs, empty when neither method is named.
///
/// `enabled` is sent as given, and a method with neither value is left out.
/// An empty processor id is refused, as on every create.
pub fn payment_methods(
    card: (Option<bool>, &Option<String>),
    ach: (Option<bool>, &Option<String>),
) -> Result<Map<String, Value>> {
    let mut methods = Map::new();
    for (key, flag, (enabled, processor)) in [
        ("card", "--card-processor-id", card),
        ("ach", "--ach-processor-id", ach),
    ] {
        reject_empty_processor_id(flag, processor.as_deref())?;
        let mut method = Map::new();
        if let Some(v) = enabled {
            method.insert("enabled".into(), Value::Bool(v));
        }
        if let Some(id) = processor {
            method.insert("processorId".into(), Value::String(id.clone()));
        }
        if !method.is_empty() {
            methods.insert(key.to_string(), Value::Object(method));
        }
    }
    Ok(methods)
}

/// A create's `enabled` for one payment method: a method named by its switch
/// or by its processor id is offered, and one named by neither is left out.
pub fn offered(enabled: bool, processor: &Option<String>) -> Option<bool> {
    (enabled || processor.is_some()).then_some(true)
}

/// The `sortOrder` pair for an `--asc`/`--desc` flag pair, or none when
/// neither is set.
///
/// Both directions are sent explicitly: `sortOrder` declares a default of
/// "asc", but an omitted one answers newest first.
pub fn sort_order(asc: bool, desc: bool) -> Option<(&'static str, String)> {
    if asc {
        Some(("sortOrder", "asc".into()))
    } else if desc {
        Some(("sortOrder", "desc".into()))
    } else {
        None
    }
}

/// A flag enum's wire spelling, as its `Serialize` derive writes it, for a
/// query pair or a message.
pub fn wire(value: impl serde::Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(s)) => s,
        other => unreachable!("a flag enum serialises to a string, got {other:?}"),
    }
}

/// Case-sensitive on the wire. `AccountType` declares exactly `Checking` and
/// `Savings`, and the schema sets `additionalProperties: false`, so a
/// lowercase near-miss is rejected rather than forgiven.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum, serde::Serialize)]
pub enum AccountType {
    Checking,
    Savings,
}

/// Case-sensitive on the wire: `Auto` or `Manual`. The `CaptureMethod` enum
/// declares exactly those two with `Auto` as the default, and `"auto"` is not
/// a near-miss the server forgives. `--capture-method` accepts lowercase on
/// the command line, as clap value-enums conventionally do.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, clap::ValueEnum, serde::Serialize)]
pub enum CaptureMethod {
    #[default]
    Auto,
    Manual,
}

/// `Card` or `Cash`, capitalised on the wire.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum, serde::Serialize)]
pub enum PricingType {
    Card,
    Cash,
}

/// Likewise `Business` and `Personal`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum, serde::Serialize)]
pub enum AccountHolderType {
    Business,
    Personal,
}

/// Parse `MM/YY` or `MM/YYYY` into `(month, year)`.
pub fn parse_exp(s: &str) -> Result<(u32, u32)> {
    let parts: Vec<&str> = s.splitn(2, '/').collect();
    if parts.len() != 2 {
        anyhow::bail!("expiry must be MM/YY or MM/YYYY (got '{s}')");
    }
    // Both halves are digits and nothing else: `u32::from_str` accepts a
    // leading `+`, which counts towards the year's length and reads as a year
    // the caller never typed.
    let digits_only = |token: &str| !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit());
    if !digits_only(parts[0]) {
        anyhow::bail!("invalid month in expiry '{s}'");
    }
    let month: u32 = parts[0]
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid month in expiry '{s}'"))?;
    if month == 0 || month > 12 {
        anyhow::bail!("month must be 01-12, got {month} (in '{s}')");
    }
    let token = parts[1];
    if token.len() != 2 && token.len() != 4 {
        anyhow::bail!(
            "year must be exactly 2 digits (YY) or 4 digits (YYYY), got {} digits (in '{s}')",
            token.len()
        );
    }
    if !digits_only(token) {
        anyhow::bail!("invalid year in expiry '{s}'");
    }
    let raw: u32 = token
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid year in expiry '{s}'"))?;
    Ok((month, if token.len() == 2 { 2000 + raw } else { raw }))
}

/// The body of a success the bundle declares one for.
///
/// The operations that answer bodyless confirm from the request instead and
/// never reach here, so an absent body is the resource the caller asked for
/// going missing — rendering it as `null` reports a success with no content.
/// A JSON `null` is that same absence spelled out, and no response schema
/// declares it.
pub fn body_of(body: Option<Value>) -> Result<Value, ApiError> {
    match body {
        Some(Value::Null) | None => Err(ApiError::Decode(
            "the response declares a body and carried none".to_string(),
        )),
        Some(value) => Ok(value),
    }
}

/// The JSON type of a value, for a message a caller can act on.
pub(crate) fn json_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// The declared collection array of one page, read from `key`.
///
/// Every page schema declares `items` nullable and optional, so an absent or
/// null one is an empty page — and so is an empty array. That is what stops a
/// walk. `api-keys list` declares `apiKeys` the same way. A body that is not an
/// object, or a collection that is present and is neither an array nor null,
/// is a shape this CLI cannot read, and calling it empty would report "no
/// results" for a response nobody parsed.
pub fn items_of(page: &Value, key: &str) -> Result<Vec<Value>, ApiError> {
    let Some(object) = page.as_object() else {
        return Err(ApiError::Decode(format!(
            "a collection response must be a JSON object, got {}",
            json_type(page)
        )));
    };
    match object.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => Ok(items.clone()),
        Some(other) => Err(ApiError::Decode(format!(
            "a collection response's `{key}` must be an array or null, got {}",
            json_type(other)
        ))),
    }
}

/// Whether the API says another page exists.
///
/// `hasMore` only. No field of `pageInfo` is declared required, so an absent
/// one stops the walk, and `totalPages` is a count rather than a statement
/// about *more* — inferring from it is how a walk loops past the end. The
/// field is declared a boolean and nothing else, so a present value of any
/// other type is unreadable rather than a quiet "no": reading it as one would
/// report a collection complete after its first page.
pub fn has_more(page: &Value) -> Result<bool, ApiError> {
    match page.pointer("/pageInfo/hasMore") {
        None => Ok(false),
        Some(Value::Bool(more)) => Ok(*more),
        Some(other) => Err(ApiError::Decode(format!(
            "a collection response's `hasMore` must be a boolean, got {}",
            json_type(other)
        ))),
    }
}

/// Read one page of a collection, or every page under `--all`, and render it.
///
/// Under `--all` the data spans every page, so no single `pageInfo` describes
/// it and none is reported.
pub async fn list(
    ctx: &crate::Ctx,
    resource: &Resource,
    path: &'static str,
    query: &[(&'static str, String)],
    pagination: &PaginationArgs,
) -> Result<()> {
    if pagination.all {
        let (items, correlation_id) =
            fetch_all(&ctx.api, path, query, pagination.page_size).await?;
        render::page(ctx, resource, &items, None, correlation_id)
    } else {
        let resp = ctx
            .api
            .request(reqwest::Method::GET, path, query, None)
            .await?;
        let body = body_of(resp.body)?;
        render::page(
            ctx,
            resource,
            &items_of(&body, "items")?,
            body.get("pageInfo").cloned(),
            resp.correlation_id,
        )
    }
}

/// Issue a delete or revoke and confirm it, mapping a 404 to exit 0.
///
/// A 404 is the outcome the caller asked for, so a retry after a timed-out
/// delete is safe. The server answers it alike for "already removed" and
/// "never existed", so it renders through [`render::absent`] and claims no
/// removal. `done` and `absent` are the two table lines.
pub async fn delete(
    ctx: &crate::Ctx,
    resource: &Resource,
    path: crate::api::ApiPath,
    id: &str,
    verb: &'static str,
    done: &str,
    absent: &str,
) -> Result<()> {
    match ctx
        .api
        .request(reqwest::Method::DELETE, path, &[], None)
        .await
    {
        Ok(resp) => render::confirmed(ctx, resource, id, verb, done, resp.correlation_id),
        Err(ApiError::Api {
            status: 404,
            correlation_id,
            ..
        }) => render::absent(ctx, resource, id, verb, absent, correlation_id),
        Err(e) => Err(e.into()),
    }
}

/// More pages than any collection this API paginates could hold.
const MAX_PAGES: u32 = 10_000;

/// Exhaust a paginated collection, following `pageInfo.hasMore`.
///
/// The page index is sent explicitly on every request, page zero included:
/// the walk is deliberately positioned rather than relying on the server's
/// default for its first request and its own arithmetic afterwards.
///
/// Returns the union of every page's items and the last correlation id, which
/// is the only one a caller could quote about the whole sequence.
///
/// `hasMore` is the server's claim, and the walk is bounded against it twice:
/// a page identical to the one before it means the index was ignored, and a
/// run past the page cap means the end is never coming. Both end the walk as
/// a decode failure rather than a request loop nobody can interrupt.
pub async fn fetch_all(
    api: &ApiClient,
    path: &'static str,
    filters: &[(&str, String)],
    page_size: Option<u32>,
) -> Result<(Vec<Value>, Option<String>), ApiError> {
    let mut collected = Vec::new();
    let mut correlation_id = None;
    let mut previous: Option<Vec<Value>> = None;
    for index in 0..MAX_PAGES {
        let mut query: Vec<(&str, String)> = filters.to_vec();
        query.push(("pageIndex", index.to_string()));
        if let Some(size) = page_size {
            query.push(("pageSize", size.to_string()));
        }
        let resp = api
            .request(reqwest::Method::GET, path, &query, None)
            .await?;
        correlation_id = resp.correlation_id.or(correlation_id);
        let page = body_of(resp.body)?;
        let items = items_of(&page, "items")?;
        if previous.as_ref() == Some(&items) {
            return Err(ApiError::Decode(format!(
                "page {index} repeated the previous page's items: the server is \
                 ignoring pageIndex"
            )));
        }
        if items.is_empty() || !has_more(&page)? {
            collected.extend(items);
            return Ok((collected, correlation_id));
        }
        collected.extend(items.iter().cloned());
        previous = Some(items);
    }
    Err(ApiError::Decode(format!(
        "gave up after {MAX_PAGES} pages with the collection still unexhausted"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value that is empty after trimming, such as an unset shell variable
    /// or a stray space, is not given: a create body and a free-text filter
    /// drop it, a resource filter and an unclearable field refuse it, and a
    /// merge-patch field clears.
    #[test]
    fn a_blank_value_counts_as_not_given_at_every_kind_of_call_site() {
        let blank = Some("  ".to_string());
        let mut body = Map::new();
        put_str(&mut body, "k", &blank);
        assert!(body.is_empty(), "{body:?}");
        let mut query = Vec::new();
        push_str(&mut query, "k", &blank);
        assert!(query.is_empty(), "{query:?}");
        assert!(push_id(&mut query, "--id", "k", &blank).is_err());
        assert_eq!(patch_string(&blank), Some(Value::Null));
        assert!(reject_unclearable("name", Some("  ")).is_err());
        assert!(reject_empty_processor_id("--payment-processor-id", Some(" ")).is_err());
    }

    /// `u32::from_str` accepts a leading `+`, and `+023` is four characters
    /// long, so the sign would pass the digit-count check and send the year
    /// 23 under a spelling nobody typed.
    #[test]
    fn rejects_a_signed_month_or_year() {
        for bad in ["12/+023", "12/+2032", "+1/2032", "+12/2032"] {
            assert!(parse_exp(bad).is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn parses_two_and_four_digit_years_and_rejects_the_rest() {
        assert_eq!(parse_exp("12/32").unwrap(), (12, 2032));
        assert_eq!(parse_exp("01/2032").unwrap(), (1, 2032));
        assert!(parse_exp("13/2032").is_err());
        assert!(parse_exp("00/2032").is_err());
        assert!(parse_exp("12/203").is_err());
        assert!(parse_exp("122032").is_err());
    }

    fn args(page_index: Option<u32>, page_size: Option<u32>, all: bool) -> PaginationArgs {
        PaginationArgs {
            page_index,
            page_size,
            all,
        }
    }

    /// Absent means absent: the parameter is not sent, so the server's own
    /// defaults (0 and 20) govern.
    #[test]
    fn absent_pagination_flags_send_no_query_at_all() {
        assert!(args(None, None, false).query().is_empty());
    }

    #[test]
    fn present_pagination_flags_use_the_api_wire_names() {
        let q = args(Some(2), Some(50), false).query();
        assert_eq!(
            q,
            vec![
                ("pageIndex", "2".to_string()),
                ("pageSize", "50".to_string())
            ]
        );
    }

    /// Straight from the parameter schema: minimum 1, maximum 100.
    #[test]
    fn page_size_is_bounded_one_to_one_hundred() {
        assert!(args(None, Some(1), false).validate().is_ok());
        assert!(args(None, Some(100), false).validate().is_ok());
        assert!(args(None, Some(0), false).validate().is_err());
        assert!(args(None, Some(101), false).validate().is_err());
    }

    /// Under `--all` the walk owns the pagination, so the flags contribute
    /// nothing to the filters it is given.
    #[test]
    fn pagination_under_all_is_left_to_the_walk() {
        assert!(args(None, Some(5), true).query().is_empty());
    }

    /// A zero page index is a legitimate value, not an absent one.
    #[test]
    fn page_index_zero_is_sent_explicitly() {
        assert_eq!(
            args(Some(0), None, false).query(),
            vec![("pageIndex", "0".to_string())]
        );
    }

    /// `--all` exhausts the collection, so a starting page contradicts it.
    #[test]
    fn all_with_a_page_index_is_refused() {
        let err = args(Some(2), None, true)
            .validate()
            .unwrap_err()
            .to_string();
        assert!(err.contains("--all"), "{err}");
        // A batch size is not a starting point, so this combination is fine.
        assert!(args(None, Some(10), true).validate().is_ok());
    }

    /// `hasMore` is the only field the walk may consult, and no field of
    /// `pageInfo` is declared required.
    #[test]
    fn has_more_is_false_when_the_field_is_absent() {
        assert!(!has_more(&serde_json::json!({"pageInfo": {"pageIndex": 0}})).unwrap());
        assert!(!has_more(&serde_json::json!({})).unwrap());
        assert!(!has_more(&serde_json::json!({"pageInfo": {"hasMore": false}})).unwrap());
        assert!(has_more(&serde_json::json!({"pageInfo": {"hasMore": true}})).unwrap());
    }

    /// A `hasMore` the walk cannot read must not be taken for "no more": the
    /// collection would be reported complete having been read to page one.
    #[test]
    fn a_has_more_that_is_not_a_boolean_is_a_decode_error() {
        for (page, expected_type) in [
            (
                serde_json::json!({"pageInfo": {"hasMore": "true"}}),
                "string",
            ),
            (serde_json::json!({"pageInfo": {"hasMore": 1}}), "number"),
            (serde_json::json!({"pageInfo": {"hasMore": null}}), "null"),
        ] {
            let Err(ApiError::Decode(message)) = has_more(&page) else {
                panic!("{page} was accepted");
            };
            assert!(message.contains(expected_type), "{message}");
        }
    }

    /// `totalPages` alone must never imply a further page: it is a count, and
    /// the walk's only stop condition is what the API says about *more*.
    #[test]
    fn total_pages_alone_does_not_imply_another_page() {
        assert!(
            !has_more(&serde_json::json!({"pageInfo": {"pageIndex": 0, "totalPages": 8}})).unwrap()
        );
    }

    #[test]
    fn items_of_a_page_are_the_declared_items_array() {
        assert_eq!(
            items_of(&serde_json::json!({"items": [{"a": 1}]}), "items")
                .unwrap()
                .len(),
            1
        );
        // An empty array is an empty page, and that is what stops the walk.
        assert!(
            items_of(&serde_json::json!({"items": [], "pageInfo": {}}), "items")
                .unwrap()
                .is_empty()
        );
    }

    /// `items` is declared nullable and optional on every page schema, so
    /// absent and null are both an empty page.
    #[test]
    fn an_absent_or_null_items_array_is_an_empty_page() {
        assert!(
            items_of(&serde_json::json!({"pageInfo": {}}), "items")
                .unwrap()
                .is_empty()
        );
        assert!(
            items_of(&serde_json::json!({"items": null, "pageInfo": {}}), "items")
                .unwrap()
                .is_empty()
        );
    }

    /// A page the walk cannot read must not be reported as "no results", and
    /// the message names the type that arrived so a caller can quote it.
    #[test]
    fn a_body_that_is_not_a_page_is_a_decode_error() {
        for (body, expected_type) in [
            (serde_json::json!({"items": "oops"}), "string"),
            (serde_json::json!({"items": 7}), "number"),
            (serde_json::json!([{"a": 1}]), "array"),
            (serde_json::Value::Null, "null"),
        ] {
            let Err(ApiError::Decode(message)) = items_of(&body, "items") else {
                panic!("{body} was accepted");
            };
            assert!(message.contains(expected_type), "{message}");
        }
    }

    /// Thirteen operations answer bodyless and are confirmed from the request
    /// instead; everywhere else a missing body is a missing resource.
    #[test]
    fn an_absent_body_on_a_body_bearing_operation_is_a_decode_error() {
        assert!(matches!(body_of(None), Err(ApiError::Decode(_))));
        // A JSON `null` is a body that names no resource, which is the same
        // absence spelled out.
        assert!(matches!(
            body_of(Some(Value::Null)),
            Err(ApiError::Decode(_))
        ));
        assert_eq!(
            body_of(Some(serde_json::json!({"a": 1}))).unwrap(),
            serde_json::json!({"a": 1})
        );
    }
}
