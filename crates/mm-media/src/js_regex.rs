//! ECMAScript non-Unicode RegExp and GetSubstitution over UTF-16 code units.
//!
//! Match continuations and backtracking live on the heap, including repetitions.
//! Lookarounds are atomic and run their own continuation in the specified direction.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

/// Matcher steps one batch request may spend across every value and rule it evaluates.
pub(crate) const BATCH_MAX_STEPS: u64 = 400_000_000;
/// Wall-clock ceiling of one batch request, checked every [`DEADLINE_CHECK_INTERVAL`] steps.
pub(crate) const BATCH_DEADLINE: Duration = Duration::from_secs(30);
const DEADLINE_CHECK_INTERVAL: u64 = 4096;
pub(crate) const STEP_LIMIT_ERROR: &str = "Find/Replace exceeded its work limit";
pub(crate) const DEADLINE_ERROR: &str = "Find/Replace exceeded its time limit";
pub(crate) const CANCELLED_ERROR: &str = "Find/Replace was cancelled";

#[derive(Clone, Copy)]
struct Flags {
    ignore_case: bool,
    multiline: bool,
    dot_all: bool,
}

enum Expr {
    Sequence(Vec<Expr>),
    Alternative(Vec<Expr>),
    Unit(u16, bool),
    Class(Box<[u64; 1024]>, bool, bool),
    Dot(bool),
    Start(bool),
    End(bool),
    Boundary(bool),
    Capture(usize, Box<Expr>),
    Backref(usize, bool),
    NamedBackref(String, bool),
    Look(Box<Expr>, bool, bool),
    Repeat {
        atom: Box<Expr>,
        min: usize,
        max: usize,
        lazy: bool,
        captures: Range<usize>,
    },
}

/// Non-u Canonicalize deliberately does not use Unicode simple case folding.
pub(crate) fn canonicalize(unit: u16) -> u16 {
    if unit < 128 {
        return if (b'a' as u16..=b'z' as u16).contains(&unit) {
            unit - 32
        } else {
            unit
        };
    }
    let Some(ch) = char::from_u32(u32::from(unit)) else {
        return unit;
    };
    let mut upper = ch.to_uppercase();
    let Some(first) = upper.next().map(u32::from) else {
        return unit;
    };
    if upper.next().is_some() || !(128..=0xffff).contains(&first) {
        unit
    } else {
        first as u16
    }
}

// Unicode 17/18 additions to the locked regex crate's Unicode 16 identifier tables.
// Verified against Node v26.13.1 / ICU 79.1 for every code point.
pub(crate) fn identifier_character(ch: char, first: bool) -> bool {
    let additional_start = matches!(ch,
            '\u{558}'
            | '\u{58b}'..='\u{58c}'
            | '\u{88f}'
            | '\u{c5c}'
            | '\u{cdc}'
            | '\u{208f}'
            | '\u{209d}'..='\u{209f}'
            | '\u{a7ce}'..='\u{a7cf}'
            | '\u{a7d2}'
            | '\u{a7d4}'
            | '\u{a7dd}'
            | '\u{a7e2}'
            | '\u{a7f1}'
            | '\u{ab6c}'..='\u{ab6d}'
            | '\u{107bb}'..='\u{107bf}'
            | '\u{10940}'..='\u{10959}'
            | '\u{10ec5}'..='\u{10ec7}'
            | '\u{10ed9}'..='\u{10eee}'
            | '\u{11b0a}'
            | '\u{11db0}'..='\u{11ddb}'
            | '\u{11df1}'
            | '\u{1246f}'
            | '\u{12475}'..='\u{1247f}'
            | '\u{12550}'..='\u{12686}'
            | '\u{16ea0}'..='\u{16eb8}'
            | '\u{16ebb}'..='\u{16ed3}'
            | '\u{16ff2}'..='\u{16ff6}'
            | '\u{187f8}'..='\u{187ff}'
            | '\u{18cd6}'..='\u{18cda}'
            | '\u{18d09}'..='\u{18d20}'
            | '\u{18d80}'..='\u{18df2}'
            | '\u{18e00}'..='\u{19191}'
            | '\u{191a0}'..='\u{191d2}'
            | '\u{1b123}'..='\u{1b128}'
            | '\u{1b168}'
            | '\u{1d6a6}'
            | '\u{1df1f}'..='\u{1df24}'
            | '\u{1df2b}'..='\u{1df81}'
            | '\u{1df90}'..='\u{1df96}'
            | '\u{1dfcd}'..='\u{1dfff}'
            | '\u{1e6c0}'..='\u{1e6de}'
            | '\u{1e6e0}'..='\u{1e6e2}'
            | '\u{1e6e4}'..='\u{1e6e5}'
            | '\u{1e6e7}'..='\u{1e6ed}'
            | '\u{1e6f0}'..='\u{1e6f4}'
            | '\u{1e6fe}'..='\u{1e6ff}'
            | '\u{2b73a}'..='\u{2b73f}'
            | '\u{2b81e}'
            | '\u{2cea2}'..='\u{2cead}'
            | '\u{323b0}'..='\u{33479}'
            | '\u{3d000}'..='\u{3fc3f}');
    let additional_continue = !first
        && matches!(ch,
            '\u{5c8}'..='\u{5c9}'
            | '\u{b53}'..='\u{b54}'
            | '\u{1acf}'..='\u{1af0}'
            | '\u{10ecb}'..='\u{10ecf}'
            | '\u{10ef0}'..='\u{10efb}'
            | '\u{11b60}'..='\u{11b67}'
            | '\u{11de0}'..='\u{11de9}'
            | '\u{11df0}'
            | '\u{1d127}'..='\u{1d128}'
            | '\u{1d250}'..='\u{1d252}'
            | '\u{1d25b}'..='\u{1d25c}'
            | '\u{1d25f}'
            | '\u{1d280}'..='\u{1d281}'
            | '\u{1e6e3}'
            | '\u{1e6e6}'
            | '\u{1e6ee}'..='\u{1e6ef}'
            | '\u{1e6f5}');
    if ch == '$'
        || ch == '_'
        || additional_start
        || additional_continue
        || !first && matches!(ch, '\u{200c}' | '\u{200d}')
    {
        return true;
    }
    static START: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\A\p{ID_Start}\z").expect("valid Unicode class"));
    static CONTINUE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\A\p{ID_Continue}\z").expect("valid Unicode class"));
    let property = if first { &*START } else { &*CONTINUE };
    property.is_match(ch.encode_utf8(&mut [0; 4]))
}

fn line_terminator(unit: u16) -> bool {
    matches!(unit, 0x0a | 0x0d | 0x2028 | 0x2029)
}

fn word(unit: u16) -> bool {
    matches!(unit, 0x30..=0x39 | 0x41..=0x5a | 0x5f | 0x61..=0x7a)
}

fn space(unit: u16) -> bool {
    matches!(unit, 0x09..=0x0d | 0x20 | 0xa0 | 0x1680 | 0x2000..=0x200a
        | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000 | 0xfeff)
}

fn set_bit(bits: &mut [u64; 1024], unit: u16) {
    bits[usize::from(unit >> 6)] |= 1 << (unit & 63);
}

fn has_bit(bits: &[u64; 1024], unit: u16) -> bool {
    bits[usize::from(unit >> 6)] & (1 << (unit & 63)) != 0
}

struct Parser {
    source: Vec<u16>,
    pos: usize,
    captures: usize,
    total_captures: usize,
    has_names: bool,
    names: BTreeMap<String, Vec<usize>>,
    references: Vec<String>,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<u16> {
        self.source.get(self.pos).copied()
    }

    fn eat(&mut self, ch: u8) -> bool {
        if self.peek() == Some(u16::from(ch)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn error(&self, message: &str) -> String {
        format!(
            "Invalid regular expression at UTF-16 offset {}: {message}",
            self.pos
        )
    }

    fn disjunction(&mut self, flags: Flags) -> Result<(Expr, BTreeSet<String>), String> {
        self.depth += 1;
        // Bound parser/lookaround nesting before it can exhaust the native stack.
        if self.depth > 128 {
            return Err(self.error("pattern nesting is too deep"));
        }
        let mut alternatives = Vec::new();
        let mut names = BTreeSet::new();
        loop {
            let (alternative, alternative_names) = self.alternative(flags)?;
            alternatives.push(alternative);
            names.extend(alternative_names);
            if !self.eat(b'|') {
                break;
            }
        }
        self.depth -= 1;
        let expr = match <[Expr; 1]>::try_from(alternatives) {
            Ok([single]) => single,
            Err(alternatives) => Expr::Alternative(alternatives),
        };
        Ok((expr, names))
    }

    fn alternative(&mut self, flags: Flags) -> Result<(Expr, BTreeSet<String>), String> {
        let mut sequence = Vec::new();
        let mut seq_names = BTreeSet::new();
        while self.peek().is_some_and(|ch| ch != 0x29 && ch != 0x7c) {
            let capture_start = self.captures + 1;
            let (mut atom, repeatable, names) = self.atom(flags)?;
            for name in names {
                if !seq_names.insert(name) {
                    return Err(self.error("duplicate capture group name"));
                }
            }
            if let Some((min, max, lazy)) = self.quantifier()? {
                if !repeatable {
                    return Err(self.error("nothing to repeat"));
                }
                atom = Expr::Repeat {
                    atom: Box::new(atom),
                    min,
                    max,
                    lazy,
                    captures: capture_start..self.captures + 1,
                };
            }
            sequence.push(atom);
        }
        Ok((Expr::Sequence(sequence), seq_names))
    }

    fn atom(&mut self, flags: Flags) -> Result<(Expr, bool, BTreeSet<String>), String> {
        let mut names = BTreeSet::new();
        let ch = self
            .peek()
            .ok_or_else(|| self.error("unexpected end of pattern"))?;
        self.pos += 1;
        let atom = match ch {
            0x2a | 0x2b | 0x3f => return Err(self.error("nothing to repeat")),
            0x7b => {
                self.pos -= 1;
                if self.quantifier()?.is_some() {
                    return Err(self.error("nothing to repeat"));
                }
                self.pos += 1;
                Expr::Unit(ch, flags.ignore_case)
            }
            0x5e => return Ok((Expr::Start(flags.multiline), false, names)),
            0x24 => return Ok((Expr::End(flags.multiline), false, names)),
            0x2e => Expr::Dot(flags.dot_all),
            0x5b => self.class(flags)?,
            0x5c => {
                if self.eat(b'b') {
                    return Ok((Expr::Boundary(true), false, names));
                }
                if self.eat(b'B') {
                    return Ok((Expr::Boundary(false), false, names));
                }
                if self
                    .peek()
                    .is_some_and(|unit| (0x31..=0x39).contains(&unit))
                {
                    let start = self.pos;
                    let n = self.decimal();
                    if n <= self.total_captures {
                        return Ok((Expr::Backref(n, flags.ignore_case), true, names));
                    }
                    self.pos = start;
                }
                if self.has_names && self.eat(b'k') {
                    if !self.eat(b'<') {
                        return Err(self.error("invalid named reference"));
                    }
                    let name = self.group_name()?;
                    self.references.push(name.clone());
                    return Ok((Expr::NamedBackref(name, flags.ignore_case), true, names));
                }
                match self.escape(false)? {
                    ClassAtom::Unit(unit) => Expr::Unit(unit, flags.ignore_case),
                    ClassAtom::Set(kind) => self.class_from_atom(kind, flags.ignore_case),
                }
            }
            0x28 => {
                let mut inner_flags = flags;
                let mut capture = None;
                let mut group_name = None;
                let mut look = None;
                if self.eat(b'?') {
                    if self.eat(b':') {
                        // Noncapturing group.
                    } else if self.eat(b'=') {
                        look = Some((true, false));
                    } else if self.eat(b'!') {
                        look = Some((false, false));
                    } else if self.eat(b'<') {
                        if self.eat(b'=') {
                            look = Some((true, true));
                        } else if self.eat(b'!') {
                            look = Some((false, true));
                        } else {
                            let name = self.group_name()?;
                            self.captures += 1;
                            capture = Some(self.captures);
                            self.names
                                .entry(name.clone())
                                .or_default()
                                .push(self.captures);
                            group_name = Some(name);
                        }
                    } else {
                        inner_flags = self.modifiers(flags)?;
                    }
                } else {
                    self.captures += 1;
                    capture = Some(self.captures);
                }
                let (inner, inner_names) = self.disjunction(inner_flags)?;
                names = inner_names;
                if let Some(name) = group_name
                    && !names.insert(name)
                {
                    return Err(self.error("duplicate capture group name"));
                }
                let inner = Box::new(inner);
                if !self.eat(b')') {
                    return Err(self.error("unterminated group"));
                }
                if let Some((positive, backward)) = look {
                    return Ok((Expr::Look(inner, positive, backward), !backward, names));
                }
                if let Some(index) = capture {
                    Expr::Capture(index, inner)
                } else {
                    *inner
                }
            }
            _ => Expr::Unit(ch, flags.ignore_case),
        };
        Ok((atom, true, names))
    }

    fn modifiers(&mut self, mut flags: Flags) -> Result<Flags, String> {
        let mut seen = 0;
        let mut enabling = true;
        loop {
            let (bit, target) = match self.peek() {
                Some(0x69) => (1, &mut flags.ignore_case),
                Some(0x6d) => (2, &mut flags.multiline),
                Some(0x73) => (4, &mut flags.dot_all),
                Some(0x2d) if enabling => {
                    enabling = false;
                    self.pos += 1;
                    continue;
                }
                Some(0x3a) if seen != 0 => {
                    self.pos += 1;
                    return Ok(flags);
                }
                _ => return Err(self.error("invalid group modifiers")),
            };
            if seen & bit != 0 {
                return Err(self.error("repeated group modifier"));
            }
            seen |= bit;
            *target = enabling;
            self.pos += 1;
        }
    }

    fn group_name(&mut self) -> Result<String, String> {
        let mut units = Vec::new();
        while let Some(next) = self.peek().filter(|&ch| ch != 0x3e) {
            if self.eat(b'\\') {
                if !self.eat(b'u') {
                    return Err(self.error("invalid capture group name escape"));
                }
                if self.eat(b'{') {
                    let mut cp = 0u32;
                    let start = self.pos;
                    while let Some(digit) = self.peek().and_then(hex) {
                        cp = cp.saturating_mul(16).saturating_add(u32::from(digit));
                        self.pos += 1;
                    }
                    if self.pos == start || !self.eat(b'}') {
                        return Err(self.error("invalid capture group name escape"));
                    }
                    let ch = char::from_u32(cp)
                        .ok_or_else(|| self.error("invalid capture group name code point"))?;
                    units.extend(ch.encode_utf16(&mut [0; 2]).iter().copied());
                } else {
                    let unit = self
                        .hex_escape(4)
                        .ok_or_else(|| self.error("invalid capture group name escape"))?;
                    units.push(unit);
                }
            } else {
                units.push(next);
                self.pos += 1;
            }
        }
        if !self.eat(b'>') {
            return Err(self.error("unterminated capture group name"));
        }
        let name =
            String::from_utf16(&units).map_err(|_| self.error("invalid capture group name"))?;
        if name.is_empty()
            || !name
                .chars()
                .enumerate()
                .all(|(index, ch)| identifier_character(ch, index == 0))
        {
            return Err(self.error("invalid capture group name"));
        }
        Ok(name)
    }

    fn decimal(&mut self) -> usize {
        let mut value = 0usize;
        while let Some(ch @ 0x30..=0x39) = self.peek() {
            value = value
                .saturating_mul(10)
                .saturating_add(usize::from(ch - 0x30));
            self.pos += 1;
        }
        value
    }

    fn quantifier(&mut self) -> Result<Option<(usize, usize, bool)>, String> {
        let bounds = match self.peek() {
            Some(0x2a) => {
                self.pos += 1;
                (0, usize::MAX)
            }
            Some(0x2b) => {
                self.pos += 1;
                (1, usize::MAX)
            }
            Some(0x3f) => {
                self.pos += 1;
                (0, 1)
            }
            Some(0x7b) => {
                let start = self.pos;
                self.pos += 1;
                let low_start = self.pos;
                // V8 saturates finite repeat bounds at its signed 32-bit counter limit.
                let min = self.decimal().min(i32::MAX as usize);
                if low_start == self.pos {
                    self.pos = start;
                    return Ok(None);
                }
                let max = if self.eat(b',') {
                    let high_start = self.pos;
                    let value = self.decimal().min(i32::MAX as usize);
                    if high_start == self.pos {
                        usize::MAX
                    } else {
                        value
                    }
                } else {
                    min
                };
                if !self.eat(b'}') {
                    self.pos = start;
                    return Ok(None);
                }
                if min > max {
                    return Err(self.error("quantifier range is out of order"));
                }
                (min, max)
            }
            _ => return Ok(None),
        };
        Ok(Some((bounds.0, bounds.1, self.eat(b'?'))))
    }

    fn hex_escape(&mut self, count: usize) -> Option<u16> {
        let digits = self.source.get(self.pos..self.pos + count)?;
        let mut unit = 0;
        for &digit in digits {
            unit = unit * 16 + hex(digit)?;
        }
        self.pos += count;
        Some(unit)
    }

    fn escape(&mut self, in_class: bool) -> Result<ClassAtom, String> {
        let ch = self
            .peek()
            .ok_or_else(|| self.error("trailing backslash"))?;
        self.pos += 1;
        let unit = match ch {
            0x64 | 0x44 | 0x77 | 0x57 | 0x73 | 0x53 => return Ok(ClassAtom::Set(ch)),
            0x62 if in_class => 8,
            0x74 => 9,
            0x6e => 10,
            0x76 => 11,
            0x66 => 12,
            0x72 => 13,
            0x63 => {
                if let Some(next) = self.peek()
                    && (matches!(next, 0x41..=0x5a | 0x61..=0x7a)
                        || in_class && matches!(next, 0x30..=0x39 | 0x5f))
                {
                    self.pos += 1;
                    next % 32
                } else {
                    // Annex B keeps the backslash and reparses the c as a separate atom.
                    self.pos -= 1;
                    0x5c
                }
            }
            0x78 => self.hex_escape(2).unwrap_or(ch),
            0x75 => self.hex_escape(4).unwrap_or(ch),
            0x30..=0x37 => {
                let mut value = ch - 0x30;
                let limit = if ch <= 0x33 { 2 } else { 1 };
                for _ in 0..limit {
                    if let Some(next @ 0x30..=0x37) = self.peek() {
                        value = value * 8 + next - 0x30;
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                value
            }
            _ => ch,
        };
        Ok(ClassAtom::Unit(unit))
    }

    fn class_atom(&mut self) -> Result<ClassAtom, String> {
        if self.eat(b'\\') {
            self.escape(true)
        } else {
            let unit = self
                .peek()
                .ok_or_else(|| self.error("unterminated class"))?;
            self.pos += 1;
            Ok(ClassAtom::Unit(unit))
        }
    }

    fn add_class_atom(bits: &mut [u64; 1024], atom: ClassAtom, ignore_case: bool) {
        match atom {
            ClassAtom::Unit(unit) => set_bit(
                bits,
                if ignore_case {
                    canonicalize(unit)
                } else {
                    unit
                },
            ),
            ClassAtom::Set(kind) => {
                for unit in 0..=u16::MAX {
                    let found = match kind | 0x20 {
                        0x64 => (0x30..=0x39).contains(&unit),
                        0x77 => word(unit),
                        _ => space(unit),
                    };
                    if found == (kind & 0x20 != 0) {
                        set_bit(
                            bits,
                            if ignore_case {
                                canonicalize(unit)
                            } else {
                                unit
                            },
                        );
                    }
                }
            }
        }
    }

    fn class_from_atom(&self, kind: u16, ignore_case: bool) -> Expr {
        let mut bits = Box::new([0; 1024]);
        Self::add_class_atom(&mut bits, ClassAtom::Set(kind), ignore_case);
        Expr::Class(bits, false, ignore_case)
    }

    fn class(&mut self, flags: Flags) -> Result<Expr, String> {
        let invert = self.eat(b'^');
        let mut bits = Box::new([0; 1024]);
        loop {
            if self.eat(b']') {
                break;
            }
            if self.peek().is_none() {
                return Err(self.error("unterminated class"));
            }
            let left = self.class_atom()?;
            if self.peek() == Some(0x2d) && self.source.get(self.pos + 1) != Some(&0x5d) {
                self.pos += 1;
                let right = self.class_atom()?;
                if let (ClassAtom::Unit(start), ClassAtom::Unit(end)) = (left, right) {
                    if start > end {
                        return Err(self.error("class range is out of order"));
                    }
                    for unit in start..=end {
                        Self::add_class_atom(&mut bits, ClassAtom::Unit(unit), flags.ignore_case);
                    }
                } else {
                    for atom in [left, ClassAtom::Unit(0x2d), right] {
                        Self::add_class_atom(&mut bits, atom, flags.ignore_case);
                    }
                }
            } else {
                Self::add_class_atom(&mut bits, left, flags.ignore_case);
            }
        }
        Ok(Expr::Class(bits, invert, flags.ignore_case))
    }
}

#[derive(Clone, Copy)]
enum ClassAtom {
    Unit(u16),
    Set(u16),
}

fn hex(unit: u16) -> Option<u16> {
    match unit {
        0x30..=0x39 => Some(unit - 0x30),
        0x41..=0x46 => Some(unit - 0x41 + 10),
        0x61..=0x66 => Some(unit - 0x61 + 10),
        _ => None,
    }
}

pub(crate) struct Regex {
    expr: Expr,
    captures: usize,
    names: BTreeMap<String, Vec<usize>>,
}

impl Regex {
    pub(crate) fn new(pattern: &str, regex: bool, case_sensitive: bool) -> Result<Self, String> {
        let source = pattern.encode_utf16().collect::<Vec<_>>();
        if !regex {
            return Ok(Self {
                expr: Expr::Sequence(
                    source
                        .into_iter()
                        .map(|unit| Expr::Unit(unit, !case_sensitive))
                        .collect(),
                ),
                captures: 0,
                names: BTreeMap::new(),
            });
        }
        // First pass counts forward numeric references and enables named-reference grammar.
        let mut total_captures = 0;
        let mut has_names = false;
        let mut in_class = false;
        let mut pos = 0;
        while pos < source.len() {
            match source[pos] {
                0x5c => pos += 1,
                0x5b if !in_class => in_class = true,
                0x5d => in_class = false,
                0x28 if !in_class => {
                    let named = source.get(pos + 1) == Some(&0x3f)
                        && source.get(pos + 2) == Some(&0x3c)
                        && !matches!(source.get(pos + 3), Some(0x3d | 0x21));
                    if named || source.get(pos + 1) != Some(&0x3f) {
                        total_captures += 1;
                    }
                    has_names |= named;
                }
                _ => {}
            }
            pos += 1;
        }
        let mut parser = Parser {
            source,
            pos: 0,
            captures: 0,
            total_captures,
            has_names,
            names: BTreeMap::new(),
            references: Vec::new(),
            depth: 0,
        };
        let (expr, _) = parser.disjunction(Flags {
            ignore_case: !case_sensitive,
            multiline: false,
            dot_all: false,
        })?;
        if parser.pos != parser.source.len() {
            return Err(parser.error("unmatched closing parenthesis"));
        }
        if parser
            .references
            .iter()
            .any(|name| !parser.names.contains_key(name))
        {
            return Err(parser.error("unknown named capture reference"));
        }
        Ok(Self {
            expr,
            captures: parser.captures,
            names: parser.names,
        })
    }

    /// `replace` of a single value under a fresh request budget.
    #[cfg(test)]
    pub(crate) fn replace(&self, value: &str, replacement: &str) -> Result<String, String> {
        self.replace_within(value, replacement, &mut Budget::for_batch(Arc::default()))
    }

    /// `String.prototype.replace(globalRegExp, replacement)`, spending steps from `budget`,
    /// which the caller shares across every value of one request.
    pub(crate) fn replace_within(
        &self,
        value: &str,
        replacement: &str,
        budget: &mut Budget,
    ) -> Result<String, String> {
        let input = value.encode_utf16().collect::<Vec<_>>();
        let replacement = replacement.encode_utf16().collect::<Vec<_>>();
        let mut out = Vec::new();
        let mut next = 0;
        let mut copied = 0;
        while next <= input.len() {
            let state = MatchState {
                pos: next,
                captures: vec![None; self.captures + 1],
            };
            if let Some(mut matched) = self.run(&input, &self.expr, state, false, budget)? {
                append_output(&mut out, &input[copied..next])?;
                matched.captures[0] = Some((next, matched.pos));
                self.substitute(&mut out, &input, &replacement, &matched)?;
                copied = matched.pos;
                next = matched.pos + usize::from(matched.pos == next);
            } else {
                next += 1;
            }
        }
        append_output(&mut out, &input[copied..])?;
        Ok(String::from_utf16_lossy(&out))
    }

    fn substitute(
        &self,
        out: &mut Vec<u16>,
        input: &[u16],
        template: &[u16],
        matched: &MatchState,
    ) -> Result<(), String> {
        let (start, end) = matched.captures[0].expect("a successful match records capture 0");
        let mut pos = 0;
        while pos < template.len() {
            if template[pos] == 0x24
                && let Some(&next) = template.get(pos + 1)
            {
                let mut consumed = 2;
                let range = match next {
                    0x24 => {
                        append_output(out, &[0x24])?;
                        Some((0, 0))
                    }
                    0x26 => Some((start, end)),
                    0x60 => Some((0, start)),
                    0x27 => Some((end, input.len())),
                    0x30..=0x39 => {
                        let first = usize::from(next - 0x30);
                        let second = template
                            .get(pos + 2)
                            .filter(|unit| (0x30..=0x39).contains(*unit));
                        let index = if let Some(second) = second
                            && first * 10 + usize::from(second - 0x30) <= self.captures
                            && first * 10 + usize::from(second - 0x30) != 0
                        {
                            consumed = 3;
                            first * 10 + usize::from(second - 0x30)
                        } else {
                            first
                        };
                        if index > 0 && index <= self.captures {
                            Some(matched.captures[index].unwrap_or((0, 0)))
                        } else {
                            None
                        }
                    }
                    0x3c if !self.names.is_empty() => {
                        if let Some(close) =
                            template[pos + 2..].iter().position(|unit| *unit == 0x3e)
                        {
                            consumed = close + 3;
                            let name =
                                String::from_utf16_lossy(&template[pos + 2..pos + 2 + close]);
                            Some(
                                self.names
                                    .get(&name)
                                    .and_then(|indices| {
                                        indices.iter().find_map(|&i| matched.captures[i])
                                    })
                                    .unwrap_or((0, 0)),
                            )
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some((start, end)) = range {
                    append_output(out, &input[start..end])?;
                    pos += consumed;
                    continue;
                }
            }
            append_output(out, &[template[pos]])?;
            pos += 1;
        }
        Ok(())
    }

    fn run(
        &self,
        input: &[u16],
        expr: &Expr,
        state: MatchState,
        backward: bool,
        budget: &mut Budget,
    ) -> Result<Option<MatchState>, String> {
        let mut state = state;
        let mut tasks = vec![Task::Match(expr, backward)];
        let mut choices = Vec::new();
        let initial_saved_bytes = budget.saved_bytes;
        let result = (|| {
            loop {
                budget.step()?;
                let Some(task) = tasks.pop() else {
                    return Ok(Some(state));
                };
                let success = match task {
                    Task::Save(index, start) => {
                        state.captures[index] = Some((start.min(state.pos), start.max(state.pos)));
                        true
                    }
                    Task::RepeatEnd(repeat, count, previous, backward) => {
                        let Expr::Repeat { min, .. } = repeat else {
                            unreachable!()
                        };
                        if count >= *min && previous == state.pos {
                            false
                        } else {
                            tasks.push(Task::Repeat(repeat, count + 1, backward));
                            true
                        }
                    }
                    Task::Repeat(repeat, count, backward) => {
                        let Expr::Repeat {
                            atom,
                            min,
                            max,
                            lazy,
                            captures,
                        } = repeat
                        else {
                            unreachable!()
                        };
                        if count == *max {
                            true
                        } else {
                            if count >= *min {
                                budget
                                    .save_choice(&state, tasks.len() + if *lazy { 2 } else { 0 })?;
                            }
                            let mut again = tasks.clone();
                            again.push(Task::RepeatEnd(repeat, count, state.pos, backward));
                            again.push(Task::Match(atom, backward));
                            let mut cleared = state.clone();
                            for index in captures.clone() {
                                cleared.captures[index] = None;
                            }
                            if count < *min {
                                state = cleared;
                                tasks = again;
                            } else if *lazy {
                                choices.push((cleared, again));
                            } else {
                                choices.push((state.clone(), tasks));
                                state = cleared;
                                tasks = again;
                            }
                            true
                        }
                    }
                    Task::Match(expr, backward) => match expr {
                        Expr::Sequence(sequence) => {
                            if backward {
                                tasks.extend(
                                    sequence.iter().map(|expr| Task::Match(expr, backward)),
                                );
                            } else {
                                tasks.extend(
                                    sequence
                                        .iter()
                                        .rev()
                                        .map(|expr| Task::Match(expr, backward)),
                                );
                            }
                            true
                        }
                        Expr::Alternative(alternatives) => {
                            for alternative in alternatives[1..].iter().rev() {
                                budget.save_choice(&state, tasks.len() + 1)?;
                                let mut branch = tasks.clone();
                                branch.push(Task::Match(alternative, backward));
                                choices.push((state.clone(), branch));
                            }
                            tasks.push(Task::Match(&alternatives[0], backward));
                            true
                        }
                        Expr::Capture(index, expr) => {
                            tasks.push(Task::Save(*index, state.pos));
                            tasks.push(Task::Match(expr, backward));
                            true
                        }
                        Expr::Repeat { .. } => {
                            tasks.push(Task::Repeat(expr, 0, backward));
                            true
                        }
                        Expr::Look(expr, positive, backward) => {
                            let result = self.run(input, expr, state.clone(), *backward, budget)?;
                            if let Some(result) = result {
                                if *positive {
                                    state.captures = result.captures;
                                    true
                                } else {
                                    false
                                }
                            } else {
                                !positive
                            }
                        }
                        Expr::Start(multiline) => {
                            state.pos == 0 || *multiline && line_terminator(input[state.pos - 1])
                        }
                        Expr::End(multiline) => {
                            state.pos == input.len()
                                || *multiline && line_terminator(input[state.pos])
                        }
                        Expr::Boundary(positive) => {
                            let before = state.pos > 0 && word(input[state.pos - 1]);
                            let after = state.pos < input.len() && word(input[state.pos]);
                            (before != after) == *positive
                        }
                        Expr::Backref(index, ignore_case) => {
                            match_backref(input, &mut state, *index, *ignore_case, backward)
                        }
                        Expr::NamedBackref(name, ignore_case) => {
                            let index = self.names[name]
                                .iter()
                                .copied()
                                .find(|&index| state.captures[index].is_some());
                            index.is_none_or(|index| {
                                match_backref(input, &mut state, index, *ignore_case, backward)
                            })
                        }
                        Expr::Unit(..) | Expr::Class(..) | Expr::Dot(..) => {
                            let unit = if backward {
                                state.pos.checked_sub(1).and_then(|pos| input.get(pos))
                            } else {
                                input.get(state.pos)
                            };
                            if let Some(&unit) = unit {
                                let found = match expr {
                                    Expr::Unit(expected, ignore_case) => {
                                        equal(unit, *expected, *ignore_case)
                                    }
                                    Expr::Class(bits, invert, ignore_case) => {
                                        has_bit(
                                            bits,
                                            if *ignore_case {
                                                canonicalize(unit)
                                            } else {
                                                unit
                                            },
                                        ) != *invert
                                    }
                                    Expr::Dot(dot_all) => *dot_all || !line_terminator(unit),
                                    _ => unreachable!(),
                                };
                                if found {
                                    if backward {
                                        state.pos -= 1;
                                    } else {
                                        state.pos += 1;
                                    }
                                }
                                found
                            } else {
                                false
                            }
                        }
                    },
                };
                if !success {
                    if let Some((saved, continuation)) = choices.pop() {
                        budget.saved_bytes -= saved_choice_bytes(&saved, continuation.len());
                        state = saved;
                        tasks = continuation;
                    } else {
                        return Ok(None);
                    }
                }
            }
        })();
        budget.saved_bytes = initial_saved_bytes;
        result
    }
}

#[derive(Clone)]
struct MatchState {
    pos: usize,
    captures: Vec<Option<(usize, usize)>>,
}

#[derive(Clone)]
enum Task<'a> {
    Match(&'a Expr, bool),
    Save(usize, usize),
    Repeat(&'a Expr, usize, bool),
    RepeatEnd(&'a Expr, usize, usize, bool),
}

/// Work allowance of one find/replace request: a deterministic step cap, an overall deadline,
/// and a cancel flag checked on every step.
pub(crate) struct Budget {
    max_steps: u64,
    deadline: Instant,
    cancel: Arc<AtomicBool>,
    steps: u64,
    saved_bytes: usize,
    /// Raises `cancel` once this many steps ran, as a canceller on another thread would.
    #[cfg(test)]
    cancel_at: Option<u64>,
}

impl Budget {
    pub(crate) fn new(max_steps: u64, deadline: Instant, cancel: Arc<AtomicBool>) -> Self {
        Self {
            max_steps,
            deadline,
            cancel,
            steps: 0,
            saved_bytes: 0,
            #[cfg(test)]
            cancel_at: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn cancel_at(mut self, steps: u64) -> Self {
        self.cancel_at = Some(steps);
        self
    }

    /// The budget of one batch request ([`BATCH_MAX_STEPS`], [`BATCH_DEADLINE`]).
    pub(crate) fn for_batch(cancel: Arc<AtomicBool>) -> Self {
        Self::new(BATCH_MAX_STEPS, Instant::now() + BATCH_DEADLINE, cancel)
    }

    /// Steps spent so far.
    pub(crate) fn steps(&self) -> u64 {
        self.steps
    }

    fn save_choice(&mut self, state: &MatchState, tasks: usize) -> Result<(), String> {
        let bytes = saved_choice_bytes(state, tasks);
        // Bound backtracking across nested lookarounds before cloning more paths.
        if self.saved_bytes + bytes > 64 * 1024 * 1024 {
            return Err("Find/Replace exceeded 64 MiB of backtracking state".into());
        }
        self.saved_bytes += bytes;
        Ok(())
    }

    fn step(&mut self) -> Result<(), String> {
        #[cfg(test)]
        if self.cancel_at == Some(self.steps) {
            self.cancel.store(true, Ordering::Relaxed);
        }
        if self.cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED_ERROR.into());
        }
        if self.steps >= self.max_steps {
            return Err(STEP_LIMIT_ERROR.into());
        }
        self.steps += 1;
        if self.steps.is_multiple_of(DEADLINE_CHECK_INTERVAL) && Instant::now() >= self.deadline {
            Err(DEADLINE_ERROR.into())
        } else {
            Ok(())
        }
    }
}

fn append_output(out: &mut Vec<u16>, units: &[u16]) -> Result<(), String> {
    // Prefix/suffix substitutions can otherwise allocate quadratically inside the desktop process.
    if out.len().saturating_add(units.len()) > 32 * 1024 * 1024 {
        return Err("Find/Replace exceeded 64 MiB of UTF-16 output".into());
    }
    out.extend_from_slice(units);
    Ok(())
}

fn saved_choice_bytes(state: &MatchState, tasks: usize) -> usize {
    size_of::<(MatchState, Vec<Task<'_>>)>()
        + state.captures.len() * size_of::<Option<(usize, usize)>>()
        + tasks * size_of::<Task<'_>>()
}

fn equal(left: u16, right: u16, ignore_case: bool) -> bool {
    left == right || ignore_case && canonicalize(left) == canonicalize(right)
}

fn match_backref(
    input: &[u16],
    state: &mut MatchState,
    index: usize,
    ignore_case: bool,
    backward: bool,
) -> bool {
    let Some((start, end)) = state.captures[index] else {
        return true;
    };
    let len = end - start;
    let next = if backward {
        state.pos.checked_sub(len)
    } else {
        state.pos.checked_add(len)
    };
    let Some(next) = next.filter(|&next| next <= input.len()) else {
        return false;
    };
    let offset = next.min(state.pos);
    if input[start..end]
        .iter()
        .zip(&input[offset..offset + len])
        .all(|(&a, &b)| equal(a, b, ignore_case))
    {
        state.pos = next;
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repetition_uses_heap_continuations_and_timeout_returns_an_error() {
        let regex = Regex::new("a+", true, true).unwrap();
        assert_eq!(regex.replace(&"a".repeat(32_768), "#").unwrap(), "#");
        let mut budget = Budget::new(u64::MAX, Instant::now(), Arc::default());
        budget.steps = DEADLINE_CHECK_INTERVAL - 1;
        let state = MatchState {
            pos: 0,
            captures: vec![None],
        };
        assert_eq!(
            regex
                .run(&[0x61], &regex.expr, state, false, &mut budget)
                .err()
                .unwrap(),
            DEADLINE_ERROR
        );
        let mut budget = Budget::for_batch(Arc::default());
        budget.saved_bytes = 64 * 1024 * 1024;
        let state = MatchState {
            pos: 0,
            captures: vec![None],
        };
        assert_eq!(
            regex
                .run(&[0x61], &regex.expr, state, false, &mut budget)
                .err()
                .unwrap(),
            "Find/Replace exceeded 64 MiB of backtracking state"
        );
        assert_eq!(
            append_output(&mut Vec::new(), &vec![0; 32 * 1024 * 1024 + 1]).unwrap_err(),
            "Find/Replace exceeded 64 MiB of UTF-16 output"
        );
        let deeply_nested = format!("{}a{}", "(?:".repeat(128), ")".repeat(128));
        assert!(Regex::new(&deeply_nested, true, true).is_err());
    }

    /// One budget spans every value: a catastrophic pattern stops at the shared cap instead of
    /// spending a fresh allowance on each value.
    #[test]
    fn the_step_cap_is_shared_across_values() {
        let regex = Regex::new("^(a+)+$", true, true).unwrap();
        let value = format!("{}b", "a".repeat(24));
        let mut budget = Budget::new(
            50_000,
            Instant::now() + Duration::from_secs(3600),
            Arc::default(),
        );
        let mut evaluated = 0;
        let error = (0..1_000)
            .find_map(|_| {
                evaluated += 1;
                regex.replace_within(&value, "x", &mut budget).err()
            })
            .unwrap();
        assert_eq!(error, STEP_LIMIT_ERROR);
        assert_eq!(budget.steps(), 50_000, "stops exactly at the cap");
        assert_eq!(evaluated, 1, "the first value already exhausts the request");
    }

    #[test]
    fn a_raised_cancel_flag_stops_the_next_step() {
        let regex = Regex::new("^(a+)+$", true, true).unwrap();
        let value = format!("{}b", "a".repeat(24));
        let cancel = Arc::new(AtomicBool::new(false));
        let mut budget = Budget::new(
            u64::MAX,
            Instant::now() + Duration::from_secs(3600),
            Arc::clone(&cancel),
        );
        assert_eq!(regex.replace_within("aaa", "x", &mut budget).unwrap(), "x");
        let before = budget.steps();
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            regex.replace_within(&value, "x", &mut budget).unwrap_err(),
            CANCELLED_ERROR
        );
        assert_eq!(budget.steps(), before, "no step runs once the flag is up");
    }
}
