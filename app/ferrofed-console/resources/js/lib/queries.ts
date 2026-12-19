// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import type { Tone } from '@ferrohealth/ui';

import type { QueryResult, QuerySummary } from '@/types/view';

/** The tone a query's result is drawn in: only a problem is coloured. */
export function resultTone(result: QueryResult): Tone {
    switch (result) {
        case 'complete':
            return 'ok';
        case 'partial':
            return 'warn';
        case 'refused':
        case 'timed-out':
        case 'failed':
            return 'bad';
    }
}

/** The tone a member's §11.1 status is drawn in. */
export function statusTone(status: string): Tone {
    switch (status) {
        case 'active':
            return 'ok';
        case 'offline':
        case 'time-out':
        case 'node-error':
            return 'bad';
        case 'consent-denied':
            return 'info';
        default:
            return 'neutral';
    }
}

/** A time in milliseconds as `412 ms` below a second and `1.84 s` from one. */
export function millis(ms: number, number: (value: number) => string): string {
    if (ms < 1000) return `${number(ms)} ms`;
    return `${number(Math.round(ms / 10) / 100)} s`;
}

/** The share of `part` in `whole` as a whole percentage, a dash for no whole. */
export function percent(part: number, whole: number): string {
    if (whole === 0) return '–';
    return `${Math.round((part / whole) * 100)}%`;
}

/** The queries of the summary that were refused, timed out or failed. */
export function unanswered(summary: QuerySummary): number {
    return summary.results.refused + summary.results['timed-out'] + summary.results.failed;
}
