// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The reference implementation's image, built before the differential run,
//! so a build that cannot get its dependencies fails here as an
//! infrastructure failure and never as a differential verdict.

use ferrofed_testkit::containers;
use ferrofed_testkit::reference;

#[tokio::test]
async fn the_pinned_reference_implementation_builds() -> Result<(), reference::ReferenceError> {
    if !containers::e2e_enabled() {
        return Ok(());
    }
    reference::image().await
}
