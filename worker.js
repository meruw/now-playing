/* The mailbox between the PC and the page: one song, and nothing before it.
 *
 * PUT /   the program on the PC leaves the song that is on, or {} when none is. It needs the key.
 * GET /   anybody reads it: `now` says whether it is playing or was the last one. {} when there has never been one.
 *
 * Every song is left with the seconds it has to go. Past that time it is the last one, so a PC that was
 * turned off in the middle of a song does not keep playing it for ever.
 */
const SPARE = 30;             // seconds of grace after a song should have ended
const LONGEST = 4 * 3600;     // no song is believed to last longer
const LARGEST = 4096;         // bytes of a request

// the players that are known, and where each one looks for a song
const FROM = {
  spotify: 'https://open.spotify.com/search/',
  soundcloud: 'https://soundcloud.com/search?q='
};

const text = value => typeof value === 'string' ? value.trim().slice(0, 200) : '';
const empty = status => new Response(null, { status });

function json(body, env) {
  return new Response(JSON.stringify(body), {
    headers: {
      'content-type': 'application/json; charset=utf-8',
      'access-control-allow-origin': env.SITE,
      vary: 'origin',
      'cache-control': 'no-store',
      'x-content-type-options': 'nosniff'
    }
  });
}

/* Whether two texts are equal, in a time that does not tell how much of them is. */
async function same(a, b) {
  const digest = async value => new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(value)));
  const [x, y] = await Promise.all([digest(a), digest(b)]);
  let difference = 0;
  x.forEach((byte, i) => { difference |= byte ^ y[i]; });
  return difference === 0;
}

async function allowed(request, env) {
  return Boolean(env.KEY) && same(request.headers.get('authorization') || '', 'Bearer ' + env.KEY);
}

export class Box {
  constructor(state, env) {
    this.store = state.storage;
    this.env = env;
  }

  fetch(request) {
    return request.method === 'GET' ? this.read() : this.leave(request);
  }

  async read() {
    const song = await this.store.get('song');
    if (!song) return json({}, this.env);
    const { from, name, by, until } = song;
    return json({ now: until > Date.now(), from, name, by, url: FROM[from] + encodeURIComponent(`${name} ${by}`) }, this.env);
  }

  async leave(request) {
    const song = await request.json().catch(() => null);
    if (!song || typeof song !== 'object') return empty(400);

    const name = text(song.name), by = text(song.by);
    const left = Math.min(LONGEST, Math.max(0, +song.left || 0));
    if (Object.hasOwn(FROM, song.from) && name && by) {
      const until = left ? Date.now() + (left + SPARE) * 1000 : 0;
      await this.store.put('song', { from: song.from, name, by, until });
    } else {
      // nothing is on: the one that was playing becomes the last one
      const last = await this.store.get('song');
      if (last) await this.store.put('song', { ...last, until: 0 });
    }
    return empty(204);
  }
}

export default {
  async fetch(request, env) {
    if (new URL(request.url).pathname !== '/') return empty(404);
    if (!['GET', 'PUT'].includes(request.method)) return empty(405);
    if (request.method === 'PUT' && !await allowed(request, env)) return empty(403);
    if (+request.headers.get('content-length') > LARGEST) return empty(413);
    return env.BOX.get(env.BOX.idFromName('song')).fetch(request);
  }
};
