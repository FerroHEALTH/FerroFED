// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Alert,
    AlertDescription,
    AlertTitle,
    Card,
    CardContent,
    CardHeader,
    CardTitle,
    PageHeader,
    KeyText,
    StatusBadge,
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
    buttonVariants,
    useFormat,
    type Tone,
} from '@ferrohealth/ui';
import { Head } from '@inertiajs/react';
import { DownloadIcon, TriangleAlertIcon } from 'lucide-react';
import type { ReactNode } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { FrameProps } from '@/types/global';
import type { Part, PublishedKey, RotationState, Trust, TrustCertificate, Validity } from '@/types/view';

/** The page's props (`handlers::trust::index`). */
type Props = { trust: Part<Trust> };

/** The tone each validity is drawn in. */
const validityTones: Record<Validity, Tone> = {
    valid: 'ok',
    expiring: 'warn',
    expired: 'bad',
    notYetValid: 'warn',
    unreadable: 'bad',
};

/** The tone each rotation state is drawn in. */
const stateTones: Record<RotationState, Tone> = { current: 'ok', previous: 'neutral', next: 'info' };

/** Whether a certificate is an anchor the gateway checks others against, rather than one it presents. */
function anchor(certificate: TrustCertificate): boolean {
    return certificate.used === 'clientListenerAnchor' || certificate.used === 'adminListenerAnchor';
}

/** One card holding one table, with the words it shows when the table is empty. */
function TableCard({
    title,
    head,
    rows,
    empty,
}: Readonly<{ title: string; head: readonly string[]; rows: ReactNode[]; empty: string }>) {
    return (
        <Card>
            <CardHeader>
                <CardTitle>
                    <h2 className="text-base font-semibold">{title}</h2>
                </CardTitle>
            </CardHeader>
            <CardContent>
                {rows.length === 0 ? (
                    <p className="text-sm text-muted-foreground">{empty}</p>
                ) : (
                    <Table>
                        <TableHeader>
                            <TableRow>
                                {head.map((label) => (
                                    <TableHead key={label}>{label}</TableHead>
                                ))}
                            </TableRow>
                        </TableHeader>
                        <TableBody>{rows}</TableBody>
                    </Table>
                )}
            </CardContent>
        </Card>
    );
}

/** The gateway's certificates, issuers and published keys, read-only, with its JWK Set to download. */
export default function TrustIndex({ trust }: Readonly<Props>) {
    const t = useConsoleMessages();
    const r = t.trust;
    const { date } = useFormat();

    if (trust.state === 'failed') {
        return (
            <>
                <Head title={r.title} />
                <PageHeader title={r.title} description={r.line} />
                <FailureNote failure={trust.failure} />
            </>
        );
    }
    const { jwks, issuers, keys, certificates, replica } = trust.value;
    const used = (certificate: TrustCertificate) =>
        certificate.used === 'onward'
            ? fill(r.uses.onward, { endpoint: certificate.endpoint ?? '' })
            : r.uses[certificate.used];
    const validity = (certificate: TrustCertificate) => {
        if (certificate.validity === 'valid') {
            return anchor(certificate) ? r.validity.trusted : r.validity.valid;
        }
        if (certificate.validity === 'expiring') {
            return fill(r.validity.expiring, { days: certificate.daysLeft ?? 0 });
        }
        return r.validity[certificate.validity];
    };
    const ending = certificates.filter((c) => c.validity === 'expiring' || c.validity === 'expired');
    const expired = ending.some((c) => c.validity === 'expired');
    const key = (published: PublishedKey) => published.kid ?? published.thumbprint;

    return (
        <>
            <Head title={r.title} />
            <PageHeader
                title={r.title}
                description={`${r.line} ${fill(r.lineReplica, { replica })}`}
                primary={
                    jwks ? (
                        <a href={jwks} download="jwks.json" className={buttonVariants()}>
                            <DownloadIcon aria-hidden="true" />
                            {r.jwks}
                        </a>
                    ) : undefined
                }
            />
            {ending.length > 0 ? (
                <Alert variant={expired ? 'destructive' : 'default'}>
                    <TriangleAlertIcon aria-hidden="true" />
                    <AlertTitle>{expired ? r.expiredTitle : r.expiringTitle}</AlertTitle>
                    <AlertDescription>
                        {ending.map((certificate) => (
                            <p key={certificate.sha256}>
                                {fill(r.expiringLine, {
                                    subject: certificate.subject,
                                    use: used(certificate),
                                    date: date(certificate.notAfter),
                                })}
                            </p>
                        ))}
                    </AlertDescription>
                </Alert>
            ) : null}
            <div className="flex flex-col gap-4">
                <TableCard
                    title={r.certificates}
                    head={[r.subject, r.usedFor, r.issuedBy, r.key, r.valid, r.state]}
                    empty={r.noCertificates}
                    rows={certificates.map((certificate) => (
                        <TableRow key={`${certificate.used}-${certificate.sha256}`}>
                            <TableCell className="max-w-72 whitespace-normal">
                                <span className="flex flex-col gap-0.5">
                                    <span className="font-medium">
                                        <KeyText text={certificate.subject} />
                                    </span>
                                    <span className="font-mono text-xs text-muted-foreground break-all">
                                        {fill(r.fingerprint, { fingerprint: certificate.sha256 })}
                                    </span>
                                </span>
                            </TableCell>
                            <TableCell>{used(certificate)}</TableCell>
                            <TableCell className="max-w-56 whitespace-normal">
                                <KeyText text={certificate.issuer} />
                            </TableCell>
                            <TableCell>{certificate.key}</TableCell>
                            <TableCell>
                                {certificate.validity === 'unreadable'
                                    ? '–'
                                    : fill(r.until, { date: date(certificate.notAfter) })}
                            </TableCell>
                            <TableCell>
                                <StatusBadge tone={validityTones[certificate.validity]}>
                                    {validity(certificate)}
                                </StatusBadge>
                            </TableCell>
                        </TableRow>
                    ))}
                />
                <TableCard
                    title={r.issuers}
                    head={[r.issuer, r.kind, r.audience, r.keys, r.contactPoint]}
                    empty={r.noIssuers}
                    rows={issuers.map((issuer) => (
                        <TableRow key={issuer.iss}>
                            <TableCell className="font-mono text-sm whitespace-normal">
                                <KeyText text={issuer.iss} />
                            </TableCell>
                            <TableCell>{r.roles[issuer.role]}</TableCell>
                            <TableCell className="font-mono text-sm whitespace-normal">
                                {issuer.audience.join(', ')}
                            </TableCell>
                            <TableCell>{r.verified[issuer.verified]}</TableCell>
                            <TableCell>{issuer.contactPoint ? r.yes : r.no}</TableCell>
                        </TableRow>
                    ))}
                />
                <TableCard
                    title={r.signingKeys}
                    head={[r.keyId, r.algorithm, r.use, r.state]}
                    empty={r.noKeys}
                    rows={keys.map((published) => (
                        <TableRow key={key(published)}>
                            <TableCell className="max-w-72 whitespace-normal">
                                <span className="flex flex-col gap-0.5">
                                    <span className="font-mono text-sm break-all">{key(published)}</span>
                                    <span className="font-mono text-xs text-muted-foreground break-all">
                                        {fill(r.thumbprint, { thumbprint: published.thumbprint })}
                                    </span>
                                </span>
                            </TableCell>
                            <TableCell>{published.alg ?? '–'}</TableCell>
                            <TableCell>{r.signs[published.signs]}</TableCell>
                            <TableCell>
                                <StatusBadge tone={published.state ? stateTones[published.state] : 'ok'}>
                                    {r.states[published.state ?? 'current']}
                                </StatusBadge>
                            </TableCell>
                        </TableRow>
                    ))}
                />
            </div>
        </>
    );
}

TrustIndex.layout = (): FrameProps => ({ crumbs: [{ nav: 'trust' }] });
