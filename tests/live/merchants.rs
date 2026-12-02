//! Live scenarios for `merchants`. **Committed.**
//!
//! Reads only, as the partner: the endpoint needs a partner token.

use crate::*;

#[test]
#[ignore = "live sandbox; opt in with --ignored"]
fn live_merchants_list_reads_the_partner_s_merchants() {
    account(Partner);
    let listed = json(&["merchants", "list", "--page-size", "5"]);
    assert_eq!(listed["object"], "merchant_list");
    assert!(listed["data"].is_array(), "{listed}");
    assert!(listed["meta"]["page_info"].is_object(), "{listed}");
}
