// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { Field, FieldDescription, FieldError, FieldLabel, Input } from '@ferrohealth/ui';

/** One text field of a form, with its hint and the problem the console found. */
export function TextField({
    id,
    label,
    hint,
    problem,
    value,
    onChange,
    mono = false,
    disabled = false,
}: Readonly<{
    id: string;
    label: string;
    hint?: string;
    problem?: string;
    value: string;
    onChange: (value: string) => void;
    mono?: boolean;
    disabled?: boolean;
}>) {
    return (
        <Field data-invalid={problem ? true : undefined}>
            <FieldLabel htmlFor={id}>{label}</FieldLabel>
            <Input
                id={id}
                className={mono ? 'font-mono' : undefined}
                value={value}
                onChange={(event) => onChange(event.target.value)}
                autoComplete="off"
                disabled={disabled}
                aria-invalid={problem ? true : undefined}
            />
            {hint ? <FieldDescription>{hint}</FieldDescription> : null}
            <FieldError>{problem}</FieldError>
        </Field>
    );
}
