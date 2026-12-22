//! The generics an entity declares, read from its source text, so the
//! testbench settings can list them with their types and defaults.
//!
//! Like the scanner, this isn't a VHDL parser: it looks for
//! `entity NAME is generic ( ... )` and splits what's in the brackets.

use std::ops::Range;

use crate::highlight::{TokenKind, highlight};

/// One generic, as written in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generic {
    pub name: String,
    pub vhdl_type: String,
    /// The text after `:=`, if there is any.
    pub default: Option<String>,
}

/// The generics of `entity` in `source`, in order. Empty if it has none or
/// isn't in this file.
pub fn entity_generics(source: &str, entity: &str) -> Vec<Generic> {
    let code = Code::new(source);
    let Some(open) = code.generic_clause(entity) else { return Vec::new() };
    code.declarations(open).into_iter().flat_map(|range| code.generics_in(range)).collect()
}

/// Source text without its comments. `structural` says for each byte
/// whether it can be punctuation: brackets and semicolons inside a string
/// or character literal don't count.
struct Code {
    text: String,
    structural: Vec<bool>,
}

impl Code {
    fn new(source: &str) -> Code {
        let mut code = Code { text: String::new(), structural: Vec::new() };
        for span in highlight(source) {
            let piece = if span.kind == TokenKind::Comment { " " } else { &source[span.range] };
            code.text.push_str(piece);
            code.structural.resize(code.text.len(), span.kind != TokenKind::Literal);
        }
        code
    }

    /// Position of the `(` that opens the generic clause of `entity`.
    fn generic_clause(&self, entity: &str) -> Option<usize> {
        let words = self.words_and_brackets();
        words.windows(5).find_map(|window| {
            let is = |index: usize, text: &str| self.text[window[index].clone()].eq_ignore_ascii_case(text);
            let found = is(0, "entity") && is(1, entity) && is(2, "is") && is(3, "generic") && is(4, "(");
            found.then_some(window[4].start)
        })
    }

    /// Every word, and every other character on its own, without spaces.
    fn words_and_brackets(&self) -> Vec<Range<usize>> {
        let mut found: Vec<Range<usize>> = Vec::new();
        let mut in_word = false;
        for (index, c) in self.text.char_indices() {
            let word_character = c.is_ascii_alphanumeric() || c == '_';
            let end = index + c.len_utf8();
            match found.last_mut() {
                Some(last) if in_word && word_character => last.end = end,
                _ if !c.is_whitespace() => found.push(index..end),
                _ => {}
            }
            in_word = word_character;
        }
        found
    }

    /// The pieces between the `;`s inside the brackets opening at `open`.
    fn declarations(&self, open: usize) -> Vec<Range<usize>> {
        let mut pieces = Vec::new();
        let mut start = open + 1;
        let mut depth = 0;
        for (index, byte) in self.text.bytes().enumerate().skip(open) {
            if !self.structural[index] {
                continue;
            }
            match byte {
                b'(' => depth += 1,
                b')' if depth == 1 => {
                    pieces.push(start..index);
                    return pieces;
                }
                b')' => depth -= 1,
                b';' if depth == 1 => {
                    pieces.push(start..index);
                    start = index + 1;
                }
                _ => {}
            }
        }
        // The bracket is never closed: a half-typed file. Better nothing
        // than nonsense.
        Vec::new()
    }

    /// `[constant] A, B : [in] TYPE [:= DEFAULT]`.
    fn generics_in(&self, range: Range<usize>) -> Vec<Generic> {
        let Some(colon) = self.find(range.clone(), ":") else { return Vec::new() };
        let names = without_word(self.text[range.start..colon].trim(), "constant");
        // VHDL-2008 also allows types, subprograms and packages as
        // generics; those can't be set from outside.
        let first = names.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
        if ["type", "package", "function", "procedure", "pure", "impure"].contains(&first.as_str()) {
            return Vec::new();
        }
        let assign = self.find(colon + 1..range.end, ":=");
        let vhdl_type = without_word(self.text[colon + 1..assign.unwrap_or(range.end)].trim(), "in");
        let default = assign.map(|at| one_line(&self.text[at + 2..range.end]));
        names
            .split(',')
            .map(|name| Generic {
                name: name.trim().to_string(),
                vhdl_type: one_line(vhdl_type),
                default: default.clone(),
            })
            .collect()
    }

    fn find(&self, range: Range<usize>, wanted: &str) -> Option<usize> {
        self.text[range.clone()]
            .match_indices(wanted)
            .map(|(offset, _)| range.start + offset)
            .find(|&index| self.structural[index])
    }
}

/// `text` without `word` in front, if it's there.
fn without_word<'a>(text: &'a str, word: &str) -> &'a str {
    match text.split_once(char::is_whitespace) {
        Some((first, rest)) if first.eq_ignore_ascii_case(word) => rest.trim_start(),
        _ => text,
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(source: &str, entity: &str) -> Vec<(String, String, Option<String>)> {
        entity_generics(source, entity).into_iter().map(|g| (g.name, g.vhdl_type, g.default)).collect()
    }

    fn generic(name: &str, vhdl_type: &str, default: Option<&str>) -> (String, String, Option<String>) {
        (name.to_string(), vhdl_type.to_string(), default.map(str::to_string))
    }

    #[test]
    fn reads_names_types_and_defaults() {
        let source = "
            -- entity uart_tb is generic (WRONG : integer);
            library ieee;
            ENTITY uart_tb IS
                Generic (
                    CLKS_PER_BIT : positive := 868;  -- at 100 MHz; (roughly)
                    constant WIDTH, DEPTH : in natural range 1 to 64 := 2 ** (3 + 1);
                    INIT : std_logic_vector(7 downto 0) := (others => '0');
                    NAME : string := \"a;b)\";
                    SEPARATOR : character := ';';
                    PERIOD : time
                );
                port (clk : in std_logic);
            end entity;";
        assert_eq!(
            found(source, "UART_TB"),
            [
                generic("CLKS_PER_BIT", "positive", Some("868")),
                generic("WIDTH", "natural range 1 to 64", Some("2 ** (3 + 1)")),
                generic("DEPTH", "natural range 1 to 64", Some("2 ** (3 + 1)")),
                generic("INIT", "std_logic_vector(7 downto 0)", Some("(others => '0')")),
                generic("NAME", "string", Some("\"a;b)\"")),
                generic("SEPARATOR", "character", Some("';'")),
                generic("PERIOD", "time", None),
            ]
        );
    }

    #[test]
    fn finds_the_right_entity_or_nothing() {
        let source = "
            entity a_tb is end entity;
            entity b_tb is generic (type T; N : integer := 1); end entity;
            architecture sim of a_tb is
                component c is generic (M : integer); end component;
            begin end;";
        assert!(found(source, "a_tb").is_empty());
        assert_eq!(found(source, "b_tb"), [generic("N", "integer", Some("1"))], "type generics can't be set");
        assert!(found(source, "c").is_empty(), "a component isn't an entity");
        assert!(found("entity x is generic (N : integer", "x").is_empty(), "half typed");
        assert!(found("", "x").is_empty());
    }
}
