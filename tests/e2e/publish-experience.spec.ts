import { execFile } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { promisify } from 'node:util';
import { expect, test as base } from '@playwright/test';
import { login, type Actor } from './fixtures';

type Writers = { token: string; owner: Actor; contributor: Actor };

const exec = promisify(execFile);
const test = base.extend<{ writers: Writers }>({
    writers: async ({ baseURL }, use) => {
        if (baseURL !== 'http://127.0.0.1:8000') {
            throw new Error('Unexpected browser origin');
        }
        const token = randomBytes(10).toString('hex');
        const fixture = 'tests/e2e/seed-preview-users.py';
        const { stdout } = await exec('python3', [fixture, 'create', token]);
        try {
            const users: Omit<Writers, 'token'> = JSON.parse(stdout);
            await use({ token, ...users });
        } finally {
            await exec('python3', [fixture, 'cleanup', token]);
        }
    },
});

test('a guest can read a new method and a second member’s experience', async ({
    page,
    browser,
    baseURL,
    writers,
}, testInfo) => {
    const topic = `Publishing a handoff checklist ${writers.token}`;
    const method = 'Test the client editor on a phone';
    const steps = 'Publish the edits to a test copy and verify them signed out.';
    const outcome = 'I updated the hours and price from my phone without help.';

    await login(page, writers.owner);
    await page.goto('/topics/create');
    await page.getByLabel('Topic', { exact: true }).fill(topic);
    await page.getByRole('checkbox', { name: 'Add my method too' }).check();
    await page.getByLabel('Method title').fill(method);
    await page.getByRole('textbox', { name: 'How you do it' }).fill(steps);
    await page.getByRole('button', { name: 'Publish topic & method' }).click();
    await expect(page).toHaveURL(/\/topics\/[^/]+$/);
    await expect(page.getByRole('heading', { name: topic })).toBeVisible();
    const topicUrl = page.url();

    const { viewport, isMobile, hasTouch } = testInfo.project.use;
    const contextOptions = { baseURL, viewport, isMobile, hasTouch };
    const guest = await browser.newContext(contextOptions);
    const contributor = await browser.newContext(contextOptions);
    try {
        const visitor = await guest.newPage();
        await visitor.goto(topicUrl);
        await expect(visitor.getByRole('heading', { name: topic })).toBeVisible();
        await visitor.getByRole('link', { name: method, exact: true }).click();
        await expect(visitor).toHaveURL(/\/topics\/[^/]+\/methods\/\d+$/);
        await expect(visitor.getByRole('heading', { name: method })).toBeVisible();
        await expect(visitor.getByText(steps, { exact: true })).toBeVisible();
        const methodUrl = visitor.url();

        const response = await contributor.newPage();
        await login(response, writers.contributor);
        await response.goto(methodUrl);
        await response
            .getByRole('link', { name: 'I tried this', exact: true })
            .click();
        await response
            .locator('input[name="outcome"][value="worked"]')
            .check();
        await response
            .getByRole('textbox', { name: 'How did it go?' })
            .fill(outcome);
        await response
            .getByRole('button', { name: 'Publish my response' })
            .click();

        await expect(
            response.getByRole('heading', { name: '1 experience', exact: true }),
        ).toBeVisible();
        await visitor.reload();
        await expect(visitor).toHaveURL(methodUrl);
        await expect(visitor.getByRole('heading', { name: method })).toBeVisible();
        const experience = visitor
            .locator('#experiences')
            .getByRole('article')
            .filter({ hasText: outcome });
        await expect(experience).toBeVisible();
        await expect(
            experience.getByText(writers.contributor.name, { exact: true }),
        ).toBeVisible();
    } finally {
        await contributor.close();
        await guest.close();
    }
});
