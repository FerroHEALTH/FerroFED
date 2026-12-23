// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The address of the person a request is for, passed on to the gateway.
//!
//! The gateway's access record names the address a call came from. A call of
//! the console comes from the console's machine, so each one names the
//! person's own address in `X-Forwarded-For`. The gateway believes it when
//! its `[server] trusted_proxies` holds the console.

use std::net::IpAddr;

use http::HeaderValue;
use laravel::http::{Next, Request, Response, middleware};
use openehr_its::rest::client::Request as Call;

/// The header the gateway reads with `forwarded_header = "x-forwarded-for"`.
const FORWARDED_FOR: &str = "x-forwarded-for";

tokio::task_local! {
    /// The address the request this task answers came from.
    static ADDRESS: IpAddr;
}

/// Keeps the address the request came from for the calls made for it.
// NOTE: RFC 7239 §8.1: the address is the peer's, or the one a proxy of `[server]
// trusted_proxies` names, so a caller cannot choose it.
#[middleware]
pub async fn keep_address(request: Request, next: Next) -> Response {
    ADDRESS.scope(request.ip(), next.run(request)).await
}

/// `call` with the address of the person it is made for, when one is known.
pub(crate) fn on_behalf(mut call: Call) -> Call {
    // NOTE: a call outside a request, such as the read of the provider at start, is for nobody.
    let known = ADDRESS
        .try_with(|address| *address)
        .ok()
        .filter(|address| !address.is_unspecified())
        .and_then(|address| HeaderValue::try_from(address.to_string()).ok());
    if let Some(address) = known {
        call.headers_mut().insert(FORWARDED_FOR, address);
    }
    call
}
