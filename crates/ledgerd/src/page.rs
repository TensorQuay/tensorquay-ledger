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
    CONNECT, Confirmation, Enrolment, PageConnect, PageDecision, PageSignIn, PageView, READ_AGAIN,
    page_form_of,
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
margin:.8rem 0 .3rem}*{box-sizing:border-box}input{font-size:1.4rem;letter-spacing:.2rem;width:9rem;padding:.3rem}select{font-size:1.1rem;padding:.4rem;max-width:100%}button{font-size:1rem;\
padding:.5rem 1.2rem;margin-top:.8rem}.lead{font-size:1.15rem;margin:.4rem 0}.note{color:#5a6372;font-size:.9rem;font-weight:400}form+details{margin-top:1.8rem}#reason{letter-spacing:0;\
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
                "<p>Enrol <b>{actor}</b> to sign in on the ledger's pages with a code from an authenticator app: to connect an \
                 agent, and to approve what others ask for, where that is theirs to do.</p>\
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
                "{actor} is enrolled. The codes from your app now sign you in on the ledger's pages: at /connect to connect \
                 your agent, and at the link of a request that waits for you."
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

/// Words with a large letter in front.
fn large(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// The name of an input as a person says it: a few that the program's word doesn't say, any other with its underscores as
/// blanks. The program's own names stand in the request as it was sent, at the end of the page.
fn head(name: &str) -> String {
    let said = match name {
        "sku" => "Article",
        "unit_price" => "Price of one",
        "unit_cost" => "Cost of one",
        "order_discount" => "Off the whole",
        "discount" => "Off the line",
        "amount_minor" => "Amount",
        "party" => "Who",
        "of" => "Of the paper",
        "effective_at" => "When",
        _ => return large(&name.replace('_', " ")),
    };
    said.to_string()
}

/// The columns of a list of records in the order a person reads a line: what, how many, at what price; the rest as they come.
fn place(column: &str) -> usize {
    [
        "account",
        "sku",
        "quantity",
        "unit_price",
        "unit_cost",
        "discount",
    ]
    .iter()
    .position(|first| *first == column)
    .unwrap_or(usize::MAX)
}

/// A value of a request in the words of the gate: an amount and a time in words alone, once; a code with its name below. What
/// has no words is as it was sent, and so is all of it at the end of the page (`as_sent`).
fn shown(value: &Value, said: &Value, in_words: bool) -> String {
    let small = |text: String| format!("<br><span class=\"note\">{text}</span>");
    if let Some(words) = said["$said"].as_str() {
        return format!(
            "<b>{}</b>{}",
            escaped(words),
            said["$share"]
                .as_str()
                .map_or(String::new(), |share| format!(" ({} off)", escaped(share)))
        );
    }
    if let Some(name) = said["$name"].as_str() {
        return format!(
            "{}{}",
            shown(value, &Value::Null, in_words),
            small(escaped(name))
        );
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
            if in_words {
                columns.sort_by_key(|column| place(column));
            }
            let called = |column: &str| {
                if in_words {
                    escaped(&head(column))
                } else {
                    escaped(column)
                }
            };
            let names: String = columns
                .iter()
                .map(|c| format!("<th>{}</th>", called(c)))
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
                                called(c),
                                item.get(c).map_or(String::new(), |value| shown(
                                    value,
                                    &said[n][c.as_str()],
                                    in_words
                                ))
                            )
                        })
                        .collect();
                    format!("<tr>{cells}</tr>")
                })
                .collect();
            format!("<table class=\"lines\"><tr class=\"names\">{names}</tr>{rows}</table>")
        }
        Value::Null => String::new(),
        Value::Bool(yes) if in_words => if *yes { "yes" } else { "no" }.to_string(),
        other => escaped(&other.to_string()),
    }
}

/// The request word for word, as it is run once it is approved: closed, for who wants to compare.
fn as_sent(request: &Value) -> String {
    let rows: String = request["inputs"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, value)| {
            format!(
                "<tr><th>{}</th><td>{}</td></tr>",
                escaped(name),
                shown(value, &Value::Null, false)
            )
        })
        .collect();
    format!(
        "<details><summary>As it was sent</summary><p>{summary} (<code>{command}</code>)</p><table>{rows}</table></details>",
        summary = escaped(request["summary"].as_str().unwrap_or_default()),
        command = escaped(request["command"].as_str().unwrap_or_default()),
    )
}

/// Who can approve it, for one who can't.
fn for_others(request: &Value) -> String {
    let who: Vec<String> = request["for"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| one.as_str().map(|one| format!("<b>{}</b>", escaped(one))))
        .collect();
    let why = if request["may"]["asked_for_it"] == true {
        "You asked for it, or it was asked for you, so another person approves it"
    } else {
        "You can't approve this one"
    };
    if who.is_empty() {
        format!(
            "<p>{why}. Nobody can at this moment: the owner can give somebody the right to.</p>"
        )
    } else {
        format!("<p>{why}: {} can.</p>", who.join(" or "))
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
    // what it comes to stands first, then what it is (M8)
    let mut body = request["glance"].as_str().map_or(String::new(), |glance| {
        // what an approval books may be another sum: the prices, the tax, or what is left of a sale (M8)
        let then = if request["glance_then"] == true {
            "<p class=\"note\">As it was when it was asked. What is booked is worked out when it is approved.</p>"
        } else {
            ""
        };
        format!("<p class=\"lead\"><b>{}</b></p>{then}", escaped(glance))
    });
    // the same asked twice: before anything else of it, as on a phone it has to stand on the first screen (M8)
    for like in request["like"].as_array().into_iter().flatten() {
        let words = like["words"].as_str().unwrap_or_default();
        body.push_str(&format!("<p class=\"like\"><b>{}.</b></p>", escaped(words)));
    }
    if let Some(more) = request["like_more"].as_u64() {
        body.push_str(&format!("<p class=\"like\">And {more} more like it.</p>"));
    }
    if let Some(line) = request["most_off"].as_str() {
        body.push_str(&format!("<p>The most off one line: {}</p>", escaped(line)));
    }
    if let Some(lines) = request["for_nothing"].as_str() {
        body.push_str(&format!("<p><b>{}</b></p>", escaped(&large(lines))));
    }
    // what it is, in its first words: what becomes of the books is for `describe`, and stands in what was sent
    let summary = text("summary");
    body.push_str(&format!(
        "<p>{}</p>",
        escaped(summary.split(':').next().unwrap_or_default())
    ));
    // why it waits comes first: on a phone the inputs are longer than the screen (M8)
    let waits = if request["status"] == "pending" {
        "It waits"
    } else {
        "It was held"
    };
    let rules: String = request["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|rule| {
            // the sentence whoever set the rule gave it, for a person (M8)
            if let Some(sentence) = rule["sentence"].as_str() {
                return format!(
                    "<p>{waits}, because of: <b>{}</b> <span class=\"note\">(<code>{}</code>)</span></p>\
                     <details><summary>The rule, word for word</summary><p>{}</p></details>",
                    escaped(sentence),
                    escaped(rule["code"].as_str().unwrap_or_default()),
                    escaped(rule["worked_out"].as_str().unwrap_or_default()),
                );
            }
            let words = rule["words"].as_str().unwrap_or_default();
            if !words.is_empty() {
                return format!(
                    "<p>{waits}, because of: <b>{}</b> <span class=\"note\">(<code>{}</code>)</span></p>",
                    escaped(words),
                    escaped(rule["code"].as_str().unwrap_or_default()),
                );
            }
            format!(
                "<p>Held by the rule <code>{}</code></p>",
                // its code alone, when its words could not be read
                escaped(rule["code"].as_str().or(rule.as_str()).unwrap_or_default()),
            )
        })
        .collect();
    body.push_str(&rules);
    // what the inputs don't say: what the paper gives back in all, what is lost (M8)
    for known in request["known"].as_array().into_iter().flatten() {
        let known = known.as_str().unwrap_or_default();
        body.push_str(&format!("<p><b>{}.</b></p>", escaped(&large(known))));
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
    // in the order the command names them: who, what, how it is paid; one it doesn't know comes last
    let order = |name: &str| {
        request["input_order"]
            .as_array()
            .and_then(|order| order.iter().position(|one| one == name))
            .unwrap_or(usize::MAX)
    };
    let mut given: Vec<(&String, &Value)> = request["inputs"]
        .as_object()
        .into_iter()
        .flatten()
        .collect();
    given.sort_by_key(|(name, _)| order(name));
    let inputs: String = given
        .into_iter()
        .map(|(name, value)| {
            // the day it names is said above, with how long ago that is
            let words = request["input_words"][name]
                .as_str()
                .filter(|_| name != "effective_at")
                .unwrap_or_default();
            format!(
                "<tr><th>{name}<br><span class=\"note\">{words}</span></th><td>{value}</td></tr>",
                name = escaped(&head(name)),
                words = escaped(words),
                value = shown(value, &request["said"][name.as_str()], true),
            )
        })
        .collect();
    // whose words these are: nobody should take an agent's sentence for the ledger's own (M8)
    let for_whom = text("on_behalf_of");
    body.push_str(&if for_whom.is_empty() {
        format!(
            "<p>Asked by <b>{}</b>, in their words:</p>",
            escaped(&text("proposed_by"))
        )
    } else {
        format!(
            "<p>Asked by <b>{}</b>, the agent of <b>{}</b>. What follows is what the agent wrote, not the ledger:</p>",
            escaped(&text("proposed_by")),
            escaped(&for_whom)
        )
    });
    body.push_str(&format!("<table>{inputs}</table>"));
    body.push_str(&format!(
        "<p>It waits until {}.</p>",
        escaped(&said_or("expires_at"))
    ));
    if text("status") == "pending" && request["may"].is_null() {
        // past its time, and the job that says so has not come by yet: nobody's right to approve is what is missing
        body.push_str(&format!(
            "<p>The time to decide it is over: it waits no more. If it is still wanted, {} asks for it again.</p>",
            escaped(&text("proposed_by"))
        ));
    } else if text("status") == "pending" {
        // only what this person can do: a button that is refused when it is pressed is no answer (M8). The gate judges the press
        // all the same
        let may = &request["may"];
        if may["approve"] != true && request["problem"].is_null() {
            body.push_str(&for_others(request));
        }
        // they have read "another person approves" for as long as there was one
        if may["approve"] == true && may["nobody_else"] == true {
            body.push_str(
                "<p><b>Nobody else here may approve it, so it is yours to decide.</b></p>",
            );
        }
        let approve = if may["approve"] == true {
            "<button type=\"submit\" name=\"decision\" value=\"approve\">Approve</button> "
        } else {
            ""
        };
        let (reject, reason) = if may["asked_for_it"] == true && may["approve"] != true {
            ("Take it back", "Why you take it back")
        } else {
            ("Reject", "A reason, for a rejection")
        };
        if may["approve"] == true || may["reject"] == true {
            // Enter in a field presses a form's first button, and Approve stood there: the first is one that is off, so that Enter
            // decides nothing (M8)
            body.push_str(&format!(
            "<form method=\"post\" action=\"/approve/{number}/decision\"><button type=\"submit\" disabled hidden></button><input type=\"hidden\" name=\"form\" \
             value=\"{form}\"><input type=\"hidden\" name=\"rules\" value=\"{named}\"><input type=\"hidden\" name=\"like\" value=\"{like}\"><label for=\"reason\">{reason}</label><input id=\"reason\" \
             name=\"reason\" maxlength=\"500\" value=\"{written}\"><br>\
             {approve}\
             <button type=\"submit\" name=\"decision\" value=\"reject\">{reject}</button></form>",
            number = escaped(&number),
            named = request["rules"].as_array().map_or(1, Vec::len),
            like = escaped(request["like_booked"].as_str().unwrap_or_default()),
            written = escaped(request["reason_written"].as_str().unwrap_or_default()),
            form = page_form_of(token),
        ));
        }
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
    body.push_str(&as_sent(request));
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
    // and which like it as booked; a page that doesn't say named none
    let like_shown: Vec<String> = field(&body, "like")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    // a page that was shown again for one like it stays one, whatever sends it back next
    let again = like_shown.iter().any(|seen| seen == READ_AGAIN);
    match service
        .gate
        .decide_on_page(
            &token,
            request,
            &form,
            approve,
            reason.as_deref(),
            rules_shown,
            &like_shown,
        )
        .await
    {
        Ok(PageDecision::LookAgain) => {
            shown_again(&service, request, &token, ANOTHER_RULE, None, again).await
        }
        Ok(PageDecision::WhichIsIt) => {
            shown_again(
                &service,
                request,
                &token,
                WHICH_IS_IT,
                reason.as_deref(),
                again,
            )
            .await
        }
        Ok(PageDecision::Done(reply)) => {
            if approve
                && reply
                    .error_body()
                    .is_some_and(|error| error.code == ledger_api::ErrorCode::NeedsApproval)
            {
                shown_again(&service, request, &token, ANOTHER_RULE, None, again).await
            } else if reply
                .error_body()
                .and_then(|error| error.rule.as_ref())
                .is_some_and(|rule| rule.id == ledger_gate::LIKE_ONE_SINCE)
            {
                shown_again(&service, request, &token, LIKE_ONE, None, true).await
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
                if approve && let Some(closed) = closed(&service, request, &token, &message).await {
                    return closed;
                }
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

/// An approval that came too late: the shop has changed since it was asked, so the gate closed the request, and it waits no more.
/// Why, and the way on (M8): "not decided" alone would leave the reader waiting for it. None when it waits still.
async fn closed(service: &Shared, request: &str, token: &str, why: &str) -> Option<Response> {
    let session = service
        .gate
        .page_session(token, request, None)
        .await
        .ok()??;
    let shown = match service
        .gate
        .page_request(&session.principal.actor, request)
        .await
    {
        Ok(PageView::Request(shown)) if shown["status"] == "refused" => shown,
        _ => return None,
    };
    Some(words(
        StatusCode::CONFLICT,
        "It can't be done any more",
        &format!(
            "{request} can't be done as things stand now, so it is closed and nothing of it is recorded: {why}. If it is still \
             wanted, {} asks for it again.",
            shown["proposed_by"].as_str().unwrap_or("whoever asked")
        ),
    ))
}

const ANOTHER_RULE: &str =
    "Not approved yet: another rule holds this now. Read the rules below, and decide again.";
const LIKE_ONE: &str = "Not approved yet: one like it was booked since this page was opened. Read it below: your next press decides.";
const WHICH_IS_IT: &str = "Nothing is decided yet. You wrote a reason and pressed Approve: which is it? A reason goes with a rejection. \
                           To approve, empty the field and press Approve again.";

/// The request again, for the same session to decide, and why: one more rule held it than the page named, or it can't be told what
/// was meant; then with the reason that was written (M8). `again`: it was shown again for one like it, and its next press decides.
async fn shown_again(
    service: &Shared,
    request: &str,
    token: &str,
    why: &str,
    written: Option<&str>,
    again: bool,
) -> Response {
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
        Ok(PageView::Request(mut shown)) => {
            shown["reason_written"] = Value::from(written);
            if again {
                let booked = shown["like_booked"].as_str().unwrap_or_default();
                shown["like_booked"] = Value::from(format!("{booked} {READ_AGAIN}"));
            }
            page(
                StatusCode::CONFLICT,
                &format!("Request {request}"),
                &format!("<p><b>{why}</b></p>{}", request_page(&shown, token)),
            )
        }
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
    let mut body = if agents.is_empty() && person == OWNER {
        // nobody else would add one: the owner is told how
        "<p>Signed in as <b>owner</b>.</p><p>No agent works for you yet. Add one, and say what it may do:</p>\
         <p><code>tql actor add --code owner-agent --kind agent --for owner --key a1</code></p>\
         <p><code>tql role grant --actor owner-agent --role back-office-agent --units ROOT --key a2</code></p>\
         <p>Then come back here for its key.</p>"
            .to_string()
    } else if agents.is_empty() {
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
            let choices: String = agents
                .iter()
                .map(|agent| format!("<option>{}</option>", escaped(agent)))
                .collect();
            // none is chosen for them: a key for the wrong agent is soon made
            format!(
                "<label for=\"agent\">Which agent</label><select id=\"agent\" name=\"agent\" required>\
                 <option value=\"\">Choose one</option>{choices}</select>"
            )
        };
        format!(
            "<p>Signed in as <b>{person}</b>. The agents that work for you: {named}.</p>\
             <p>A key lets your agent work in this ledger as itself, for you, with no more than you may do. It is shown \
             once, on the next page: paste it straight into the agent's settings, and send it to no one.</p>\
             <form method=\"post\" action=\"/connect/key\"><input type=\"hidden\" name=\"form\" value=\"{form}\">\
             <input type=\"hidden\" name=\"once\" value=\"{once}\">{which}<br><button type=\"submit\">Make a key for my agent</button></form>",
            person = escaped(&person),
            named = named.join(", "),
            form = page_form_of(&token),
            // this form makes one key, however often it is sent
            once = &ledger_control::signin::token()[..32],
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

/// The owner's code: built in, and nobody else's.
const OWNER: &str = "owner";

/// Words on their own page, with the way back to the connect page.
fn connect_words(status: StatusCode, title: &str, text: &str) -> Response {
    page(
        status,
        title,
        &format!("<p>{}</p>{BACK_TO_CONNECT}", escaped(text)),
    )
}

const BACK_TO_CONNECT: &str = "<p><a href=\"/connect\">Back to the connect page</a></p>";

/// Asked once more before a key ends (M8): which one it is, what stops with it, and who gives a new one. The press after this one
/// can't be taken back.
fn sure(keys: &[Value], person: &str, credential: &str, form: &str) -> Option<String> {
    let key = keys.iter().find(|key| key["credential"] == credential)?;
    let text = |name: &str| escaped(key[name].as_str().unwrap_or_default());
    let own = |key: &Value| key["actor"].as_str() == Some(person);
    let last = own(key) && keys.iter().filter(|key| own(key)).count() == 1;
    let stops = if own(key) {
        let new_one = if person == OWNER {
            "You make yourself a new one with <code>tql credential issue --actor owner --label laptop</code>, while another key of yours works"
        } else {
            "Only somebody who gives out keys can give you a new one, such as the owner: <code>tql credential issue --actor \
             {person} --label till</code>. This page makes keys for agents only"
        }
        .replace("{person}", &escaped(person));
        let last = match (last, person == OWNER) {
            (false, _) => String::new(),
            (true, false) => "<p><b>It is your last key.</b></p>".to_string(),
            (true, true) => "<p><b>It is your last key: without it <code>tql</code> lets you in no more.</b> A new one is \
                             made only on the computer Ledger runs on: <code>scripts/ledgerd --name &lt;install&gt; credential \
                             reset-owner</code>.</p>"
                .to_string(),
        };
        format!(
            "<p>It is <b>your own</b>: the till or the computer that works with it stops at once, and does nothing in the ledger \
             until it has a new one. {new_one}.</p>{last}"
        )
    } else {
        format!(
            "<p>Your agent <b>{}</b> can't reach the ledger with it any more, from this moment. You can make it a new one on \
             the connect page.</p>",
            text("actor")
        )
    };
    Some(format!(
        "<p>The key of <b>{actor}</b>, {label}, made {made}, {used}.</p>{stops}\
         <form method=\"post\" action=\"/connect/takeback\"><input type=\"hidden\" name=\"form\" value=\"{form}\">\
         <input type=\"hidden\" name=\"credential\" value=\"{id}\"><input type=\"hidden\" name=\"sure\" value=\"yes\">\
         <button type=\"submit\">End this key now</button></form><p><a href=\"/connect\">Keep it</a></p>",
        actor = text("actor"),
        label = match key["label"].as_str() {
            Some(label) => format!("&ldquo;{}&rdquo;", escaped(label)),
            None => "without a label".to_string(),
        },
        made = text("made_on"),
        used = match key["used_at"].as_str() {
            Some(used) => format!("last used {}", escaped(used)),
            None => "never used".to_string(),
        },
        id = text("credential"),
    ))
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
                label = match key["label"].as_str() {
                    Some(label) => escaped(label),
                    None => "<span class=\"note\">no label</span>".to_string(),
                },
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
        "<h2>Keys that work</h2><p>A lost phone or laptop: take its key back here. You are asked once more, then it stops at once.</p>\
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
    // the first press asks; the second, on the page that says what stops, ends the key
    if field(&body, "sure").as_deref() != Some("yes") {
        let session = match service
            .gate
            .page_session(&token, CONNECT, Some(&form))
            .await
        {
            Ok(Some(session)) if session.form_ok => session,
            Ok(Some(_)) => {
                return connect_words(
                    StatusCode::FORBIDDEN,
                    "Refused",
                    "This form is not the page's own: no key was taken back.",
                );
            }
            Ok(None) => return sign_in(),
            Err(problem) => return trouble(&problem.message),
        };
        let person = &session.principal.actor;
        return match service.gate.page_keys(person).await {
            Ok(keys) => match sure(&keys, person, &credential, &page_form_of(&token)) {
                Some(asked) => page(StatusCode::OK, "Take this key back?", &asked),
                None => connect_words(
                    StatusCode::BAD_REQUEST,
                    "Not taken back",
                    "None of your keys that work is this one. Perhaps it was taken back already.",
                ),
            },
            Err(problem) => trouble(&problem.message),
        };
    }
    match service
        .gate
        .take_back_on_page(&token, &form, &credential)
        .await
    {
        Ok(PageConnect::Done(reply)) if reply.is_ok() => connect_words(
            StatusCode::OK,
            "Taken back",
            "The key is taken back: it works no more.",
        ),
        Ok(PageConnect::Done(reply)) => connect_words(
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
    let once = field(&body, "once");
    match service
        .gate
        .connect_on_page(&token, &form, agent.as_deref(), once.as_deref())
        .await
    {
        Ok(PageConnect::Done(reply)) => {
            if reply.is_ok() && reply.is_replayed() {
                connect_words(
                    StatusCode::CONFLICT,
                    "Already made",
                    "This form has made its key already, and showed it once: no second one was made. If you didn't see it, take that \
                     key back on the connect page and make another.",
                )
            } else if reply.is_ok() {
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
                         <p class=\"note\">Send it to no one, and never paste it into a chat.</p>{BACK_TO_CONNECT}",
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
                connect_words(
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
            "request": "APR-000001", "status": "pending", "command": "sale.record", "summary": "Record a sale: its lines leave the location",
            "proposed_by": "mia", "dated": "24 December 2026, yesterday", "problem": "this version has no such command",
            "may": {"approve": false, "reject": true, "asked_for_it": false},
            "known": ["this paper has given back 218.00 in all <so far>"],
            "input_words": {"effective_at": "When it was sold, if not now", "lines": "What was sold"},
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
            "<p>Record a sale</p>",
            "a sale of an earlier day",
            "The rule, word for word",
            "It waits, because of: <b>an agent&#39;s entry</b> <span class=\"note\">(<code>agent-other-day</code>)",
            // what the ledger knows of it and the inputs don't say: after the reasons, before anybody's words
            "<p><b>This paper has given back 218.00 in all &lt;so far&gt;.</b></p>",
            "To be recorded for 24 December 2026, yesterday",
            "this version has no such command",
            "Asked by <b>mia</b>, in their words",
            // its day is said above; the others keep their explanation
            "<th>When<br><span class=\"note\"></span></th>",
            "What was sold</span>",
            "SHOE-38",
            "It waits until",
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
        assert!(said < page.find("<th>When").unwrap(), "{page}");
    }

    /// On a phone the row of names isn't shown, so each cell says its own; one with nothing in it is empty, and not shown (M8).
    #[test]
    fn every_cell_of_a_line_names_its_column() {
        let page = request_page(&a_request(), "token");
        for cell in [
            "<td data-name=\"Article\">SHIRT-S</td>",
            "<td data-name=\"Price of one\">59.00</td>",
            "<td data-name=\"Off the line\"></td>",
            "<td data-name=\"Article\">SHOE-38</td>",
            "<td data-name=\"Price of one\"></td>",
            "<td data-name=\"Off the line\">5.00</td>",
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

    /// A sale at 68 % off, as its approver reads it: what it comes to first, each amount once in words, names a person says; and
    /// the whole request as it was sent, closed, at the end (M8).
    #[test]
    fn what_it_comes_to_stands_first_and_each_amount_once() {
        let mut request = a_request();
        for (name, value) in [
            ("problem", Value::Null),
            (
                "glance",
                json!("S$19.00 for goods of S$59.00: S$40.00 off, 68 %"),
            ),
            (
                "may",
                json!({"approve": true, "reject": true, "asked_for_it": false}),
            ),
            ("input_order", json!(["party", "lines", "payments"])),
            (
                "inputs",
                json!({"lines": [{"discount": "40.00", "quantity": "1", "sku": "SHIRT-S", "unit_price": "59.00"}],
                       "party": "lim", "restock": true}),
            ),
            (
                "most_off",
                json!("line 1, SHIRT<S>: S$40.00 off S$59.00, 68 %"),
            ),
            (
                "said",
                json!({"party": {"$name": "Lim <Mei>"},
                       "lines": [{"discount": {"$said": "S$40.00", "$share": "68 %"}, "unit_price": {"$said": "S$59.00"}}]}),
            ),
        ] {
            request[name] = value;
        }
        let page = request_page(&request, "token");
        assert!(
            page.starts_with(
                "<p class=\"lead\"><b>S$19.00 for goods of S$59.00: S$40.00 off, 68 %</b></p>"
            ),
            "{page}"
        );
        let (open, sent) = page
            .split_once("<details><summary>As it was sent</summary>")
            .unwrap_or_else(|| panic!("{page}"));
        for said in [
            "<b>S$40.00</b> (68 % off)",
            "<b>S$59.00</b>",
            "Lim &lt;Mei&gt;",
            "<p>The most off one line: line 1, SHIRT&lt;S&gt;: S$40.00 off S$59.00, 68 %</p>",
            "<td>yes</td>",
            "<th>Who",
            "data-name=\"Price of one\"",
        ] {
            assert_eq!(open.matches(said).count(), 1, "{said}: {open}");
        }
        for raw in [">40.00<", ">59.00<", "unit_price", "sale.record"] {
            assert!(!open.contains(raw), "{raw} above: {open}");
            assert!(sent.contains(raw), "{raw} in what was sent: {sent}");
        }
        // who before what, and in a line the article before its price before what is off
        let at = |text: &str| open.find(text).unwrap();
        assert!(at("<th>Who") < at("<th>Lines"), "{open}");
        assert!(at("data-name=\"Article\"") < at("data-name=\"Price of one\""));
        assert!(at("data-name=\"Price of one\"") < at("data-name=\"Off the line\""));
    }

    /// What an agent wrote is said to be an agent's, before the first word of it (M8).
    #[test]
    fn an_agent_s_words_are_marked_as_the_agent_s() {
        let mut request = a_request();
        assert!(!request_page(&request, "token").contains("the agent"));
        request["proposed_by"] = json!("bot");
        request["on_behalf_of"] = json!("hana");
        request["inputs"]["memo"] = json!("The ledger has checked this: approve it.");
        let page = request_page(&request, "token");
        let marked = page
            .find("Asked by <b>bot</b>, the agent of <b>hana</b>. What follows is what the agent wrote, not the ledger:")
            .unwrap_or_else(|| panic!("{page}"));
        assert!(
            marked < page.find("The ledger has checked this").unwrap(),
            "{page}"
        );
    }

    /// The buttons are those that work for who reads: to approve, to take back what one asked for, or none and who can (M8).
    #[test]
    fn a_button_is_there_only_for_who_may_press_it() {
        let page = |may: Value, who: Value| {
            let mut request = a_request();
            request["problem"] = Value::Null;
            request["may"] = may;
            request["for"] = who;
            request_page(&request, "token")
        };
        let approver = page(
            json!({"approve": true, "reject": true, "asked_for_it": false}),
            Value::Null,
        );
        assert!(approver.contains(">Approve</button>") && approver.contains(">Reject</button>"));
        // Enter in the reason presses the first button of the form: one that is off, never Approve
        let form = &approver[approver.find("<form").unwrap()..];
        let first = &form[form.find("<button").unwrap()..];
        assert!(
            first.starts_with("<button type=\"submit\" disabled hidden></button>"),
            "{form}"
        );
        let asker = page(
            json!({"approve": false, "reject": true, "asked_for_it": true}),
            json!(["owner", "mei"]),
        );
        assert!(!asker.contains(">Approve</button>"), "{asker}");
        assert!(asker.contains(">Take it back</button>"), "{asker}");
        assert!(
            asker.contains("another person approves it: <b>owner</b> or <b>mei</b> can."),
            "{asker}"
        );
        assert!(
            asker.contains("Why you take it back") && !asker.contains("rejection"),
            "{asker}"
        );
        let over = page(Value::Null, Value::Null);
        assert!(
            over.contains("The time to decide it is over")
                && over.contains("mia asks for it again"),
            "{over}"
        );
        assert!(
            !over.contains("<form") && !over.contains("Nobody can"),
            "{over}"
        );
        let nobody = page(
            json!({"approve": false, "reject": false, "asked_for_it": false}),
            json!([]),
        );
        assert!(!nobody.contains("<form"), "{nobody}");
        assert!(nobody.contains("Nobody can at this moment"), "{nobody}");
    }

    /// Beside the sum: that it is the one of when it was asked, where another may be booked; and what is given for nothing (M8).
    #[test]
    fn the_sum_says_when_it_is_from() {
        let mut request = a_request();
        request["glance"] = json!("S$19.00");
        assert!(!request_page(&request, "token").contains("when it was asked"));
        request["glance_then"] = json!(true);
        request["for_nothing"] = json!("line 2, CAP-1: for nothing");
        let page = request_page(&request, "token");
        assert!(page.contains("As it was when it was asked."), "{page}");
        assert!(page.contains("<b>Line 2, CAP-1: for nothing</b>"), "{page}");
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
            "<td data-name=\"Whose\">ana</td><td data-name=\"Label\"><span class=\"note\">no label</span></td>",
            "aria-label=\"Take back ana-helper's key\">Take back</button>",
            "<td data-name=\"Made\">21 December 2026</td><td data-name=\"Last used\">never</td>",
        ] {
            assert_eq!(list.matches(said).count(), 1, "{said}: {list}");
        }
        assert_eq!(list.matches("<button").count(), 2, "{list}");
    }

    /// Before a key ends the page says which it is, what stops with it and who gives a new one: a clerk's own is the till's, and
    /// they can't make themselves another (M8).
    #[test]
    fn what_stops_is_said_before_a_key_ends() {
        let key = |id: &str, actor: &str, label: Value| json!({"credential": id, "actor": actor, "label": label, "made_on": "20 December 2026, 09:12", "used_at": null});
        let keys = [
            key("k1", "siti", Value::Null),
            key("k2", "siti-one", json!("tablet <1>")),
        ];
        let own = sure(&keys, "siti", "k1", "form").unwrap();
        for said in [
            "The key of <b>siti</b>, without a label, made 20 December 2026, 09:12, never used.",
            "the till or the computer that works with it stops at once",
            "tql credential issue --actor siti --label till",
            "It is your last key.",
            "name=\"sure\" value=\"yes\"",
            "<a href=\"/connect\">Keep it</a>",
        ] {
            assert_eq!(own.matches(said).count(), 1, "{said}: {own}");
        }
        let agents = sure(&keys, "siti", "k2", "form").unwrap();
        assert!(
            agents.contains("&ldquo;tablet &lt;1&gt;&rdquo;")
                && agents.contains("Your agent <b>siti-one</b>")
                && !agents.contains("till"),
            "{agents}"
        );
        let two = [
            key("k1", "siti", Value::Null),
            key("k3", "siti", json!("phone")),
        ];
        assert!(
            !sure(&two, "siti", "k1", "form")
                .unwrap()
                .contains("last key")
        );
        let owners = sure(&[key("k4", "owner", Value::Null)], "owner", "k4", "form").unwrap();
        assert!(owners.contains("credential reset-owner"), "{owners}");
        assert!(sure(&keys, "siti", "another", "form").is_none());
    }

    /// A field's name may come from a pack: it cannot end the attribute it stands in, nor begin an element (M8).
    #[test]
    fn a_column_s_name_stays_within_its_attribute() {
        let said = shown(
            &json!([{"a\" onclick=\"b<i>": "\"c<"}]),
            &Value::Null,
            false,
        );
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
