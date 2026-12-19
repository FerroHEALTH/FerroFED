// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

/** The `$name` parameters an AQL text binds, each once, in the order it first names them. */
export function parametersOf(aql: string): string[] {
    const found = aql.match(/\$[A-Za-z_][A-Za-z0-9_]*/g) ?? [];
    return [...new Set(found)];
}

/** The next minor version after `newest`, `1.0.0` when there is none or it is no version. */
export function nextVersion(newest: string | null): string {
    const parts = (newest ?? '').split('.').map((part) => Number.parseInt(part, 10));
    const [major, minor] = parts;
    if (parts.length !== 3 || major === undefined || minor === undefined || parts.some(Number.isNaN)) return '1.0.0';
    return `${major}.${minor + 1}.0`;
}
