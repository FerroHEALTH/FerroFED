// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { StateLine, pickedNode } from '@ferrohealth/ui/flow';
import { Handle, Position, type Node, type NodeProps, type NodeTypes } from '@xyflow/react';
import type { ReactNode } from 'react';

import type { OrganisationData } from '@/lib/topology';

// The look of the library's step node, so an organisation's card reads as one with the parts beside it.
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

/**
 * An organisation the gateway asks, on its right: its state, then a line per node with its answer
 * time. Its edge comes in by the handle named for its left side, as the `columns` layout sends it.
 */
function OrganisationNode({ data, selected }: NodeProps<Node<OrganisationData, 'organisation'>>) {
    return (
        <div className={`${card} ${selected ? pickedNode : ''}`}>
            <Handle id="left" type="target" position={Position.Left} className={handle} />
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

/** The node type of the topology beside the library's steps: an organisation's card. */
export const topologyNodeTypes = {
    organisation: OrganisationNode,
} satisfies NodeTypes;
