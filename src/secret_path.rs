//! `--secret-path`: only HTTP requests that carry a secret reach the app,
//! every other connection is closed without an answer. The secret is the
//! first segment of the path (`/<secret>/api/orders`), taken out before the
//! app sees it, so it works for any client: a browser, curl, a webhook.
//!
//! The pages of an app link to `/main.js` or `/api`, without the secret. So a
//! page opened in a browser is redirected to its path without the secret,
//! with a cookie that lets the next requests of that browser in. A form posted
//! under the secret is answered in place, and the answer sets the cookie.
//!
//! Every request is checked, not only the first one of a connection (a proxy
//! may send requests of many visitors over one): the app is asked to close
//! the connection after its answer, and nothing past the request is passed on.

use crate::auth::{data_dir, random_bytes, read_key_file, safe_equal, to_hex, write_private_file};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

const COOKIE: &str = "tunnelr-secret";
const SECRET_BYTES: usize = 16;
const MAX_HEAD_SIZE: usize = 32 * 1024;
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);

/// The secret kept in `~/.tunnelr/secret-path`, made on the first use, so the
/// addresses stay the same.
pub fn load_or_create() -> Result<String, String> {
    let path = data_dir().join("secret-path");
    let kept = read_key_file(&path);
    if !kept.is_empty() {
        let valid = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
        return match kept.bytes().all(valid) {
            true => Ok(kept),
            false => Err(format!(
                "The secret in {} may have only letters, digits, - and _. Delete the file for a new one",
                path.display()
            )),
        };
    }
    let secret = to_hex(&random_bytes::<SECRET_BYTES>());
    write_private_file(&path, &format!("{secret}\n"))
        .map_err(|err| format!("Cannot save the secret to {}: {err}", path.display()))?;
    Ok(secret)
}

#[derive(Debug, PartialEq)]
pub enum Admission {
    Forward {
        /// Bytes to send to the app.
        request: Vec<u8>,
        /// How many more bytes of the visitor may follow.
        more: u64,
        /// Header line to add to the answer of the app, or nothing.
        cookie: String,
    },
    /// Answer for the visitor, the app is not asked.
    Answer(Vec<u8>),
}

/// Reads the request of a visitor. `None` when it may not come in.
/// `https` tells that visitors use an https address (the cookie is `Secure`).
pub fn admit(receiver: &Receiver<Vec<u8>>, secret: &str, https: bool) -> Option<Admission> {
    let (head, body) = read_head(receiver)?;
    match check(&head, secret, https)? {
        Admission::Forward {
            mut request,
            more,
            cookie,
        } => {
            let now = body.len().min(usize::try_from(more).unwrap_or(usize::MAX));
            request.extend_from_slice(&body[..now]);
            Some(Admission::Forward {
                request,
                more: more - now as u64,
                cookie,
            })
        }
        answer => Some(answer),
    }
}

/// The request head without its empty line, and the bytes after it.
fn read_head(receiver: &Receiver<Vec<u8>>) -> Option<(String, Vec<u8>)> {
    let deadline = Instant::now() + HEAD_TIMEOUT;
    let mut data: Vec<u8> = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let searched = data.len().saturating_sub(3);
        data.extend(receiver.recv_timeout(left).ok()?);
        let found = data[searched..].windows(4).position(|w| w == b"\r\n\r\n");
        let end = found.map_or(data.len(), |at| searched + at);
        if end > MAX_HEAD_SIZE {
            return None;
        }
        if found.is_some() {
            let body = data.split_off(end + 4);
            data.truncate(end);
            return Some((String::from_utf8(data).ok()?, body));
        }
    }
}

/// Checks a request head and rewrites it for the app. Anything unusual is
/// refused, so that the app cannot read the request in another way.
fn check(head: &str, secret: &str, https: bool) -> Option<Admission> {
    let mut lines = head.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split(' ');
    let (method, target, version) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !version.starts_with("HTTP/1.") {
        return None;
    }
    let mut headers: Vec<(&str, &str)> = Vec::new();
    for line in lines {
        let (name, value) = line.split_once(':')?;
        if name.is_empty() || name.contains(|c: char| c.is_whitespace() || c.is_control()) {
            return None;
        }
        headers.push((name, value.trim()));
    }
    if head.replace("\r\n", "").contains(['\r', '\n', '\0']) {
        return None;
    }
    let values = |name: &'static str| {
        headers
            .iter()
            .filter(move |(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| *value)
    };

    let inside = without_secret(target, secret);
    if inside.is_none()
        && !values("cookie")
            .flat_map(|value| value.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .any(|(name, value)| name == COOKIE && safe_equal(value, secret))
    {
        return None;
    }
    let browser = values("accept").any(|value| value.contains("text/html"));
    let secure = if https { "; Secure" } else { "" };
    let cookie = match inside.is_some() && browser {
        true => {
            format!("Set-Cookie: {COOKIE}={secret}; Path=/; HttpOnly; SameSite=Lax{secure}\r\n")
        }
        false => String::new(),
    };
    if let Some(path) = &inside
        && browser
        && method == "GET"
    {
        return Some(Admission::Answer(
            format!(
                "HTTP/1.1 302 Found\r\nlocation: {path}\r\n{cookie}cache-control: no-store\r\nreferrer-policy: no-referrer\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            )
            .into_bytes(),
        ));
    }

    let websocket = values("upgrade").any(|value| value.eq_ignore_ascii_case("websocket"));
    let mut lengths = values("content-length");
    let length = match (lengths.next(), lengths.next()) {
        (None, _) => None,
        (Some(length), None) if length.bytes().all(|b| b.is_ascii_digit()) => {
            Some(length.parse::<u64>().ok()?)
        }
        _ => return None,
    };
    let chunked = values("transfer-encoding").next().is_some();
    if chunked && length.is_some() {
        return None;
    }
    let length = match websocket || chunked {
        true => u64::MAX,
        false => length.unwrap_or(0),
    };

    let target = inside.as_deref().unwrap_or(target);
    let mut rewritten = format!("{method} {target} {version}\r\n");
    for (name, value) in &headers {
        if websocket || !name.eq_ignore_ascii_case("connection") {
            rewritten += &format!("{name}: {value}\r\n");
        }
    }
    if !websocket {
        rewritten += "Connection: close\r\n";
    }
    rewritten += "\r\n";
    Some(Admission::Forward {
        request: rewritten.into_bytes(),
        more: length,
        cookie,
    })
}

/// `/<secret>/a?b` -> `/a?b`. Always one slash at the start: `//host` in a
/// redirect would lead to another site.
fn without_secret(target: &str, secret: &str) -> Option<String> {
    let rest = target.strip_prefix('/')?;
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (first, rest) = rest.split_at(end);
    safe_equal(first, secret).then(|| format!("/{}", rest.trim_start_matches(['/', '\\'])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn forwarded(head: &str) -> Option<(String, u64)> {
        match check(head, "s3cret", false) {
            Some(Admission::Forward { request, more, .. }) => {
                Some((String::from_utf8(request).unwrap(), more))
            }
            _ => None,
        }
    }

    fn redirect(head: &str, https: bool) -> String {
        match check(head, "s3cret", https) {
            Some(Admission::Answer(bytes)) => String::from_utf8(bytes).unwrap(),
            other => panic!("no redirect: {other:?}"),
        }
    }

    #[test]
    fn takes_the_secret_out_of_the_path() {
        for (target, inside) in [
            ("/s3cret", "/"),
            ("/s3cret/", "/"),
            ("/s3cret?a=1", "/?a=1"),
            ("/s3cret/api/x?a=/b", "/api/x?a=/b"),
            ("/s3cret/s3cret/x", "/s3cret/x"),
            ("/s3cret//evil.com", "/evil.com"),
            ("/s3cret/\\evil.com", "/evil.com"),
        ] {
            assert_eq!(without_secret(target, "s3cret").as_deref(), Some(inside));
        }
        assert_eq!(
            forwarded(
                "POST /s3cret/hook HTTP/1.1\r\nHost: a\r\nConnection: keep-alive\r\nContent-Length: 5"
            ),
            Some((
                "POST /hook HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\nConnection: close\r\n\r\n"
                    .into(),
                5
            ))
        );
    }

    #[test]
    fn lets_the_cookie_in_with_the_path_as_it_is() {
        let (head, more) =
            forwarded("GET /main.js HTTP/1.1\r\nCookie: a=b; tunnelr-secret=s3cret").unwrap();
        assert!(head.starts_with("GET /main.js HTTP/1.1\r\n"), "{head}");
        assert_eq!(more, 0);
    }

    #[test]
    fn refuses_everything_else() {
        for head in [
            "GET / HTTP/1.1",
            "GET /s3cre HTTP/1.1",
            "GET /s3cretx/ HTTP/1.1",
            "GET /a/s3cret HTTP/1.1",
            "GET /?s3cret HTTP/1.1",
            "GET http://a/s3cret/ HTTP/1.1",
            "GET / HTTP/1.1\r\nCookie: tunnelr-secret=s3cre",
            "GET / HTTP/1.1\r\nCookie: other=s3cret",
            "GET / HTTP/1.1\r\nReferer: http://a/s3cret/",
            "PRI * HTTP/2.0",
            "SSH-2.0-OpenSSH_9.9",
            // requests that an app could read in another way
            "GET /s3cret/ HTTP/1.1\r\nno colon",
            "GET /s3cret/ HTTP/1.1\r\nA: b\r\n folded: c",
            "GET /s3cret/ HTTP/1.1\r\nContent-Length : 5",
            "GET /s3cret/ HTTP/1.1\r\nA: b\nContent-Length: 5",
            "GET /s3cret/\r HTTP/1.1",
            "POST /s3cret/ HTTP/1.1\r\nContent-Length: 5\r\nContent-Length: 6",
            "POST /s3cret/ HTTP/1.1\r\nContent-Length: +5",
            "POST /s3cret/ HTTP/1.1\r\nContent-Length: 5\r\nTransfer-Encoding: chunked",
        ] {
            assert_eq!(check(head, "s3cret", false), None, "{head}");
        }
    }

    #[test]
    fn redirects_a_page_opened_in_a_browser() {
        let page = "GET /s3cret/cups/1?a=b HTTP/1.1\r\nAccept: text/html,*/*;q=0.8";
        let answer = redirect(page, false);
        assert!(answer.starts_with("HTTP/1.1 302 "), "{answer}");
        assert!(answer.contains("\r\nlocation: /cups/1?a=b\r\n"), "{answer}");
        assert!(
            answer.contains(
                "\r\nSet-Cookie: tunnelr-secret=s3cret; Path=/; HttpOnly; SameSite=Lax\r\n"
            ),
            "{answer}"
        );
        assert!(redirect(page, true).contains("SameSite=Lax; Secure\r\n"));
        // curl and webhooks are answered in place
        assert!(forwarded("GET /s3cret/ HTTP/1.1\r\nAccept: */*").is_some());
        assert!(forwarded("POST /s3cret/ HTTP/1.1\r\nAccept: text/html").is_some());
    }

    #[test]
    fn a_form_posted_by_a_browser_gets_the_cookie_with_the_answer() {
        let cookie = |head: &str| match check(head, "s3cret", false) {
            Some(Admission::Forward { cookie, .. }) => cookie,
            other => panic!("not forwarded: {other:?}"),
        };
        assert_eq!(
            cookie("POST /s3cret/saml/sso HTTP/1.1\r\nAccept: text/html"),
            "Set-Cookie: tunnelr-secret=s3cret; Path=/; HttpOnly; SameSite=Lax\r\n"
        );
        assert_eq!(cookie("POST /s3cret/hook HTTP/1.1\r\nAccept: */*"), "");
        assert_eq!(
            cookie("POST /a HTTP/1.1\r\nAccept: text/html\r\nCookie: tunnelr-secret=s3cret"),
            ""
        );
    }

    #[test]
    fn a_websocket_and_a_chunked_body_have_no_limit() {
        let (head, more) =
            forwarded("GET /s3cret/ws HTTP/1.1\r\nConnection: Upgrade\r\nUpgrade: websocket")
                .unwrap();
        assert!(head.contains("\r\nConnection: Upgrade\r\n"), "{head}");
        assert!(!head.contains("close"), "{head}");
        assert_eq!(more, u64::MAX);
        let chunked = "POST /s3cret/ HTTP/1.1\r\nTransfer-Encoding: chunked";
        assert_eq!(forwarded(chunked).unwrap().1, u64::MAX);
    }

    #[test]
    fn reads_a_head_in_pieces_and_drops_what_follows_the_request() {
        let send = |pieces: &[&str]| {
            let (sender, receiver) = mpsc::channel();
            for piece in pieces {
                sender.send(piece.as_bytes().to_vec()).unwrap();
            }
            drop(sender);
            admit(&receiver, "s3cret", false)
        };
        let expect = |body: &str, more| {
            let head = "POST /a HTTP/1.1\r\nContent-Length: 4\r\nConnection: close\r\n\r\n";
            Some(Admission::Forward {
                request: format!("{head}{body}").into_bytes(),
                more,
                cookie: String::new(),
            })
        };
        let head = "POST /s3cret/a HTTP/1.1\r\nContent-Length: 4\r";
        assert_eq!(send(&[head, "\n\r", "\nab"]), expect("ab", 2));
        assert_eq!(
            send(&[head, "\n\r\nabcdGET /admin HTTP/1.1\r\n\r\n"]),
            expect("abcd", 0)
        );
        assert_eq!(send(&[head]), None);
        assert_eq!(send(&[&"a".repeat(MAX_HEAD_SIZE + 1), "\r\n\r\n"]), None);
    }
}
