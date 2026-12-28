# Sending files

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
  directory listing, uploads or link following.
- A public share binds loopback and goes through the `cloudflared` the person
  installed. neati never installs it, never reads a Cloudflare credential and
  offers only `brew install cloudflared` to copy and a link to Cloudflare's
  download page. Reaching the local network is
  a separate choice that binds this Mac's private address, never `0.0.0.0`.
- Both choices are confirmed with the file names, the audience and the expiry.
  A likely credential needs its own yes; report a kind and a count, never a
  value.
- Never log a token, file name, path or address of a share. Tests use loopback
  and a script named `cloudflared`; never open a real tunnel in a test.
