/* Windows calls every tab "chrome.exe", so SoundCloud signs its songs: the album says "soundcloud: " and the title. The program of
 * now-playing only believes a signature that carries the title it goes with. Nothing is sent from here. */
(() => {
  const own = Object.getOwnPropertyDescriptor(MediaSession.prototype, 'metadata');
  Object.defineProperty(MediaSession.prototype, 'metadata', { ...own, set(song) {
    if (song) song.album = 'soundcloud: ' + song.title;
    own.set.call(this, song);
  } });
})();
