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
