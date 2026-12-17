//! The load generator of the budgets (milestone M6, task 8: OPS-002; design `m6-foundation-exit.md`, "Task 8 in
//! detail"). It speaks HTTP to the service directly, over plain TCP from the standard library, so that the simulator
//! depends on nothing of the service (DEP-001) and the figures measure the service, not a process started for each
//! command.
//!
//! The busy shop: items of ten variants each, a shop floor holding a thousand of every variant, customers, cash and
//! sales. A sale is a quantity journal (a pair out to the customers) or a money journal (its price into the cash), in
//! turn, each with a key of its own run so that two runs never replay each other.

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// One command to send: its name, its inputs and its key.
#[derive(Debug, Clone)]
pub struct Call {
    pub command: String,
    pub inputs: Value,
    pub key: String,
}

fn call(command: &str, inputs: Value, key: String) -> Call {
    Call {
        command: command.to_string(),
        inputs,
        key,
    }
}

/// The price of a pair, in cents.
const PRICE: i64 = 6_000;
/// What the shop floor holds of each variant at the start.
const STOCK: i64 = 1_000;
/// Variants a stock receipt names: well within the body limit.
const PER_RECEIPT: usize = 100;

/// The busy shop of `variants` variants and `customers` customers.
#[derive(Debug, Clone, Copy)]
pub struct Shop {
    variants: usize,
    customers: usize,
}

impl Shop {
    pub fn new(variants: usize, customers: usize) -> Self {
        Self {
            variants: variants.max(1),
            customers: customers.max(1),
        }
    }

    pub fn sku(n: usize) -> String {
        format!("S-{n:05}")
    }

    pub fn customer(n: usize) -> String {
        format!("P-{n:04}")
    }

    /// The set-up: accounts, items of ten variants, customers, and a receipt of stock for every variant.
    pub fn setup(&self) -> Vec<Call> {
        let mut calls = Vec::new();
        for (code, kind, currency) in [
            ("LOC-SHOP", "quantity", None),
            ("BND-SUPPLIERS", "boundary", None),
            ("BND-CUSTOMERS", "boundary", None),
            ("CASH", "money", Some("SGD")),
            ("SALES", "money", Some("SGD")),
        ] {
            let mut inputs = json!({"code": code, "name": code, "kind": kind});
            if let Some(currency) = currency {
                inputs["currency"] = json!(currency);
                inputs["allow_negative"] = json!(code == "SALES");
            }
            calls.push(call(
                "account.add",
                inputs,
                format!("bench-setup-account-{code}"),
            ));
        }
        let items = self.variants.div_ceil(10);
        for item in 0..items {
            let variants: Vec<Value> = (item * 10..((item + 1) * 10).min(self.variants))
                .map(|n| json!({"sku": Self::sku(n)}))
                .collect();
            calls.push(call(
                "item.add",
                json!({"code": format!("ITEM-{item:04}"), "name": format!("Shoe {item}"), "kind": "good",
                       "variants": variants}),
                format!("bench-setup-item-{item}"),
            ));
        }
        for n in 0..self.customers {
            calls.push(call(
                "party.add",
                json!({"code": Self::customer(n), "kind": "person", "name": format!("Customer {n}"),
                       "roles": ["customer"]}),
                format!("bench-setup-party-{n}"),
            ));
        }
        for (r, start) in (0..self.variants).step_by(PER_RECEIPT).enumerate() {
            let mut lines = Vec::new();
            for n in start..(start + PER_RECEIPT).min(self.variants) {
                lines.push(json!({"account": "LOC-SHOP", "sku": Self::sku(n), "quantity": STOCK.to_string()}));
                lines.push(json!({"account": "BND-SUPPLIERS", "sku": Self::sku(n), "quantity": (-STOCK).to_string()}));
            }
            calls.push(call(
                "journal.post",
                json!({"kind": "quantity", "lines": lines}),
                format!("bench-setup-receipt-{r}"),
            ));
        }
        calls
    }

    /// The `n`th sale of a run: a pair out (even) or its price in (odd), of a variant spread over the shop.
    pub fn sale(&self, n: usize, run: &str) -> Call {
        let sku = Self::sku((n / 2).wrapping_mul(7_919) % self.variants);
        let inputs = if n.is_multiple_of(2) {
            json!({"kind": "quantity", "lines": [
                {"account": "BND-CUSTOMERS", "sku": sku, "quantity": "1"},
                {"account": "LOC-SHOP", "sku": sku, "quantity": "-1"}]})
        } else {
            json!({"kind": "money", "lines": [
                {"account": "CASH", "amount_minor": PRICE, "currency": "SGD"},
                {"account": "SALES", "amount_minor": -PRICE, "currency": "SGD"}]})
        };
        call("journal.post", inputs, format!("bench-{run}-{n}"))
    }

    pub fn customers(&self) -> usize {
        self.customers
    }
}

/// The `p`th percentile of samples, by nearest rank; NaN for none.
pub fn percentile(samples: &[f64], p: f64) -> f64 {
    if samples.is_empty() {
        return f64::NAN;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = ((p / 100.0) * sorted.len() as f64).ceil().max(1.0) as usize;
    sorted[rank.min(sorted.len()) - 1]
}

/// A client of the service at a base address (`http://host:port`), signed in by a bearer credential.
#[derive(Debug, Clone)]
pub struct Client {
    address: String,
    credential: String,
}

/// What came back: the HTTP status and the reply.
pub type Answer = (u16, Value);

impl Client {
    pub fn new(url: &str, credential: &str) -> Result<Self, String> {
        let address = url
            .strip_prefix("http://")
            .ok_or_else(|| format!("the service's address must begin with http://: {url}"))?
            .trim_end_matches('/')
            .to_string();
        Ok(Self {
            address,
            credential: credential.trim().to_string(),
        })
    }

    /// Send a command under its key.
    pub fn command(&self, call: &Call) -> Result<Answer, String> {
        let body = json!({"inputs": call.inputs}).to_string();
        self.exchange(
            "POST",
            &format!("/v1/commands/{}", call.command),
            &[("Idempotency-Key", call.key.as_str())],
            body.as_bytes(),
        )
    }

    /// Run a read with its inputs as the query.
    pub fn read(&self, name: &str, inputs: &[(&str, &str)]) -> Result<Answer, String> {
        let query: Vec<String> = inputs
            .iter()
            .map(|(k, v)| format!("{k}={}", encode(v)))
            .collect();
        let path = if query.is_empty() {
            format!("/v1/reads/{name}")
        } else {
            format!("/v1/reads/{name}?{}", query.join("&"))
        };
        self.exchange("GET", &path, &[], b"")
    }

    fn exchange(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Result<Answer, String> {
        let mut stream = TcpStream::connect(&self.address).map_err(|problem| {
            format!("the service at {} does not answer: {problem}", self.address)
        })?;
        stream.set_read_timeout(Some(Duration::from_secs(120))).ok();
        let mut head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAuthorization: Bearer {}\r\n",
            self.address, self.credential
        );
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        ));
        stream
            .write_all(head.as_bytes())
            .and_then(|()| stream.write_all(body))
            .map_err(|problem| format!("the request could not be sent: {problem}"))?;
        let mut answer = Vec::new();
        stream
            .read_to_end(&mut answer)
            .map_err(|problem| format!("the answer could not be read: {problem}"))?;
        let answer = String::from_utf8_lossy(&answer);
        let (head, body) = answer
            .split_once("\r\n\r\n")
            .ok_or("the answer has no head")?;
        let status = head
            .split(' ')
            .nth(1)
            .and_then(|code| code.parse().ok())
            .ok_or("the answer has no status")?;
        Ok((status, serde_json::from_str(body).unwrap_or(Value::Null)))
    }
}

/// A query value with what a URL may not hold written as %XX.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b':' => {
                (b as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}
