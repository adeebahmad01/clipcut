// Smoke test for tools/mock-server.mjs: starts the mock with a few MOCK_*
// flag combinations and checks the status codes and shapes of the routes
// that have no other test (queue, clips, ideas, YouTube publishing, downloads).
//
//   node tools/mock-smoke.mjs
//
// No dependencies. Needs ffmpeg only if /tmp/clipcut-mock is empty.

import { spawn } from 'node:child_process';
import { setTimeout as sleep } from 'node:timers/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const DONE = '20261008-091200-a1b2c3'; // the finished demo project every mock starts with
let failures = 0;

function check(name, cond, detail = '') {
  if (cond) console.log(`ok    ${name}`);
  else { failures++; console.log(`FAIL  ${name}${detail ? ` — ${detail}` : ''}`); }
}

async function start(env) {
  const port = 20000 + Math.floor(Math.random() * 20000);
  const child = spawn(process.execPath, [path.join(HERE, 'mock-server.mjs'), String(port)], { env: { ...process.env, ...env }, stdio: ['ignore', 'pipe', 'inherit'] });
  let log = '';
  child.stdout.on('data', (d) => { log += d; });
  const base = `http://127.0.0.1:${port}`;
    for (let i = 0; i < 100; i++) {
    if (child.exitCode !== null) throw new Error(`mock exited: ${log}`);
    try { if ((await fetch(`${base}/api/status`)).ok) break; } catch { /* not up yet */ }
    await sleep(100);
  }
  const stop = () => new Promise((r) => { child.once('exit', r); child.kill(); });
  const call = async (method, p, body) => {
    const r = await fetch(base + p, body === undefined ? { method } : { method, headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
    const text = await r.text();
    let json = null; try { json = JSON.parse(text); } catch { /* not json */ }
    return { status: r.status, json, text, type: r.headers.get('content-type') || '' };
  };
  const head = async (p) => { const x = await fetch(base + p); await x.arrayBuffer(); return x; };
  return { base, call, stop, head };
}

async function section(env, fn) {
  const s = await start(env);
  try { await fn(s); } catch (e) { failures++; console.log(`FAIL  ${JSON.stringify(env)} crashed — ${e.message}`); }
  await s.stop();
}

const waitFor = async (call, pred, ms = 60_000) => {
  const end = Date.now() + ms;
  let r;
  while (Date.now() < end) { r = await call('GET', '/api/queue'); if (pred(r.json)) return r; await sleep(500); }
  return r;
};

await section({}, async ({ call, head }) => {
  let r = await call('GET', '/api/queue');
  check('queue GET', r.status === 200 && Array.isArray(r.json.items) && r.json.paused === false, r.text);
  r = await call('PATCH', '/api/queue', { paused: 'yes' });
  check('queue PATCH bad paused is 400', r.status === 400, r.text);
  r = await call('PATCH', '/api/queue', { paused: true });
  check('queue PATCH pauses', r.status === 200 && r.json.paused === true, r.text);
  r = await call('POST', '/api/queue', { items: [{ topic: 'A quiet test of the queue' }, { topic: 'Second one' }] });
  const first = r.json?.[0]?.id, second = r.json?.[1]?.id;
  check('queue POST makes waiting items', r.status === 200 && r.json.length === 2 && r.json.every((i) => i.status === 'waiting' && i.project_id === null), r.text);
  r = await call('GET', '/api/queue');
  check('paused queue does not run items', r.json.items.length === 2 && r.json.items.every((i) => i.status === 'waiting'));
  r = await call('POST', `/api/queue/${first}/retry`);
  check('retry of a waiting item is 400', r.status === 400, r.text);
  r = await call('POST', '/api/queue/q-nope/retry');
  check('unknown item is 404', r.status === 404, r.text);
  r = await call('DELETE', `/api/queue/${second}`);
  check('queue DELETE removes a waiting item', r.status === 200 && r.json.items.length === 1, r.text);
  r = await call('POST', '/api/queue', { items: [{ topic: 'x', format: 'square' }], publish_every_minutes: -1 });
  check('bad publish_every_minutes is 400', r.status === 400, r.text);
  await call('PATCH', '/api/queue', { paused: false });
  r = await waitFor(call, (q) => q.items[0]?.status === 'done');
  check('queue runs an item to done', r.json.items[0].status === 'done' && r.json.items[0].project_id, JSON.stringify(r.json.items[0]));
  const made = r.json.items[0].project_id;
  r = await call('DELETE', `/api/queue/${first}`);
  check('DELETE of a finished item removes it', r.status === 200 && r.json.items.length === 0, r.text);
  r = await call('GET', `/api/projects/${made}`);
  check('queue made a project', r.status === 200 && r.json.topic === 'A quiet test of the queue', r.text);

  await call('POST', '/api/queue', { items: [{ topic: 'make this one fail' }] });
  r = await waitFor(call, (q) => q.items.some((i) => i.status === 'failed'));
  const bad = r.json.items.find((i) => i.status === 'failed');
  check('topic with "fail" fails', !!bad && !!bad.error, JSON.stringify(r.json.items));
  r = await call('POST', `/api/queue/${bad?.id}/retry`);
  check('retry of a failed item is 200', r.status === 200, r.text);
  r = await waitFor(call, (q) => q.items.find((i) => i.id === bad.id)?.finished_at !== bad.finished_at);
  check('retry runs the item again', r.json.items.find((i) => i.id === bad.id)?.started_at !== bad.started_at, JSON.stringify(r.json.items));
  r = await call('POST', '/api/queue/clear');
  check('queue clear keeps running items', r.status === 200 && typeof r.json.removed === 'number', r.text);

  r = await call('GET', '/api/ideas?source=trends&limit=3');
  check('ideas trends', r.status === 200 && r.json.length === 3 && r.json.every((i) => i.title && i.source === 'google_trends' && i.url), r.text);
  r = await call('GET', '/api/ideas?source=news&q=coffee');
  check('ideas news', r.status === 200 && r.json.length > 0 && r.json[0].source === 'duckduckgo', r.text);
  r = await call('GET', '/api/ideas?source=wiki');
  check('bad ideas source is 400', r.status === 400, r.text);
  r = await call('GET', '/api/ideas?geo=USA');
  check('bad ideas geo is 400', r.status === 400, r.text);
  r = await call('GET', '/api/ideas?limit=99');
  check('bad ideas limit is 400', r.status === 400, r.text);

  r = await call('POST', '/api/clips', { url: 'https://www.youtube.com/watch?v=mock12345678', count: 2, min_s: 20, max_s: 60, job: 'job-1' });
  check('clips POST makes clip projects', r.status === 200 && r.json.length === 2, r.text);
  let clip = r.json?.[0];
  check('clip project shape', clip?.kind === 'clip' && clip.clip?.start_s != null && clip.stages.some((s) => s.status === 'skipped'), JSON.stringify(clip));
  r = await call('GET', '/api/queue');
  check('clips are queued', r.json.items.filter((i) => ['waiting', 'running'].includes(i.status)).length === 2, r.text);
  const idle = (await call('GET', `/api/projects/${r.json.items.find((i) => i.status === 'waiting').project_id}`)).json;
  r = await call('PATCH', `/api/projects/${idle.id}`, { topic: 'renamed' });
  check('clip topic edit is 400', r.status === 400, r.text);
  r = await call('POST', `/api/projects/${idle.id}/run`, { from: 'script' });
  check('clip run from script is 400', r.status === 400, r.text);
  r = await call('POST', '/api/clips', { url: '' });
  check('clips without url is 400', r.status === 400, r.text);
  r = await call('POST', '/api/clips', { url: 'x', count: 9 });
  check('clips bad count is 400', r.status === 400, r.text);
  r = await call('POST', '/api/clips', { url: 'https://www.youtube.com/watch?v=no-captions', start: false });
  check('clips without captions is 400', r.status === 400, r.text);

  r = await call('GET', '/api/publish/youtube');
  check('youtube GET starts disconnected', r.status === 200 && r.json.connected === false && r.json.configured === false, r.text);
  r = await call('POST', `/api/projects/${DONE}/publish`, { privacy: 'public' });
  check('publish without YouTube is 400', r.status === 400, r.text);
  r = await call('PUT', '/api/publish/youtube', {});
  check('youtube PUT without client is 400', r.status === 400, r.text);
  r = await call('PUT', '/api/publish/youtube', { client_json: JSON.stringify({ installed: { client_id: 'a', client_secret: 'b' } }) });
  check('youtube PUT configures', r.status === 200 && r.json.configured === true && r.json.client_id === 'a', r.text);
  r = await call('POST', '/api/publish/youtube/callback-url', { url: 'http://127.0.0.1:1/x' });
  check('callback without a sign-in is 400', r.status === 400, r.text);
  r = await call('POST', '/api/publish/youtube/connect');
  check('connect returns an auth url', r.status === 200 && typeof r.json.url === 'string' && r.json.url.startsWith('https://accounts.google.com/'), r.text);
  r = await call('POST', '/api/publish/youtube/callback-url', { url: 'https://evil.example/x' });
  check('callback from another host is 400', r.status === 400, r.text);
  r = await call('POST', '/api/publish/youtube/callback-url', { url: 'http://127.0.0.1:1/x' });
  check('callback connects', r.status === 200 && r.json.connected === true && r.json.channel === 'Mock Channel', r.text);
  r = await call('POST', `/api/projects/${DONE}/publish`, { privacy: 'sideways' });
  check('bad privacy is 400', r.status === 400, r.text);
  r = await call('POST', `/api/projects/${DONE}/publish`, { format: 'horizontal' });
  check('publish of an unrendered format is 400', r.status === 400, r.text);
  r = await call('POST', `/api/projects/${DONE}/publish`, { privacy: 'unlisted' });
  check('publish returns a PublishRecord', r.status === 200 && r.json.platform === 'youtube' && /^https:\/\/youtu\.be\/[\w-]+$/.test(r.json.url) && r.json.privacy === 'unlisted', r.text);
  r = await call('GET', `/api/projects/${DONE}`);
  check('project remembers the publish', r.json.published.length === 1, r.text);
  r = await call('DELETE', '/api/publish/youtube?all=true');
  check('youtube DELETE forgets all', r.status === 200 && r.json.connected === false && r.json.configured === false, r.text);

  r = await call('PATCH', `/api/projects/${DONE}`, { extra_formats: ['square', 'sideways'] });
  check('bad extra_formats is 400', r.status === 400, r.text);
  r = await call('PATCH', `/api/projects/${DONE}`, { extra_formats: ['square'] });
  check('extra_formats PATCH resets the render', r.status === 200 && r.json.extra_formats[0] === 'square' && !r.json.render, r.text);
  r = await call('POST', `/api/projects/${DONE}/run`, { from: 'render' });
  for (let i = 0; i < 120 && !(await call('GET', `/api/projects/${DONE}`)).json.render; i++) await sleep(500);
  r = await call('GET', `/api/projects/${DONE}`);
  check('render fills the variants', !!r.json.render?.thumbnail_jpg && r.json.render?.variants?.some((v) => v.format === 'square'), JSON.stringify(r.json.render));
    for (const [file, want, type] of [['square', 200, 'video'], ['horizontal', 404], ['srt', 200, 'text'], ['vtt', 200, 'text'], ['thumb', 200, 'image'], ['credits', 200, 'text'], ['bogus', 400]]) {
    const x = await head(`/api/projects/${DONE}/download?file=${file}`);
    check(`download ${file} is ${want}`, x.status === want && (want !== 200 || (x.headers.get('content-type') || '').includes(type)), `${x.status} ${x.headers.get('content-type')}`);
  }
  for (const [rel, want] of [['files/render/final-square.mp4', 200], ['files/render/captions.srt', 200], ['files/render/thumb.jpg', 200], ['files/render/final-horizontal.mp4', 404]]) {
    const x = await head(`/api/projects/${DONE}/${rel}`);
    check(`${rel} is ${want}`, x.status === want, String(x.status));
  }
});

await section({ MOCK_YT_CONNECTED: '1', MOCK_YT_QUOTA: '1' }, async ({ call }) => {
  let r = await call('GET', '/api/publish/youtube');
  check('MOCK_YT_CONNECTED starts connected', r.json.connected && r.json.channel === 'Mock Channel', r.text);
  r = await call('POST', `/api/projects/${DONE}/publish`, {});
  check('MOCK_YT_QUOTA fails the publish with 502', r.status === 502 && /quota/.test(r.json.error), r.text);
  await call('POST', '/api/queue', { items: [{ topic: 'a publish me', publish: { privacy: 'public' } }] });
  r = await waitFor(call, (q) => q.items.some((i) => i.status !== 'running' && i.status !== 'waiting'));
  check('queued publish fails on quota', r.json.items.some((i) => i.status === 'failed' && /quota/.test(i.error || '')), JSON.stringify(r.json.items));
});

await section({ MOCK_IDEAS_FAIL: '1' }, async ({ call }) => {
  const r = await call('GET', '/api/ideas');
  check('MOCK_IDEAS_FAIL is 502', r.status === 502 && r.json.error, r.text);
});

console.log(failures ? `\n${failures} check(s) failed` : '\nall checks passed');
process.exit(failures ? 1 : 0);
