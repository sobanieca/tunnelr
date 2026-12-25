# A secret at the start of the path

## Context

A public port is easy to guess (`srv41-30185.wykr.es`), and tunnelr forwards plain TCP: whoever opens
it reaches the app, often a development server with no sign-in. The protection has to work for clients
that are not browsers (curl, webhooks), with no change in the app.

The pages of an app link to its root (`/main.js`, `/api`), so a prefix alone breaks them in a browser.

## Decision

**With `--secret-path` a request reaches the app only when its path starts with `/<secret>`, or when
it carries the secret in the `tunnelr-secret` cookie. Every other connection is closed without an
answer.**

- The secret is taken out of the path, the app gets the rest.
- A page opened in a browser (a `GET` that accepts `text/html`) under the secret is redirected to its
  path without it, with the cookie (`HttpOnly; SameSite=Lax`, and `Secure` when `--url` is `https://`).
  All other requests are answered in place. A form that a browser posts under the secret (the SAML POST
  binding) gets the cookie added to the answer of the app, so the page it leads to opens.
- The check runs in the client: the secret stays on the machine of the app, and the server and the
  protocol do not change.
- Every request is checked. A proxy in front may send requests of many visitors over one connection, so
  one connection carries one request: the app gets `Connection: close`, and bytes past the
  `Content-Length` are dropped. A WebSocket and a chunked body have no such limit.
- A request that an app could read in another way (two lengths, folded headers, a bare line feed) is
  refused. The head has at most 32 KiB and 10 seconds to arrive.
- The secret is 128 random bits in hex, kept in `~/.tunnelr/secret-path` (mode `0600`), one for all
  tunnels, so addresses survive restarts. It is compared in constant time.

## Consequences

- HTTP/1.1 and WebSockets only. SSH, TLS and HTTP/2 need a forward without the option.
- A new connection for every request costs one round trip more to the VPS.
- After a chunked body the limit is the app closing the connection, as `Connection: close` asks.
- The secret is in URLs, so in the history of the browser and the logs of a proxy. Whoever has the URL
  gets in, and plain `http://` shows it on the way.
- Cookies are shared by all ports of a host name. On a host name shared with others
  (`srv41.mikr.us:<port>`) their ports get the cookie when the browser visits them; an address of its
  own (`srv41-<port>.wykr.es`) avoids it.
