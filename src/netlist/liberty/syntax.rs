//! The syntax of Liberty: groups, which hold attributes and other groups.
//! What they mean is up to the reader.

use super::LibertyError;

/// The deepest that groups may be nested. A real library needs six levels.
const MAX_DEPTH: usize = 64;

/// `name (arguments) { ... }`
#[derive(Debug, Default)]
pub(super) struct Group<'a> {
    pub name: &'a str,
    pub arguments: Vec<&'a str>,
    pub line: usize,
    pub attributes: Vec<Attribute<'a>>,
    pub lists: Vec<List<'a>>,
    pub groups: Vec<Group<'a>>,
}

/// `name : value ;`. Quotes are removed.
#[derive(Debug)]
pub(super) struct Attribute<'a> {
    pub name: &'a str,
    pub value: &'a str,
    pub line: usize,
}

/// `name (values) ;`, which Liberty calls a complex attribute.
#[derive(Debug)]
pub(super) struct List<'a> {
    pub name: &'a str,
    pub values: Vec<&'a str>,
    pub line: usize,
}

impl<'a> Group<'a> {
    /// The attribute with this name. The last one counts, as it does for other
    /// readers.
    pub fn attribute(&self, name: &str) -> Option<&Attribute<'a>> {
        self.attributes.iter().rev().find(|a| a.name == name)
    }

    pub fn value(&self, name: &str) -> Option<&'a str> {
        self.attribute(name).map(|a| a.value)
    }

    /// The list with this name. The last one counts.
    pub fn list(&self, name: &str) -> Option<&List<'a>> {
        self.lists.iter().rev().find(|l| l.name == name)
    }

    /// Whether the attribute is there and true.
    pub fn is_true(&self, name: &str) -> bool {
        self.value(name)
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    }

    /// The groups inside this one with this name.
    pub fn named(&self, name: &str) -> impl Iterator<Item = &Group<'a>> {
        self.groups.iter().filter(move |g| g.name == name)
    }
}

/// Parse a file, which is one group.
pub(super) fn parse(text: &str) -> Result<Group<'_>, LibertyError> {
    let mut p = Parser {
        text,
        at: 0,
        line: 1,
    };
    // Groups that are still open, the outermost first.
    let mut open: Vec<Group> = vec![];
    loop {
        p.skip_space()?;
        if !open.is_empty() && p.eat('}') {
            let Some(done) = open.pop() else { continue };
            let Some(parent) = open.last_mut() else {
                p.skip_space()?;
                p.eat(';');
                p.skip_space()?;
                return match p.peek() {
                    None => Ok(done),
                    Some(c) => Err(p.error(format!("found '{c}' after the library"))),
                };
            };
            parent.groups.push(done);
            continue;
        }
        if p.eat(';') {
            continue;
        }
        let line = p.line;
        let name = p.name()?;
        p.skip_space()?;
        if p.eat(':') {
            let value = p.value()?;
            let Some(group) = open.last_mut() else {
                return Err(p.error("the file must start with a group"));
            };
            group.attributes.push(Attribute { name, value, line });
        } else if p.eat('(') {
            let arguments = p.arguments()?;
            p.skip_space()?;
            if p.eat('{') {
                if open.len() >= MAX_DEPTH {
                    return Err(p.error("the groups are nested too deeply"));
                }
                open.push(Group {
                    name,
                    arguments,
                    line,
                    ..Group::default()
                });
            } else if let Some(group) = open.last_mut() {
                let values = arguments;
                group.lists.push(List { name, values, line });
            } else {
                return Err(p.error("the file must start with a group"));
            }
        } else {
            return Err(p.error(format!("expected ':' or '(' after '{name}'")));
        }
    }
}

struct Parser<'a> {
    text: &'a str,
    /// The position in bytes, always at the start of a character.
    at: usize,
    line: usize,
}

impl<'a> Parser<'a> {
    fn error(&self, what: impl Into<String>) -> LibertyError {
        LibertyError {
            line: self.line,
            what: what.into(),
        }
    }

    fn rest(&self) -> &'a str {
        self.text.get(self.at..).unwrap_or_default()
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// Take the next `bytes` bytes.
    fn take(&mut self, bytes: usize) -> &'a str {
        let taken = self.rest().get(..bytes).unwrap_or(self.rest());
        let lines = taken.bytes().filter(|b| *b == b'\n').count();
        self.at = self.at.saturating_add(taken.len());
        self.line = self.line.saturating_add(lines);
        taken
    }

    /// Take everything before the first character that ends it.
    fn take_until(&mut self, end: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        self.take(rest.find(end).unwrap_or(rest.len()))
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.take(c.len_utf8());
        }
        found
    }

    /// Skip white space, comments, and the backslash that continues a line.
    fn skip_space(&mut self) -> Result<(), LibertyError> {
        loop {
            self.take_until(|c| !c.is_whitespace() && c != '\\');
            if self.rest().starts_with("/*") {
                let Some(length) = self.rest().find("*/") else {
                    return Err(self.error("a comment has no end"));
                };
                self.take(length.saturating_add(2));
            } else if self.rest().starts_with("//") {
                self.take_until(|c| c == '\n');
            } else {
                return Ok(());
            }
        }
    }

    fn name(&mut self) -> Result<&'a str, LibertyError> {
        let name = self.take_until(|c| !c.is_ascii_alphanumeric() && c != '_');
        if name.is_empty() {
            return Err(match self.peek() {
                Some(c) => self.error(format!("expected a name, found '{c}'")),
                None => self.error("the file ends inside a group"),
            });
        }
        Ok(name)
    }

    /// The rest of a string, after its first quote.
    fn string(&mut self) -> Result<&'a str, LibertyError> {
        let error = self.error("a string has no end");
        let text = self.take_until(|c| c == '"');
        if !self.eat('"') {
            return Err(error);
        }
        Ok(text)
    }

    /// The value of a simple attribute. The `;` may be missing at the end of a
    /// line.
    fn value(&mut self) -> Result<&'a str, LibertyError> {
        self.skip_space()?;
        if self.eat('"') {
            return self.string();
        }
        let value = self
            .take_until(|c| matches!(c, ';' | '\n' | '{' | '}'))
            .trim();
        if value.is_empty() {
            return Err(self.error("an attribute has no value"));
        }
        Ok(value)
    }

    /// Arguments up to and with the `)`.
    fn arguments(&mut self) -> Result<Vec<&'a str>, LibertyError> {
        let mut arguments = vec![];
        loop {
            self.skip_space()?;
            if self.eat(')') {
                return Ok(arguments);
            }
            if self.eat(',') {
                continue;
            }
            if self.eat('"') {
                arguments.push(self.string()?);
                continue;
            }
            let ends = |c: char| c.is_whitespace() || "\\,(){};\"".contains(c);
            let argument = self.take_until(ends);
            if argument.is_empty() {
                return Err(self.error("expected ')' after the arguments"));
            }
            arguments.push(argument);
        }
    }
}
