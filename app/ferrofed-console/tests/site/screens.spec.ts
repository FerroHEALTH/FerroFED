// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { expect, test } from '@playwright/test';

import { capture } from '../e2e/capture';

test('who asks, the gateway, and every organisation it asks, whole', async ({ page }) => {
    await page.goto('/topology');
    await expect(page.getByRole('heading', { level: 1, name: 'Topology' })).toBeVisible();
    const graph = page.getByRole('figure');
    const parts = graph.locator('.react-flow__node');
    for (const name of ['City Hospital', 'Harbour Practice', 'Lakeside Care Home', 'hospital-record', 'care-record']) {
        await expect(parts.filter({ hasText: name })).toBeVisible();
    }
    await expect(graph.getByText(/Unreachable|Degraded|Not probed/)).toHaveCount(0);
    // The picture shows a federation only when no part of it runs past the edge of the graph.
    const box = await graph.boundingBox();
    for (const part of await parts.all()) {
        const card = await part.boundingBox();
        const name = await part.innerText();
        expect(card && box, `${name} is drawn`).toBeTruthy();
        if (!card || !box) continue;
        expect(card.x, `${name} stands inside on the left`).toBeGreaterThanOrEqual(box.x);
        expect(card.y, `${name} stands inside at the top`).toBeGreaterThanOrEqual(box.y);
        expect(card.x + card.width, `${name} stands inside on the right`).toBeLessThanOrEqual(box.x + box.width);
        expect(card.y + card.height, `${name} stands inside at the foot`).toBeLessThanOrEqual(box.y + box.height);
    }
    await capture(page, 'site-topology');
});
