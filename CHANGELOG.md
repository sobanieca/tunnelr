# 0.8.1

- `wss://` connections offer post-quantum key exchange (X25519MLKEM768): TLS,
  HMAC and random numbers use `aws-lc-rs` instead of `ring`. Keys and saved
  connections work as before
- Security fixes of `rustls` and the root certificates

# 0.8.0

- Breaking change: `--secret-path` is removed, it made tunnelr too complex. A
  saved connection that used it opens without the secret, so everyone who finds
  the public port reaches the app. `~/.tunnelr/secret-path` can be deleted

# 0.7.0

- `--secret-path` for the client and `tunnelr add`: only HTTP requests whose
  path starts with a secret (`/<secret>/api/orders`) reach the app, every other
  connection is closed without an answer. The app gets the path without the
  secret. A browser gets a cookie, so the pages of the app work as they are. The
  secret is kept in `~/.tunnelr/secret-path`. The server needs no update

# 0.6.1

- A binary for Android on arm64, so tunnelr runs in Termux. The install script and `tunnelr update` pick
  it. The arm64 Linux binary did not start there (`Could not find a PHDR: broken executable?`)

# 0.6.0

- `--url <address>` for the client and `tunnelr add`: the address visitors
  open, printed when the tunnel opens. `{port}` is replaced with the public
  port, as in `--url 'https://srv41-{port}.wykr.es'` for the free HTTPS
  addresses of mikr.us. Saved connections keep it and `tunnelr ls` shows it

# 0.5.0

- Breaking change: tunnelr keeps everything in `~/.tunnelr`. The default key
  file is `~/.tunnelr/key` instead of `~/.secret/tunnelr-key`, saved
  connections are in `~/.tunnelr/connections.json` instead of
  `~/.config/tunnelr`, and the update check is no longer in `~/.cache`
- The three ports have clear names everywhere (help, messages, README, landing
  page): the **tunnel port** on the VPS that the client connects to, the
  **public port** on the VPS that visitors open, and the **app port** on your
  machine. `tunnelr server --tunnel-port <port>` is a new long form of
  `server -p`. The server banner shows the tunnel port and an example client
  command, the client prints each `public port -> app port` when the tunnel
  opens, and errors name the port they are about
- A `-p` value with more than one `:` (like `1:2:3`) is now an error instead of
  ignoring the rest

# 0.4.1

- The install script installs tunnelr to `~/.tunnelr/bin`, with no `sudo`
  needed, and asks to add that folder to `PATH` in your shell's startup file.
  Run as root (`curl ... | sudo bash`, as on the VPS) it installs to
  `/usr/local/bin`
- The arm64 Linux binary is a static-pie executable, so it also runs in Termux
  on Android

# 0.4.0

- Breaking change: the default control port is 4000 instead of 8500, for
  `tunnelr server` and for a client target without a port. An installed
  service keeps its port in the unit file until `sudo tunnelr server` runs
  again without `-p`. To keep the old port, run `tunnelr server -p 8500` and
  connect to `<host>:8500`

# 0.3.0

- tunnelr is rewritten in Rust and distributed only as a standalone binary
  (static on Linux, about 3 MB). The Deno/JSR package (`jsr:@sobanieca/tunnelr`)
  is no longer published. Install with
  `curl -fsSL adam.sobaniec.com/tunnelr/install.sh | bash`. The wire protocol,
  key files and saved connections are unchanged, so 0.2 clients and servers
  work with 0.3 ones
- `tunnelr update` downloads the latest release and replaces the binary
  (`--deno` option removed). tunnelr checks for a new version once a day and
  prints a notice when one is available (`TUNNELR_NO_UPDATE_CHECK=1` disables
  it, the server inside the systemd service never checks)
- Fix: the systemd service started by `sudo tunnelr server` now runs
  `tunnelr server ...` (0.2.0 wrote a unit without the `server` command, so the
  service did not start the server). Run `sudo tunnelr server -p <port>` once
  to update the unit
- Unknown options are reported as errors instead of being ignored
- The help text is published at https://adam.sobaniec.com/tunnelr/help.txt

# 0.2.0

- Breaking: the server starts with `tunnelr server -p <port>` (was
  `tunnelr -p <port>`) and `tunnelr server --uninstall` removes the systemd
  service (was `tunnelr service uninstall`, `service install` is gone)
- Breaking: `--local-host` is now `--to <host>`, the host the client forwards to
  (default 127.0.0.1)
- Saved connections: `tunnelr add <name> <vps> -p <ports>` remembers the
  address, ports and key file, `tunnelr ls` and `tunnelr rm <name>` manage them
- `tunnelr` alone opens the last used connection, `tunnelr <name>` a chosen one,
  `-p <port>` changes the local port while keeping the saved VPS port

# 0.1.0

- First prerelease
- Server mode (`sudo tunnelr -p 20185`) installs and starts a systemd service on
  the VPS, so the server survives reboots; `--foreground` skips systemd
- Client mode (`tunnelr <vps> -p 3000,4000`) opens ports on the server
  dynamically, supports `remote:local` mapping and reconnects by itself
- Key is kept in `~/.secret/tunnelr-key` on both machines; `-a` takes the key or
  a path to a key file
- Every request carries a one-time token signed with the key (60 s TTL), so the
  key never travels over the network and a captured token cannot be reused
- HTTP API to list and close ports, `tunnelr token` prints a token for it
