// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { useConsoleMessages } from '@/lang';
import type { Saver } from '@/types/view';

/** Who saved or applied a revision, in words. */
export function useSaver(): (saver: Saver) => string {
    const r = useConsoleMessages().revisions;
    return (saver) => (saver.kind === 'operator' ? saver.subject : (r.authors[saver.kind] ?? saver.kind));
}
