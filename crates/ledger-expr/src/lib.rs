//! The expression language of TensorQuay Ledger (milestone M5; design `m5-dictionary-rules-calculations.md`, sections
//! 4.2 and 6.1; decision 0008). A subset of CEL's syntax, with a fixed set of functions and no loop an expression
//! controls, so every expression ends.
//!
//! Task 2 builds the language: the parser, the tree with the span of every node, the size limits, printing a tree
//! back as text, and the words of a tree. Task 3 adds the types, the exact numbers and evaluation.

use std::collections::BTreeMap;
use std::fmt;

mod check;
mod date;
mod decimal;
mod eval;

pub use check::{CheckError, Checked, Currency, Schema, Table, Type, check};
pub use date::{Date, DateError};
pub use decimal::{Decimal, NumberError};
pub use eval::{EvalError, EvalErrorKind, Facts, Row, Rows, RowsRead, Value};

/// The limits of an expression (design, section 6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// At most this many characters of text.
    pub max_chars: usize,
    /// At most this many nodes in its tree.
    pub max_nodes: usize,
    /// At most this many steps when evaluated (task 3).
    pub max_steps: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_chars: 2_000,
            max_nodes: 200,
            max_steps: 100_000,
        }
    }
}

/// Where a node's text is: byte offsets into the expression, end excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// A place in the text: line and column, counted in characters from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// Why a text is not an expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub at: Position,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.at.line, self.at.column, self.message
        )
    }
}

/// The operators of two operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    Add,
    Sub,
    Mul,
    Div,
}

/// What a node is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A number exactly as written: `12.50` is 1250 at scale 2.
    Number {
        units: u128,
        scale: u8,
    },
    Text(String),
    Bool(bool),
    List(Vec<Node>),
    Name(String),
    /// `of.name`
    Member {
        of: Box<Node>,
        name: String,
    },
    /// `name(args)`
    Call {
        name: String,
        args: Vec<Node>,
    },
    /// `of.name(args)`
    MethodCall {
        of: Box<Node>,
        name: String,
        args: Vec<Node>,
    },
    Not(Box<Node>),
    Neg(Box<Node>),
    Binary {
        op: Op,
        left: Box<Node>,
        right: Box<Node>,
    },
    /// `cond ? then : otherwise`
    Choice {
        cond: Box<Node>,
        then: Box<Node>,
        otherwise: Box<Node>,
    },
}

/// A node of the tree, with the span of its text. Two nodes are equal when their kinds are: spans do not count.
#[derive(Debug, Clone, Eq)]
pub struct Node {
    pub kind: Kind,
    pub span: Span,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

/// Parse an expression: the grammar of the design's section 6.1, within the limits.
pub fn parse(text: &str, limits: &Limits) -> Result<Node, ParseError> {
    let characters = text.chars().count();
    if characters > limits.max_chars {
        let offset = text
            .char_indices()
            .nth(limits.max_chars)
            .map(|(at, _)| at)
            .unwrap_or(text.len());
        return Err(error_at(
            text,
            offset,
            format!(
                "the expression is {characters} characters; the limit is {}",
                limits.max_chars
            ),
        ));
    }
    let tokens = lex(text)?;
    let mut parser = Parser {
        text,
        tokens,
        at: 0,
    };
    let node = parser.choice(None)?;
    if !parser.is_end() {
        return Err(parser.error_here("expected the end"));
    }
    let nodes = node.count();
    if nodes > limits.max_nodes {
        return Err(error_at(
            text,
            0,
            format!(
                "the expression has {nodes} parts; the limit is {}",
                limits.max_nodes
            ),
        ));
    }
    Ok(node)
}

pub(crate) fn position(text: &str, offset: usize) -> Position {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    Position { line, column }
}

fn error_at(text: &str, offset: usize, message: String) -> ParseError {
    ParseError {
        at: position(text, offset),
        message,
    }
}

// ---------------------------------------------------------------- the tokens

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Number { units: u128, scale: u8 },
    Text(String),
    Name(String),
    True,
    False,
    In,
    Sym(&'static str),
    End,
}

#[derive(Debug, Clone)]
struct Token {
    tok: Tok,
    start: usize,
    end: usize,
}

/// The symbols, longest first, so `<=` is not read as `<` then `=`.
const SYMBOLS: [&str; 21] = [
    "<=", ">=", "==", "!=", "&&", "||", "(", ")", "[", "]", ",", ".", "?", ":", "!", "-", "+", "*",
    "/", "<", ">",
];

fn lex(text: &str) -> Result<Vec<Token>, ParseError> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let c = text[i..].chars().next().unwrap_or(' ');
        if c == ' ' || c == '\t' || c == '\n' || c == '\r' {
            i += c.len_utf8();
            continue;
        }
        let start = i;
        if c.is_ascii_digit() {
            let mut units: u128 = 0;
            let mut scale: u8 = 0;
            let mut too_large = false;
            while i < text.len() && bytes[i].is_ascii_digit() {
                match units
                    .checked_mul(10)
                    .and_then(|u| u.checked_add(u128::from(bytes[i] - b'0')))
                {
                    Some(u) => units = u,
                    None => too_large = true,
                }
                i += 1;
            }
            if i < text.len() && bytes[i] == b'.' {
                i += 1;
                if i >= text.len() || !bytes[i].is_ascii_digit() {
                    return Err(error_at(
                        text,
                        i,
                        String::from("expected a digit after `.`"),
                    ));
                }
                let mut decimals = 0usize;
                while i < text.len() && bytes[i].is_ascii_digit() {
                    match units
                        .checked_mul(10)
                        .and_then(|u| u.checked_add(u128::from(bytes[i] - b'0')))
                    {
                        Some(u) => units = u,
                        None => too_large = true,
                    }
                    decimals += 1;
                    i += 1;
                }
                if decimals > 18 {
                    return Err(error_at(
                        text,
                        start,
                        String::from("a number has at most 18 decimals"),
                    ));
                }
                scale = decimals as u8;
            }
            if too_large {
                return Err(error_at(text, start, String::from("a number is too large")));
            }
            tokens.push(Token {
                tok: Tok::Number { units, scale },
                start,
                end: i,
            });
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            while i < text.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &text[start..i];
            let tok = match word {
                "true" => Tok::True,
                "false" => Tok::False,
                "in" => Tok::In,
                _ => Tok::Name(word.to_string()),
            };
            tokens.push(Token { tok, start, end: i });
            continue;
        }
        if c == '"' {
            i += 1;
            let mut value = String::new();
            loop {
                let Some(d) = text[i..].chars().next() else {
                    return Err(error_at(
                        text,
                        start,
                        String::from("the text is not closed"),
                    ));
                };
                if d == '"' {
                    i += 1;
                    break;
                }
                if d == '\\' {
                    match text[i + 1..].chars().next() {
                        Some('"') => value.push('"'),
                        Some('\\') => value.push('\\'),
                        Some(other) => {
                            return Err(error_at(
                                text,
                                i,
                                format!("an unknown escape `\\{other}`"),
                            ));
                        }
                        None => {
                            return Err(error_at(
                                text,
                                start,
                                String::from("the text is not closed"),
                            ));
                        }
                    }
                    i += 2;
                    continue;
                }
                value.push(d);
                i += d.len_utf8();
            }
            tokens.push(Token {
                tok: Tok::Text(value),
                start,
                end: i,
            });
            continue;
        }
        let symbol = SYMBOLS
            .iter()
            .find(|symbol| text[i..].starts_with(**symbol));
        match symbol {
            Some(symbol) => {
                i += symbol.len();
                tokens.push(Token {
                    tok: Tok::Sym(symbol),
                    start,
                    end: i,
                });
            }
            None => return Err(error_at(text, start, format!("an unknown character `{c}`"))),
        }
    }
    tokens.push(Token {
        tok: Tok::End,
        start: text.len(),
        end: text.len(),
    });
    Ok(tokens)
}

// ---------------------------------------------------------------- the parser

struct Parser<'a> {
    text: &'a str,
    tokens: Vec<Token>,
    at: usize,
}

fn node(kind: Kind, start: usize, end: usize) -> Node {
    Node {
        kind,
        span: Span { start, end },
    }
}

impl Parser<'_> {
    fn peek(&self) -> &Token {
        &self.tokens[self.at]
    }

    fn is_end(&self) -> bool {
        self.peek().tok == Tok::End
    }

    fn is(&self, symbol: &str) -> bool {
        matches!(&self.peek().tok, Tok::Sym(s) if *s == symbol)
    }

    fn advance(&mut self) -> Token {
        let token = self.tokens[self.at].clone();
        if self.at + 1 < self.tokens.len() {
            self.at += 1;
        }
        token
    }

    fn found(&self) -> String {
        let token = self.peek();
        if token.tok == Tok::End {
            String::from("the end")
        } else {
            format!("`{}`", &self.text[token.start..token.end])
        }
    }

    fn error_here(&self, expected: &str) -> ParseError {
        error_at(
            self.text,
            self.peek().start,
            format!("{expected}, found {}", self.found()),
        )
    }

    fn expect(&mut self, symbol: &str) -> Result<Token, ParseError> {
        if self.is(symbol) {
            Ok(self.advance())
        } else {
            Err(self.error_here(&format!("expected `{symbol}`")))
        }
    }

    // choice = or [ "?" choice ":" choice ]
    fn choice(&mut self, after: Option<&str>) -> Result<Node, ParseError> {
        let cond = self.or(after)?;
        if !self.is("?") {
            return Ok(cond);
        }
        self.advance();
        let then = self.choice(Some("?"))?;
        self.expect(":")?;
        let otherwise = self.choice(Some(":"))?;
        let (start, end) = (cond.span.start, otherwise.span.end);
        Ok(node(
            Kind::Choice {
                cond: Box::new(cond),
                then: Box::new(then),
                otherwise: Box::new(otherwise),
            },
            start,
            end,
        ))
    }

    fn binary_loop(
        &mut self,
        after: Option<&str>,
        ops: &[(&'static str, Op)],
        next: fn(&mut Self, Option<&str>) -> Result<Node, ParseError>,
    ) -> Result<Node, ParseError> {
        let mut left = next(self, after)?;
        loop {
            let Some((symbol, op)) = ops.iter().find(|(symbol, _)| self.is(symbol)).copied() else {
                return Ok(left);
            };
            self.advance();
            let right = next(self, Some(symbol))?;
            let (start, end) = (left.span.start, right.span.end);
            left = node(
                Kind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                start,
                end,
            );
        }
    }

    // or = and { "||" and }
    fn or(&mut self, after: Option<&str>) -> Result<Node, ParseError> {
        self.binary_loop(after, &[("||", Op::Or)], Self::and)
    }

    // and = not { "&&" not }
    fn and(&mut self, after: Option<&str>) -> Result<Node, ParseError> {
        self.binary_loop(after, &[("&&", Op::And)], Self::not)
    }

    // not = [ "!" ] compare
    fn not(&mut self, after: Option<&str>) -> Result<Node, ParseError> {
        if !self.is("!") {
            return self.compare(after);
        }
        let start = self.advance().start;
        let inner = self.compare(Some("!"))?;
        let end = inner.span.end;
        Ok(node(Kind::Not(Box::new(inner)), start, end))
    }

    // compare = sum [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" ) sum ]
    fn compare(&mut self, after: Option<&str>) -> Result<Node, ParseError> {
        let left = self.sum(after)?;
        let found = match &self.peek().tok {
            Tok::In => Some(("in", Op::In)),
            Tok::Sym(symbol) => [
                ("==", Op::Eq),
                ("!=", Op::Ne),
                ("<=", Op::Le),
                (">=", Op::Ge),
                ("<", Op::Lt),
                (">", Op::Gt),
            ]
            .into_iter()
            .find(|(s, _)| s == symbol),
            _ => None,
        };
        let Some((symbol, op)) = found else {
            return Ok(left);
        };
        self.advance();
        let right = self.sum(Some(symbol))?;
        let (start, end) = (left.span.start, right.span.end);
        Ok(node(
            Kind::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            },
            start,
            end,
        ))
    }

    // sum = product { ( "+" | "-" ) product }
    fn sum(&mut self, after: Option<&str>) -> Result<Node, ParseError> {
        self.binary_loop(after, &[("+", Op::Add), ("-", Op::Sub)], Self::product)
    }

    // product = unary { ( "*" | "/" ) unary }
    fn product(&mut self, after: Option<&str>) -> Result<Node, ParseError> {
        self.binary_loop(after, &[("*", Op::Mul), ("/", Op::Div)], Self::unary)
    }

    // unary = [ "-" ] member
    fn unary(&mut self, after: Option<&str>) -> Result<Node, ParseError> {
        if !self.is("-") {
            return self.member(after);
        }
        let start = self.advance().start;
        let inner = self.member(Some("-"))?;
        let end = inner.span.end;
        Ok(node(Kind::Neg(Box::new(inner)), start, end))
    }

    // member = primary { "." name [ "(" [ args ] ")" ] }
    fn member(&mut self, after: Option<&str>) -> Result<Node, ParseError> {
        let mut of = self.primary(after)?;
        while self.is(".") {
            self.advance();
            let Tok::Name(name) = self.peek().tok.clone() else {
                return Err(self.error_here("expected a name after `.`"));
            };
            let mut end = self.advance().end;
            let start = of.span.start;
            if self.is("(") {
                let (args, close) = self.args()?;
                end = close;
                of = node(
                    Kind::MethodCall {
                        of: Box::new(of),
                        name,
                        args,
                    },
                    start,
                    end,
                );
            } else {
                of = node(
                    Kind::Member {
                        of: Box::new(of),
                        name,
                    },
                    start,
                    end,
                );
            }
        }
        Ok(of)
    }

    /// `( [ args ] )`: the arguments and the end of the `)`.
    fn args(&mut self) -> Result<(Vec<Node>, usize), ParseError> {
        self.expect("(")?;
        let mut args = Vec::new();
        if !self.is(")") {
            loop {
                args.push(self.choice(None)?);
                if self.is(",") {
                    self.advance();
                    continue;
                }
                break;
            }
        }
        let close = self.expect(")")?;
        Ok((args, close.end))
    }

    // primary = number | text | "true" | "false" | list | name [ "(" [ args ] ")" ] | "(" expr ")"
    fn primary(&mut self, after: Option<&str>) -> Result<Node, ParseError> {
        let token = self.peek().clone();
        match token.tok {
            Tok::Number { units, scale } => {
                self.advance();
                Ok(node(Kind::Number { units, scale }, token.start, token.end))
            }
            Tok::Text(value) => {
                self.advance();
                Ok(node(Kind::Text(value), token.start, token.end))
            }
            Tok::True => {
                self.advance();
                Ok(node(Kind::Bool(true), token.start, token.end))
            }
            Tok::False => {
                self.advance();
                Ok(node(Kind::Bool(false), token.start, token.end))
            }
            Tok::Name(name) => {
                self.advance();
                if self.is("(") {
                    let (args, end) = self.args()?;
                    Ok(node(Kind::Call { name, args }, token.start, end))
                } else {
                    Ok(node(Kind::Name(name), token.start, token.end))
                }
            }
            Tok::Sym("[") => {
                self.advance();
                let mut items = Vec::new();
                if !self.is("]") {
                    loop {
                        items.push(self.choice(None)?);
                        if self.is(",") {
                            self.advance();
                            continue;
                        }
                        break;
                    }
                }
                let close = self.expect("]")?;
                Ok(node(Kind::List(items), token.start, close.end))
            }
            Tok::Sym("(") => {
                self.advance();
                let inner = self.choice(None)?;
                self.expect(")")?;
                Ok(inner)
            }
            _ => Err(match after {
                Some(op) => self.error_here(&format!("expected a value after `{op}`")),
                None => self.error_here("expected a value"),
            }),
        }
    }
}

// ---------------------------------------------------------------- counting, printing

impl Node {
    /// How many nodes the tree has: this one and all below it.
    pub fn count(&self) -> usize {
        1 + match &self.kind {
            Kind::Number { .. } | Kind::Text(_) | Kind::Bool(_) | Kind::Name(_) => 0,
            Kind::List(items) => items.iter().map(Node::count).sum(),
            Kind::Member { of, .. } => of.count(),
            Kind::Call { args, .. } => args.iter().map(Node::count).sum(),
            Kind::MethodCall { of, args, .. } => {
                of.count() + args.iter().map(Node::count).sum::<usize>()
            }
            Kind::Not(inner) | Kind::Neg(inner) => inner.count(),
            Kind::Binary { left, right, .. } => left.count() + right.count(),
            Kind::Choice {
                cond,
                then,
                otherwise,
            } => cond.count() + then.count() + otherwise.count(),
        }
    }
}

impl Op {
    fn symbol(self) -> &'static str {
        match self {
            Op::Or => "||",
            Op::And => "&&",
            Op::Eq => "==",
            Op::Ne => "!=",
            Op::Lt => "<",
            Op::Le => "<=",
            Op::Gt => ">",
            Op::Ge => ">=",
            Op::In => "in",
            Op::Add => "+",
            Op::Sub => "-",
            Op::Mul => "*",
            Op::Div => "/",
        }
    }
}

fn number_text(units: u128, scale: u8) -> String {
    let digits = units.to_string();
    let scale = usize::from(scale);
    if scale == 0 {
        return digits;
    }
    let padded = if digits.len() <= scale {
        format!("{}{digits}", "0".repeat(scale + 1 - digits.len()))
    } else {
        digits
    };
    let point = padded.len() - scale;
    format!("{}.{}", &padded[..point], &padded[point..])
}

/// An operand as printed: a `!` is bracketed, as the grammar takes it only where a whole condition may stand.
fn operand(node: &Node) -> String {
    match node.kind {
        Kind::Not(_) => format!("({node})"),
        _ => node.to_string(),
    }
}

/// What a `.` follows, as printed: a number, a `!` or a `-` is bracketed.
fn receiver(node: &Node) -> String {
    match node.kind {
        Kind::Number { .. } | Kind::Not(_) | Kind::Neg(_) => format!("({node})"),
        _ => node.to_string(),
    }
}

fn list(items: &[Node]) -> String {
    items
        .iter()
        .map(Node::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// A tree prints back as text that parses to the same tree, with every operation bracketed.
impl fmt::Display for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            Kind::Number { units, scale } => write!(f, "{}", number_text(*units, *scale)),
            Kind::Text(value) => write!(
                f,
                "\"{}\"",
                value.replace('\\', "\\\\").replace('"', "\\\"")
            ),
            Kind::Bool(value) => write!(f, "{value}"),
            Kind::List(items) => write!(f, "[{}]", list(items)),
            Kind::Name(name) => write!(f, "{name}"),
            Kind::Member { of, name } => write!(f, "{}.{name}", receiver(of)),
            Kind::Call { name, args } => write!(f, "{name}({})", list(args)),
            Kind::MethodCall { of, name, args } => {
                write!(f, "{}.{name}({})", receiver(of), list(args))
            }
            Kind::Not(inner) => write!(f, "!{}", operand(inner)),
            Kind::Neg(inner) => match inner.kind {
                Kind::Neg(_) | Kind::Not(_) => write!(f, "-({inner})"),
                _ => write!(f, "-{inner}"),
            },
            Kind::Binary { op, left, right } => {
                write!(f, "({} {} {})", operand(left), op.symbol(), operand(right))
            }
            Kind::Choice {
                cond,
                then,
                otherwise,
            } => write!(f, "({cond} ? {then} : {otherwise})"),
        }
    }
}

// ---------------------------------------------------------------- the words

/// The sentence of an expression, from its tree alone (EXP-005). Task 3 adds what only types know, such as a currency.
pub fn words(node: &Node) -> String {
    say(node, None, &Known::default())
}

/// The words of a tree, with what only types know.
pub(crate) fn say_with(node: &Node, known: &Known) -> String {
    // a whole condition that is always so, or never: "true" is a program's word
    match node.kind {
        Kind::Bool(true) => String::from("always"),
        Kind::Bool(false) => String::from("never"),
        _ => say(node, None, known),
    }
}

/// What only types know of a tree, by span.
#[derive(Debug, Clone, Default)]
pub(crate) struct Known {
    /// The numbers written beside money, as said: "SGD 500.00".
    pub(crate) money: BTreeMap<(usize, usize), String>,
    /// The comparisons of two days (M8).
    pub(crate) days: std::collections::BTreeSet<(usize, usize)>,
}

/// The variable a function over lines or changed fields binds, and the noun it reads as.
type Bound<'a> = Option<(&'a str, &'static str)>;

fn spaced(name: &str) -> String {
    name.replace('_', " ")
}

fn either(items: &[String]) -> String {
    match items.split_last() {
        None => String::from("nothing"),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
    }
}

fn both(items: &[String]) -> String {
    match items.split_last() {
        None => String::from("nothing"),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

pub(crate) fn say(node: &Node, bound: Bound<'_>, known: &Known) -> String {
    match &node.kind {
        Kind::Number { .. } => known
            .money
            .get(&(node.span.start, node.span.end))
            .cloned()
            .unwrap_or_else(|| node.to_string()),
        Kind::Text(_) | Kind::Bool(_) => node.to_string(),
        Kind::List(items) if items.is_empty() => String::from("the empty list"),
        Kind::List(items) => format!(
            "the list of {}",
            both(
                &items
                    .iter()
                    .map(|item| say(item, bound, known))
                    .collect::<Vec<_>>()
            )
        ),
        Kind::Name(name) => match bound {
            Some((variable, noun)) if variable == name => format!("the {noun}"),
            _ if name == "today" => String::from("today"),
            _ if name == "date" => String::from("the day"),
            _ => format!("the {}", spaced(name)),
        },
        Kind::Member { of, name } => match (&of.kind, bound) {
            (Kind::Name(variable), Some((bound_name, noun))) if variable == bound_name => {
                format!("the {noun}'s {}", spaced(name))
            }
            _ => format!("the {} of {}", spaced(name), say(of, bound, known)),
        },
        Kind::Call { name, args } => {
            let said: Vec<String> = args.iter().map(|arg| say(arg, bound, known)).collect();
            match (name.as_str(), args.as_slice()) {
                (
                    "date",
                    [
                        Node {
                            kind: Kind::Text(value),
                            ..
                        },
                    ],
                ) => value.clone(),
                ("date", [_]) => format!("the date of {}", said[0]),
                ("years_between", [_, _]) => {
                    format!("the full years from {} to {}", said[0], said[1])
                }
                ("days_between", [_, _]) => format!("the days from {} to {}", said[0], said[1]),
                ("lookup", [_, _, ..]) => {
                    format!("the row of {} for {}", said[0], both(&said[1..]))
                }
                ("round", [_, _]) => format!("{} rounded to {} places", said[0], said[1]),
                ("min", [_, _]) => format!("the smaller of {} and {}", said[0], said[1]),
                ("max", [_, _]) => format!("the larger of {} and {}", said[0], said[1]),
                (_, []) => format!("the {}", spaced(name)),
                _ => format!("the {} of {}", spaced(name), both(&said)),
            }
        }
        Kind::MethodCall { of, name, args } => {
            let over = match &of.kind {
                Kind::Name(collection) if collection == "lines" => Some(("line", "lines")),
                Kind::Name(collection) if collection == "changed" => {
                    Some(("changed field", "changed fields"))
                }
                _ => None,
            };
            let variable = match args.first().map(|arg| &arg.kind) {
                Some(Kind::Name(variable)) => Some(variable.as_str()),
                _ => None,
            };
            let inner = |noun: &'static str| -> Option<String> {
                let body = args.get(1)?;
                let noun = if noun == "changed field" {
                    "field"
                } else {
                    noun
                };
                Some(say(body, variable.map(|v| (v, noun)), known))
            };
            match (over, name.as_str(), args.len()) {
                (Some((one, all)), "sum", 2) => format!(
                    "the sum over the {all} of {}",
                    inner(one).unwrap_or_default()
                ),
                (Some((_, all)), "count", 0) => format!("the number of {all}"),
                (Some((one, all)), "count", 2) => {
                    format!(
                        "the number of {all} where {}",
                        inner(one).unwrap_or_default()
                    )
                }
                (Some((one, all)), "min", 2) => {
                    format!(
                        "the smallest over the {all} of {}",
                        inner(one).unwrap_or_default()
                    )
                }
                (Some((one, all)), "max", 2) => {
                    format!(
                        "the largest over the {all} of {}",
                        inner(one).unwrap_or_default()
                    )
                }
                (Some((one, _)), "all", 2) => {
                    format!("for every {one}, {}", inner(one).unwrap_or_default())
                }
                (Some((one, _)), "any", 2) => {
                    format!("for some {one}, {}", inner(one).unwrap_or_default())
                }
                _ => {
                    let said: Vec<String> = args.iter().map(|arg| say(arg, bound, known)).collect();
                    if said.is_empty() {
                        format!("the {} of {}", spaced(name), say(of, bound, known))
                    } else {
                        format!(
                            "the {} of {} with {}",
                            spaced(name),
                            say(of, bound, known),
                            both(&said)
                        )
                    }
                }
            }
        }
        Kind::Not(inner) => format!("it is not so that {}", say(inner, bound, known)),
        Kind::Neg(inner) => format!("minus {}", say(inner, bound, known)),
        Kind::Binary { op, left, right } => {
            let (l, r) = (say(left, bound, known), say(right, bound, known));
            let days = known.days.contains(&(node.span.start, node.span.end));
            match op {
                Op::Gt if days => format!("{l} is after {r}"),
                Op::Ge if days => format!("{l} is on or after {r}"),
                Op::Lt if days => format!("{l} is before {r}"),
                Op::Le if days => format!("{l} is on or before {r}"),
                Op::Gt => format!("{l} is over {r}"),
                Op::Ge => format!("{l} is at least {r}"),
                Op::Lt => format!("{l} is under {r}"),
                Op::Le => format!("{l} is at most {r}"),
                Op::Eq => format!("{l} is {r}"),
                Op::Ne => format!("{l} is not {r}"),
                Op::In => match &right.kind {
                    Kind::List(items) => format!(
                        "{l} is {}",
                        either(
                            &items
                                .iter()
                                .map(|item| say(item, bound, known))
                                .collect::<Vec<_>>()
                        )
                    ),
                    _ => format!("{l} is one of {r}"),
                },
                Op::And => format!("{l} and {r}"),
                Op::Or => format!("{l} or {r}"),
                Op::Add => format!("{l} plus {r}"),
                Op::Sub => format!("{l} minus {r}"),
                Op::Mul => format!("{l} times {r}"),
                Op::Div => format!("{l} divided by {r}"),
            }
        }
        Kind::Choice {
            cond,
            then,
            otherwise,
        } => format!(
            "{} if {}, otherwise {}",
            say(then, bound, known),
            say(cond, bound, known),
            say(otherwise, bound, known)
        ),
    }
}
