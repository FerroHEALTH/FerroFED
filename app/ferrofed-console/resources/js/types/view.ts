// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

/** How a read of the gateway failed (`gateway::Failure`). */
export type Failure = {
    kind: 'forbidden' | 'refused' | 'unreachable' | 'unreadable';
    status: number | null;
    code: string | null;
};

/** One part of a page, read on its own (`views::overview::Part`). */
export type Part<T> = { state: 'read'; value: T } | { state: 'failed'; failure: Failure };

/** A state the gateway observed (`federation::Health`). */
export type Health = 'reachable' | 'notProbed' | 'degraded' | 'unreachable' | 'excluded';

/** One member endpoint (`federation::Endpoint`). */
export type Endpoint = { id: string; health: Health; latencyMsP50: number | null; latencyMsP95: number | null };

/** One node (`federation::Node`). */
export type FederationNode = { id: string; systemId: string | null; health: Health; endpoints: Endpoint[] };

/** One organisation (`federation::Organisation`). */
export type Organisation = { id: string; health: Health; nodes: FederationNode[] };

/** One service the gateway asks (`federation::Service`). */
export type Service = { key: string; health: Health; fault: string | null };

/** The federation (`federation::Federation`). */
export type Federation = { organisations: Organisation[]; services: Service[]; replica: string | null };

/** How the gateway is deployed (`views::overview::Deployment`). */
export type Deployment = { production: boolean; version: string; replica: string };

/** How a query ended (`ferrofed_operator_api::query::QueryResult`). */
export type QueryResult = 'complete' | 'partial' | 'refused' | 'timed-out' | 'failed';

/** Every result, in the order a summary counts them. */
export const queryResults: readonly QueryResult[] = ['complete', 'partial', 'refused', 'timed-out', 'failed'];

/** One query as the log lists it (`views::queries::QueryRow`). */
export type QueryRow = {
    id: string;
    at: string;
    stored: { name: string; version: string } | null;
    aql: string | null;
    client: string | null;
    purposes: string[];
    result: QueryResult;
    answered: number;
    inScope: number;
    durationMs: number;
    rows: number;
};

/** The figures of the record's last day (`views::queries::Summary`). */
export type QuerySummary = {
    queries: number;
    results: Record<QueryResult, number>;
    medianMs: number | null;
    p95Ms: number | null;
    hourly: { hour: string; queries: number }[];
};

/** One member's part in a query (`views::queries::NodePart`). */
export type NodePart = {
    endpoint: string;
    node: string | null;
    organisation: string | null;
    status: string;
    latencyMs: number | null;
    rows: number | null;
};

/** The Dashboard's query figures (`views::queries::Figures`). */
export type QueryFigures = { summary: QuerySummary; recent: QueryRow[] };
