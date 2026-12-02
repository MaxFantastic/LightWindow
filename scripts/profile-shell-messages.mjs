import { readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';

const [profile, output, durationArgument = '45'] = process.argv.slice(2);
const seconds = Number(durationArgument);
if (!profile || !output || !Number.isFinite(seconds) || seconds < 5 || seconds > 120) {
  throw new Error('Usage: node scripts/profile-shell-messages.mjs <isolated-profile> <output.json> [5..120 seconds]');
}
const events = (await readFile(path.join(profile, 'latest-events.jsonl'), 'utf8'))
  .trim().split(/\r?\n/).map(line => JSON.parse(line));
const startup = events.find(event => event.event === 'startup')?.data;
const origin = new URL(startup.uiOrigin);
if (origin.hostname !== '127.0.0.1') throw new Error('Expected an isolated local shell');
const portFile = path.join(profile, 'profiles', 'ui', 'EBWebView', 'DevToolsActivePort');
const port = Number((await readFile(portFile, 'utf8')).split(/\r?\n/)[0]);
if (!Number.isInteger(port) || port < 1 || port > 65535) throw new Error('Invalid debugging port');
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const target = targets.find(target => {
  const url = new URL(target.url);
  return url.hostname === '127.0.0.1' && url.pathname === '/index.html'
    && url.searchParams.get('mode') === 'shell';
});
if (!target) throw new Error('The isolated shell target was not found');
const socketUrl = new URL(target.webSocketDebuggerUrl);
if (socketUrl.hostname !== '127.0.0.1' && socketUrl.hostname !== 'localhost') throw new Error('Debugging endpoint is not local');
const socket = new WebSocket(socketUrl);
const pending = new Map();
let sequence = 0;
socket.addEventListener('message', event => {
  const response = JSON.parse(event.data);
  const waiting = pending.get(response.id);
  if (!waiting) return;
  pending.delete(response.id);
  clearTimeout(waiting.timer);
  if (response.error) waiting.reject(new Error(response.error.message));
  else waiting.resolve(response.result);
});
await new Promise((resolve, reject) => {
  socket.addEventListener('open', resolve, { once: true });
  socket.addEventListener('error', reject, { once: true });
});
async function evaluate(expression) {
  const id = ++sequence;
  const result = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => { pending.delete(id); reject(new Error('Profiling request timed out')); }, 10000);
    pending.set(id, { resolve, reject, timer });
    socket.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression, returnByValue: true } }));
  });
  if (result.exceptionDetails) throw new Error('Profiling expression failed');
  return result.result.value;
}
try {
  await evaluate(`(() => {
    if (window.__lightwindowProfile) throw new Error('Profiler already attached');
    const stats = { messages: 0, bytes: 0, stateMessages: 0, identicalStates: 0, eventCounts: {} };
    let previous;
    const receive = event => {
      const message = event.data;
      if (message?.protocolVersion !== 1 || typeof message.event !== 'string') return;
      stats.messages++;
      stats.bytes += new TextEncoder().encode(JSON.stringify(message)).length;
      stats.eventCounts[message.event] = (stats.eventCounts[message.event] ?? 0) + 1;
      if (message.event === 'state.changed') {
        stats.stateMessages++;
        const { revision, ...state } = message.data;
        const value = JSON.stringify(state);
        if (value === previous) stats.identicalStates++;
        previous = value;
      }
    };
    window.chrome.webview.addEventListener('message', receive);
    window.__lightwindowProfile = { stats, receive };
    return true;
  })()`);
  process.stdout.write(`Attached shell message counters for ${seconds}s\n`);
  await new Promise(resolve => setTimeout(resolve, seconds * 1000));
  const stats = await evaluate('window.__lightwindowProfile.stats');
  const report = {
    durationSeconds: seconds,
    runtime: startup.runtime,
    stats,
    note: 'Aggregate shell message counts. Attached through a local debugging endpoint in an isolated profile. This measurement is separate from score comparisons.'
  };
  await writeFile(output, JSON.stringify(report, null, 2));
  process.stdout.write(JSON.stringify(report, null, 2) + '\n');
} finally {
  try {
    await evaluate(`(() => {
      window.chrome.webview.removeEventListener('message', window.__lightwindowProfile.receive);
      delete window.__lightwindowProfile;
      return true;
    })()`);
  } finally { socket.close(); }
}
