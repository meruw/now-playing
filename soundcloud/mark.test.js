// node --test: the signature, with a stand-in for the media session of the browser
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

test('every song is signed with its own title, and nothing else changes', () => {
  class MediaSession {
    #song = null;
    get metadata() { return this.#song; }
    set metadata(song) { this.#song = song; }
  }
  vm.runInNewContext(readFileSync(new URL('mark.js', import.meta.url), 'utf8'), { MediaSession, Object });

  const session = new MediaSession(), song = { title: 'a song', artist: 'somebody', album: 'its album' };
  session.metadata = song;
  assert.equal(session.metadata, song);
  assert.deepEqual(song, { title: 'a song', artist: 'somebody', album: 'soundcloud: a song' });

  session.metadata = null;
  assert.equal(session.metadata, null);
});
