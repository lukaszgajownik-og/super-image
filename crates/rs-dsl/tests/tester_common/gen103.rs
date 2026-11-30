//! US-103 D-5 (tester): a generator of valid, deliberately non-canonical
//! `.rsm` files, written from `docs/dsl-spec.md` (sections 3 - 5) only.
//!
//! It covers the constructs the parser of this branch reads (the language
//! of US-101; the US-207 extensions arrive with US-208) and wraps them in
//! the noise a hand-edited file has: odd indentation (tabs, 0 - 4 spaces),
//! no spaces around punctuation, extra blank lines everywhere, one-line
//! blocks in places the formatter expands, lists and calls broken over
//! lines, trailing commas, comments inside lists and parentheses, trailing
//! comments, `//` comments, doc comments and `@assume` lines in every place
//! the spec allows them, and integer literals with arbitrary `_`.
//!
//! The generator is seeded: the same seed always gives the same file, so a
//! failing seed printed by a property test reproduces the case.

#![allow(dead_code, reason = "each test crate uses a different part")]

/// splitmix64: small, deterministic, no dependency.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// 0 .. n
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        (self.next() % n as u64) as usize
    }
    /// `true` with probability `p` percent.
    pub fn chance(&mut self, p: u64) -> bool {
        self.next() % 100 < p
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// Comment texts (what follows `//`). Nasty but, by the spec, harmless:
/// empty, no space, trailing whitespace, tabs, non-ASCII, quotes, braces,
/// text that looks like code, and texts that start with `//` (so the
/// comment is written `////...`, an ordinary comment).
pub const CLEAN_COMMENTS: &[&str] = &[
    "",
    " c",
    "x",
    " trailing spaces   ",
    " tab\tinside\t",
    "\t",
    "   ",
    " ąćęłńóśźż — 🎲 zażółć",
    " \"quoted\" and \\ backslash",
    " } { ) ( , :",
    " move all from a to b",
    " @assume A1 \"not an annotation\"",
    "// four slashes",
    "//",
    "///// many",
    " dsl 1",
    "!",
    " a very long comment that would never fit into the width limit of one hundred columns, not even close to it",
];

/// Comment texts that start with exactly one `/`: written back as `///`,
/// which on its own line is a doc comment (section 3.4).
pub const SLASH_COMMENTS: &[&str] = &["/", "/ x", "/x", "/ ", "/\t"];

/// Comment texts that, written before the generator's `\n`, make a comment
/// that ends with a carriage return: `// x\r\r\n` is the comment ` x\r`
/// and a CRLF line end (section 3.1). A CRLF file converted to CRLF a
/// second time has such lines.
pub const CR_COMMENTS: &[&str] = &[" x\r\r", "\r\r", " a\r\r\r"];

/// Doc texts (what follows `///`).
pub const DOCS: &[&str] = &[
    " Doc.",
    "",
    " ",
    "no space",
    "  two spaces",
    " trailing   ",
    " ąść 🎲",
    " /slash",
    " \"q\" // not a comment",
];

const NAMES: &[&str] = &[
    "a",
    "b",
    "x1",
    "heap",
    "pile",
    "draw_pile",
    "score",
    "red",
    "very_long_name_that_takes_a_lot_of_the_line_width_on_its_own_xyz",
    "n_0_9",
    "z_",
    "seats",
    "public",
    "draw",
    "owner",
];

/// Values for integer literals: edges of section 3.8 and 3.10.
const INTS: &[u64] = &[
    0,
    1,
    2,
    9,
    10,
    99,
    999,
    1_000,
    1_001,
    10_000,
    99_999,
    100_000,
    123_456_789,
    9_007_199_254_740_991,
];

pub struct Gen {
    pub rng: Rng,
    /// Texts of comments on their own line (above an item, before `}`).
    pub comments: Vec<&'static str>,
    /// Texts of comments after code on the same line (trailing comments,
    /// comments in lists and parentheses, after `}` and `else {`).
    pub inline: Vec<&'static str>,
    /// Probability (percent) of trivia at each place.
    pub trivia: u64,
    /// Probability (percent) of layout noise at each place.
    pub noise: u64,
    next_assume: u32,
}

/// One item of a block before layout: its prefix (blank lines, comments,
/// doc, `@assume`), its text and an optional trailing comment.
pub struct Item {
    pub blank: usize,
    pub comments: Vec<String>,
    pub docs: Vec<String>,
    pub assumes: Vec<String>,
    pub body: Body,
    pub trailing: Option<String>,
    /// Comment after the closing `}` of a multi-line block item.
    pub after_close: Option<String>,
}

pub enum Body {
    /// One logical line (it may contain line breaks inside parentheses or
    /// after commas).
    Line(String),
    /// `head { items }`.
    Block {
        head: String,
        items: Vec<Item>,
        end_comments: Vec<String>,
        /// Statement and section blocks may be one line in the source too,
        /// this only says whether the generator may try.
        may_one_line: bool,
    },
    /// `if c { } else if c { } else { }`.
    If {
        branches: Vec<(String, Vec<Item>, Vec<String>)>,
        otherwise: Option<(Vec<Item>, Vec<String>)>,
    },
}

impl Item {
    pub fn line(text: String) -> Item {
        Item {
            blank: 0,
            comments: vec![],
            docs: vec![],
            assumes: vec![],
            body: Body::Line(text),
            trailing: None,
            after_close: None,
        }
    }
    pub fn block(head: String, items: Vec<Item>) -> Item {
        Item {
            blank: 0,
            comments: vec![],
            docs: vec![],
            assumes: vec![],
            body: Body::Block {
                head,
                items,
                end_comments: vec![],
                may_one_line: true,
            },
            trailing: None,
            after_close: None,
        }
    }
    fn has_prefix(&self) -> bool {
        self.blank > 0
            || !self.comments.is_empty()
            || !self.docs.is_empty()
            || !self.assumes.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// A declaration: doc comments and `@assume` allowed.
    Decl,
    /// A property, statement or condition line: `@assume` only.
    Other,
}

impl Gen {
    pub fn new(seed: u64) -> Self {
        Gen {
            rng: Rng::new(seed),
            comments: CLEAN_COMMENTS.to_vec(),
            inline: CLEAN_COMMENTS.to_vec(),
            trivia: 25,
            noise: 30,
            next_assume: 1,
        }
    }

    pub fn comment(&mut self) -> String {
        let c = *self.rng.pick(&self.comments);
        c.to_owned()
    }

    pub fn inline_comment(&mut self) -> String {
        let c = *self.rng.pick(&self.inline);
        c.to_owned()
    }

    fn name(&mut self) -> String {
        if self.rng.chance(15) {
            // A long, but legal, name: at most 64 characters.
            let n = 20 + self.rng.below(45);
            let mut s = String::from("n");
            while s.len() < n {
                s.push(*self.rng.pick(&['a', 'b', '_', '7', 'q']));
            }
            s
        } else {
            (*self.rng.pick(NAMES)).to_owned()
        }
    }

    /// An integer literal in some valid spelling: plain, canonical with `_`,
    /// or with `_` between arbitrary digits.
    pub fn int(&mut self) -> String {
        let v = if self.rng.chance(20) {
            self.rng.next() % 9_007_199_254_740_992
        } else {
            *self.rng.pick(INTS)
        };
        let digits = v.to_string();
        match self.rng.below(3) {
            0 => digits,
            1 => group(&digits),
            _ => {
                let mut s = String::new();
                let n = digits.len();
                for (i, ch) in digits.chars().enumerate() {
                    s.push(ch);
                    if i + 1 < n && self.rng.chance(30) {
                        s.push('_');
                    }
                }
                s
            }
        }
    }

    fn signed_int(&mut self) -> String {
        let i = self.int();
        if self.rng.chance(30) {
            if self.rng.chance(50) {
                format!("-{i}")
            } else {
                format!("- {i}")
            }
        } else {
            i
        }
    }

    fn sp(&mut self) -> &'static str {
        // Space around punctuation, or none, or several.
        if self.rng.chance(self.noise) {
            self.rng.pick(&["", "  ", "\t", " \t "])
        } else {
            " "
        }
    }

    /// The separator after a comma in a list or call: `, ` or a line break
    /// (newlines after a comma are ignored, section 3.3), maybe with a
    /// comment before the break.
    fn comma(&mut self) -> String {
        if self.rng.chance(self.noise / 2) {
            let mut s = String::from(",");
            if self.rng.chance(self.trivia) {
                s.push_str("  //");
                s.push_str(&self.inline_comment());
            }
            s.push('\n');
            s.push_str(self.rng.pick(&["", "  ", "      ", "\t"]));
            s
        } else if self.rng.chance(10) {
            ",".to_owned()
        } else {
            ", ".to_owned()
        }
    }

    /// Something to put right after `(`: nothing, a line break or a comment
    /// and a line break (newlines inside parentheses are ignored).
    fn in_paren(&mut self) -> String {
        if self.rng.chance(self.noise / 3) {
            if self.rng.chance(self.trivia) {
                format!("  //{}\n", self.inline_comment())
            } else {
                "\n".to_owned()
            }
        } else {
            String::new()
        }
    }

    fn list<F: FnMut(&mut Gen) -> String>(&mut self, n: usize, mut f: F) -> String {
        let mut s = String::new();
        for i in 0..n {
            if i > 0 {
                let c = self.comma();
                s.push_str(&c);
            }
            let e = f(self);
            s.push_str(&e);
        }
        s
    }

    // ----- expressions (grammar of section 4.4) -----

    pub fn expr(&mut self, depth: u32) -> String {
        // or_expr / and_expr: a chain of one kind only (E1016).
        if depth > 0 && self.rng.chance(20) {
            let op = if self.rng.chance(50) { "and" } else { "or" };
            let n = 2 + self.rng.below(2);
            let parts: Vec<String> = (0..n).map(|_| self.not_expr(depth - 1)).collect();
            return parts.join(&format!(" {op} "));
        }
        self.not_expr(depth)
    }

    fn not_expr(&mut self, depth: u32) -> String {
        if depth > 0 && self.rng.chance(15) {
            let sp = if self.rng.chance(30) { "  " } else { " " };
            return format!("not{sp}{}", self.not_expr(depth - 1));
        }
        self.cmp(depth)
    }

    fn cmp(&mut self, depth: u32) -> String {
        if depth > 0 && self.rng.chance(40) {
            let a = self.arith(depth - 1);
            if self.rng.chance(20) {
                let lo = self.arith(depth - 1);
                let hi = self.arith(depth - 1);
                return format!("{a} in {lo} to {hi}");
            }
            let op = *self.rng.pick(&["==", "!=", "<", "<=", ">", ">="]);
            let b = self.arith(depth - 1);
            let s1 = self.sp();
            let s2 = self.sp();
            // `<` or `>` next to `=` or `-` without a space could lex as
            // another operator; keep one space at least on the right.
            let s2 = if s2.is_empty() { " " } else { s2 };
            let s1 = if s1.is_empty() { " " } else { s1 };
            return format!("{a}{s1}{op}{s2}{b}");
        }
        self.arith(depth)
    }

    pub fn arith(&mut self, depth: u32) -> String {
        if depth > 0 && self.rng.chance(30) {
            let n = 2 + self.rng.below(2);
            let mut s = self.term(depth - 1);
            for _ in 1..n {
                let op = *self.rng.pick(&["+", "-"]);
                let t = self.term(depth - 1);
                // `a - -b`: keep a space so `- -` does not touch.
                s = format!("{s} {op} {t}");
            }
            return s;
        }
        self.term(depth)
    }

    fn term(&mut self, depth: u32) -> String {
        if depth > 0 && self.rng.chance(25) {
            let op = *self.rng.pick(&["*", "/", "mod"]);
            let a = self.unary(depth - 1);
            let b = self.unary(depth - 1);
            return format!("{a} {op} {b}");
        }
        self.unary(depth)
    }

    fn unary(&mut self, depth: u32) -> String {
        if depth > 0 && self.rng.chance(12) {
            let sp = if self.rng.chance(50) { "" } else { " " };
            return format!("-{sp}{}", self.unary(depth - 1));
        }
        self.postfix(depth)
    }

    fn postfix(&mut self, depth: u32) -> String {
        let mut p = self.primary(depth);
        if depth > 0 && self.rng.chance(10) {
            p = format!("{p}.{}", self.name());
        }
        p
    }

    fn primary(&mut self, depth: u32) -> String {
        let choice = if depth == 0 {
            self.rng.below(3)
        } else {
            self.rng.below(7)
        };
        match choice {
            0 => self.int(),
            1 => (*self.rng.pick(&["true", "false", "players"])).to_owned(),
            2 => self.name(),
            3 | 4 => {
                // call
                let callee = self.name();
                let n = 1 + self.rng.below(3);
                let open = self.in_paren();
                let args = self.list(n, |g| g.expr(depth - 1));
                let close = if self.rng.chance(5) { "," } else { "" };
                format!("{callee}({open}{args}{close})")
            }
            5 => {
                let callee = *self.rng.pick(&["all", "any", "sum", "count"]);
                let body = self.expr(depth - 1);
                let var = self.name();
                let over = self.set_expr(depth - 1);
                let open = self.in_paren();
                format!("{callee}({open}{body} for {var} in {over})")
            }
            _ => {
                let open = self.in_paren();
                let e = self.expr(depth - 1);
                let close = self.in_paren();
                format!("({open}{e}{close})")
            }
        }
    }

    fn set_expr(&mut self, depth: u32) -> String {
        if self.rng.chance(40) {
            format!("{} to {}", self.arith(depth), self.arith(depth))
        } else {
            self.arith(depth)
        }
    }

    fn zone_ref(&mut self, depth: u32) -> String {
        let z = self.name();
        if self.rng.chance(50) {
            let open = self.in_paren();
            format!("{z}({open}{})", self.expr(depth))
        } else {
            z
        }
    }

    fn string(&mut self) -> String {
        let parts = [
            "Nim",
            " ",
            "\\\"",
            "\\\\",
            "\\n",
            "ą",
            "🎲",
            "// not a comment",
            "x",
            "'",
            "\t",
        ];
        let n = self.rng.below(6);
        let mut s = String::from("\"");
        for _ in 0..n {
            s.push_str(self.rng.pick(&parts));
        }
        s.push('"');
        s
    }

    fn type_(&mut self) -> String {
        match self.rng.below(3) {
            0 => format!("int {} to {}", self.arith(1), self.arith(1)),
            1 => "bool".to_owned(),
            _ => self.name(),
        }
    }

    fn field(&mut self) -> String {
        let n = self.name();
        let s = self.sp();
        let t = self.type_();
        format!("{n}:{s}{t}")
    }

    /// `( fields )` with optional line breaks, comments and trailing comma.
    fn fields(&mut self) -> String {
        let n = 1 + self.rng.below(4);
        let open = self.in_paren();
        let f = self.list(n, |g| g.field());
        let close = if self.rng.chance(15) { "," } else { "" };
        format!("({open}{f}{close})")
    }

    /// `{ a, b }` for `enum` and `node`.
    fn name_list(&mut self) -> String {
        let n = 1 + self.rng.below(12);
        let open = if self.rng.chance(self.noise / 2) {
            if self.rng.chance(self.trivia) {
                format!("  //{}\n", self.inline_comment())
            } else {
                "\n".to_owned()
            }
        } else {
            " ".to_owned()
        };
        let names = self.list(n, |g| g.name());
        let close = match self.rng.below(6) {
            0 => ",\n".to_owned(),
            1 => "\n".to_owned(),
            2 => ", ".to_owned(),
            _ => " ".to_owned(),
        };
        format!("{{{open}{names}{close}}}")
    }

    fn names_after_colon(&mut self) -> String {
        let n = 1 + self.rng.below(8);
        self.list(n, |g| g.name())
    }

    // ----- trivia -----

    pub fn decorate(&mut self, mut item: Item, kind: Kind) -> Item {
        if self.rng.chance(self.trivia) {
            item.blank = 1 + self.rng.below(3);
        }
        if self.rng.chance(self.trivia) {
            for _ in 0..1 + self.rng.below(3) {
                let c = self.comment();
                item.comments.push(c);
            }
        }
        if kind == Kind::Decl && self.rng.chance(self.trivia) {
            for _ in 0..1 + self.rng.below(3) {
                item.docs.push((*self.rng.pick(DOCS)).to_owned());
            }
        }
        if self.rng.chance(self.trivia / 2) {
            for _ in 0..1 + self.rng.below(2) {
                let id = self.next_assume;
                self.next_assume += 1;
                let text = self.string();
                // Exactly one space between the parts (section 3.5).
                item.assumes.push(format!("@assume A{id} {text}"));
            }
        }
        if self.rng.chance(self.trivia) {
            item.trailing = Some(self.inline_comment());
        }
        if let Body::Block { end_comments, .. } = &mut item.body
            && self.rng.chance(self.trivia)
        {
            for _ in 0..1 + self.rng.below(2) {
                end_comments.push((*self.rng.pick(&self.comments)).to_owned());
            }
        }
        if matches!(item.body, Body::Block { .. } | Body::If { .. })
            && self.rng.chance(self.trivia / 2)
        {
            item.after_close = Some(self.inline_comment());
        }
        item
    }

    // ----- statements (section 4.3) -----

    pub fn statements(&mut self, depth: u32) -> Vec<Item> {
        let n = self.rng.below(4);
        (0..n).map(|_| self.statement(depth)).collect()
    }

    fn statement(&mut self, depth: u32) -> Item {
        let choice = if depth == 0 {
            self.rng.below(6)
        } else {
            self.rng.below(8)
        };
        let item = match choice {
            0 => {
                let amount = if self.rng.chance(30) {
                    "all".to_owned()
                } else {
                    self.arith(1)
                };
                let from = self.zone_ref(1);
                let bottom = if self.rng.chance(30) {
                    "bottom of "
                } else {
                    ""
                };
                let to = self.zone_ref(1);
                Item::line(format!("move {amount} from {from} to {bottom}{to}"))
            }
            1 => {
                let amount = if self.rng.chance(30) {
                    "all".to_owned()
                } else {
                    self.arith(1)
                };
                let from = self.zone_ref(1);
                let to = self.name();
                Item::line(format!("deal {amount} from {from} to {to}"))
            }
            2 => Item::line(format!("shuffle {}", self.zone_ref(1))),
            3 => {
                let n = self.name();
                let s = self.sp();
                if self.rng.chance(30) {
                    let a = self.arith(1);
                    let b = self.arith(1);
                    Item::line(format!("let {n}{s}={s}roll {a} to {b}"))
                } else {
                    let e = self.expr(2);
                    Item::line(format!("let {n} ={s}{e}"))
                }
            }
            4 | 5 => {
                let target = self.zone_ref(1);
                let op = *self.rng.pick(&["=", "+=", "-="]);
                let e = self.expr(2);
                Item::line(format!("{target} {op} {e}"))
            }
            6 => {
                let n = 1 + self.rng.below(3);
                let mut branches = vec![];
                for _ in 0..n {
                    let c = self.expr(2);
                    let body = self.statements(depth - 1);
                    let ends = self.end_comments();
                    branches.push((c, body, ends));
                }
                let otherwise = if self.rng.chance(50) {
                    let body = self.statements(depth - 1);
                    let ends = self.end_comments();
                    Some((body, ends))
                } else {
                    None
                };
                Item {
                    body: Body::If {
                        branches,
                        otherwise,
                    },
                    ..Item::line(String::new())
                }
            }
            _ => {
                let var = self.name();
                let over = self.set_expr(1);
                let body = self.statements(depth - 1);
                Item::block(format!("for {var} in {over}"), body)
            }
        };
        self.decorate(item, Kind::Other)
    }

    fn end_comments(&mut self) -> Vec<String> {
        if self.rng.chance(self.trivia) {
            (0..1 + self.rng.below(2)).map(|_| self.comment()).collect()
        } else {
            vec![]
        }
    }

    fn prop(&mut self, key: &str, value: String) -> Item {
        let s = self.sp();
        let item = Item::line(format!("{key}:{s}{value}"));
        self.decorate(item, Kind::Other)
    }

    fn sub_block(&mut self, head: &str, items: Vec<Item>) -> Item {
        let item = Item::block(head.to_owned(), items);
        self.decorate(item, Kind::Other)
    }

    // ----- sections (section 4.2) -----

    pub fn file(&mut self) -> String {
        let mut sections: Vec<Item> = vec![];
        if self.rng.chance(70) {
            let title = self.string();
            let t = self.prop("title", title);
            let name = self.name();
            let mut g = Item::block(format!("game {name}"), vec![t]);
            g = self.decorate(g, Kind::Decl);
            sections.push(g);
        }
        if self.rng.chance(50) {
            let n = 1 + self.rng.below(3);
            let items = (0..n)
                .map(|_| {
                    let name = self.name();
                    let s = self.sp();
                    let text = if self.rng.chance(60) {
                        let lo = self.signed_int();
                        let hi = self.signed_int();
                        let d = self.signed_int();
                        format!("param {name}:{s}int {lo} to {hi}{s}={s}{d}")
                    } else {
                        let b = *self.rng.pick(&["true", "false"]);
                        format!("param {name}: bool = {b}")
                    };
                    self.decorate(Item::line(text), Kind::Decl)
                })
                .collect();
            sections.push(self.section("params", items));
        }
        if self.rng.chance(70) {
            let a = self.int();
            let text = match self.rng.below(3) {
                0 => a,
                1 => format!("{a} to {}", self.int()),
                _ => format!("{a} to {a}"),
            };
            let p = self.prop("count", text);
            sections.push(self.section("players", vec![p]));
        }
        if self.rng.chance(60) {
            let n = 1 + self.rng.below(4);
            let items = (0..n).map(|_| self.component()).collect();
            sections.push(self.section("components", items));
        }
        if self.rng.chance(30) {
            let n = 1 + self.rng.below(2);
            let items = (0..n).map(|_| self.board_decl()).collect();
            sections.push(self.section("board", items));
        }
        if self.rng.chance(60) {
            let n = 1 + self.rng.below(3);
            let items = (0..n)
                .map(|_| {
                    let name = self.name();
                    let per = if self.rng.chance(40) {
                        format!(" per {}", self.name())
                    } else {
                        String::new()
                    };
                    let v = (*self.rng.pick(&["public", "owner", "hidden", "x"])).to_owned();
                    let mut props = vec![self.prop("visibility", v)];
                    if self.rng.chance(50) {
                        let b = (*self.rng.pick(&["true", "false"])).to_owned();
                        props.push(self.prop("ordered", b));
                    }
                    let item = Item::block(format!("zone {name}{per}"), props);
                    self.decorate(item, Kind::Decl)
                })
                .collect();
            sections.push(self.section("zones", items));
        }
        if self.rng.chance(50) {
            let items = self.statements(2);
            sections.push(self.section("setup", items));
        }
        if self.rng.chance(60) {
            let o = (*self.rng.pick(&["seats", "x"])).to_owned();
            let mut items = vec![self.prop("order", o)];
            for _ in 0..1 + self.rng.below(2) {
                let name = self.name();
                let names = self.names_after_colon();
                let c = self.prop("choose", names);
                let item = Item::block(format!("step {name}"), vec![c]);
                items.push(self.decorate(item, Kind::Decl));
            }
            sections.push(self.section("turn", items));
        }
        if self.rng.chance(60) {
            let n = 1 + self.rng.below(3);
            let items = (0..n).map(|_| self.action()).collect();
            sections.push(self.section("actions", items));
        }
        if self.rng.chance(30) {
            let n = 1 + self.rng.below(2);
            let items = (0..n)
                .map(|_| {
                    let name = self.name();
                    let per = if self.rng.chance(40) {
                        format!(" per {}", self.name())
                    } else {
                        String::new()
                    };
                    let z = self.zone_ref(1);
                    let mut props = vec![self.prop("on", format!("emptied({z})"))];
                    if self.rng.chance(50) {
                        let e = self.expr(2);
                        props.push(self.prop("when", e));
                    }
                    let body = self.statements(1);
                    props.push(self.sub_block("effect", body));
                    let item = Item::block(format!("trigger {name}{per}"), props);
                    self.decorate(item, Kind::Decl)
                })
                .collect();
            sections.push(self.section("triggers", items));
        }
        if self.rng.chance(50) {
            let n = 1 + self.rng.below(2);
            let items = (0..n)
                .map(|_| {
                    let name = self.name();
                    let per = if self.rng.chance(40) {
                        format!(" per {}", self.name())
                    } else {
                        String::new()
                    };
                    let e = self.expr(3);
                    let w = self.prop("when", e);
                    let outcome = match self.rng.below(4) {
                        0 => "draw".to_owned(),
                        1 => "by_score".to_owned(),
                        2 => format!("win({})", self.expr(1)),
                        _ => {
                            let open = self.in_paren();
                            format!("lose({open}{})", self.expr(1))
                        }
                    };
                    let o = self.prop("outcome", outcome);
                    let item = Item::block(format!("condition {name}{per}"), vec![w, o]);
                    self.decorate(item, Kind::Decl)
                })
                .collect();
            sections.push(self.section("end", items));
        }
        if self.rng.chance(30) {
            let mut items = vec![];
            if self.rng.chance(60) {
                let body = self.statements(1);
                items.push(self.sub_block("final", body));
            }
            let names = self.names_after_colon();
            items.push(self.prop("rank_by", names));
            sections.push(self.section("scoring", items));
        }
        if self.rng.chance(50) {
            let n = 1 + self.rng.below(3);
            let items = (0..n)
                .map(|_| {
                    let name = self.name();
                    let s = self.sp();
                    let e = self.expr(4);
                    self.decorate(Item::line(format!("invariant {name}:{s}{e}")), Kind::Decl)
                })
                .collect();
            sections.push(self.section("invariants", items));
        }
        if self.rng.chance(40) {
            let n = 1 + self.rng.below(3);
            let items = (0..n)
                .map(|_| {
                    let name = self.name();
                    let g = self.goal();
                    self.decorate(Item::line(format!("goal {name}: {g}")), Kind::Decl)
                })
                .collect();
            sections.push(self.section("goals", items));
        }

        // Layout.
        let mut out = String::new();
        if self.rng.chance(10) {
            out.push('\u{feff}');
        }
        for _ in 0..self.rng.below(3) {
            if self.rng.chance(self.trivia) {
                out.push_str(&format!("//{}\n", self.comment()));
            }
            if self.rng.chance(30) {
                out.push('\n');
            }
        }
        out.push_str("dsl");
        out.push_str(self.rng.pick(&[" ", "  ", "\t"]));
        out.push('0');
        if self.rng.chance(self.trivia) {
            out.push_str(&format!("  //{}", self.inline_comment()));
        }
        out.push('\n');
        let indent = *self.rng.pick(&["  ", "    ", "\t", " ", ""]);
        for s in &sections {
            // Sections need a line break between them; the blank line is
            // optional.
            if self.rng.chance(70) {
                out.push('\n');
            }
            self.render(s, 0, indent, &mut out);
        }
        if self.rng.chance(self.trivia) {
            if self.rng.chance(50) {
                out.push('\n');
            }
            out.push_str(&format!("//{}", self.comment()));
            if self.rng.chance(80) {
                out.push('\n');
            }
        }
        if self.rng.chance(20) {
            out.push_str("\n\n");
        }
        out
    }

    fn section(&mut self, key: &str, items: Vec<Item>) -> Item {
        let mut s = Item::block(key.to_owned(), items);
        // Comments, `@assume` and a trailing comment on a section header.
        if self.rng.chance(self.trivia) {
            s.comments.push(self.comment());
        }
        if self.rng.chance(self.trivia / 3) {
            let id = self.next_assume;
            self.next_assume += 1;
            s.assumes.push(format!("@assume A{id} \"section\""));
        }
        if self.rng.chance(self.trivia) {
            s.trailing = Some(self.inline_comment());
        }
        if let Body::Block { end_comments, .. } = &mut s.body
            && self.rng.chance(self.trivia)
        {
            end_comments.push((*self.rng.pick(&self.comments)).to_owned());
        }
        if self.rng.chance(self.trivia / 2) {
            s.after_close = Some(self.inline_comment());
        }
        s
    }

    fn component(&mut self) -> Item {
        let name = self.name();
        let item = match self.rng.below(4) {
            0 => {
                let l = self.name_list();
                Item::line(format!("enum {name} {l}"))
            }
            1 => {
                let mut props = vec![];
                if self.rng.chance(60) {
                    let e = self.arith(2);
                    props.push(self.prop("copies", e));
                }
                let z = self.zone_ref(1);
                props.push(self.prop("start", z));
                Item::block(format!("token {name}"), props)
            }
            2 => {
                let f = self.fields();
                let mut props = vec![];
                if self.rng.chance(40) {
                    let e = self.arith(2);
                    props.push(self.prop("copies", e));
                }
                let z = self.zone_ref(1);
                props.push(self.prop("start", z));
                Item::block(format!("card {name}{f}"), props)
            }
            _ => {
                let per = if self.rng.chance(40) {
                    format!(" per {}", self.name())
                } else {
                    String::new()
                };
                let a = self.arith(1);
                let b = self.arith(1);
                let d = self.arith(1);
                let s = self.sp();
                Item::line(format!("counter {name}{per}:{s}int {a} to {b}{s}={s}{d}"))
            }
        };
        self.decorate(item, Kind::Decl)
    }

    fn board_decl(&mut self) -> Item {
        let name = self.name();
        let item = if self.rng.chance(50) {
            let mut items = vec![];
            for _ in 0..1 + self.rng.below(2) {
                let n = self.name();
                let l = self.name_list();
                items.push(self.decorate(Item::line(format!("node {n} {l}")), Kind::Decl));
            }
            for _ in 0..self.rng.below(2) {
                let e = self.name();
                let mut rows = vec![];
                for _ in 0..1 + self.rng.below(2) {
                    let r = self.name();
                    let a = self.name();
                    let b = self.name();
                    let c = self.comma();
                    rows.push(self.decorate(Item::line(format!("{r}: {a}{c}{b}")), Kind::Decl));
                }
                let item = Item::block(format!("edge {e}"), rows);
                items.push(self.decorate(item, Kind::Decl));
            }
            Item::block(format!("graph {name}"), items)
        } else {
            let cell = self.name();
            let c = self.decorate(Item::line(format!("cell {cell}")), Kind::Other);
            let w = self.arith(1);
            let h = self.arith(1);
            let w = self.prop("width", w);
            let h = self.prop("height", h);
            Item::block(format!("grid {name}"), vec![c, w, h])
        };
        self.decorate(item, Kind::Decl)
    }

    fn action(&mut self) -> Item {
        let name = self.name();
        let params = if self.rng.chance(60) {
            self.fields()
        } else {
            String::new()
        };
        let mut items = vec![];
        if self.rng.chance(60) {
            let n = self.rng.below(3);
            let conds = (0..n)
                .map(|_| {
                    let e = self.expr(3);
                    self.decorate(Item::line(e), Kind::Other)
                })
                .collect();
            items.push(self.sub_block("require", conds));
        }
        if self.rng.chance(30) {
            let body = self.statements(1);
            items.push(self.sub_block("cost", body));
        }
        if self.rng.chance(80) {
            let body = self.statements(2);
            items.push(self.sub_block("effect", body));
        }
        let item = Item::block(format!("action {name}{params}"), items);
        self.decorate(item, Kind::Decl)
    }

    fn goal_value(&mut self) -> String {
        let i = self.int();
        let unit = *self.rng.pick(&["", "", "%", "pp"]);
        let minus = if self.rng.chance(20) { "-" } else { "" };
        format!("{minus}{i}{unit}")
    }

    fn goal(&mut self) -> String {
        let metric = self.name();
        let metric = if self.rng.chance(60) {
            let n = 1 + self.rng.below(3);
            let args = self.list(n, |g| match g.rng.below(3) {
                0 => g.name(),
                1 => {
                    let k = g.name();
                    let v = if g.rng.chance(50) {
                        g.goal_value()
                    } else {
                        g.name()
                    };
                    format!("{k}: {v}")
                }
                _ => g.goal_value(),
            });
            format!("{metric}({args})")
        } else {
            metric
        };
        if self.rng.chance(30) {
            let a = self.goal_value();
            let b = self.goal_value();
            format!("{metric} in {a} to {b}")
        } else {
            let op = *self.rng.pick(&["==", "!=", "<", "<=", ">", ">="]);
            let v = self.goal_value();
            format!("{metric} {op} {v}")
        }
    }

    // ----- layout -----

    fn ind(level: usize, unit: &str) -> String {
        unit.repeat(level)
    }

    fn render_prefix(&mut self, item: &Item, level: usize, unit: &str, out: &mut String) {
        for _ in 0..item.blank {
            out.push('\n');
        }
        let pad = Self::ind(level, unit);
        for c in &item.comments {
            out.push_str(&format!("{pad}//{c}\n"));
            if self.rng.chance(10) {
                // A blank line between the comments and the item.
                out.push('\n');
            }
        }
        for d in &item.docs {
            out.push_str(&format!("{pad}///{d}\n"));
        }
        for a in &item.assumes {
            out.push_str(&format!("{pad}{a}\n"));
        }
    }

    /// The item on one line, when it can be: no prefix, no comments, no line
    /// break anywhere inside.
    fn one_line(&mut self, item: &Item) -> Option<String> {
        if item.has_prefix() || item.trailing.is_some() || item.after_close.is_some() {
            return None;
        }
        match &item.body {
            Body::Line(t) if !t.contains('\n') && !t.contains("//") => Some(t.clone()),
            Body::Line(_) => None,
            Body::Block {
                head,
                items,
                end_comments,
                ..
            } => {
                if items.len() != 1 || !end_comments.is_empty() {
                    return None;
                }
                let inner = self.one_line(&items[0])?;
                let s1 = self.sp();
                let s2 = self.sp();
                Some(format!("{head}{s1}{{{s2}{inner}{s2}}}"))
            }
            Body::If { .. } => None,
        }
    }

    pub fn render(&mut self, item: &Item, level: usize, unit: &str, out: &mut String) {
        self.render_prefix(item, level, unit, out);
        let pad = Self::ind(level, unit);
        let trailing = |out: &mut String, t: &Option<String>| {
            if let Some(c) = t {
                out.push_str(&format!("  //{c}"));
            }
        };
        match &item.body {
            Body::Line(t) => {
                out.push_str(&pad);
                out.push_str(t);
                trailing(out, &item.trailing);
                out.push('\n');
            }
            Body::Block {
                head,
                items,
                end_comments,
                may_one_line,
            } => {
                if *may_one_line && items.len() == 1 && self.rng.chance(40) {
                    // Try the one-line form `head { item }` (section 4.1).
                    let inner_ok = self.one_line(&items[0]);
                    if let (Some(inner), true) = (inner_ok, end_comments.is_empty()) {
                        let s1 = self.sp();
                        let s2 = self.sp();
                        out.push_str(&format!("{pad}{head}{s1}{{{s2}{inner}{s2}}}"));
                        trailing(out, &item.trailing);
                        out.push('\n');
                        return;
                    }
                }
                let s1 = self.sp();
                out.push_str(&format!("{pad}{head}{s1}{{"));
                trailing(out, &item.trailing);
                out.push('\n');
                if self.rng.chance(20) {
                    out.push('\n');
                }
                for (i, it) in items.iter().enumerate() {
                    // The first item never needs its blank lines, but they
                    // are harmless: keep them.
                    let _ = i;
                    self.render(it, level + 1, unit, out);
                }
                for c in end_comments {
                    if self.rng.chance(20) {
                        out.push('\n');
                    }
                    out.push_str(&format!("{}//{c}\n", Self::ind(level + 1, unit)));
                }
                if self.rng.chance(20) {
                    out.push('\n');
                }
                out.push_str(&format!("{pad}}}"));
                trailing(out, &item.after_close);
                out.push('\n');
            }
            Body::If {
                branches,
                otherwise,
            } => {
                for (i, (cond, body, ends)) in branches.iter().enumerate() {
                    if i == 0 {
                        out.push_str(&format!("{pad}if {cond} {{"));
                        trailing(out, &item.trailing);
                    } else {
                        out.push_str(&format!("{pad}}} else if {cond} {{"));
                        if self.rng.chance(self.trivia) {
                            out.push_str(&format!("  //{}", self.inline_comment()));
                        }
                    }
                    out.push('\n');
                    for it in body {
                        self.render(it, level + 1, unit, out);
                    }
                    for c in ends {
                        out.push_str(&format!("{}//{c}\n", Self::ind(level + 1, unit)));
                    }
                }
                if let Some((body, ends)) = otherwise {
                    out.push_str(&format!(
                        "{pad}}}{}else{}{{",
                        self.sp_nonempty(),
                        self.sp_nonempty()
                    ));
                    if self.rng.chance(self.trivia) {
                        out.push_str(&format!("  //{}", self.inline_comment()));
                    }
                    out.push('\n');
                    for it in body {
                        self.render(it, level + 1, unit, out);
                    }
                    for c in ends {
                        out.push_str(&format!("{}//{c}\n", Self::ind(level + 1, unit)));
                    }
                }
                out.push_str(&format!("{pad}}}"));
                trailing(out, &item.after_close);
                out.push('\n');
            }
        }
    }

    fn sp_nonempty(&mut self) -> &'static str {
        if self.rng.chance(self.noise) {
            self.rng.pick(&["  ", "\t"])
        } else {
            " "
        }
    }
}

/// `1234567` -> `1_234_567`, the canonical spelling of section 3.10.
pub fn group(digits: &str) -> String {
    let n = digits.len();
    let mut s = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (n - i).is_multiple_of(3) {
            s.push('_');
        }
        s.push(ch);
    }
    s
}

/// A random file from `seed` with the clean comment texts.
pub fn file(seed: u64) -> String {
    Gen::new(seed).file()
}
