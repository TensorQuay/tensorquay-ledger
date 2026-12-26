//! The approval page (milestone M7, task 10b; decision 0014, item 2; `docs/design/m7-shared-services.md`, "Task 10b
//! in detail"). Part 1: enrolment. Part 2: a person signs in with a code, sees a request in plain words, and decides it
//! through the gate.
//!
//! A person enrols their authenticator app from a one-time link (`signin.enrol`): the page shows the secret once, as a
//! QR code and as text, and takes one code from the app to confirm it. The gate does the work (`open_enrolment`,
//! `confirm_enrolment`); this module turns it into pages.
//!
//! Every answer of the page: HTML with no script and nothing from elsewhere; a policy that allows only its own style
//! (by its hash) and forms to itself, and no frames; nothing cached; no referrer to another site.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use ledger_gate::handlers::NO_PAGE_KEY;
use ledger_gate::{
    CONNECT, Confirmation, Enrolment, PageConnect, PageDecision, PageSignIn, PageView, page_form_of,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

use crate::serve::Shared;

/// The page's one style, allowed by its hash and nothing else. On a phone a table is no table: a name stands above its value,
/// and in the lines of a sale each cell says its column's name, as the row of names isn't shown (M8).
const STYLE: &str = "body{font-family:system-ui,sans-serif;max-width:36rem;margin:2rem auto;padding:0 1rem;\
line-height:1.5;color:#1d2433;background:#fbfaf7}h1{font-size:1.4rem}code{overflow-wrap:anywhere;\
background:#eef0f3;padding:.1rem .3rem}.qr{max-width:16rem}.qr svg{width:100%;height:auto}label{display:block;\
margin:.8rem 0 .3rem}*{box-sizing:border-box}input{font-size:1.4rem;letter-spacing:.2rem;width:9rem;padding:.3rem}button{font-size:1rem;\
padding:.5rem 1.2rem;margin-top:.8rem}.note{color:#5a6372;font-size:.9rem}#reason{letter-spacing:0;\
width:100%;font-size:1rem}table{border-collapse:collapse;margin:.6rem 0;max-width:100%;display:block;overflow-x:auto}th,td{border:1px solid #d5d9e0;padding:.2rem .4rem;\
text-align:left;vertical-align:top}\
@media (max-width:40rem){table,tbody,tr,th,td{display:block}table{overflow:visible}th,td{border:0;padding:.2rem 0;\
overflow-wrap:anywhere}tr{border-top:1px solid #d5d9e0;padding:.3rem 0}.lines{margin:0}.lines .names,.lines td:empty{display:none}\
.lines tr:nth-child(2){border-top:0}.lines td{padding-left:7.5rem}.lines td::before{content:attr(data-name);float:left;width:7rem;\
margin-left:-7.5rem;color:#5a6372}.lines td::after{content:\"\";display:block;clear:both}}";

fn policy() -> &'static str {
    static POLICY: OnceLock<String> = OnceLock::new();
    POLICY.get_or_init(|| {
        format!(
            "default-src 'none'; style-src 'sha256-{}'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
            base64(&Sha256::digest(STYLE.as_bytes()))
        )
    })
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let n =
            chunk.iter().fold(0_u32, |n, b| (n << 8) | u32::from(*b)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            if i <= chunk.len() {
                text.push(char::from(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// Text made safe to stand in HTML.
fn escaped(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            '\'' => "&#39;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// One page: its status, its title (escaped here) and its body (already HTML).
fn page(status: StatusCode, title: &str, body: &str) -> Response {
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title} - TensorQuay Ledger</title>\
         <style>{STYLE}</style></head><body><h1>{title}</h1>{body}</body></html>",
        title = escaped(title),
    );
    let mut response = (status, html).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    guarded(response)
}

/// Every answer of the page, a redirect too: its policy, nothing cached, no referrer to another site, its type never
/// guessed.
fn guarded(mut response: Response) -> Response {
    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(policy()) {
        headers.insert(header::CONTENT_SECURITY_POLICY, value);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    // `same-origin`, not `no-referrer`: under `no-referrer` a browser sends the page's own forms with `Origin: null`,
    // which `from_elsewhere` must refuse (APR-016). The link's token still never reaches another site.
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

fn words(status: StatusCode, title: &str, text: &str) -> Response {
    page(status, title, &format!("<p>{}</p>", escaped(text)))
}

/// A token as a link carries it: 64 lower-case hexadecimal digits, or nothing.
fn token_of(text: &str) -> Option<&str> {
    (text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .then_some(text)
}

/// One field of a form sent as `application/x-www-form-urlencoded`.
fn field(body: &[u8], name: &str) -> Option<String> {
    let text = std::str::from_utf8(body).ok()?;
    text.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decoded(key)? == name).then(|| decoded(value)).flatten()
    })
}

fn decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut input = text.bytes();
    while let Some(b) = input.next() {
        match b {
            b'+' => bytes.push(b' '),
            b'%' => {
                let high = (input.next()? as char).to_digit(16)?;
                let low = (input.next()? as char).to_digit(16)?;
                bytes.push((high * 16 + low) as u8);
            }
            b => bytes.push(b),
        }
    }
    String::from_utf8(bytes).ok()
}

/// A form sent from another site is refused: its `Origin`, when it has one, must be the page's own host.
pub(crate) fn from_elsewhere(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let named = origin.split_once("://").map_or("", |(_, rest)| rest);
    origin == "null" || named != host
}

/// The QR code of the app's link, as SVG to stand in the page.
fn qr(link: &str) -> String {
    use qrcode::render::svg;
    match qrcode::QrCode::new(link.as_bytes()) {
        Ok(code) => {
            let drawn = code
                .render::<svg::Color<'_>>()
                .min_dimensions(240, 240)
                .dark_color(svg::Color("#000000"))
                .light_color(svg::Color("#ffffff"))
                .build();
            // the drawing alone: the XML declaration has no place inside HTML
            drawn
                .find("<svg")
                .map_or(drawn.clone(), |start| drawn[start..].to_string())
        }
        Err(_) => String::new(),
    }
}

fn confirm_form(action: &str) -> String {
    format!(
        "<form method=\"post\" action=\"{action}\"><label for=\"code\">The code your app shows now</label>\
         <input id=\"code\" name=\"code\" inputmode=\"numeric\" autocomplete=\"one-time-code\" maxlength=\"9\" required>\
         <br><button type=\"submit\">Confirm</button></form>",
        action = escaped(action),
    )
}

/// `GET /approve/enrol/{token}`: the secret, once.
pub(crate) async fn enrol_get(
    State(service): State<Shared>,
    Path(token): Path<String>,
) -> Response {
    let Some(token) = token_of(&token) else {
        return words(
            StatusCode::NOT_FOUND,
            "No such link",
            "There is no such enrolment link.",
        );
    };
    match service.gate.open_enrolment(token).await {
        Ok(Enrolment::Open {
            actor,
            otpauth,
            secret,
        }) => {
            let grouped: Vec<String> = secret
                .as_bytes()
                .chunks(4)
                .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
                .collect();
            let body = format!(
                "<p>Enrol <b>{actor}</b> to approve requests on this ledger with a code from an authenticator app.</p>\
                 <p>1. In your authenticator app, add an account by scanning this code:</p><div class=\"qr\">{qr}</div>\
                 <p class=\"note\">Or type this key into the app: <code>{grouped}</code><br>The app's link: \
                 <code>{otpauth}</code></p>\
                 <p class=\"note\">This is shown once. Do not send it to anyone, and never to an agent.</p>\
                 <p>2. Type the code the app shows, to confirm:</p>{form}",
                actor = escaped(&actor),
                qr = qr(&otpauth),
                grouped = escaped(&grouped.join(" ")),
                otpauth = escaped(&otpauth),
                form = confirm_form(&format!("/approve/enrol/{token}")),
            );
            page(StatusCode::OK, "Enrol your app", &body)
        }
        Ok(Enrolment::Opened) => words(
            StatusCode::GONE,
            "Link already opened",
            "This link was already opened, and its key is shown once only. Finish on the screen where you opened it, \
             or ask for a new link.",
        ),
        Ok(Enrolment::Expired) => words(
            StatusCode::GONE,
            "Link expired",
            "This link has expired: a link works for 24 hours, until it is used or revoked. Ask for a new one.",
        ),
        Ok(Enrolment::Unknown) => words(
            StatusCode::NOT_FOUND,
            "No such link",
            "There is no such enrolment link.",
        ),
        Ok(Enrolment::NoKey) => words(StatusCode::SERVICE_UNAVAILABLE, "Not ready", NO_PAGE_KEY),
        Err(problem) => {
            eprintln!(
                "ledgerd: an enrolment link could not be opened: {}",
                problem.message
            );
            words(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong",
                "The ledger could not open this link.",
            )
        }
    }
}

/// `POST /approve/enrol/{token}`: the code that confirms it.
pub(crate) async fn enrol_post(
    State(service): State<Shared>,
    Path(token): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if from_elsewhere(&headers) {
        return words(
            StatusCode::FORBIDDEN,
            "Refused",
            "A form from another site is refused.",
        );
    }
    let Some(token) = token_of(&token) else {
        return words(
            StatusCode::NOT_FOUND,
            "No such link",
            "There is no such enrolment link.",
        );
    };
    let code = field(&body, "code").unwrap_or_default();
    match service.gate.confirm_enrolment(token, &code).await {
        Ok(Confirmation::Enrolled { actor }) => words(
            StatusCode::OK,
            "Enrolled",
            &format!(
                "{actor} is enrolled. The codes from your app now sign you in on the approval page, when an agent \
                 gives you a request's link."
            ),
        ),
        Ok(Confirmation::WrongCode) => page(
            StatusCode::BAD_REQUEST,
            "Code not right",
            &format!(
                "<p>That code is not right. Type the code your app shows now; it changes every 30 seconds.</p>{}",
                confirm_form(&format!("/approve/enrol/{token}"))
            ),
        ),
        Ok(Confirmation::Used) => words(
            StatusCode::GONE,
            "Link used",
            "This link was already used: the app is enrolled.",
        ),
        Ok(Confirmation::Expired) => words(
            StatusCode::GONE,
            "Link expired",
            "This link has expired: a link works for 24 hours, until it is used or revoked. Ask for a new one.",
        ),
        Ok(Confirmation::Unopened) => words(
            StatusCode::CONFLICT,
            "Open the link first",
            "Open the link first, to see its key.",
        ),
        Ok(Confirmation::Unknown) => words(
            StatusCode::NOT_FOUND,
            "No such link",
            "There is no such enrolment link.",
        ),
        Ok(Confirmation::NoKey) => words(StatusCode::SERVICE_UNAVAILABLE, "Not ready", NO_PAGE_KEY),
        Err(problem) => {
            eprintln!(
                "ledgerd: an enrolment could not be confirmed: {}",
                problem.message
            );
            words(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong",
                "The ledger could not confirm this.",
            )
        }
    }
}

/// A request's number as the page's path carries it: `APR-` and six digits, or nothing.
fn request_of(text: &str) -> Option<&str> {
    let digits = text.strip_prefix("APR-")?;
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit())).then_some(text)
}

/// The session's token from the page's cookie, if the request carries one.
fn session_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(';'))
        .find_map(|pair| pair.trim().strip_prefix("ledger_page="))
        .and_then(|token| token_of(token).map(str::to_string))
}

/// The words of every refused sign-in, whatever was wrong.
const REFUSED: &str =
    "The name or the code is not right. Type your sign-in name, and the code your app shows now.";

fn sign_in_form(request: &str, note: Option<&str>) -> String {
    let note = note.map_or(String::new(), |text| {
        format!("<p><b>{}</b></p>", escaped(text))
    });
    format!(
        "<p>Request {request} waits for a person's decision. Sign in to see it.</p>{note}\
         <form method=\"post\" action=\"/approve/{request}\">\
         <label for=\"actor\">Your sign-in name</label><input id=\"actor\" name=\"actor\" autocomplete=\"username\" \
         autocapitalize=\"none\" required>\
         <label for=\"code\">The code your app shows now</label><input id=\"code\" name=\"code\" inputmode=\"numeric\" \
         autocomplete=\"one-time-code\" maxlength=\"9\" required><br><button type=\"submit\">Sign in</button></form>",
        request = escaped(request),
    )
}

/// A value of a request as it was sent, with what the gate says of it in words: an amount and a time in words first and as
/// sent below, in small; a code as sent, with its name below.
fn shown(value: &Value, said: &Value) -> String {
    let small = |text: String| format!("<br><span class=\"note\">{text}</span>");
    if let Some(words) = said["$said"].as_str() {
        return format!(
            "<b>{}</b>{}",
            escaped(words),
            small(shown(value, &Value::Null))
        );
    }
    if let Some(name) = said["$name"].as_str() {
        return format!("{}{}", shown(value, &Value::Null), small(escaped(name)));
    }
    match value {
        Value::String(text) => escaped(text),
        Value::Array(items) if items.iter().all(Value::is_object) && !items.is_empty() => {
            let mut columns: Vec<String> = Vec::new();
            for item in items {
                for key in item.as_object().into_iter().flatten().map(|(k, _)| k) {
                    if !columns.contains(key) {
                        columns.push(key.clone());
                    }
                }
            }
            let head: String = columns
                .iter()
                .map(|c| format!("<th>{}</th>", escaped(c)))
                .collect();
            let rows: String = items
                .iter()
                .enumerate()
                .map(|(n, item)| {
                    let cells: String = columns
                        .iter()
                        .map(|c| {
                            format!(
                                "<td data-name=\"{}\">{}</td>",
                                escaped(c),
                                item.get(c).map_or(String::new(), |value| shown(
                                    value,
                                    &said[n][c.as_str()]
                                ))
                            )
                        })
                        .collect();
                    format!("<tr>{cells}</tr>")
                })
                .collect();
            format!("<table class=\"lines\"><tr class=\"names\">{head}</tr>{rows}</table>")
        }
        Value::Null => String::new(),
        other => escaped(&other.to_string()),
    }
}

fn request_page(request: &Value, token: &str) -> String {
    let text = |name: &str| request[name].as_str().unwrap_or_default().to_string();
    // a moment by the shop's own clock
    let said_or = |name: &str| {
        request[format!("{name}_said").as_str()]
            .as_str()
            .map_or_else(|| text(name), str::to_string)
    };
    let number = text("request");
    let mut body = format!(
        "<p>{summary} (<code>{command}</code>)</p>",
        summary = escaped(&text("summary")),
        command = escaped(&text("command")),
    );
    // why it waits comes first: on a phone the inputs are longer than the screen (M8)
    let rules: String = request["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|rule| {
            // the sentence whoever set the rule gave it, for a person (M8)
            if let Some(sentence) = rule["sentence"].as_str() {
                return format!(
                    "<p>{}, because of: <b>{}</b> <span class=\"note\">(<code>{}</code>)</span></p>\
                     <details><summary>The rule, word for word</summary><p>{}</p></details>",
                    if request["status"] == "pending" {
                        "It waits"
                    } else {
                        "It was held"
                    },
                    escaped(sentence),
                    escaped(rule["code"].as_str().unwrap_or_default()),
                    escaped(rule["worked_out"].as_str().unwrap_or_default()),
                );
            }
            let words = rule["words"].as_str().unwrap_or_default();
            format!(
                "<p>Held by the rule <code>{}</code>{}</p>",
                // its code alone, when its words could not be read
                escaped(rule["code"].as_str().or(rule.as_str()).unwrap_or_default()),
                if words.is_empty() {
                    String::new()
                } else {
                    format!(": {}", escaped(words))
                },
            )
        })
        .collect();
    body.push_str(&rules);
    // what the inputs don't say: what the paper gives back in all, what is lost (M8)
    for known in request["known"].as_array().into_iter().flatten() {
        let known = known.as_str().unwrap_or_default();
        body.push_str(&format!("<p><b>{}</b></p>", escaped(known)));
    }
    // the day is easily read over in a table of inputs: said by itself when it isn't today
    if let Some(dated) = request["dated"].as_str() {
        body.push_str(&format!(
            "<p><b>To be recorded for {}.</b></p>",
            escaped(dated)
        ));
    }
    // asked on an earlier day, by a command that takes no day of its own
    if let Some(asked) = request["asked"].as_str() {
        body.push_str(&format!("<p><b>It was {}.</b></p>", escaped(asked)));
    }
    if let Some(problem) = request["problem"].as_str() {
        body.push_str(&format!(
            "<p><b>It can't run:</b> {}.</p>",
            escaped(problem)
        ));
    }
    let inputs: String = request["inputs"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, value)| {
            let words = request["input_words"][name].as_str().unwrap_or_default();
            format!(
                "<tr><th>{name}<br><span class=\"note\">{words}</span></th><td>{value}</td></tr>",
                name = escaped(name),
                words = escaped(words),
                value = shown(value, &request["said"][name.as_str()]),
            )
        })
        .collect();
    body.push_str(&format!("<table>{inputs}</table>"));
    let for_whom = text("on_behalf_of");
    body.push_str(&format!(
        "<p>Proposed by {by}{whom}. It waits until {until}.</p>",
        by = escaped(&text("proposed_by")),
        whom = if for_whom.is_empty() {
            String::new()
        } else {
            format!(", for {}", escaped(&for_whom))
        },
        until = escaped(&said_or("expires_at")),
    ));
    if text("status") == "pending" {
        let approve = if request["problem"].is_string() {
            ""
        } else {
            "<button type=\"submit\" name=\"decision\" value=\"approve\">Approve</button> "
        };
        body.push_str(&format!(
            "<form method=\"post\" action=\"/approve/{number}/decision\"><input type=\"hidden\" name=\"form\" \
             value=\"{form}\"><input type=\"hidden\" name=\"rules\" value=\"{named}\"><label for=\"reason\">A reason, for a rejection</label><input id=\"reason\" \
             name=\"reason\" maxlength=\"500\"><br>\
             {approve}\
             <button type=\"submit\" name=\"decision\" value=\"reject\">Reject</button></form>",
            number = escaped(&number),
            named = request["rules"].as_array().map_or(1, Vec::len),
            form = page_form_of(token),
        ));
    } else {
        body.push_str(&format!(
            "<p>It is {status}, by {by}, at {at}.</p>",
            status = match request["withdrawn_by"].as_str() {
                Some(_) => "withdrawn".to_string(),
                None => escaped(&text("status")),
            },
            by = escaped(&text("decided_by")),
            at = escaped(&said_or("decided_at")),
        ));
    }
    body
}

/// `GET /approve/{request}`: the sign-in form; with a session, the request in plain words.
pub(crate) async fn request_get(
    State(service): State<Shared>,
    Path(request): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Some(request) = request_of(&request) else {
        return words(
            StatusCode::NOT_FOUND,
            "No such request",
            "There is no such request.",
        );
    };
    let session = match session_cookie(&headers) {
        Some(token) => match service.gate.page_session(&token, request, None).await {
            Ok(Some(session)) => Some((token, session)),
            Ok(None) => None,
            Err(problem) => return trouble(&problem.message),
        },
        None => None,
    };
    let Some((token, session)) = session else {
        return page(StatusCode::OK, "Sign in", &sign_in_form(request, None));
    };
    match service
        .gate
        .page_request(&session.principal.actor, request)
        .await
    {
        Ok(PageView::Request(shown)) => page(
            StatusCode::OK,
            &format!("Request {request}"),
            &request_page(&shown, &token),
        ),
        Ok(PageView::NotAmong) => words(
            StatusCode::OK,
            &format!("Request {request}"),
            &format!(
                "You are not among the people who may decide {request}, so the page shows nothing of it. Ask the person \
                 who sent you the link."
            ),
        ),
        Ok(PageView::Unknown) => words(
            StatusCode::NOT_FOUND,
            "No such request",
            &format!("There is no request {request}."),
        ),
        Err(problem) => trouble(&problem.message),
    }
}

/// `POST /approve/{request}`: sign in with a name and a code.
pub(crate) async fn request_post(
    State(service): State<Shared>,
    Path(request): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if from_elsewhere(&headers) {
        return words(
            StatusCode::FORBIDDEN,
            "Refused",
            "A form from another site is refused.",
        );
    }
    let Some(request) = request_of(&request) else {
        return words(
            StatusCode::NOT_FOUND,
            "No such request",
            "There is no such request.",
        );
    };
    let actor = field(&body, "actor").unwrap_or_default();
    let code = field(&body, "code").unwrap_or_default();
    match service
        .gate
        .sign_in_on_page(actor.trim(), &code, request)
        .await
    {
        Ok(PageSignIn::Session { token }) => {
            let mut response = StatusCode::SEE_OTHER.into_response();
            let headers = response.headers_mut();
            if let Ok(location) = HeaderValue::from_str(&format!("/approve/{request}")) {
                headers.insert(header::LOCATION, location);
            }
            if let Ok(cookie) = HeaderValue::from_str(&format!(
                "ledger_page={token}; Path=/approve/{request}; HttpOnly; Secure; SameSite=Strict; Max-Age=600"
            )) {
                headers.insert(header::SET_COOKIE, cookie);
            }
            guarded(response)
        }
        Ok(PageSignIn::Refused) => page(
            StatusCode::UNAUTHORIZED,
            "Sign in",
            &sign_in_form(request, Some(REFUSED)),
        ),
        Ok(PageSignIn::NoKey) => words(StatusCode::SERVICE_UNAVAILABLE, "Not ready", NO_PAGE_KEY),
        Err(problem) => trouble(&problem.message),
    }
}

/// `POST /approve/{request}/decision`: approve or reject, through the gate, as the session's person.
pub(crate) async fn decision_post(
    State(service): State<Shared>,
    Path(request): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if from_elsewhere(&headers) {
        return words(
            StatusCode::FORBIDDEN,
            "Refused",
            "A form from another site is refused.",
        );
    }
    let Some(request) = request_of(&request) else {
        return words(
            StatusCode::NOT_FOUND,
            "No such request",
            "There is no such request.",
        );
    };
    let Some(token) = session_cookie(&headers) else {
        return page(
            StatusCode::UNAUTHORIZED,
            "Sign in",
            &sign_in_form(request, Some("Sign in again to decide.")),
        );
    };
    let Some(form) = field(&body, "form").filter(|form| !form.is_empty()) else {
        return words(
            StatusCode::FORBIDDEN,
            "Refused",
            "This form is not the page's own: nothing was decided.",
        );
    };
    let approve = match field(&body, "decision").as_deref() {
        Some("approve") => true,
        Some("reject") => false,
        _ => {
            return words(
                StatusCode::BAD_REQUEST,
                "Choose",
                "Approve or reject: nothing was decided.",
            );
        }
    };
    let reason = field(&body, "reason");
    // how many rules the page named when the button was pressed; a page that doesn't say named one, as every page did
    let rules_shown = field(&body, "rules")
        .and_then(|shown| shown.parse().ok())
        .unwrap_or(1);
    match service
        .gate
        .decide_on_page(
            &token,
            request,
            &form,
            approve,
            reason.as_deref(),
            rules_shown,
        )
        .await
    {
        Ok(PageDecision::LookAgain) => shown_again(&service, request, &token).await,
        Ok(PageDecision::Done(reply)) => {
            if approve
                && reply
                    .error_body()
                    .is_some_and(|error| error.code == ledger_api::ErrorCode::NeedsApproval)
            {
                shown_again(&service, request, &token).await
            } else if reply.is_ok() {
                let what = if approve {
                    format!("{request} is approved, and its command is recorded.")
                } else {
                    format!("{request} is rejected: nothing of it is recorded.")
                };
                words(
                    StatusCode::OK,
                    if approve { "Approved" } else { "Rejected" },
                    &what,
                )
            } else {
                let (status, message) = reply.error_body().map_or(
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        String::from("The ledger could not decide this."),
                    ),
                    |error| {
                        let status = match error.code {
                            ledger_api::ErrorCode::Forbidden => StatusCode::FORBIDDEN,
                            ledger_api::ErrorCode::Invalid => StatusCode::BAD_REQUEST,
                            ledger_api::ErrorCode::Error => StatusCode::INTERNAL_SERVER_ERROR,
                            _ => StatusCode::CONFLICT,
                        };
                        (status, error.message.clone())
                    },
                );
                words(
                    status,
                    "Not decided",
                    &format!("{request} was not decided: {message}"),
                )
            }
        }
        Ok(PageDecision::Already { approved }) => {
            if approved {
                words(
                    StatusCode::OK,
                    "Approved",
                    &format!("{request} is approved, and its command is recorded."),
                )
            } else {
                words(
                    StatusCode::OK,
                    "Rejected",
                    &format!("{request} is rejected: nothing of it is recorded."),
                )
            }
        }
        Ok(PageDecision::Other) => words(
            StatusCode::CONFLICT,
            "Decided already",
            "This sign-in already decided once: sign in again to decide anew.",
        ),
        Ok(PageDecision::NoSession) => page(
            StatusCode::UNAUTHORIZED,
            "Sign in",
            &sign_in_form(request, Some("Your sign-in has ended: sign in again.")),
        ),
        Ok(PageDecision::BadForm) => words(
            StatusCode::FORBIDDEN,
            "Refused",
            "This form is not the page's own: nothing was decided.",
        ),
        Err(problem) => trouble(&problem.message),
    }
}

/// The request again, with every rule that holds it now, for the same session to decide: one held it that the page did not
/// name (M8).
async fn shown_again(service: &Shared, request: &str, token: &str) -> Response {
    let session = match service.gate.page_session(token, request, None).await {
        Ok(Some(session)) => session,
        Ok(None) => {
            return page(
                StatusCode::UNAUTHORIZED,
                "Sign in",
                &sign_in_form(request, Some("Your sign-in has ended: sign in again.")),
            );
        }
        Err(problem) => return trouble(&problem.message),
    };
    match service
        .gate
        .page_request(&session.principal.actor, request)
        .await
    {
        Ok(PageView::Request(shown)) => page(
            StatusCode::CONFLICT,
            &format!("Request {request}"),
            &format!(
                "<p><b>Not approved yet: another rule holds this now. Read the rules below, and decide again.</b></p>{}",
                request_page(&shown, token)
            ),
        ),
        Ok(_) => words(
            StatusCode::NOT_FOUND,
            "No such request",
            &format!("There is no request {request}."),
        ),
        Err(problem) => trouble(&problem.message),
    }
}

// "Connect my agent" (M8, task T14d; decision 0019, point 8): a person signs in here as on a request's page, and makes
// a key for an agent that works for them, shown once on the page and kept nowhere. The page's session is for this page
// only (`CONNECT`), never for a request, and a request's session never opens it.

fn connect_sign_in_form(note: Option<&str>) -> String {
    let note = note.map_or(String::new(), |text| {
        format!("<p><b>{}</b></p>", escaped(text))
    });
    format!(
        "<p>Connect your agent: sign in, then make a key for an agent that works for you, to paste into the agent's \
         settings.</p>{note}\
         <form method=\"post\" action=\"/connect\">\
         <label for=\"actor\">Your sign-in name</label><input id=\"actor\" name=\"actor\" autocomplete=\"username\" \
         autocapitalize=\"none\" required>\
         <label for=\"code\">The code your app shows now</label><input id=\"code\" name=\"code\" inputmode=\"numeric\" \
         autocomplete=\"one-time-code\" maxlength=\"9\" required><br><button type=\"submit\">Sign in</button></form>"
    )
}

/// `GET /connect`: the sign-in form; with a session, the person's agents and the button that makes a key.
pub(crate) async fn connect_get(State(service): State<Shared>, headers: HeaderMap) -> Response {
    let session = match session_cookie(&headers) {
        Some(token) => match service.gate.page_session(&token, CONNECT, None).await {
            Ok(Some(session)) => Some((token, session)),
            Ok(None) => None,
            Err(problem) => return trouble(&problem.message),
        },
        None => None,
    };
    let Some((token, session)) = session else {
        return page(
            StatusCode::OK,
            "Connect your agent",
            &connect_sign_in_form(None),
        );
    };
    let person = session.principal.actor.clone();
    let agents = match service.gate.page_agents(&person).await {
        Ok(agents) => agents,
        Err(problem) => return trouble(&problem.message),
    };
    let keys = match service.gate.page_keys(&person).await {
        Ok(keys) => keys,
        Err(problem) => return trouble(&problem.message),
    };
    let mut body = if agents.is_empty() {
        format!(
            "<p>Signed in as <b>{person}</b>.</p><p>No agent works for you yet. Ask the owner to add one for you; \
             then come back here.</p>",
            person = escaped(&person),
        )
    } else {
        let named: Vec<String> = agents
            .iter()
            .map(|agent| format!("<code>{}</code>", escaped(agent)))
            .collect();
        let which = if agents.len() == 1 {
            format!(
                "<input type=\"hidden\" name=\"agent\" value=\"{}\">",
                escaped(&agents[0])
            )
        } else {
            "<label for=\"agent\">Which agent</label><input id=\"agent\" name=\"agent\" autocapitalize=\"none\" \
             required>"
                .to_string()
        };
        format!(
            "<p>Signed in as <b>{person}</b>. The agents that work for you: {named}.</p>\
             <p>A key lets your agent work in this ledger as itself, for you, with no more than you may do. It is shown \
             once, on the next page: paste it straight into the agent's settings, and send it to no one.</p>\
             <form method=\"post\" action=\"/connect/key\"><input type=\"hidden\" name=\"form\" value=\"{form}\">\
             {which}<br><button type=\"submit\">Make a key for my agent</button></form>",
            person = escaped(&person),
            named = named.join(", "),
            form = page_form_of(&token),
        )
    };
    // a key that rests says so here, to the agent's own person: the task about it is the owner's
    let mut keys = keys;
    for key in &mut keys {
        let id = key["credential"].as_str().unwrap_or_default();
        let Some((left, tries)) = service.guesses.rest(id, std::time::Instant::now()) else {
            continue;
        };
        match service.gate.clock_after(left).await {
            Ok(until) => {
                key["rests"] = Value::from(format!(
                    "resting until {until}: it tried {tries} different addresses or commands that are not there, or that it \
                     may not use"
                ));
            }
            Err(problem) => return trouble(&problem.message),
        }
    }
    body.push_str(&key_list(&keys, &page_form_of(&token)));
    page(StatusCode::OK, "Connect your agent", &body)
}

/// A person's keys that work, theirs and their agents', each with a button that ends it.
fn key_list(keys: &[Value], form: &str) -> String {
    if keys.is_empty() {
        return String::new();
    }
    let rows: String = keys
        .iter()
        .map(|key| {
            let text = |name: &str| escaped(key[name].as_str().unwrap_or_default());
            format!(
                "<tr><td data-name=\"Whose\">{actor}</td><td data-name=\"Label\">{label}{rests}</td>\
                 <td data-name=\"Made\">{made}</td><td data-name=\"Last used\">{used}</td><td data-name=\"\">\
                 <form method=\"post\" action=\"/connect/takeback\"><input type=\"hidden\" name=\"form\" value=\"{form}\">\
                 <input type=\"hidden\" name=\"credential\" value=\"{id}\">\
                 <button type=\"submit\" aria-label=\"Take back {actor}'s key\">Take back</button></form></td></tr>",
                actor = text("actor"),
                label = text("label"),
                rests = match key["rests"].as_str() {
                    Some(rests) => format!("<br><b>{}</b>", escaped(rests)),
                    None => String::new(),
                },
                made = text("made_on"),
                used = escaped(key["used_at"].as_str().unwrap_or("never")),
                id = text("credential"),
            )
        })
        .collect();
    format!(
        "<h2>Keys that work</h2><p>A lost phone or laptop: take its key back here. It stops at once.</p>\
         <table class=\"lines\"><tr class=\"names\"><th>Whose</th><th>Label</th><th>Made</th><th>Last used</th><th></th></tr>{rows}</table>"
    )
}

/// `POST /connect/takeback`: end a key of the session's person, or of an agent of theirs, through the gate.
pub(crate) async fn connect_takeback_post(
    State(service): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let own = field(&body, "form").filter(|form| !form.is_empty() && !from_elsewhere(&headers));
    let Some(form) = own else {
        return words(
            StatusCode::FORBIDDEN,
            "Refused",
            "This form is not the page's own: no key was taken back.",
        );
    };
    let sign_in = || {
        page(
            StatusCode::UNAUTHORIZED,
            "Connect your agent",
            &connect_sign_in_form(Some("Sign in to take a key back.")),
        )
    };
    let Some(token) = session_cookie(&headers) else {
        return sign_in();
    };
    let credential = field(&body, "credential").unwrap_or_default();
    match service
        .gate
        .take_back_on_page(&token, &form, &credential)
        .await
    {
        Ok(PageConnect::Done(reply)) if reply.is_ok() => words(
            StatusCode::OK,
            "Taken back",
            "The key is taken back: it works no more. Make a new one on the connect page when you need it.",
        ),
        Ok(PageConnect::Done(reply)) => words(
            StatusCode::BAD_REQUEST,
            "Not taken back",
            &reply.error_body().map_or_else(
                || "The ledger could not take it back.".to_string(),
                |error| error.message.clone(),
            ),
        ),
        Ok(PageConnect::BadForm) => words(
            StatusCode::FORBIDDEN,
            "Refused",
            "This form is not the page's own: no key was taken back.",
        ),
        Ok(PageConnect::NoSession) => sign_in(),
        Err(problem) => trouble(&problem.message),
    }
}

/// `POST /connect`: sign in with a name and a code, for this page only.
pub(crate) async fn connect_post(
    State(service): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if from_elsewhere(&headers) {
        return words(
            StatusCode::FORBIDDEN,
            "Refused",
            "A form from another site is refused.",
        );
    }
    let actor = field(&body, "actor").unwrap_or_default();
    let code = field(&body, "code").unwrap_or_default();
    match service
        .gate
        .sign_in_on_page(actor.trim(), &code, CONNECT)
        .await
    {
        Ok(PageSignIn::Session { token }) => {
            let mut response = StatusCode::SEE_OTHER.into_response();
            let headers = response.headers_mut();
            headers.insert(header::LOCATION, HeaderValue::from_static("/connect"));
            if let Ok(cookie) = HeaderValue::from_str(&format!(
                "ledger_page={token}; Path=/connect; HttpOnly; Secure; SameSite=Strict; Max-Age=600"
            )) {
                headers.insert(header::SET_COOKIE, cookie);
            }
            guarded(response)
        }
        Ok(PageSignIn::Refused) => page(
            StatusCode::UNAUTHORIZED,
            "Connect your agent",
            &connect_sign_in_form(Some(REFUSED)),
        ),
        Ok(PageSignIn::NoKey) => words(StatusCode::SERVICE_UNAVAILABLE, "Not ready", NO_PAGE_KEY),
        Err(problem) => trouble(&problem.message),
    }
}

/// `POST /connect/key`: make a key for the session's person's own agent, through the gate, and show it once.
pub(crate) async fn connect_key_post(
    State(service): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    // a form from another site, or one without a form token, makes nothing, whatever cookie it carries
    let form = field(&body, "form").filter(|form| !form.is_empty());
    let (false, Some(form)) = (from_elsewhere(&headers), form) else {
        return words(
            StatusCode::FORBIDDEN,
            "Refused",
            "This form is not the page's own: no key was made.",
        );
    };
    let Some(token) = session_cookie(&headers) else {
        return page(
            StatusCode::UNAUTHORIZED,
            "Connect your agent",
            &connect_sign_in_form(Some("Sign in to make a key.")),
        );
    };
    let agent = field(&body, "agent");
    match service
        .gate
        .connect_on_page(&token, &form, agent.as_deref())
        .await
    {
        Ok(PageConnect::Done(reply)) => {
            if reply.is_ok() {
                let result = reply.result_value().cloned().unwrap_or(Value::Null);
                let key = result["credential"].as_str().unwrap_or_default();
                let agent = result["actor"].as_str().unwrap_or_default();
                page(
                    StatusCode::OK,
                    "Your agent's key",
                    &format!(
                        "<p>The key of <b>{agent}</b>, shown this once:</p><p><code>{key}</code></p>\
                         <p>Paste it now into your agent's settings: in TensorQuay Agent, your Keys, for the connector \
                         of this ledger. It is not shown again, and the ledger keeps only its digest. If it is lost, \
                         make a new one here and take the old one back.</p>\
                         <p class=\"note\">Send it to no one, and never paste it into a chat.</p>",
                        agent = escaped(agent),
                        key = escaped(key),
                    ),
                )
            } else {
                let (status, message) = reply.error_body().map_or(
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        String::from("The ledger could not make a key."),
                    ),
                    |error| {
                        let status = match error.code {
                            ledger_api::ErrorCode::Forbidden => StatusCode::FORBIDDEN,
                            ledger_api::ErrorCode::Invalid => StatusCode::BAD_REQUEST,
                            ledger_api::ErrorCode::Error => StatusCode::INTERNAL_SERVER_ERROR,
                            _ => StatusCode::CONFLICT,
                        };
                        (status, error.message.clone())
                    },
                );
                words(
                    status,
                    "No key made",
                    &format!("No key was made: {message}"),
                )
            }
        }
        Ok(PageConnect::NoSession) => page(
            StatusCode::UNAUTHORIZED,
            "Connect your agent",
            &connect_sign_in_form(Some("Your sign-in has ended: sign in again.")),
        ),
        Ok(PageConnect::BadForm) => words(
            StatusCode::FORBIDDEN,
            "Refused",
            "This form is not the page's own: no key was made.",
        ),
        Err(problem) => trouble(&problem.message),
    }
}

fn trouble(problem: &str) -> Response {
    eprintln!("ledgerd: the approval page could not answer: {problem}");
    words(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Something went wrong",
        "The ledger could not answer this.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A sale of two lines that waits, of another day, which this version cannot run.
    fn a_request() -> Value {
        json!({
            "request": "APR-000001", "status": "pending", "command": "sale.record", "summary": "Record a sale",
            "proposed_by": "mia", "dated": "24 December 2026, yesterday", "problem": "this version has no such command",
            "inputs": {
                "effective_at": "2026-12-24T15:00:00+08:00",
                "lines": [{"sku": "SHIRT-S", "unit_price": "59.00"}, {"sku": "SHOE-38", "discount": "5.00"}],
            },
            "rules": [
                {"code": "sale-back-dated", "sentence": "a sale of an earlier day", "worked_out": "the day is before today"},
                {"code": "agent-other-day", "words": "an agent's entry"},
            ],
        })
    }

    /// Whoever approves on a phone reads from the top: why it waits, the day and what stops it stand before what was sent (M8).
    #[test]
    fn why_it_waits_stands_before_what_was_sent() {
        let page = request_page(&a_request(), "token");
        let at = |text: &str| {
            page.find(text)
                .unwrap_or_else(|| panic!("{text} is not there: {page}"))
        };
        let order = [
            "Record a sale",
            "a sale of an earlier day",
            "The rule, word for word",
            "agent-other-day",
            "To be recorded for 24 December 2026, yesterday",
            "this version has no such command",
            "<th>effective_at",
            "SHOE-38",
            "Proposed by mia",
            "value=\"reject\"",
        ];
        for two in order.windows(2) {
            assert!(at(two[0]) < at(two[1]), "{} before {}", two[0], two[1]);
        }
    }

    /// One asked on an earlier day, by a command that takes no day: it will stand on the day of the approval, and the page says
    /// so above what was sent (M8).
    #[test]
    fn one_asked_earlier_says_so_above_what_was_sent() {
        let mut request = a_request();
        assert!(!request_page(&request, "token").contains("It was asked"));
        request["asked"] = json!("asked on 23 December 2026, 2 days ago; recorded <today>");
        let page = request_page(&request, "token");
        let said = page
            .find("It was asked on 23 December 2026, 2 days ago; recorded &lt;today&gt;.")
            .unwrap_or_else(|| panic!("{page}"));
        assert!(said < page.find("<th>effective_at").unwrap(), "{page}");
    }

    /// On a phone the row of names isn't shown, so each cell says its own; one with nothing in it is empty, and not shown (M8).
    #[test]
    fn every_cell_of_a_line_names_its_column() {
        let page = request_page(&a_request(), "token");
        for cell in [
            "<td data-name=\"sku\">SHIRT-S</td>",
            "<td data-name=\"unit_price\">59.00</td>",
            "<td data-name=\"discount\"></td>",
            "<td data-name=\"sku\">SHOE-38</td>",
            "<td data-name=\"unit_price\"></td>",
            "<td data-name=\"discount\">5.00</td>",
        ] {
            assert_eq!(page.matches(cell).count(), 1, "{cell}: {page}");
        }
        // what the style asks for is what the page has
        assert!(
            page.contains("<table class=\"lines\"><tr class=\"names\"><th>"),
            "{page}"
        );
        for rule in [
            "@media (max-width:40rem){",
            concat!(".lines .names,", ".lines td:empty{display:none}"),
            ".lines td::before{content:attr(data-name);",
        ] {
            assert!(STYLE.contains(rule), "{rule}");
        }
        // a code breaks at its hyphens, not inside a word
        assert!(!STYLE.contains("break-all"));
    }

    /// The keys on the connect page: each value says what it is, so that on a phone nobody has to guess which of two dates is
    /// which before pressing the button that ends a key (M8).
    #[test]
    fn a_key_s_values_say_what_they_are() {
        let keys = [
            json!({"credential": "c1", "actor": "ana-helper", "label": "laptop", "made_on": "20 December 2026",
                   "used_at": "24 December 2026, 21:00", "rests": "resting until 21:52: it tried 30 different addresses"}),
            json!({"credential": "c2", "actor": "ana", "label": null, "made_on": "21 December 2026", "used_at": null}),
        ];
        let list = key_list(&keys, "form");
        for said in [
            "<table class=\"lines\"><tr class=\"names\"><th>Whose</th>",
            "<td data-name=\"Whose\">ana-helper</td><td data-name=\"Label\">laptop<br><b>resting until 21:52",
            "<td data-name=\"Made\">20 December 2026</td><td data-name=\"Last used\">24 December 2026, 21:00</td>",
            "<td data-name=\"Whose\">ana</td><td data-name=\"Label\"></td>",
            "aria-label=\"Take back ana-helper's key\">Take back</button>",
            "<td data-name=\"Made\">21 December 2026</td><td data-name=\"Last used\">never</td>",
        ] {
            assert_eq!(list.matches(said).count(), 1, "{said}: {list}");
        }
        assert_eq!(list.matches("<button").count(), 2, "{list}");
    }

    /// A field's name may come from a pack: it cannot end the attribute it stands in, nor begin an element (M8).
    #[test]
    fn a_column_s_name_stays_within_its_attribute() {
        let said = shown(&json!([{"a\" onclick=\"b<i>": "\"c<"}]), &Value::Null);
        assert!(
            said.contains("<td data-name=\"a&quot; onclick=&quot;b&lt;i&gt;\">"),
            "{said}"
        );
        assert!(
            !said.contains("onclick=\"") && !said.contains("<i>"),
            "{said}"
        );
    }

    #[test]
    fn base64_is_rfc_4648s() {
        for (bytes, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(bytes.as_bytes()), text);
        }
    }

    #[test]
    fn a_form_field_is_decoded() {
        assert_eq!(field(b"code=492+117", "code").as_deref(), Some("492 117"));
        assert_eq!(field(b"a=1&code=%34%39", "code").as_deref(), Some("49"));
        assert_eq!(field(b"a=1", "code"), None);
        assert_eq!(field(b"code=%zz", "code"), None);
    }

    #[test]
    fn a_form_from_another_site_is_known() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::HOST,
            HeaderValue::from_static("ledger.bugis.lan:7443"),
        );
        assert!(
            !from_elsewhere(&headers),
            "no Origin: a form of the page's own, or not a browser"
        );
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://ledger.bugis.lan:7443"),
        );
        assert!(!from_elsewhere(&headers));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://evil.example"),
        );
        assert!(from_elsewhere(&headers));
        headers.insert(header::ORIGIN, HeaderValue::from_static("null"));
        assert!(from_elsewhere(&headers));
    }

    #[test]
    fn text_is_escaped() {
        assert_eq!(
            escaped("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }
}
