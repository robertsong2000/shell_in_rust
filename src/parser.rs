//! Command line parser
//!
//! Tokenizes and parses shell input into structured commands.

use crate::redirect::Redirection;
use std::path::PathBuf;

/// Represents a parsed command
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Program name or built-in command name
    pub name: String,
    /// Command arguments
    pub args: Vec<String>,
    /// I/O redirections
    pub redirects: Vec<Redirection>,
    /// Whether this runs in background
    pub background: bool,
}

impl Command {
    /// Create a new empty command
    pub fn new(name: String) -> Self {
        Command {
            name,
            args: Vec::new(),
            redirects: Vec::new(),
            background: false,
        }
    }

    /// Add an argument to the command
    pub fn add_arg(&mut self, arg: String) {
        self.args.push(arg);
    }

    /// Add a redirection to the command
    pub fn add_redirect(&mut self, redirect: Redirection) {
        self.redirects.push(redirect);
    }

    /// Get all arguments including the command name
    pub fn all_args(&self) -> Vec<String> {
        let mut result = vec![self.name.clone()];
        result.extend(self.args.iter().cloned());
        result
    }
}

/// Represents a complete input line (possibly with multiple commands)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// Single command
    Single(Command),
    /// Pipeline of commands
    Pipeline(Vec<Command>),
    /// Sequence of commands separated by ;
    Sequence(Vec<Input>),
    /// Conditional AND (&&)
    And(Box<Input>, Box<Input>),
    /// Conditional OR (||)
    Or(Box<Input>, Box<Input>),
    /// Empty input
    Empty,
    /// Comment line
    Comment,
}

/// Token type
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// Word (command name, argument, etc.)
    Word(String),
    /// Pipe operator |
    Pipe,
    /// Background operator &
    Background,
    /// Sequence operator ;
    Semicolon,
    /// And operator &&
    And,
    /// Or operator ||
    Or,
    /// Input redirection <
    RedirIn,
    /// Output redirection >
    RedirOut,
    /// Append output >>
    RedirOutAppend,
    /// Redirect stderr 2>
    RedirErr,
    /// Append stderr 2>>
    RedirErrAppend,
    /// Redirect both &>
    RedirBoth,
    /// Append both &>>
    RedirBothAppend,
    /// Newline (command separator)
    Newline,
}

/// Tokenizer for shell input
pub struct Tokenizer {
    input: Vec<char>,
    pos: usize,
}

impl Tokenizer {
    /// Create a new tokenizer
    pub fn new(input: &str) -> Self {
        Tokenizer {
            input: input.chars().collect(),
            pos: 0,
        }
    }

    /// Get current character
    fn current(&self) -> Option<char> {
        if self.pos < self.input.len() {
            Some(self.input[self.pos])
        } else {
            None
        }
    }

    /// Peek at next character
    fn peek(&self) -> Option<char> {
        if self.pos + 1 < self.input.len() {
            Some(self.input[self.pos + 1])
        } else {
            None
        }
    }

    /// Advance to next character
    fn advance(&mut self) {
        self.pos += 1;
    }

    /// Skip whitespace
    fn skip_whitespace(&mut self) {
        while let Some(c) = self.current() {
            if c.is_whitespace() && c != '\n' {
                self.advance();
            } else {
                break;
            }
        }
    }

    /// Read a quoted string
    fn read_quoted(&mut self, quote: char) -> Result<String, String> {
        self.advance(); // consume opening quote
        let mut result = String::new();

        while let Some(c) = self.current() {
            if c == '\\' {
                // Escape character
                self.advance();
                if let Some(escaped) = self.current() {
                    result.push(escaped);
                }
            } else if c == quote {
                self.advance(); // consume closing quote
                return Ok(result);
            } else {
                result.push(c);
            }
            self.advance();
        }

        Err(format!("unclosed quote: expected '{}'", quote))
    }

    /// Read a word (unquoted sequence of non-special characters)
    fn read_word(&mut self) -> String {
        let mut result = String::new();

        while let Some(c) = self.current() {
            if c.is_whitespace() || Self::is_special(c) {
                break;
            }
            if c == '\\' {
                self.advance();
                if let Some(next) = self.current() {
                    result.push(next);
                }
            } else {
                result.push(c);
            }
            self.advance();
        }

        result
    }

    /// Check if character is special (operator)
    fn is_special(c: char) -> bool {
        matches!(c, '|' | '&' | ';' | '<' | '>' | '(' | ')' | '$')
    }

    /// Tokenize input
    pub fn tokenize(&mut self) -> Result<Vec<Token>, String> {
        let mut tokens = Vec::new();

        while let Some(c) = self.current() {
            self.skip_whitespace();

            match self.current() {
                None => break,
                Some('\n') => {
                    tokens.push(Token::Newline);
                    self.advance();
                }
                Some('#') => {
                    // Comment - skip to end of line
                    while let Some(c) = self.current() {
                        if c == '\n' {
                            break;
                        }
                        self.advance();
                    }
                }
                Some('|') => {
                    if self.peek() == Some('|') {
                        tokens.push(Token::Or);
                        self.advance();
                        self.advance();
                    } else {
                        tokens.push(Token::Pipe);
                        self.advance();
                    }
                }
                Some('&') => {
                    if self.peek() == Some('&') {
                        tokens.push(Token::And);
                        self.advance();
                        self.advance();
                    } else {
                        tokens.push(Token::Background);
                        self.advance();
                    }
                }
                Some(';') => {
                    tokens.push(Token::Semicolon);
                    self.advance();
                }
                Some('<') => {
                    tokens.push(Token::RedirIn);
                    self.advance();
                }
                Some('>') => {
                    if self.peek() == Some('>') {
                        tokens.push(Token::RedirOutAppend);
                        self.advance();
                        self.advance();
                    } else {
                        tokens.push(Token::RedirOut);
                        self.advance();
                    }
                }
                Some('2') => {
                    if self.peek() == Some('>') {
                        self.advance();
                        self.advance();
                        if self.current() == Some('>') {
                            tokens.push(Token::RedirErrAppend);
                            self.advance();
                        } else {
                            tokens.push(Token::RedirErr);
                        }
                    } else {
                        // Just the digit 2
                        tokens.push(Token::Word("2".to_string()));
                    }
                }
                Some('"') => {
                    let word = self.read_quoted('"')?;
                    tokens.push(Token::Word(word));
                }
                Some('\'') => {
                    let word = self.read_quoted('\'')?;
                    tokens.push(Token::Word(word));
                }
                Some(_) => {
                    let word = self.read_word();
                    if !word.is_empty() {
                        tokens.push(Token::Word(word));
                    }
                }
            }
        }

        Ok(tokens)
    }
}

/// Parse input into structured command(s)
pub fn parse(input: &str) -> Result<Input, String> {
    let input = input.trim();

    // Empty input
    if input.is_empty() {
        return Ok(Input::Empty);
    }

    // Comment only
    if input.starts_with('#') {
        return Ok(Input::Comment);
    }

    let mut tokenizer = Tokenizer::new(input);
    let tokens = tokenizer.tokenize()?;

    if tokens.is_empty() {
        return Ok(Input::Empty);
    }

    parse_tokens(&tokens)
}

/// Parse tokens into Input
fn parse_tokens(tokens: &[Token]) -> Result<Input, String> {
    // First, split by semicolons (sequences)
    let sequences = split_by_token(tokens, |t| matches!(t, Token::Semicolon | Token::Newline));

    if sequences.len() > 1 {
        let mut inputs = Vec::new();
        for seq in sequences {
            if !seq.is_empty() {
                inputs.push(parse_tokens(seq)?);
            }
        }
        return Ok(Input::Sequence(inputs));
    }

    // Check for &&
    let and_parts = split_by_token(tokens, |t| matches!(t, Token::And));
    if and_parts.len() > 1 {
        let mut result = parse_tokens(and_parts[0])?;
        for part in &and_parts[1..] {
            result = Input::And(Box::new(result), Box::new(parse_tokens(part)?));
        }
        return Ok(result);
    }

    // Check for ||
    let or_parts = split_by_token(tokens, |t| matches!(t, Token::Or));
    if or_parts.len() > 1 {
        let mut result = parse_tokens(or_parts[0])?;
        for part in &or_parts[1..] {
            result = Input::Or(Box::new(result), Box::new(parse_tokens(part)?));
        }
        return Ok(result);
    }

    // Parse pipeline or single command
    let pipeline = split_by_token(tokens, |t| matches!(t, Token::Pipe));

    if pipeline.len() > 1 {
        let mut commands = Vec::new();
        for part in pipeline {
            commands.push(parse_single_command(part)?);
        }
        Ok(Input::Pipeline(commands))
    } else {
        Ok(Input::Single(parse_single_command(tokens)?))
    }
}

/// Split tokens by a predicate
fn split_by_token<F>(tokens: &[Token], pred: F) -> Vec<&[Token]>
where
    F: Fn(&Token) -> bool,
{
    let mut result = Vec::new();
    let mut start = 0;

    for (i, token) in tokens.iter().enumerate() {
        if pred(token) {
            if start < i {
                result.push(&tokens[start..i]);
            }
            start = i + 1;
        }
    }

    if start < tokens.len() {
        result.push(&tokens[start..]);
    }

    result
}

/// Parse a single command from tokens
fn parse_single_command(tokens: &[Token]) -> Result<Command, String> {
    let mut iter = tokens.iter().peekable();
    let mut cmd = Command::new(String::new());

    // First word should be the command name
    while let Some(token) = iter.next() {
        match token {
            Token::Word(word) => {
                if cmd.name.is_empty() {
                    cmd.name = word.clone();
                } else {
                    cmd.add_arg(word.clone());
                }
            }
            Token::RedirIn => {
                if let Some(Token::Word(path)) = iter.next() {
                    cmd.add_redirect(Redirection::Stdin(PathBuf::from(path)));
                } else {
                    return Err("expected filename after <".to_string());
                }
            }
            Token::RedirOut => {
                if let Some(Token::Word(path)) = iter.next() {
                    cmd.add_redirect(Redirection::Stdout(PathBuf::from(path)));
                } else {
                    return Err("expected filename after >".to_string());
                }
            }
            Token::RedirOutAppend => {
                if let Some(Token::Word(path)) = iter.next() {
                    cmd.add_redirect(Redirection::StdoutAppend(PathBuf::from(path)));
                } else {
                    return Err("expected filename after >>".to_string());
                }
            }
            Token::RedirErr => {
                if let Some(Token::Word(path)) = iter.next() {
                    cmd.add_redirect(Redirection::Stderr(PathBuf::from(path)));
                } else {
                    return Err("expected filename after 2>".to_string());
                }
            }
            Token::RedirErrAppend => {
                if let Some(Token::Word(path)) = iter.next() {
                    cmd.add_redirect(Redirection::StderrAppend(PathBuf::from(path)));
                } else {
                    return Err("expected filename after 2>>".to_string());
                }
            }
            Token::Background => {
                cmd.background = true;
            }
            _ => {
                return Err(format!("unexpected token in command: {:?}", token));
            }
        }
    }

    if cmd.name.is_empty() {
        return Err("empty command".to_string());
    }

    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tokenize_simple() {
        let mut tokenizer = Tokenizer::new("echo hello world");
        let tokens = tokenizer.tokenize().unwrap();
        assert_eq!(tokens.len(), 3);
        assert!(matches!(tokens[0], Token::Word(_)));
    }

    #[test]
    fn test_tokenize_pipe() {
        let mut tokenizer = Tokenizer::new("cat file | grep test");
        let tokens = tokenizer.tokenize().unwrap();
        assert!(tokens.contains(&Token::Pipe));
    }

    #[test]
    fn test_parse_simple() {
        let result = parse("echo hello").unwrap();
        assert!(matches!(result, Input::Single(_)));
    }

    #[test]
    fn test_parse_pipeline() {
        let result = parse("cat file | grep test").unwrap();
        assert!(matches!(result, Input::Pipeline(_)));
    }

    #[test]
    fn test_parse_empty() {
        let result = parse("").unwrap();
        assert!(matches!(result, Input::Empty));
    }

    #[test]
    fn test_parse_comment() {
        let result = parse("# this is a comment").unwrap();
        assert!(matches!(result, Input::Comment));
    }

    #[test]
    fn test_quoted_string() {
        let mut tokenizer = Tokenizer::new("echo \"hello world\"");
        let tokens = tokenizer.tokenize().unwrap();
        assert_eq!(tokens.len(), 2);
    }
}
