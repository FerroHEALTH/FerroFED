// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { StateLine, pickedNode } from '@ferrohealth/ui/flow';
import { Handle, Position, type Node, type NodeProps, type NodeTypes } from '@xyflow/react';
import type { ReactNode } from 'react';

import { SIDE, type OrganisationData, type PartData } from '@/lib/topology';

// The look of the library's step nodes, so the topology reads as one with every other flow.
const card = 'flex size-full flex-col rounded-[10px] border bg-card px-3 py-2 text-left text-card-foreground shadow-xs';
const handle = '!size-2 !border !border-muted-foreground !bg-card';

/** The head of a part: its kind in small capitals, with its state's dot at the end when it has one. */
function Head({ kind, aside }: Readonly<{ kind: string; aside?: ReactNode }>) {
    return (
        <span className="flex shrink-0 items-center gap-2">
            <span className="truncate text-[10px] leading-3.5 font-semibold tracking-wider text-muted-foreground uppercase">
                {kind}
            </span>
            {aside ? <span className="ml-auto">{aside}</span> : null}
        </span>
    );
}

/** The body of a caller, the gateway or a service: its title, then its state or one line. */
function Part({ data, selected, children }: Readonly<{ data: PartData; selected: boolean; children: ReactNode }>) {
    return (
        <div className={`${card} justify-center ${selected ? pickedNode : ''}`}>
            {children}
            <Head kind={data.kind} />
            <span className="shrink-0 truncate text-[13px] leading-5 font-semibold">{data.title}</span>
            {data.state ? (
                <StateLine tone={data.tone}>{data.state}</StateLine>
            ) : (
                <span className="shrink-0 truncate text-xs leading-4 text-muted-foreground">{data.line}</span>
            )}
        </div>
    );
}

/** A caller above the gateway: its edge leaves from its foot. */
function CallerNode({ data, selected }: NodeProps<Node<PartData, 'caller'>>) {
    return (
        <Part data={data} selected={selected}>
            <Handle type="source" position={Position.Bottom} className={handle} />
        </Part>
    );
}

/** The gateway: the callers come in at its top, the services leave to its left, the organisations to its right. */
function HubNode({ data, selected }: NodeProps<Node<PartData, 'hub'>>) {
    return (
        <Part data={data} selected={selected}>
            <Handle id={SIDE.top} type="target" position={Position.Top} className={handle} />
            <Handle id={SIDE.left} type="source" position={Position.Left} className={handle} />
            <Handle id={SIDE.right} type="source" position={Position.Right} className={handle} />
        </Part>
    );
}

/** A service the gateway uses, on its left: the edge comes in at its right. */
function ServiceNode({ data, selected }: NodeProps<Node<PartData, 'service'>>) {
    return (
        <Part data={data} selected={selected}>
            <Handle type="target" position={Position.Right} className={handle} />
        </Part>
    );
}

/** An organisation the gateway asks, on its right: its state, then a line per node with its answer time. */
function OrganisationNode({ data, selected }: NodeProps<Node<OrganisationData, 'organisation'>>) {
    return (
        <div className={`${card} ${selected ? pickedNode : ''}`}>
            <Handle type="target" position={Position.Left} className={handle} />
            <Head
                kind={data.kind}
                aside={data.state ? <StateLine tone={data.tone}>{data.state}</StateLine> : undefined}
            />
            <span className="shrink-0 truncate text-[13px] leading-5 font-semibold">{data.title}</span>
            {data.nodes.length === 0 ? (
                <span className="truncate text-xs leading-[22px] text-muted-foreground">{data.empty}</span>
            ) : (
                <ul className="flex flex-col">
                    {data.nodes.map((node) => (
                        <li key={node.id} className="flex h-[22px] items-center gap-2 text-xs">
                            <StateLine tone={node.tone} className="min-w-0 font-mono">
                                {node.id}
                            </StateLine>
                            <span className="ml-auto text-muted-foreground">{node.note}</span>
                        </li>
                    ))}
                </ul>
            )}
        </div>
    );
}

/** The words over a column of the graph, drawn and never picked. */
function HeadingNode({ data }: NodeProps<Node<{ text: string }, 'heading'>>) {
    return (
        <span className="pointer-events-none block truncate text-[11px] font-semibold tracking-wider text-muted-foreground uppercase">
            {data.text}
        </span>
    );
}

/** The node types of the topology, beside the library's. */
export const topologyNodeTypes = {
    caller: CallerNode,
    hub: HubNode,
    service: ServiceNode,
    organisation: OrganisationNode,
    heading: HeadingNode,
} satisfies NodeTypes;
