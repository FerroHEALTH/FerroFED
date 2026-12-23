// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Button,
    ChoiceField,
    ConfirmDialog,
    Field,
    FieldDescription,
    FieldLabel,
    Input,
    Sheet,
    SheetContent,
    SheetDescription,
    SheetFooter,
    SheetHeader,
    SheetTitle,
} from '@ferrohealth/ui';
import { router } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';

import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { Membership } from '@/types/view';

/** The reason a change is saved with, which the revision history keeps. */
export function ReasonField({
    id,
    value,
    onChange,
    hint,
}: Readonly<{ id: string; value: string; onChange: (value: string) => void; hint?: string }>) {
    const c = useConsoleMessages().change;
    return (
        <Field>
            <FieldLabel htmlFor={id}>{c.reason}</FieldLabel>
            <Input id={id} value={value} onChange={(event) => onChange(event.target.value)} autoComplete="off" />
            <FieldDescription>{hint ?? c.reasonHint}</FieldDescription>
        </Field>
    );
}

/** The sheet that edits an organisation the console owns: its name and whether the gateway asks it. */
export function EditOrganisationSheet({
    open,
    onOpenChange,
    id,
    name,
    membership,
    nodes,
}: Readonly<{
    open: boolean;
    onOpenChange: (open: boolean) => void;
    id: string;
    name: string | null;
    membership: Membership;
    nodes: number;
}>) {
    const c = useConsoleMessages().change;
    // Endpoints that differ stay as they are until the operator chooses one state for all of them.
    const drawn = membership === 'partial' ? 'unchanged' : membership;
    const [form, setForm] = useState<{ name: string; membership: string; reason: string }>({
        name: name ?? '',
        membership: drawn,
        reason: '',
    });
    const changed = form.name.trim() !== (name ?? '') || form.membership !== drawn;
    const [saving, setSaving] = useState(false);
    const submit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        router.put(
            `/organisations/${id}`,
            { ...form, membership: form.membership === drawn ? 'unchanged' : form.membership },
            {
                onStart: () => setSaving(true),
                onFinish: () => setSaving(false),
                onSuccess: () => onOpenChange(false),
            },
        );
    };
    return (
        <Sheet open={open} onOpenChange={onOpenChange}>
            <SheetContent side="right">
                <form onSubmit={submit} className="flex h-full flex-col">
                    <SheetHeader>
                        <SheetTitle>{fill(c.editTitle, { organisation: name ?? id })}</SheetTitle>
                        <SheetDescription>
                            {nodes > 1 ? `${c.editLine} ${fill(c.editNodes, { count: nodes })}` : c.editLine}
                        </SheetDescription>
                    </SheetHeader>
                    <div className="flex flex-1 flex-col gap-5 overflow-y-auto px-4">
                        <Field>
                            <FieldLabel htmlFor="edit-organisation-id">{c.organisationId}</FieldLabel>
                            <Input id="edit-organisation-id" className="font-mono" value={id} disabled />
                        </Field>
                        <Field>
                            <FieldLabel htmlFor="edit-organisation-name">{c.name}</FieldLabel>
                            <Input
                                id="edit-organisation-name"
                                value={form.name}
                                onChange={(event) => setForm({ ...form, name: event.target.value })}
                                autoComplete="off"
                            />
                            <FieldDescription>{c.nameHint}</FieldDescription>
                        </Field>
                        <ChoiceField
                            legend={c.membership}
                            name="membership"
                            choices={[
                                ...(membership === 'partial'
                                    ? [
                                          {
                                              value: 'unchanged',
                                              title: c.memberships.partial,
                                              description: c.membershipPartialLine,
                                          },
                                      ]
                                    : []),
                                { value: 'active', title: c.membershipActive },
                                { value: 'suspended', title: c.membershipSuspended },
                            ]}
                            value={form.membership}
                            onChange={(membership) => setForm({ ...form, membership })}
                        />
                        <ReasonField
                            id="edit-organisation-reason"
                            value={form.reason}
                            onChange={(reason) => setForm({ ...form, reason })}
                        />
                    </div>
                    <SheetFooter>
                        <Button type="submit" disabled={saving || !changed || form.reason.trim() === ''}>
                            {c.save}
                        </Button>
                        <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                            {c.cancel}
                        </Button>
                    </SheetFooter>
                </form>
            </SheetContent>
        </Sheet>
    );
}

/** The confirmation that removes an organisation, its id typed to confirm and a reason given. */
export function RemoveOrganisationDialog({
    open,
    onOpenChange,
    id,
    name,
    nodes,
}: Readonly<{ open: boolean; onOpenChange: (open: boolean) => void; id: string; name: string | null; nodes: number }>) {
    const c = useConsoleMessages().change;
    const [reason, setReason] = useState('');
    const [removing, setRemoving] = useState(false);
    const remove = () => {
        if (reason.trim() === '') return;
        router.delete(`/organisations/${id}`, {
            data: { confirm: id, reason },
            onStart: () => setRemoving(true),
            onFinish: () => setRemoving(false),
        });
    };
    return (
        <ConfirmDialog
            open={open}
            onOpenChange={onOpenChange}
            title={fill(c.removeTitle, { organisation: name ?? id })}
            description={fill(c.removeLine, { count: nodes })}
            confirmLabel={c.removeConfirm}
            onConfirm={remove}
            destructive
            typeToConfirm={id}
            processing={removing || reason.trim() === ''}
        >
            <ReasonField id="remove-organisation-reason" value={reason} onChange={setReason} />
        </ConfirmDialog>
    );
}

/** The confirmation that puts a node the console owns in or out of service, with its reason. */
export function AskNodeDialog({
    open,
    onOpenChange,
    node,
    asked,
}: Readonly<{ open: boolean; onOpenChange: (open: boolean) => void; node: string; asked: boolean }>) {
    const c = useConsoleMessages().change;
    const [reason, setReason] = useState('');
    const [saving, setSaving] = useState(false);
    const save = () => {
        if (reason.trim() === '') return;
        router.put(
            `/nodes/${node}/membership`,
            { asked, reason },
            {
                onStart: () => setSaving(true),
                onFinish: () => setSaving(false),
                onSuccess: () => onOpenChange(false),
            },
        );
    };
    return (
        <ConfirmDialog
            open={open}
            onOpenChange={onOpenChange}
            title={fill(asked ? c.askOn : c.askOff, { node })}
            description={asked ? c.askOnLine : c.askOffLine}
            confirmLabel={c.save}
            onConfirm={save}
            destructive={!asked}
            processing={saving || reason.trim() === ''}
        >
            <ReasonField id="ask-node-reason" value={reason} onChange={setReason} />
        </ConfirmDialog>
    );
}
