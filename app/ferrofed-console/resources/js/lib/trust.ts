// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

/** The id of an issuer's row on the Certificates and trust page, which the topology links a caller to. */
export function issuerAnchor(iss: string): string {
    return `issuer-${encodeURIComponent(iss)}`;
}
