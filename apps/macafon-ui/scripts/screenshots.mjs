// Screenshots of the UI in mock mode at the default window size (AGENTS.md §6).
// Usage: node scripts/screenshots.mjs <out-dir> [scenario ...]; the dev server must run.
import { chromium } from 'playwright-core';
import { existsSync, mkdirSync, readdirSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const base = process.env.MACAFON_UI_URL ?? 'http://127.0.0.1:1420/';
const out = process.argv[2] ?? '.artifacts/screenshots';
const only = new Set(process.argv.slice(3));
mkdirSync(out, { recursive: true });

/** Chromium from the Playwright cache unless CHROMIUM is set. */
function executable() {
  if (process.env.CHROMIUM) return process.env.CHROMIUM;
  const windows = process.platform === 'win32';
  const cache = windows ? join(process.env.LOCALAPPDATA ?? homedir(), 'ms-playwright') : join(homedir(), '.cache/ms-playwright');
  const dir = existsSync(cache) ? readdirSync(cache).find((name) => name.startsWith('chromium-')) : undefined;
  if (!dir) throw new Error('no Chromium found; set CHROMIUM');
  return join(cache, dir, windows ? 'chrome-win64/chrome.exe' : 'chrome-linux64/chrome');
}

/** Click through the first-run flow up to `step` (0 = welcome). */
async function onboardingTo(page, step) {
  // A first run: the mixer is not turned on yet (CH-009).
  await page.goto(`${base}?mixer=off`);
  await page.waitForSelector('.onboarding');
  if (step === 0) return;
  await page.getByRole('button', { name: 'Get started' }).click();
  if (step === 1) return page.waitForTimeout(1800);
  if (step >= 2) await page.getByRole('button', { name: 'Next' }).click();
  if (step === 2) return page.waitForTimeout(400);
  if (step >= 3) {
    await page.getByRole('button', { name: 'Start' }).click();
    await page.waitForTimeout(10_800);
  }
  if (step === 3) return;
  await page.getByRole('button', { name: 'Next' }).click();
  if (step === 4) return page.waitForTimeout(400);
  await page.getByRole('button', { name: 'Next' }).click();
  if (step === 5) return page.waitForTimeout(400);
  await page.getByRole('button', { name: 'Skip', exact: true }).click();
  await page.waitForTimeout(400);
}

const scenarios = {
  'controls-mixer': async (page) => {
    await page.goto(`${base}?platform=windows&screen=mixer`);
    await page.waitForSelector('.channels');
    await page.locator('.toast button').first().click();
  },
  'controls-microphone': async (page) => {
    await page.goto(`${base}?platform=windows`);
    await page.waitForSelector('.chain');
  },
  'controls-settings': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings`);
    await page.waitForSelector('.hotkeys');
  },
  'controls-hotkeys': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings`);
    await page.waitForSelector('.hotkeys');
    await page.locator('.hotkeys').evaluate((element) => element.closest('section').scrollIntoView({ block: 'start' }));
  },
  'controls-offline': async (page) => {
    await page.goto(`${base}?platform=windows&daemon=down`);
    await page.waitForSelector('.unavailable');
  },
  'controls-mode': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings`);
    await page.getByRole('button', { name: 'Windows sessions', exact: true }).evaluate((element) => element.closest('section').scrollIntoView({ block: 'center' }));
  },
  'controls-popup': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings`);
    await page.getByRole('radiogroup', { name: 'Popup & overlay monitor' }).scrollIntoViewIfNeeded();
  },
  'macaron-unknown': async (page) => {
    await page.goto(`${base}?platform=windows&screen=mixer&macaron=unknown`);
    await page.getByRole('button', { name: 'Device settings', exact: true }).click();
    await page.getByRole('slider', { name: 'Volume', exact: true }).waitFor();
  },
  'macaron-live': async (page) => {
    await page.goto(`${base}?platform=windows&screen=mixer&macaron=live`);
    await page.getByRole('button', { name: 'Device settings', exact: true }).click();
    await page.waitForFunction(() => document.querySelector('[role="slider"][aria-label="Volume"]')?.getAttribute('aria-valuenow') === '81');
  },
  'macaron-known': async (page) => {
    await page.goto(`${base}?platform=windows&screen=mixer&macaron=known`);
    await page.getByRole('button', { name: 'Device settings', exact: true }).click();
    await page.getByRole('button', { name: 'High', exact: true }).click();
    await page.locator('button[aria-pressed="true"]').filter({ hasText: 'High' }).waitFor();
    await page.getByRole('button', { name: 'NOS', exact: true }).click();
    await page.locator('button[aria-pressed="true"]').filter({ hasText: 'NOS' }).waitFor();
  },
  'macaron-error': async (page) => {
    await page.goto(`${base}?platform=windows&screen=mixer&macaron=error`);
    await page.getByRole('button', { name: 'Device settings', exact: true }).click();
    await page.getByRole('button', { name: 'Mid', exact: true }).click();
    await page.getByRole('alert').filter({ hasText: 'timed out' }).waitFor();
  },
  'macaron-disconnected': async (page) => {
    await page.goto(`${base}?platform=windows&screen=mixer&macaron=disconnect`);
    await page.getByRole('button', { name: 'Device settings', exact: true }).click();
    await page.getByText('Disconnected', { exact: true }).waitFor();
  },
  'macaron-absent': async (page) => {
    await page.goto(`${base}?platform=windows&screen=mixer`);
    await page.waitForSelector('.strip');
    if (await page.getByRole('button', { name: 'Device settings', exact: true }).count()) throw new Error('Controls visible without a supported DAC');
  },
  mixer: async (page) => {
    await page.goto(`${base}?screen=mixer`);
    await page.waitForSelector('.strip');
    await page.waitForTimeout(1500);
  },
  'mixer-off': async (page) => {
    await page.goto(`${base}?screen=mixer&mixer=off`);
    await page.waitForSelector('.empty-state');
    await page.waitForTimeout(500);
  },
  'mixer-eq': async (page) => {
    await page.goto(`${base}?screen=mixer`);
    await page.waitForSelector('.strip');
    await page.locator('section[aria-label="Voice"]').getByRole('button', { name: /^EQ/ }).click();
    await page.waitForTimeout(900);
  },
  'mixer-fx': async (page) => {
    await page.goto(`${base}?screen=mixer`);
    await page.waitForSelector('.strip');
    await page.locator('section[aria-label="Voice"]').getByRole('button', { name: /^FX/ }).click();
    await page.waitForTimeout(900);
  },
  'mixer-reorder': async (page) => {
    await page.goto(`${base}?screen=mixer`);
    await page.waitForSelector('.strip');
    // Keyboard: Music one place left; mouse: Main after Voice.
    await page.getByRole('button', { name: 'Move Music: drag, or press ← →' }).focus();
    await page.keyboard.press('ArrowLeft');
    await page
      .getByRole('button', { name: 'Move Main: drag, or press ← →' })
      .dragTo(page.locator('section[aria-label="Voice"]'), { targetPosition: { x: 170, y: 300 } });
    await page.getByRole('button', { name: 'Move Voice: drag, or press ← →' }).focus();
    await page.waitForTimeout(1200);
  },
  'mixer-app-volume': async (page) => {
    await page.goto(`${base}?screen=mixer`);
    await page.waitForSelector('.strip');
    await page.locator('.chip', { hasText: 'Firefox' }).click();
    for (let i = 0; i < 4; i++) await page.keyboard.press('PageDown');
    await page.waitForTimeout(600);
  },
  'mixer-channel': async (page) => {
    await page.goto(`${base}?screen=mixer`);
    await page.waitForSelector('.strip');
    await page.getByRole('button', { name: 'Music settings' }).click();
    await page.waitForTimeout(900);
  },
  'mixer-moved': async (page) => {
    await page.goto(`${base}?screen=mixer`);
    await page.waitForSelector('.strip');
    await page.locator('.chip', { hasText: 'Firefox' }).dragTo(page.locator('section[aria-label="Music"] .apps'));
    await page.waitForTimeout(1200);
  },
  'mixer-menu': async (page) => {
    await page.goto(`${base}?screen=mixer`);
    await page.waitForSelector('.strip');
    await page.locator('.chip', { hasText: 'Cyberpunk' }).click({ button: 'right' });
    await page.waitForTimeout(600);
  },
  'settings-mixer': async (page) => {
    await page.goto(`${base}?screen=settings`);
    await page.waitForSelector('section');
    await page.getByRole('button', { name: 'Add output' }).click();
    await page.getByRole('option', { name: 'Arctis Nova 7' }).click();
    await page.getByRole('button', { name: 'Add output' }).click();
    await page.getByRole('option', { name: 'Built-in Speakers' }).click();
    await page.getByText('Output priority').scrollIntoViewIfNeeded();
    await page.waitForTimeout(500);
  },
  doctor: async (page) => {
    await page.goto(`${base}?screen=settings`);
    await page.waitForSelector('.doctor li');
    await page.locator('.doctor').scrollIntoViewIfNeeded();
    await page.waitForTimeout(400);
  },
  hotkeys: async (page) => {
    await page.goto(`${base}?screen=settings`);
    await page.waitForSelector('.hotkeys li');
    // A conflict: Ctrl+Alt+M already toggles the microphone.
    // The first of each action's two bindings: the primary one.
    await page.getByRole('button', { name: 'Set shortcut for Toggle bypass' }).first().click();
    await page.keyboard.press('Control+Alt+KeyM');
    await page.getByRole('button', { name: 'Set shortcut for Voice: Toggle mute' }).first().click();
    await page.keyboard.down('Control');
    await page.keyboard.down('Shift');
    await page.locator('.hotkeys').evaluate((element) => element.closest('section').scrollIntoView({ block: 'start' }));
    await page.waitForTimeout(400);
  },
  'hotkeys-unavailable': async (page) => {
    await page.goto(`${base}?screen=settings&hotkeys=unavailable`);
    await page.waitForSelector('.hotkeys li');
    await page.locator('.hotkeys').evaluate((element) => element.closest('section').scrollIntoView({ block: 'start' }));
    await page.waitForTimeout(400);
  },
  'mixer-new': async (page) => {
    await page.goto(`${base}?screen=mixer`);
    await page.waitForSelector('.strip');
    await page.locator('button.new').click();
    await page.keyboard.type('Games');
    await page.waitForTimeout(500);
  },
  'onboarding-welcome': (page) => onboardingTo(page, 0).then(() => page.waitForTimeout(600)),
  'onboarding-mic': (page) => onboardingTo(page, 1),
  'onboarding-calibrating': async (page) => {
    await onboardingTo(page, 2);
    await page.getByRole('button', { name: 'Start' }).click();
    await page.waitForTimeout(6200);
  },
  'onboarding-result': async (page) => {
    await onboardingTo(page, 3);
    await page.getByRole('button', { name: 'Listen A/B' }).click();
    await page.waitForTimeout(2300 + 4200);
    await page.locator('.test .rec').click();
    await page.getByRole('button', { name: 'Loop' }).click();
    await page.waitForTimeout(1200);
  },
  'onboarding-use': (page) => onboardingTo(page, 4),
  'onboarding-mixer': (page) => onboardingTo(page, 5),
  'onboarding-background': (page) => onboardingTo(page, 6),
  'device-meters': async (page) => {
    await page.goto(base);
    await page.waitForSelector('.chain');
    await page.locator('.picker .trigger').click();
    await page.waitForTimeout(1200);
  },
  'settings-prefs': async (page) => {
    await page.goto(`${base}?screen=settings`);
    await page.waitForSelector('section');
    await page.getByRole('button', { name: 'Buffer size' }).click();
    await page.waitForTimeout(400);
  },
  'settings-default': async (page) => {
    await page.goto(`${base}?screen=settings`);
    await page.waitForSelector('section');
    await page.getByRole('switch', { name: 'System default microphone' }).click();
    await page.waitForTimeout(500);
  },
  'settings-default-on': async (page) => {
    await page.goto(`${base}?screen=settings`);
    await page.waitForSelector('section');
    await page.getByRole('switch', { name: 'System default microphone' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Make default' }).click();
    await page.waitForTimeout(500);
  },
  'noise-fallback': async (page) => {
    await page.goto(`${base}?overload&config=recovered`);
    await page.waitForSelector('.chain');
    await page.waitForTimeout(2600);
  },
  microphone: async (page) => {
    await page.goto(base);
    await page.waitForSelector('.chain');
    await page.waitForTimeout(1500);
  },
  advanced: async (page) => {
    await page.goto(base);
    await page.waitForSelector('.chain');
    await page.locator('section[aria-label="Compressor"] .advanced-toggle').click();
    await page.locator('section[aria-label="Compressor"] [role="slider"]').nth(1).focus();
    await page.keyboard.press('PageDown');
    await page.waitForTimeout(1200);
  },
  eq: async (page) => {
    await page.goto(base);
    await page.waitForSelector('.chain');
    await page.locator('section[aria-label="EQ"] .expand').click();
    await page.locator('.point').nth(3).focus();
    for (let i = 0; i < 6; i++) await page.keyboard.press('ArrowUp');
    await page.waitForTimeout(900);
  },
  calibration: async (page) => {
    await page.goto(base);
    await page.waitForSelector('.chain');
    await page.getByRole('button', { name: 'Calibrate' }).first().click();
    await page.getByRole('button', { name: 'Start' }).click();
    await page.waitForTimeout(6200);
  },
  'calibration-result': async (page) => {
    await page.goto(base);
    await page.waitForSelector('.chain');
    await page.getByRole('button', { name: 'Calibrate' }).first().click();
    await page.getByRole('button', { name: 'Start' }).click();
    await page.waitForTimeout(10_800);
  },
  ab: async (page) => {
    await page.goto(base);
    await page.waitForSelector('.chain');
    await page.locator('.test .rec').click();
    await page.waitForTimeout(2300 + 5200);
    await page.locator('.test .rec').click();
    await page.getByRole('button', { name: 'Loop' }).click();
    await page.waitForTimeout(1600);
  },
  disconnected: async (page) => {
    await page.goto(`${base}?mic=disconnected`);
    await page.waitForSelector('.chain');
    await page.waitForTimeout(800);
  },
  bypass: async (page) => {
    await page.goto(base);
    await page.waitForSelector('.chain');
    await page.getByRole('button', { name: 'Bypass', exact: true }).click();
    await page.waitForTimeout(800);
  },
  'quit-confirm': async (page) => {
    await page.goto(`${base}?screen=settings`);
    await page.waitForSelector('section');
    await page.getByRole('button', { name: 'Quit Macafon' }).click();
    await page.waitForTimeout(500);
  },
  muted: async (page) => {
    await page.goto(base);
    await page.waitForSelector('.chain');
    await page.getByRole('button', { name: 'Mute' }).click();
    await page.waitForTimeout(1200);
  },
  settings: async (page) => {
    await page.goto(`${base}?screen=settings`);
    await page.waitForSelector('section');
    await page.waitForTimeout(600);
  },
  'settings-popup-linux': async (page) => {
    await page.goto(`${base}?screen=settings&section=popup`);
    await page.waitForSelector('#settings-popup');
    await page.waitForTimeout(900);
  },
  'settings-popup': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings&section=popup`);
    await page.waitForSelector('#settings-popup');
    await page.waitForTimeout(900);
  },
  'settings-popup-bar': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings&section=popup`);
    await page.waitForSelector('#settings-popup');
    await page.locator('#settings-popup').getByRole('radio', { name: /Windows 11/ }).click();
    await page.waitForTimeout(300);
    await page.locator('#settings-popup').getByRole('radio', { name: 'Top', exact: true }).click();
    await page.waitForTimeout(300);
    await page.locator('#settings-popup').getByRole('slider').focus();
    for (let i = 0; i < 3; i += 1) await page.keyboard.press('PageUp');
    await page.locator('#settings-popup .live').evaluate((element) => element.scrollIntoView({ block: 'center' }));
    await page.waitForTimeout(900);
  },
  'settings-overlay': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings&section=popup`);
    await page.waitForSelector('#settings-popup');
    await page.locator('#settings-popup .row.column').last().evaluate((element) => element.scrollIntoView({ block: 'center' }));
    await page.waitForTimeout(900);
  },
  'overlay-collapsed': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay`);
    await page.waitForSelector('.overlay .controls');
    await page.waitForTimeout(600);
  },
  'overlay-sounds': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay`);
    await page.waitForSelector('.overlay .controls');
    await page.locator('.switch[aria-controls="overlay-sounds"]').click();
    await page.waitForSelector('.pads');
    await page.waitForTimeout(600);
  },
  'overlay-sounds-playing': async (page) => {
    // The sounds stay open from the previous opening; a pad plays with its transport.
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay`);
    await page.waitForSelector('.pads');
    await page.getByRole('button', { name: 'Play Elevator loop' }).click();
    await page.waitForTimeout(2500);
  },
  'overlay-sketch-list': async (page) => {
    // The sketch look with the sounds in a list and the player below them.
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay&look=sketch&sounds=list&controls=bottom`);
    await page.waitForSelector('.pads');
    await page.getByRole('button', { name: 'Play Elevator loop' }).click();
    await page.waitForTimeout(2500);
  },
  'overlay-sketch-grid': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay&look=sketch`);
    await page.waitForSelector('.overlay .controls');
    await page.locator('.switch[aria-controls="overlay-sounds"]').click();
    await page.waitForSelector('.pads');
    await page.getByRole('button', { name: 'Play Elevator loop' }).click();
    await page.waitForTimeout(2500);
  },
  'dictation-empty': async (page) => {
    await page.goto(`${base}?platform=windows&screen=dictation`);
    await page.waitForSelector('.grid');
  },
  'dictation-downloading': async (page) => {
    await page.goto(`${base}?platform=windows&screen=dictation&dictation=downloading`);
    await page.waitForSelector('.grid');
    await page.waitForTimeout(800);
  },
  'dictation-ready': async (page) => {
    await page.goto(`${base}?platform=windows&screen=dictation&dictation=ready`);
    await page.waitForSelector('.grid');
    await page.waitForTimeout(600);
  },
  'dictation-listening': async (page) => {
    await page.goto(`${base}?platform=windows&screen=dictation&dictation=ready`);
    await page.waitForSelector('.grid');
    const hold = page.getByRole('button', { name: 'Hold to talk' });
    await hold.hover();
    await page.mouse.down();
    await page.waitForTimeout(1600);
  },
  'dictation-analog': async (page) => {
    // The popup look is chosen in Settings → Dictation.
    await page.goto(`${base}?platform=windows&screen=settings&section=dictation&dictation=ready`);
    await page.waitForSelector('#settings-dictation');
    await page.getByRole('radio', { name: /Analog/ }).click();
    await page.getByRole('radio', { name: /Analog/ }).scrollIntoViewIfNeeded();
    await page.waitForTimeout(1200);
  },
  'dictation-history': async (page) => {
    await page.goto(`${base}?platform=windows&screen=dictation&dictation=ready`);
    await page.waitForSelector('.grid');
    await page.getByRole('button', { name: /^History/ }).click();
    await page.waitForTimeout(500);
  },
  'dictation-onboarding': async (page) => {
    await page.goto(`${base}?platform=windows&screen=dictation`);
    await page.waitForSelector('dialog[open]');
    await page.waitForTimeout(400);
  },
  'dictation-error': async (page) => {
    await page.goto(`${base}?platform=windows&screen=dictation&dictation=error`);
    await page.waitForSelector('.grid');
  },
  'settings-dictation-popup': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings&section=dictation&dictation=ready`);
    await page.waitForSelector('#settings-dictation');
    await page.waitForTimeout(3500);
    await page.locator('#settings-dictation').scrollIntoViewIfNeeded();
  },
  'settings-dictation-hotkeys': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings&section=hotkeys&dictation=ready`);
    await page.waitForSelector('.hotkeys');
    await page.getByText('Dictate (hold)').first().scrollIntoViewIfNeeded();
    await page.waitForTimeout(400);
  },
  'overlay-dictation': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay&dictation=ready`);
    await page.waitForSelector('.overlay');
    await page.locator('[aria-controls="overlay-dictation"]').click();
    await page.waitForTimeout(400);
  },
  'overlay-sounds-side': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay&dictation=ready`);
    await page.waitForSelector('.overlay');
    await page.locator('.switch[aria-controls="overlay-sounds"]').click();
    await page.getByRole('button', { name: /Play Air horn/ }).click();
    await page.waitForTimeout(500);
  },
  'overlay-collapsed-new': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay&dictation=ready`);
    await page.waitForSelector('.overlay');
    await page.waitForTimeout(300);
  },
  'tray-panel-dictation': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel&dictation=ready`);
    await page.waitForSelector('.panel .tiles');
    await page.waitForTimeout(600);
  },
  'tray-panel': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel`);
    await page.waitForSelector('.panel .tiles');
    await page.waitForTimeout(600);
  },
  'tray-panel-sketch': async (page) => {
    // The tray panel follows the popup's look; the microphone muted shows the alert marks.
    await page.goto(`${base}?platform=windows&view=quick-panel&look=sketch`);
    await page.waitForSelector('.panel .tiles');
    await page.getByRole('switch', { name: /Microphone/ }).click();
    await page.waitForTimeout(600);
  },
  'settings-look': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings&section=popup`);
    await page.waitForSelector('#settings-popup');
    await page.waitForTimeout(900);
  },
  'settings-overlay-sounds': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings&section=popup`);
    await page.waitForSelector('#settings-popup');
    await page.getByRole('radiogroup', { name: 'Sounds as' }).scrollIntoViewIfNeeded();
    await page.waitForTimeout(900);
  },
  'overlay-sort': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay`);
    await page.waitForSelector('.overlay .controls');
    await page.locator('.switch[aria-controls="overlay-sounds"]').click();
    await page.waitForSelector('.pads');
    await page.getByRole('button', { name: 'Sort', exact: true }).click();
    await page.waitForSelector('[role="listbox"]');
    await page.waitForTimeout(300);
  },
  'dropdown-small-window': async (page) => {
    // The smallest window: the headphones device list opens upward inside the side panel.
    await page.setViewportSize({ width: 960, height: 640 });
    await page.goto(`${base}?platform=windows&screen=sounddeck`);
    await page.waitForSelector('.list');
    const height = () => page.evaluate(() => Math.max(document.documentElement.scrollHeight, document.body.scrollHeight));
    const closed = await height();
    await page.getByRole('button', { name: 'Headphones device' }).click();
    // The SoundDeck list is a listbox too; this is the device list.
    const list = page.getByRole('listbox', { name: 'Headphones device' });
    await list.waitFor();
    const box = await list.boundingBox();
    if ((await height()) > closed) throw new Error('the open list made the page taller');
    if (!box || box.y < 0 || box.y + box.height > 640) throw new Error('the open list does not fit the window');
    await page.waitForTimeout(300);
  },
  'sounddeck-folder': async (page) => {
    await page.goto(`${base}?platform=windows&screen=sounddeck`);
    await page.waitForSelector('.list');
    await page.waitForTimeout(600);
  },
  'settings-sounddeck': async (page) => {
    await page.goto(`${base}?platform=windows&screen=settings&section=sounddeck`);
    await page.waitForSelector('#settings-sounddeck');
    await page.getByRole('button', { name: 'Change folder' }).click();
    await page.locator('#prompt-input').fill('D:\\Audio\\Stream sounds');
    await page.getByRole('button', { name: 'Use folder' }).click();
    await page.waitForTimeout(900);
  },
  sounddeck: async (page) => {
    await page.goto(`${base}?platform=windows&screen=sounddeck`);
    await page.waitForSelector('.page-header');
    await page.waitForTimeout(400);
  },
  displays: async (page) => {
    await page.goto(`${base}?platform=windows&screen=displays`);
    await page.waitForSelector('.page-header');
    await page.waitForTimeout(400);
  },
  'displays-screensaver': async (page) => {
    await page.goto(`${base}?platform=windows&screen=displays&screensaver=media`);
    await page.locator('#displays-screensaver').waitFor();
    await page.locator('#displays-screensaver').evaluate((heading) => heading.scrollIntoView());
    await page.waitForTimeout(400);
  },
  'displays-empty': async (page) => {
    await page.goto(`${base}?platform=windows&screen=displays&displays=empty`);
    await page.waitForSelector('.page-header');
    await page.waitForTimeout(400);
  },
  'displays-pending': async (page) => {
    await page.goto(`${base}?platform=windows&screen=displays&displays=pending`);
    await page.waitForSelector('.page-header');
    await page.waitForTimeout(400);
  },
  'tooltip-hover': async (page) => {
    await page.goto(`${base}?platform=windows`);
    await page.waitForSelector('.chain');
    await page.getByRole('button', { name: 'Calibrate', exact: true }).hover();
    await page.getByRole('tooltip').waitFor();
  },
  'tooltip-shortcut': async (page) => {
    await page.goto(`${base}?platform=windows`);
    await page.waitForSelector('.chain');
    // Undo is disabled here: the tooltip shows on a disabled control too.
    await page.getByRole('button', { name: 'Undo', exact: true }).hover();
    await page.getByRole('tooltip').filter({ hasText: 'Ctrl+Z' }).waitFor();
  },
  'eq-menu': async (page) => {
    await page.goto(`${base}?platform=windows`);
    await page.waitForSelector('.chain');
    await page.locator('.point').nth(2).click({ button: 'right' });
    await page.getByRole('menu').waitFor();
    await page.keyboard.press('ArrowDown');
  },
  'sidebar-hover': async (page) => {
    await page.goto(`${base}?platform=windows&screen=mixer`);
    await page.waitForSelector('.strip');
    await page.getByRole('button', { name: 'Mixer', exact: true }).hover();
    await page.waitForTimeout(700);
  },
  'overlay-expand-right': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay&dictation=ready&expand=right`);
    await page.locator('.switch[aria-controls="overlay-sounds"]').click();
    await page.waitForSelector('#overlay-sounds');
    await page.waitForTimeout(600);
  },
  'overlay-expand-left': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay&dictation=ready&expand=left`);
    await page.locator('.switch[aria-controls="overlay-sounds"]').click();
    await page.waitForSelector('#overlay-sounds');
    await page.waitForTimeout(600);
  },
  'overlay-expand-down': async (page) => {
    await page.goto(`${base}?platform=windows&view=quick-panel&mode=overlay&dictation=ready&expand=down`);
    await page.locator('.switch[aria-controls="overlay-sounds"]').click();
    await page.waitForSelector('#overlay-sounds');
    await page.waitForTimeout(600);
  },
  unavailable: async (page) => {
    await page.goto(`${base}?daemon=down`);
    await page.waitForSelector('.unavailable');
    await page.waitForTimeout(300);
  },
};

const browser = await chromium.launch({ executablePath: executable() });
const date = new Date().toISOString().slice(0, 10);
for (const [name, run] of Object.entries(scenarios)) {
  if (only.size && !only.has(name)) continue;
  // A context per scenario: saved panel state (localStorage) never leaks into the next one.
  const context = await browser.newContext({ viewport: { width: 1180, height: 760 }, deviceScaleFactor: 1 });
  const page = await context.newPage();
  // The first-run flows (the app's and the Dictation screen's) cover the screen; only their own
  // scenarios show them.
  await page.addInitScript(({ first, dictationFirst }) => {
    if (first) localStorage.removeItem('macafon.onboarding');
    else localStorage.setItem('macafon.onboarding', 'done');
    if (dictationFirst) localStorage.removeItem('macafon.dictation.onboarded');
    else localStorage.setItem('macafon.dictation.onboarded', '1');
  }, { first: name.startsWith('onboarding'), dictationFirst: name.startsWith('dictation-onboarding') });
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => message.type() === 'error' && errors.push(message.text()));
  await run(page);
  const file = join(out, `${date}-ui-${name}.png`);
  await page.screenshot({ path: file, animations: 'disabled' });
  if (name === 'macaron-live') await page.locator('dialog[open]').screenshot({ path: join(out, `${date}-ui-macaron-detail.png`), animations: 'disabled' });
  console.log(file, errors.length ? `errors: ${errors.join(' | ')}` : '');
  await context.close();
}
await browser.close();
