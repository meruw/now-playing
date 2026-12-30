# now-playing

What Spotify or SoundCloud is playing on this PC, for the mark beside "Music" on [meruw.dev/about](https://meruw.dev/about/). It uses no music API and needs no account of one: Windows already knows what plays, because the media keys talk to it.

```
Spotify, SoundCloud  ->  Windows  ->  now-playing.exe  ->  mailbox  <-  the page
```

- `src/`: a small Rust program without a window. It sleeps until Windows says that something changed, and leaves the title and the artist in the mailbox. Only songs of those two leave the PC: anything else that plays is passed over.
- `soundcloud/`: a browser extension of one file. Windows calls every tab "chrome.exe", so on soundcloud.com, and nowhere else, it signs each song with its own title. The program believes no other tab. The extension asks for no permission and sends nothing.
- `worker.js`: the mailbox, a Cloudflare Worker with one object. It keeps one song, the one that is playing or the last one, and nothing before it.
- `local.js`: the same mailbox on this PC, to try things out.

## Setting it up

It needs Windows 10 or 11, [Rust](https://rustup.rs), [Node](https://nodejs.org) and a Cloudflare account.

1. In `wrangler.toml`, change `SITE` to the origin of your own page. It is the only one whose scripts may read the mailbox.
2. Run the setup:

   ```
   powershell -ExecutionPolicy Bypass -File setup.ps1
   ```

   It signs in to Cloudflare, puts the mailbox there, makes the key and leaves the program starting with Windows. The key is never shown: one copy is a secret of the Worker and the other is in the Credential Manager. At the end it says the address of the mailbox.
3. For SoundCloud, open `chrome://extensions`, turn on developer mode, choose "Load unpacked" and pick the folder `soundcloud`.

The program and the extension run from this folder, so leave it where it is. `setup.ps1 -Remove` undoes what the setup did on the PC, and `npx wrangler delete` takes the mailbox down.

## Reading it from a page

```js
const song = await (await fetch('https://now-playing.example.workers.dev/')).json();
```

```json
{ "now": true, "from": "spotify", "name": "a song", "by": "somebody", "url": "https://open.spotify.com/search/a%20song%20somebody" }
```

`now` is `false` when the song is the last one that played, and the answer is `{}` when there has never been one. `url` is a search for the song in the player it comes from.

`SITE` keeps the scripts of other pages out, but it is not a lock: whoever opens the address can see the song. Only writing needs the key.

## Trying it out

With the program of the setup closed, since only one runs at a time:

```
set NOW_PLAYING_KEY=anything
start node local.js
cargo run --release -- http://127.0.0.1:8783/
```

Those lines are for `cmd`. The song is then at `http://127.0.0.1:8783/`.

## Tests

`cargo test` and `node --test`. Neither needs a network.

## License

MIT
