// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Alert,
    AlertDescription,
    AlertTitle,
    AppLink,
    Button,
    buttonVariants,
    Card,
    CardContent,
    Field,
    FieldDescription,
    FieldLabel,
    Input,
    InputGroup,
    InputGroupAddon,
    InputGroupInput,
    InputGroupText,
    PageHeader,
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
    SettingSourceBadge,
    Switch,
    Tabs,
    TabsList,
    TabsTrigger,
    useIsMobile,
} from '@ferrohealth/ui';
import { Head, Link, router, usePage } from '@inertiajs/react';
import { InfoIcon } from 'lucide-react';
import { useState, type FormEvent, type ReactNode } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { useSavedToast } from '@/components/SavedToast';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { changesOf, choicesOf, draftOf, wordsKey, type SettingsDraft } from '@/lib/settings';
import type { FrameProps } from '@/types/global';
import type {
    Failure,
    GatewaySettings,
    Part,
    Saved,
    SettingView,
    SettingsSection,
    SettingsSectionName,
} from '@/types/view';

type Props = { settings: Part<GatewaySettings>; saved: Saved | null; action: Failure | null };

/** The words of one setting: its name and its one line, by the key its words are kept under. */
function useWords(key: string): { label: string; hint: string | undefined; unit: string | undefined } {
    const s = useConsoleMessages().settings;
    const kept = wordsKey(key);
    return { label: s.labels[kept] ?? key, hint: s.hints[kept], unit: s.units[kept] };
}

/** A setting's name, its dotted key and where its value comes from, above its control. */
function SettingHead({
    id,
    setting,
    label,
}: Readonly<{ id: string | undefined; setting: SettingView; label: string }>) {
    return (
        <div className="flex flex-wrap items-center gap-2">
            {id ? (
                <FieldLabel htmlFor={id} className="mr-auto">
                    {label}
                </FieldLabel>
            ) : (
                <span className="mr-auto text-sm font-medium">{label}</span>
            )}
            <SettingSourceBadge source={setting.source} />
        </div>
    );
}

/** The lines under a setting: what it does, when a change takes effect and what the next start takes. */
function SettingLines({ setting, hint }: Readonly<{ setting: SettingView; hint: string | undefined }>) {
    const s = useConsoleMessages().settings;
    const lines = [
        hint,
        setting.restart ? s.nextStart : undefined,
        setting.next === null ? undefined : fill(s.nextValue, { value: setting.next }),
    ].filter((line): line is string => line !== undefined);
    return (
        <>
            {lines.length > 0 ? <FieldDescription>{lines.join(' · ')}</FieldDescription> : null}
            <span className="font-mono text-xs text-muted-foreground">{setting.key}</span>
        </>
    );
}

/** One setting with the control its kind takes; one an operator cannot change here is drawn read-only. */
function SettingField({
    setting,
    text,
    onChange,
}: Readonly<{ setting: SettingView; text: string | undefined; onChange: (text: string) => void }>) {
    const s = useConsoleMessages().settings;
    const { label, hint, unit } = useWords(setting.key);
    const id = `setting-${setting.key}`;
    const locked = !setting.editable || text === undefined;
    const shown = text ?? setting.value ?? setting.default ?? '';
    const choices = choicesOf[setting.key];

    if (setting.kind === 'secret') {
        const secret = setting.secret;
        const state = !secret?.set
            ? s.notSet
            : secret.reference
              ? fill(s.secretFile, { file: secret.reference })
              : s.secretSet;
        return (
            <Field>
                <SettingHead id={undefined} setting={setting} label={label} />
                <p className="text-sm">{state}</p>
                <FieldDescription>{s.secretLine}</FieldDescription>
                <span className="font-mono text-xs text-muted-foreground">{setting.key}</span>
            </Field>
        );
    }
    if (setting.kind === 'whole') {
        return (
            <Field>
                <SettingHead id={undefined} setting={setting} label={label} />
                <p className="font-mono text-sm break-all">{setting.value ?? s.notSet}</p>
                <SettingLines setting={setting} hint={hint ? `${hint} ${s.whole}` : s.whole} />
            </Field>
        );
    }
    if (setting.kind === 'flag') {
        return (
            <Field orientation="horizontal" data-disabled={locked || undefined}>
                <div className="flex min-w-0 flex-1 flex-col gap-1.5">
                    <SettingHead id={id} setting={setting} label={label} />
                    <SettingLines setting={setting} hint={hint} />
                </div>
                <Switch
                    id={id}
                    aria-label={label}
                    checked={shown === 'true'}
                    disabled={locked}
                    onCheckedChange={(checked) => onChange(checked ? 'true' : 'false')}
                />
            </Field>
        );
    }
    let control: ReactNode;
    if (choices && (locked || choices.includes(shown) || shown === '')) {
        control = (
            <Select value={shown} disabled={locked} onValueChange={(value) => onChange(String(value ?? ''))}>
                <SelectTrigger id={id} className="w-full sm:w-80">
                    <SelectValue>
                        {(value: string) => (value ? (s.choices[`${setting.key}=${value}`] ?? value) : s.notSet)}
                    </SelectValue>
                </SelectTrigger>
                <SelectContent>
                    {choices.map((choice) => (
                        <SelectItem key={choice} value={choice}>
                            {s.choices[`${setting.key}=${choice}`] ?? choice}
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
        );
    } else if (unit) {
        control = (
            <InputGroup className="sm:w-80">
                <InputGroupInput
                    id={id}
                    value={shown}
                    disabled={locked}
                    inputMode="numeric"
                    autoComplete="off"
                    onChange={(event) => onChange(event.target.value)}
                />
                <InputGroupAddon align="inline-end">
                    <InputGroupText>{unit}</InputGroupText>
                </InputGroupAddon>
            </InputGroup>
        );
    } else {
        control = (
            <Input
                id={id}
                className="sm:w-80"
                value={shown}
                placeholder={shown === '' ? s.notSet : undefined}
                disabled={locked}
                autoComplete="off"
                onChange={(event) => onChange(event.target.value)}
            />
        );
    }
    return (
        <Field data-disabled={locked || undefined}>
            <SettingHead id={id} setting={setting} label={label} />
            {control}
            <SettingLines setting={setting} hint={hint} />
        </Field>
    );
}

/** One section's settings, under its name and line, with what saving it needs. */
function SectionFields({
    section,
    draft,
    onChange,
    caption,
}: Readonly<{
    section: SettingsSection;
    draft: SettingsDraft;
    onChange: (key: string, text: string) => void;
    caption: string | null;
}>) {
    const s = useConsoleMessages().settings;
    return (
        <section className="flex flex-col gap-6" aria-labelledby={`section-${section.section}`}>
            <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
                <div className="flex flex-col gap-1">
                    <h2 id={`section-${section.section}`} className="text-base font-semibold">
                        {s.sections[section.section] ?? section.section}
                    </h2>
                    <p className="text-sm text-muted-foreground">{s.sectionLines[section.section]}</p>
                </div>
                {caption ? <span className="text-xs text-muted-foreground">{caption}</span> : null}
            </div>
            {section.settings.map((setting) => (
                <SettingField
                    key={setting.key}
                    setting={setting}
                    text={draft[setting.key]}
                    onChange={(text) => onChange(setting.key, text)}
                />
            ))}
            {section.approval ? <p className="text-sm text-muted-foreground">{s.approval}</p> : null}
            {section.section === 'authentication' ? (
                <AppLink href="/trust" className="text-sm font-medium underline-offset-4 hover:underline">
                    {s.trust}
                </AppLink>
            ) : null}
        </section>
    );
}

/** The section the address names, else the first. */
function sectionFrom(url: string, sections: readonly SettingsSection[]): SettingsSectionName | undefined {
    const named = new URLSearchParams(url.split('?')[1] ?? '').get('section');
    return sections.find((section) => section.section === named)?.section ?? sections[0]?.section;
}

/** The sections in their groups, and the save of every setting the operator changed. */
function SettingsForm({ value }: Readonly<{ value: GatewaySettings }>) {
    const s = useConsoleMessages().settings;
    const url = usePage().url;
    const mobile = useIsMobile();
    const [start] = useState(() => draftOf(value.sections));
    const [draft, setDraft] = useState<SettingsDraft>(start);
    const [reason, setReason] = useState('');
    const [saving, setSaving] = useState(false);
    const [current, setCurrent] = useState(() => sectionFrom(url, value.sections));
    const changes = changesOf(start, draft);
    const count = Object.keys(changes).length;
    const shown = value.sections.find((section) => section.section === current) ?? value.sections[0];
    const caption = !value.managed
        ? null
        : [
              value.base === null ? s.draftFirst : fill(s.draft, { revision: value.base }),
              count === 0 ? null : count === 1 ? s.oneChange : fill(s.changes, { count }),
          ]
              .filter(Boolean)
              .join(' · ');

    const submit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        router.put(
            '/settings',
            { base: value.base, reason: reason.trim(), settings: changes },
            { preserveScroll: true, onStart: () => setSaving(true), onFinish: () => setSaving(false) },
        );
    };

    return (
        <form onSubmit={submit} className="flex flex-col gap-6">
            {value.managed ? null : (
                <Alert>
                    <InfoIcon aria-hidden="true" />
                    <AlertTitle>{s.notManaged}</AlertTitle>
                    <AlertDescription>{s.notManagedLine}</AlertDescription>
                </Alert>
            )}
            <Tabs
                value={current}
                onValueChange={(next) => setCurrent(next as SettingsSectionName)}
                orientation={mobile ? 'horizontal' : 'vertical'}
                className="gap-6"
            >
                <TabsList
                    variant="line"
                    aria-label={s.groups}
                    className={mobile ? 'w-full justify-start overflow-x-auto' : 'w-52 shrink-0 items-stretch'}
                >
                    {value.sections.map((section) => (
                        <TabsTrigger key={section.section} value={section.section} className="justify-start">
                            {s.sections[section.section] ?? section.section}
                        </TabsTrigger>
                    ))}
                </TabsList>
                <Card className="min-w-0 flex-1">
                    <CardContent className="flex flex-col gap-6">
                        {shown ? (
                            <SectionFields
                                section={shown}
                                draft={draft}
                                caption={caption}
                                onChange={(key, text) => setDraft({ ...draft, [key]: text })}
                            />
                        ) : null}
                        {value.managed ? (
                            <div className="flex flex-col gap-4 border-t pt-6">
                                <Field>
                                    <FieldLabel htmlFor="settings-reason">{s.reason}</FieldLabel>
                                    <Input
                                        id="settings-reason"
                                        value={reason}
                                        maxLength={1000}
                                        placeholder={s.reasonHint}
                                        autoComplete="off"
                                        onChange={(event) => setReason(event.target.value)}
                                    />
                                </Field>
                                <p className="text-sm text-muted-foreground">{s.footnote}</p>
                                <div className="flex flex-wrap items-center gap-2">
                                    <Button type="submit" disabled={saving || count === 0 || reason.trim() === ''}>
                                        {saving ? s.saving : s.save}
                                    </Button>
                                    <Button
                                        type="button"
                                        variant="outline"
                                        disabled={saving || count === 0}
                                        onClick={() => {
                                            setDraft(start);
                                            setReason('');
                                        }}
                                    >
                                        {s.discard}
                                    </Button>
                                    {count > 0 ? (
                                        <span className="text-sm text-muted-foreground">{s.unsaved}</span>
                                    ) : null}
                                </div>
                            </div>
                        ) : null}
                    </CardContent>
                </Card>
            </Tabs>
        </form>
    );
}

/** The gateway's deployment-wide settings, by section, and the save of a change as a revision. */
export default function SettingsIndex({ settings, saved, action }: Readonly<Props>) {
    const s = useConsoleMessages().settings;
    useSavedToast(saved);
    const running = settings.state === 'read' ? settings.value.running : null;
    return (
        <>
            <Head title={s.title} />
            <PageHeader
                title={s.title}
                description={running === null ? s.line : fill(s.lineRunning, { revision: running })}
                secondary={
                    <Link href="/preferences" className={buttonVariants({ variant: 'outline' })}>
                        {s.preferences}
                    </Link>
                }
            />
            {action ? <FailureNote failure={action} /> : null}
            {settings.state === 'failed' ? (
                <FailureNote failure={settings.failure} />
            ) : (
                <SettingsForm key={settings.value.base ?? 0} value={settings.value} />
            )}
        </>
    );
}

SettingsIndex.layout = (): FrameProps => ({ crumbs: [{ nav: 'settings' }] });
