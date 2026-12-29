// The owner's part of the hand check's check 5, in a real browser, for HAND-CHECK-rehearsal.sh (M7, task 11).
// A throwaway headless Chrome (its own profile in <folder>, trusting only the install's TLS certificate, by the hash of
// its public key) does what the sheet asks the owner to do: open the enrolment link, take the key from the page as an
// authenticator app does, type the first code; then, at the next 30-second step, open the request's link, sign in as
// owner with the next code, read the request and press Approve. The key and the codes are kept in this process only:
// never written, never printed. It prints each page's title and the start of its text; it ends 0 when the request is
// approved, 1 otherwise.
//
// More requests after these are only looked at, on a screen 360 px wide: for each it prints a line `at 360 px: {...}` with
// what stands out over the edge, or has to be scrolled sideways, and where the sentence of what is like it stands. It decides nothing about them. One that begins with a
// slash is a page of the service, `/connect`: its line begins with that address.
//
//   node owner-browser.js <folder> <enrol-link-file> <https-address> <request> <spki-sha256-base64> [<request or /page>...]
const { spawn } = require('child_process');
const fs = require('fs'), path = require('path'), crypto = require('crypto');
const [folder, enrolFile, base, request, spki, ...lookedAt] = process.argv.slice(2);
if (!spki) { console.error('usage: node owner-browser.js <folder> <enrol-link-file> <https-address> <request> <spki>'); process.exit(64); }
const profile = path.join(folder, 'profile');
fs.mkdirSync(profile, { recursive: true, mode: 0o700 });
const chrome = spawn('google-chrome', ['--headless=new', '--remote-debugging-pipe', `--user-data-dir=${profile}`,
  `--ignore-certificate-errors-spki-list=${spki}`, '--window-size=430,932', '--no-first-run',
  '--no-default-browser-check', '--lang=en-US', 'about:blank'], {
  env: { ...process.env, TMPDIR: folder },   // what it leaves behind goes with the folder
  stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'],
});
const toChrome = chrome.stdio[3], fromChrome = chrome.stdio[4];
let nextId = 1, buffer = '', session = null;
const pending = new Map(), waiting = [];
fromChrome.on('data', d => {
  buffer += d.toString('utf8');
  let end;
  while ((end = buffer.indexOf('\0')) >= 0) {
    const m = JSON.parse(buffer.slice(0, end)); buffer = buffer.slice(end + 1);
    if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); }
    else if (m.method) {
      for (const w of waiting.splice(0)) { if (w.method === m.method) w.resolve(m); else waiting.push(w); }
    }
  }
});
const send = (method, params = {}) => new Promise(resolve => {
  const id = nextId++, message = { id, method, params };
  if (session) message.sessionId = session;
  pending.set(id, resolve); toChrome.write(JSON.stringify(message) + '\0');
});
const next = method => new Promise(resolve => waiting.push({ method, resolve }));
const sleep = ms => new Promise(r => setTimeout(r, ms));
const value = async js => (await send('Runtime.evaluate', { expression: js, returnByValue: true })).result?.result?.value;
const open = async url => { const loaded = next('Page.loadEventFired'); await send('Page.navigate', { url }); await loaded; await sleep(300); };
const press = async js => { const loaded = next('Page.loadEventFired'); await value(js); await loaded; await sleep(300); };
const fill = (selector, text) => `document.querySelector(${JSON.stringify(selector)}).value = ${JSON.stringify(text)};`;
const shot = async name => {
  const r = await send('Page.captureScreenshot', { format: 'png' });
  fs.writeFileSync(path.join(folder, name), Buffer.from(r.result.data, 'base64'), { mode: 0o600 });
};
const say = async (what, { titleOnly = false } = {}) => {
  const title = await value('document.title'), text = (await value('document.body.innerText')) || '';
  console.log(titleOnly ? `${what}: ${title}` : `${what}: ${title} | ${text.replace(/\s+/g, ' ').slice(0, 400)}`);
  return title;
};
// RFC 4648 base32 and RFC 6238 TOTP (SHA-1, 6 digits, 30 s): what an authenticator app does with the page's QR code
const fromBase32 = text => {
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'; let bits = '';
  for (const c of text.replace(/[\s=]/g, '').toUpperCase()) bits += alphabet.indexOf(c).toString(2).padStart(5, '0');
  const bytes = [];
  for (let i = 0; i + 8 <= bits.length; i += 8) bytes.push(parseInt(bits.slice(i, i + 8), 2));
  return Buffer.from(bytes);
};
const code = (key, step) => {
  const counter = Buffer.alloc(8); counter.writeBigUInt64BE(BigInt(step));
  const h = crypto.createHmac('sha1', key).update(counter).digest(), o = h[h.length - 1] & 15;
  return String((h.readUInt32BE(o) & 0x7fffffff) % 1e6).padStart(6, '0');
};
const stepNow = () => Math.floor(Date.now() / 1000 / 30);

// Everything on the page that a screen of this width doesn't show whole: an edge beyond the screen's, or more inside than fits.
const tooWide = `(() => {
  document.querySelectorAll('details').forEach(d => { d.open = true; });
  const screen = document.documentElement.clientWidth, seen = [...document.body.querySelectorAll('*')].filter(e => e.getClientRects().length);
  const out = seen.filter(e => {
    const r = e.getBoundingClientRect(), inside = getComputedStyle(e).display !== 'inline' && !e.matches('input,select,textarea');
    return r.right > screen + 0.5 || r.left < -0.5 || (inside && e.scrollWidth > e.clientWidth + 1);
  });
  const like = document.querySelector('p.like'), approve = document.querySelector('button[value=approve]');
  const edge = (e, side) => e ? Math.round(e.getBoundingClientRect()[side] + scrollY) : null;
  return JSON.stringify({ screen, tall: innerHeight, like_ends: edge(like, 'bottom'), approve_begins: edge(approve, 'top'), page: document.documentElement.scrollWidth, elements: seen.length,
    text: document.body.innerText.replace(/\\s+/g, ' '), too_wide: out.slice(0, 8).map(e => e.tagName + ' ' + e.innerText.slice(0, 40)) });
})()`;

(async () => {
  const target = await send('Target.createTarget', { url: 'about:blank' });
  session = (await send('Target.attachToTarget', { targetId: target.result.targetId, flatten: true })).result.sessionId;
  await send('Page.enable'); await send('Runtime.enable');
  // 1. the enrolment link, once: the app's link on the page, then its first code
  await open(fs.readFileSync(enrolFile, 'utf8').trim());
  await say('the enrolment link', { titleOnly: true });   // its text is the key: never printed
  const link = await value('[...document.querySelectorAll("code")].map(c => c.innerText).find(t => t.startsWith("otpauth://"))');
  if (!link) throw new Error('no app link on the enrolment page');
  const app = new URL(link);
  console.log(`the app's link: ${decodeURIComponent(app.pathname)}, ${app.searchParams.get('algorithm')}, ` +
    `${app.searchParams.get('digits')} digits, ${app.searchParams.get('period')} s (its key is not shown)`);
  await shot('1-enrolment.png');                   // the QR code: this file is removed with its folder
  const key = fromBase32(app.searchParams.get('secret')), first = stepNow();
  await press(fill('#code', code(key, first)) + 'document.querySelector("form button[type=submit]").click();');
  await say('after the first code');
  // 2. the request's link, at the next step (a code works once), and the sign-in
  while (stepNow() <= first) await sleep(1000);
  await open(`${base}/approve/${request}`);
  await say('the request, signed out');
  let used = stepNow();
  await press(fill('#actor', 'owner') + fill('#code', code(key, used)) +
    'document.querySelector("form button[type=submit]").click();');
  await say('signed in');
  console.log(`the request says: ${JSON.stringify((await value('document.body.innerText')) || '')}`);
  await shot('2-request.png');
  // 3. Approve
  await press('document.querySelector("button[name=decision][value=approve]").click();');
  const title = await say('decided');
  await shot('3-decided.png');
  // 4. the others, as a small phone shows them
  if (lookedAt.length) await send('Emulation.setDeviceMetricsOverride', { width: 360, height: 740, deviceScaleFactor: 2, mobile: true });
  for (const other of lookedAt) {
    while (stepNow() <= used) await sleep(1000);
    used = stepNow();
    const itself = other.startsWith('/');
    await open(itself ? base + other : `${base}/approve/${other}`);
    await press(fill('#actor', 'owner') + fill('#code', code(key, used)) +
      'document.querySelector("form button[type=submit]").click();');
    console.log(`${itself ? other + ' ' : ''}at 360 px: ${await value(tooWide)}`);
  }
  chrome.kill();
  process.exit(title.startsWith('Approved') ? 0 : 1);
})().catch(e => { console.log(`the browser stopped: ${e.message}`); chrome.kill(); process.exit(1); });
