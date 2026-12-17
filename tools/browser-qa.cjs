'use strict';
// Run with Node: node tools/browser-qa.cjs [port]
const http = require('node:http');
const { createHash } = require('node:crypto');

const host = '127.0.0.1';
const port = Number(process.argv[2] ?? 8765);
if (!Number.isInteger(port) || port < 1 || port > 65535) {
  console.error('Usage: node tools/browser-qa.cjs [port from 1 to 65535]');
  process.exit(1);
}

const css = `
:root { color-scheme: light dark; font: 100%/1.55 system-ui, sans-serif; }
body { background: Canvas; color: CanvasText; margin: 0; }
main { width: min(100% - 2.5rem, 43rem); margin: clamp(2rem, 7vw, 5rem) auto; }
h1 { font-size: clamp(2rem, 6vw, 3rem); line-height: 1.08; }
section { margin: 1.25rem 0; padding: 1.15rem; border: 1px solid GrayText; border-radius: .75rem; }
select, button { font: inherit; padding: .45rem .8rem; border-radius: .35rem; }
button { cursor: pointer; font-weight: 700; }
:focus-visible { outline: 3px solid Highlight; outline-offset: 4px; }
dl div { display: grid; grid-template-columns: 1fr auto; gap: .5rem 1rem;
  padding: .55rem 0; border-top: 1px solid GrayText; }
dd { margin: 0; font-weight: 700; }
`;
const script = `
'use strict';
const byId = (id) => document.getElementById(id);
const update = () => {
  byId('visibility').textContent = document.visibilityState;
  byId('focus').textContent = String(document.hasFocus());
};
const flag = navigator.webdriver;
byId('webdriver').textContent = typeof flag === 'boolean' ? String(flag) : 'Unavailable';
document.addEventListener('visibilitychange', update);
window.addEventListener('focus', update);
window.addEventListener('blur', update);
update();
let count = 0;
byId('try-click').addEventListener('click', (event) => {
  byId('click-result').textContent = 'Click ' + (++count) + ': isTrusted=' + event.isTrusted;
});
byId('try-click').disabled = false;
`;
const page = `<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<link rel="icon" href="data:,"><title>Browser QA | compute.rs</title><style>${css}</style></head>
<body><main>
  <header><p>COMPUTE.RS / LOCAL QA</p><h1>Browser QA</h1>
  <p>Compare a normal browser visit and a Compute run in the same disposable profile.</p></header>
  <section aria-labelledby="browser-state"><h2 id="browser-state">1. Check browser state</h2>
    <label for="run">Run label (optional)</label>
    <select id="run" autocomplete="off"><option>Unlabeled</option><option>Desktop baseline</option><option>Compute run</option></select>
    <dl>
      <div><dt><code>navigator.webdriver</code></dt><dd id="webdriver">Unavailable</dd></div>
      <div><dt>Tab visibility</dt><dd id="visibility">Unavailable</dd></div>
      <div><dt>Document has focus</dt><dd id="focus">Unavailable</dd></div>
    </dl>
    <p>Focus and visibility can change as you switch tabs. Compare under the same conditions.</p>
  </section>
  <section aria-labelledby="input-check"><h2 id="input-check">2. Try an input</h2>
    <button type="button" id="try-click" disabled>Test a click</button>
    <p id="click-result" role="status">No click recorded in this tab.</p>
    <p>Both a person and automated input can produce a trusted click.</p>
  </section>
  <noscript><p>JavaScript is off, so browser state and clicks are unavailable.</p></noscript>
  <footer><p>No human-or-bot verdict. No telemetry, storage, or external requests.</p></footer>
</main><script>${script}</script></body></html>
`;
const hash = (value) => "'sha256-" + createHash('sha256').update(value).digest('base64') + "'";
const csp = [
  "default-src 'none'", 'script-src ' + hash(script), 'style-src ' + hash(css),
  'img-src data:', "base-uri 'none'", "form-action 'none'", "frame-ancestors 'none'",
].join('; ');

const server = http.createServer((req, res) => {
  function send(status, type, body, headers = {}) {
    res.writeHead(status, {
      'Cache-Control': 'no-store',
      'Content-Security-Policy': csp,
      'Content-Type': type + '; charset=utf-8',
      'Content-Length': Buffer.byteLength(body),
      'Referrer-Policy': 'no-referrer',
      'X-Content-Type-Options': 'nosniff',
      ...headers,
    });
    res.end(req.method === 'HEAD' ? undefined : body);
  }
  if (req.headers.host !== host + ':' + port) send(421, 'text/plain', 'Use the printed loopback address.');
  else if (req.url !== '/') send(404, 'text/plain', 'Not found.');
  else if (req.method !== 'GET' && req.method !== 'HEAD')
    send(405, 'text/plain', 'Method not allowed.', { Allow: 'GET, HEAD' });
  else send(200, 'text/html', page);
});
server.once('error', (error) => {
  console.error('Browser QA could not bind the loopback port: ' + (error.code ?? error.message));
  process.exitCode = 1;
});
server.listen(port, host, () => {
  console.log('Browser QA: http://' + host + ':' + port + '/ (Ctrl+C to stop)');
});
