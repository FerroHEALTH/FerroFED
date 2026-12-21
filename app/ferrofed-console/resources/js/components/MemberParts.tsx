// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { ChartCard, EmptyState, StatusBadge, useFormat } from '@ferrohealth/ui';
import { SearchXIcon } from 'lucide-react';

import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { toneOf } from '@/lib/health';
import { millis } from '@/lib/queries';
import type { Answered, Health, HourPoint, Times } from '@/types/view';

/** A state as a badge: only a problem is coloured. */
export function HealthBadge({ health }: Readonly<{ health: Health }>) {
    const t = useConsoleMessages();
    return <StatusBadge tone={toneOf(health)}>{t.health[health]}</StatusBadge>;
}

/** The median and 95th percentile, or a dash where nothing was timed. */
export function TimesCell({ times, both = true }: Readonly<{ times: Times | null; both?: boolean }>) {
    const { number } = useFormat();
    if (!times) return <span className="text-muted-foreground">–</span>;
    return (
        <span className="tabular-nums">
            {both ? `${number(times.p50Ms)} / ${millis(times.p95Ms, number)}` : millis(times.p50Ms, number)}
        </span>
    );
}

/** When the last answer came and how long it took. */
export function LastAnswerCell({ answer }: Readonly<{ answer: Answered | null }>) {
    const m = useConsoleMessages().members;
    const { number, moment } = useFormat();
    if (!answer) return <span className="text-muted-foreground">{m.never}</span>;
    return (
        <span className="tabular-nums">
            {fill(m.lastAnswerValue, { time: moment(answer.at), ms: millis(answer.latencyMs, number) })}
        </span>
    );
}

/** The answers of the last 24 hours as one bar per hour, or a line where none came. */
export function AnswerTimes({ series }: Readonly<{ series: HourPoint[] }>) {
    const m = useConsoleMessages().members;
    const { number, moment, shortTime } = useFormat();
    const answered = series.reduce((sum, hour) => sum + hour.answered, 0);
    const unanswered = series.reduce((sum, hour) => sum + hour.unanswered, 0);
    if (answered + unanswered === 0) {
        return (
            <div className="rounded-xl border p-6">
                <p className="font-medium">{m.answerTimes}</p>
                <p className="text-sm text-muted-foreground">{m.noAnswers}</p>
            </div>
        );
    }
    const slowest = Math.max(0, ...series.map((hour) => hour.meanMs ?? 0));
    return (
        <ChartCard
            title={m.answerTimes}
            kind="stacked-bars"
            data={series.map((hour) => ({ start: hour.start, ms: hour.meanMs ?? 0 }))}
            xKey="start"
            series={[{ key: 'ms', label: m.meanMs }]}
            timeAxis={{ tick: shortTime, point: moment }}
            max={2000}
            reference={{ value: 1000, label: `${number(1000)} ms` }}
            failed={{
                label: m.noAnswer,
                at: series.filter((hour) => hour.answered === 0 && hour.unanswered > 0).map((hour) => hour.start),
            }}
            summary={`${fill(m.answerTimesSummary, {
                answered: number(answered),
                unanswered: number(unanswered),
                slowest: millis(slowest, number),
            })} ${fill(m.referenceLine, { ms: `${number(1000)} ms` })}`}
        />
    );
}

/** A member the federation does not hold. */
export function NotFound() {
    const m = useConsoleMessages().members;
    return <EmptyState icon={<SearchXIcon aria-hidden="true" />} title={m.notFound} description={m.notFoundLine} />;
}
