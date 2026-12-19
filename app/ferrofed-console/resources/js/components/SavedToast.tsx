// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { toast } from '@ferrohealth/ui';
import { useEffect } from 'react';

import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { Saved } from '@/types/view';

/** Says once in a toast which revision the change before this page saved. */
export function useSavedToast(saved: Saved | null | undefined) {
    const c = useConsoleMessages().change;
    const words = saved ? fill(c.saved[saved.change], { revision: saved.revision }) : null;
    useEffect(() => {
        if (words) toast.success(words);
    }, [words]);
}
