use std::fs;
use std::path::{Path, PathBuf};

const LEVELS: [&str; 5] = ["trace", "debug", "info", "warn", "error"];
const PLAYER_KEYS: [&str; 3] = ["player", "player_name", "gamertag"];

struct LogCall {
    file: PathBuf,
    line: usize,
    args: String,
}

struct LogCallScanner;

impl LogCallScanner {
    fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).expect("read source directory") {
            let path = entry.expect("directory entry").path();
            if path.is_dir() {
                Self::rust_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    fn calls() -> Vec<LogCall> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        Self::rust_files(&root, &mut files);
        files.sort();

        let mut calls = Vec::new();
        for file in files {
            let Ok(source) = fs::read(&file) else { continue };
            let source = String::from_utf8_lossy(&source).into_owned();
            let bytes = source.as_bytes();
            let mut from = 0;
            while let Some(found) = source[from..].find("curia::") {
                let at = from + found;
                from = at + "curia::".len();
                let rest = &source[from..];
                let Some(level) = LEVELS
                    .iter()
                    .find(|l| rest.starts_with(&format!("{l}!(")))
                else {
                    continue;
                };
                let line_start = source[..at].rfind('\n').map_or(0, |i| i + 1);
                if source[line_start..at].trim_start().starts_with("//") {
                    continue;
                }
                let open = from + level.len() + 1;
                if let Some(close) = Self::balanced_end(bytes, open) {
                    calls.push(LogCall {
                        file: file.clone(),
                        line: source[..at].matches('\n').count() + 1,
                        args: source[open + 1..close].to_string(),
                    });
                }
            }
        }
        calls
    }

    // Index of the parenthesis closing the one at `open`, skipping string literals.
    fn balanced_end(bytes: &[u8], open: usize) -> Option<usize> {
        let mut depth = 0usize;
        let mut i = open;
        while i < bytes.len() {
            match bytes[i] {
                b'"' => {
                    i += 1;
                    while i < bytes.len() && bytes[i] != b'"' {
                        if bytes[i] == b'\\' {
                            i += 1;
                        }
                        i += 1;
                    }
                }
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    // Splits argument text into string literal contents and everything else.
    fn tokens(args: &str) -> (Vec<(String, usize)>, String) {
        let bytes = args.as_bytes();
        let mut strings = Vec::new();
        let mut code = String::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'"' {
                let start = i + 1;
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                let end = i.min(bytes.len());
                strings.push((args[start..end].to_string(), code.len()));
                code.push('\u{1}');
            } else {
                code.push(bytes[i] as char);
            }
            i += 1;
        }
        (strings, code)
    }

    fn names_a_player(args: &str) -> Option<String> {
        let (strings, code) = Self::tokens(args);
        let code_bytes: Vec<char> = code.chars().collect();

        let followed_by_key_colon = |end: usize| {
            let mut j = end;
            while j < code_bytes.len() && code_bytes[j].is_whitespace() {
                j += 1;
            }
            code_bytes.get(j) == Some(&':') && code_bytes.get(j + 1) != Some(&':')
        };

        let mut i = 0;
        while i < code_bytes.len() {
            let c = code_bytes[i];
            if c.is_alphanumeric() || c == '_' {
                let start = i;
                while i < code_bytes.len()
                    && (code_bytes[i].is_alphanumeric() || code_bytes[i] == '_')
                {
                    i += 1;
                }
                let ident: String = code_bytes[start..i].iter().collect();
                let preceded_by_path = start >= 2
                    && code_bytes[start - 1] == ':'
                    && code_bytes[start - 2] == ':';
                if PLAYER_KEYS.contains(&ident.as_str())
                    && !preceded_by_path
                    && followed_by_key_colon(i)
                {
                    return Some(format!("field key `{ident}`"));
                }
            } else {
                i += 1;
            }
        }

        let marker_positions: Vec<usize> = code_bytes
            .iter()
            .enumerate()
            .filter(|(_, c)| **c == '\u{1}')
            .map(|(i, _)| i)
            .collect();
        for (n, (text, _)) in strings.iter().enumerate() {
            if PLAYER_KEYS.contains(&text.as_str())
                && marker_positions
                    .get(n)
                    .is_some_and(|p| followed_by_key_colon(p + 1))
            {
                return Some(format!("field key \"{text}\""));
            }
            for hole in text.split('{').skip(1) {
                let name: String = hole
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                let after = hole[name.len()..].chars().next();
                let closes = matches!(after, Some('}') | Some(':'));
                if name.starts_with("player")
                    || (name == "gamertag" && closes)
                    || (name == "name" && closes)
                {
                    return Some(format!("interpolation `{{{name}}}`"));
                }
            }
        }
        None
    }

    fn game_as_string(args: &str) -> bool {
        args.contains("game: \"") || args.contains("game : \"")
    }

    fn describe(call: &LogCall) -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let relative = call.file.strip_prefix(root).unwrap_or(&call.file);
        format!("{}:{}", relative.display(), call.line)
    }
}

#[test]
fn no_log_call_names_a_player() {
    let mut offenders = Vec::new();
    for call in LogCallScanner::calls() {
        if let Some(reason) = LogCallScanner::names_a_player(&call.args) {
            offenders.push(format!("{} ({reason})", LogCallScanner::describe(&call)));
        }
    }
    assert!(
        offenders.is_empty(),
        "log calls that name a player:\n{}",
        offenders.join("\n")
    );
}

#[test]
fn no_log_call_gives_game_as_a_string() {
    let mut offenders = Vec::new();
    for call in LogCallScanner::calls() {
        if LogCallScanner::game_as_string(&call.args) {
            offenders.push(LogCallScanner::describe(&call));
        }
    }
    assert!(
        offenders.is_empty(),
        "log calls that give `game` as a string:\n{}",
        offenders.join("\n")
    );
}
