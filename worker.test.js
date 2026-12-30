// node --test: the mailbox, with a map in place of its storage
import test from 'node:test';
import assert from 'node:assert/strict';
import worker, { Box } from './worker.js';

const SITE = 'https://meruw.dev';
const SONG = { from: 'spotify', name: 'A & B', by: 'C', left: 100 };

function make(more = {}) {
  const kept = new Map();
  const storage = {
    get: async key => kept.get(key),
    put: async (key, value) => { kept.set(key, value); }
  };
  const box = new Box({ storage }, { SITE });
  const env = { SITE, KEY: 'k', BOX: { idFromName: name => name, get: () => box }, ...more };
  const ask = (options, path = '/') => worker.fetch(new Request('https://now.test' + path, options), env);
  const read = async () => (await ask()).json();
  return { kept, ask, read };
}

const put = (body, key = 'k') => ({
  method: 'PUT',
  headers: { authorization: 'Bearer ' + key },
  body: typeof body === 'string' ? body : JSON.stringify(body)
});

test('a song that is left can be read, only from the page', async () => {
  const { ask } = make();
  assert.equal((await ask(put(SONG))).status, 204);
  const response = await ask();
  assert.deepEqual(await response.json(), {
    now: true,
    from: 'spotify',
    name: 'A & B',
    by: 'C',
    url: 'https://open.spotify.com/search/A%20%26%20B%20C'
  });
  assert.equal(response.headers.get('access-control-allow-origin'), SITE);
});

test('a song of SoundCloud is looked for there', async () => {
  const { ask, read } = make();
  await ask(put({ ...SONG, from: 'soundcloud' }));
  const song = await read();
  assert.equal(song.from, 'soundcloud');
  assert.equal(song.url, 'https://soundcloud.com/search?q=A%20%26%20B%20C');
});

test('nothing is known before, and the last one stays when it is paused or closed', async () => {
  for (const stop of [{}, { ...SONG, left: 0 }]) {
    const { ask, read } = make();
    await ask(put({}));
    assert.deepEqual(await read(), {});
    await ask(put(SONG));
    await ask(put(stop));
    const song = await read();
    assert.equal(song.now, false);
    assert.equal(song.name, 'A & B');
  }
});

test('a song that is over is the last one', async t => {
  t.mock.timers.enable({ apis: ['Date'], now: 1e12 });
  const { ask, read } = make();
  await ask(put(SONG));
  t.mock.timers.setTime(1e12 + 129e3);
  assert.equal((await read()).now, true);
  t.mock.timers.setTime(1e12 + 131e3);
  assert.equal((await read()).now, false);
});

test('without the key nothing changes', async () => {
  const { ask, kept } = make();
  for (const options of [put(SONG, 'other'), put(SONG, ''), { method: 'PUT', body: '{}' }]) {
    assert.equal((await ask(options)).status, 403);
  }
  assert.equal((await make({ KEY: '' }).ask(put(SONG, ''))).status, 403);
  assert.equal((await make({ KEY: undefined }).ask(put(SONG, 'undefined'))).status, 403);
  assert.equal(kept.size, 0);
});

test('only a title, an artist and a known player are kept', async () => {
  const { ask, kept } = make();
  const refused = [
    { ...SONG, from: 'chrome' },
    { ...SONG, from: 'constructor' },
    { ...SONG, name: '' },
    { ...SONG, by: 7 },
    []
  ];
  for (const song of refused) {
    await ask(put(song));
    assert.equal(kept.size, 0);
  }
  assert.equal((await ask(put('nope'))).status, 400);

  await ask(put({ ...SONG, name: 'x'.repeat(900), secret: 1 }));
  assert.equal(kept.get('song').name.length, 200);
  assert.ok(!('secret' in kept.get('song')));
});

test('nothing else is answered', async () => {
  const { ask } = make();
  assert.equal((await ask({}, '/x')).status, 404);
  assert.equal((await ask({ method: 'POST', body: '{}' })).status, 405);
});
