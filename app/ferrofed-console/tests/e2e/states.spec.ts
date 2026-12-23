// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { expect, test, type Page } from '@playwright/test';

import { capture } from './capture';

// The states of a page beside its usual one: nothing to list, a refused operator, a gateway that
// does not answer, a page that loads, and the menus of the frame.

/** Signs in as the operator the gateway stub is `operator` to. */
async function signIn(page: Page, operator: 'empty' | 'refused' | 'silent') {
    await page.request.post(`http://127.0.0.1:18090/next?operator=${operator}`);
    await page.goto('/login');
    await expect(page.getByRole('heading', { level: 1, name: 'Overview' })).toBeVisible();
}

test.describe('another operator', () => {
    test.use({ storageState: { cookies: [], origins: [] } });

    test('an empty federation says what comes first', async ({ page }) => {
        await signIn(page, 'empty');
        await expect(page.getByText('No query in the last day')).toBeVisible();
        await expect(page.getByText('Not read')).toHaveCount(0);
        await capture(page, 'empty-overview');
        await page.goto('/organisations');
        await expect(page.getByText('No organisations yet').first()).toBeVisible();
        await capture(page, 'empty-organisations');
        await page.goto('/queries');
        await expect(page.getByRole('heading', { level: 1, name: 'Query log' })).toBeVisible();
        await capture(page, 'empty-queries');
        await page.goto('/consent');
        await expect(page.getByRole('heading', { level: 1, name: 'Consent' })).toBeVisible();
        await capture(page, 'empty-consent');
    });

    test('an operator without the scope reads that the gateway refused', async ({ page }) => {
        await signIn(page, 'refused');
        await capture(page, 'refused-overview');
        await page.goto('/organisations');
        await expect(page.getByText('scope-insufficient').first()).toBeVisible();
        await expect(page.getByText('You need the operator scope')).toBeVisible();
        await expect(page.getByRole('link', { name: 'Add organisation' })).toHaveCount(0);
        await capture(page, 'refused');
    });

    test('a gateway that does not answer is said to be unreachable', async ({ page }) => {
        await signIn(page, 'silent');
        await capture(page, 'unavailable-overview');
        await page.goto('/organisations');
        await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible();
        await capture(page, 'unavailable');
    });
});

test('a page that takes long to load is drawn as loading', async ({ page }) => {
    await page.goto('/');
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    await page.route('**/queries', async (route) => {
        await held;
        await route.continue();
    });
    await page.getByRole('link', { name: 'View all' }).click();
    await expect(page.locator('output[aria-busy="true"]')).toBeVisible();
    // The held request keeps the network busy, so the page is photographed without waiting for it.
    await page.screenshot({
        path: `screens/${test.info().project.name}/loading.png`,
        animations: 'disabled',
    });
    release();
    await expect(page.getByRole('heading', { level: 1, name: 'Query log' })).toBeVisible();
    await expect(page.locator('output[aria-busy="true"]')).toHaveCount(0);
});

test('the user menu and the product switcher', async ({ page }, info) => {
    test.skip(info.project.name === 'phone', 'a phone holds both in its menu');
    await page.goto('/');
    await page.getByRole('button', { name: /Alex Example/ }).click();
    await expect(page.getByRole('menuitem', { name: 'Log out' })).toBeVisible();
    await capture(page, 'user-menu', { fullPage: false });
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toHaveCount(0);
    await page
        .getByRole('button', { name: /FerroFED/ })
        .first()
        .click();
    await expect(page.getByRole('menu')).toBeVisible();
    await capture(page, 'product-switcher', { fullPage: false });
});

test('the menu on a phone', async ({ page }, info) => {
    test.skip(info.project.name !== 'phone', 'a wider screen draws the sidebar');
    await page.goto('/');
    await page.getByRole('button', { name: 'Open the menu' }).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await capture(page, 'phone-menu', { fullPage: false });
});

test('the roll back dialog names what it restores', async ({ page }) => {
    await page.goto('/revisions');
    await page.getByRole('button', { name: 'Roll back' }).first().click();
    await expect(page.getByRole('alertdialog').or(page.getByRole('dialog')).first()).toBeVisible();
    await capture(page, 'rollback', { fullPage: false });
});
