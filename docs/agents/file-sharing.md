# Sending and receiving files

Part of the [engineering guide](../../AGENTS.md). Read before touching anything that listens on the network.

## Sending files (#580)

- Off by default: nothing listens until a person starts a confirmed share. One
  share runs at a time, and stopping, expiry, a lost tunnel and quitting each
  end the listener and the tunnel. Keep the idle cost at zero.
- `services/file_share/desk.rs` (`ShareDesk`) owns the workflow and reaches the
  dialog, the network and the tunnel only through the ports in
  `src/file_share`. Rules live in `neati_core::domain::share`, sockets and the
  child process in `neati_platform::file_share`.
- The window submits one-shot ids and answers, never a path. Files are opened
  once, when picked; a request can only name an index into that list. No
  directory listing or link following, and a share refuses every upload.
- A public share binds loopback and goes through the `cloudflared` the person
  installed. neati never installs it, never reads a Cloudflare credential and
  offers only `brew install cloudflared` to copy and a link to Cloudflare's
  download page. Reaching the local network is
  a separate choice that binds this Mac's private address, never `0.0.0.0`.
- Both choices are confirmed with the file names, the audience and the expiry.
  A likely credential needs its own yes; report a kind and a count, never a
  value.
- The running link of either direction is also shown as a QR code (#608), drawn in the window by
  `src/lib/utils/qr.ts`. The link is the only key to the files: never hand it to
  a service to draw. Dark on white with a four-module margin in both themes, and
  hidden once a network link has lost its address. The pinned codes in
  `src/test/qr.test.ts` were read back by a real reader; do the same before
  changing one.
- Both listeners run on `neati_platform::file_share::serving`, the one place for
  connections, deadlines and the end. The number of connections is fixed, one address of the network holds only a
  few of them, and a piece that does not leave in time ends its transfer.
- Never log a token, file name, path or address of a share. Tests use loopback
  and a script named `cloudflared`; never open a real tunnel in a test.

## Receiving files (#636)

- Off by default, like sending. A person picks one folder and presses Start; the
  page says who can send, that files travel unencrypted and when the link ends.
  One inbox runs at a time (a share may run beside it), and stopping, expiry and
  quitting each end it. `services/file_share/inbox.rs` (`InboxDesk`) owns the
  workflow.
- This Mac's private address only, never `0.0.0.0` and never a tunnel. Opening
  it to the internet is an owner decision of its own.
- The link is the only key. `PUT` to the page's address with a declared length
  and an `X-File-Name` header is the only way in; the header also keeps other
  sites from sending. The page names nothing of this Mac, and its one script is
  allowed by a nonce.
- The folder is opened once, when picked, and every file is created, named and
  removed relative to that handle. The home folder itself, hidden folders and
  Library (except cloud drives) are refused, because other programs read
  settings there.
- A name from the other side goes through `names::received_name`: one visible
  file name, no separator, no leading dot. The finished file gets it by a rename
  that cannot replace anything; a taken name gets a number.
- Until every byte arrived the file is `Receiving ….neati-part`. An upload that
  breaks off, is cut or is refused leaves nothing.
- Count, total size and free space are bounded in `share::inbox`, and an upload
  is booked at its declared length before it is read.
- An inbox ends when its work on the disk is over, not when its connections are
  cut (#642): a file can still be written and named after that. All disk work
  goes through `on_disk`, and `settled` waits for it, at most ten seconds, so the
  last result names every file that is in the folder.
- Each file is marked as downloaded (`com.apple.quarantine`) before its first
  byte and is never executable. neati never opens, unpacks or runs one.
