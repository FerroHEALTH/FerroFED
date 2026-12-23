// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

/**
 * Saves the page as `screens/<project>/<name>.png` and holds it to WCAG 2.2 AA. An open menu is
 * captured in the viewport: a full-page capture resizes the page, which closes it.
 */
export async function capture(page: Page, name: string, { fullPage = true }: { fullPage?: boolean } = {}) {
    await page.waitForLoadState('networkidle');
    // A capture photographs past the screen at scroll 0, where the phone's action bar would stand over
    // the first screen's edge, so a page with the bar is laid out in a screen as tall as itself.
    const screen = page.viewportSize();
    const tall = await page.evaluate(() => document.documentElement.scrollHeight);
    const stretch =
        fullPage &&
        screen !== null &&
        tall > screen.height &&
        (await page.locator('[data-slot="page-actions"]').isVisible());
    if (stretch && screen) await page.setViewportSize({ width: screen.width, height: tall });
    // A sheet or a dialog that still slides in is drawn where it comes to rest.
    await page.screenshot({
        path: `screens/${test.info().project.name}/${name}.png`,
        fullPage,
        animations: 'disabled',
    });
    if (stretch && screen) await page.setViewportSize(screen);
    // One title at most, and no heading level skipped on the way down (WCAG 2.2 SC 1.3.1), in the page
    // or in the dialog over it.
    const levels = await page.evaluate(() =>
        [...document.querySelectorAll('h1, h2, h3, h4, h5, h6')]
            .filter((heading) => heading.checkVisibility() && !heading.closest('[aria-hidden="true"], [inert]'))
            .map((heading) => ({ level: Number(heading.tagName.slice(1)), text: heading.textContent })),
    );
    expect(levels.filter(({ level }) => level === 1).length, `one title on ${name}`).toBeLessThanOrEqual(1);
    const jumps = levels.filter(({ level }, at) => level > (levels[at - 1]?.level ?? 1) + 1);
    expect(jumps, `headings of ${name} that skip a level`).toEqual([]);
    const axe = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa']).analyze();
    expect(axe.violations, `axe on ${name}`).toEqual([]);
}
