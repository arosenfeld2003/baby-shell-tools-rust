// ============================================================================
// Baby uniq — Implement a simplified uniq in Rust
//
// Filters adjacent duplicate lines (NOT all duplicates — only consecutive ones).
// This is why real uniq is almost always used with sort: `sort file | uniq -c`
//
// Supports: -c (count), -d (duplicates only), -u (unique only), -i (case-insensitive)
// Reads from a file or stdin.
//
// Usage: my_uniq [-c] [-d] [-u] [-i] [FILE]
// ============================================================================
//
// NEW RUST CONCEPTS INTRODUCED (building on grep + wc):
//
// 1. OPTION<T> — Rust's replacement for null/nil. A value is either:
//      Some(value) — there IS a value
//      None        — there ISN'T a value
//    The compiler FORCES you to check before using the value, eliminating
//    null pointer crashes entirely.
//
// 2. MATCHING ON OPTION — Using `match` to handle Some vs None, and
//    `if let` as shorthand when you only care about one variant.
//
// 3. `ref` KEYWORD — When pattern matching on an Option that you still own,
//    `ref` borrows the inner value instead of moving it out.
//
// 4. STATEFUL ITERATION — Tracking the "previous line" across loop iterations
//    using Option<String>. Starts as None, becomes Some after the first line.
//
// 5. ALGORITHM INSIGHT — Only adjacent duplicates means we only need to track
//    ONE previous line, not a hashmap of all lines seen. O(1) memory.
// ============================================================================

use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::process;

// --- CONFIG -----------------------------------------------------------------
struct Config {
    // CONCEPT: Option<String>
    //   filename is either None (read from stdin) or Some("file.txt") (read from file).
    //   Rust has NO null/nil. Option<T> is the safe alternative:
    //     Some(value) — a value exists
    //     None        — no value
    //   The compiler won't let you use the inner value without checking first.
    filename: Option<String>,
    show_count: bool,          // -c: prefix lines with occurrence count
    only_duplicates: bool,     // -d: print only lines that repeat
    only_unique: bool,         // -u: print only lines that DON'T repeat
    case_insensitive: bool,    // -i: ignore case when comparing
}

// --- ARGUMENT PARSING -------------------------------------------------------
fn parse_args(args: Vec<String>) -> Config {
    let mut show_count = false;
    let mut only_duplicates = false;
    let mut only_unique = false;
    let mut case_insensitive = false;
    let mut filename: Option<String> = None; // starts as None

    for arg in args.into_iter().skip(1) {
        if arg.starts_with('-') && arg.len() > 1 {
            // Same combined-flag parsing as wc: "-cdi" processes each char
            for ch in arg[1..].chars() {
                match ch {
                    'c' => show_count = true,
                    'd' => only_duplicates = true,
                    'u' => only_unique = true,
                    'i' => case_insensitive = true,
                    _ => {
                        eprintln!("my_uniq: invalid option -- '{}'", ch);
                        process::exit(2);
                    }
                }
            }
        } else {
            // Non-flag argument → it's the filename
            // Some(arg) wraps the String in an Option, changing it from None to Some
            filename = Some(arg);
        }
    }

    Config {
        filename,
        show_count,
        only_duplicates,
        only_unique,
        case_insensitive,
    }
}

// --- HELPER: COMPARE TWO LINES ---------------------------------------------
// A small pure function that compares two string slices.
// CONCEPT: &str parameters
//   Both `a` and `b` are borrowed string slices — the caller retains ownership.
//   The function just reads them and returns a bool.
fn lines_equal(a: &str, b: &str, case_insensitive: bool) -> bool {
    if case_insensitive {
        a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

// --- OUTPUT A GROUP ---------------------------------------------------------
// Called when we've finished counting a group of adjacent identical lines.
// Decides whether to print based on -d and -u flags.
fn output_group(line: &str, count: usize, config: &Config) {
    // -d: only print if count > 1 (the line was duplicated)
    if config.only_duplicates && count <= 1 {
        return;
    }
    // -u: only print if count == 1 (the line appeared exactly once)
    if config.only_unique && count > 1 {
        return;
    }

    if config.show_count {
        // {:>7} right-aligns the count in a 7-character-wide field (matches real uniq)
        println!("{:>7} {}", count, line);
    } else {
        println!("{}", line);
    }
}

// --- CORE LOGIC: PROCESS LINES ----------------------------------------------
// Uses &mut dyn BufRead (trait object) so this works with both files and stdin.
// (Same technique we learned in wc.)
fn process_lines(reader: &mut dyn BufRead, config: &Config) {
    // CONCEPT: Option for state tracking
    //   current_line starts as None — before we've read anything, there IS no
    //   "previous line." After the first line, it becomes Some("first line").
    //   This is much cleaner than using an empty string or a boolean flag.
    let mut current_line: Option<String> = None;
    let mut count: usize = 0;

    let mut buf = String::new();
    loop {
        buf.clear();
        let bytes_read = match reader.read_line(&mut buf) {
            Ok(n) => n,
            Err(_) => break,
        };
        if bytes_read == 0 {
            break; // EOF
        }

        // Strip trailing newline characters (handles both \n and \r\n)
        let line = buf.trim_end_matches('\n').trim_end_matches('\r').to_string();

        // CONCEPT: Matching on &Option — match &current_line
        //   We match on a REFERENCE to the Option (using &) so we don't consume
        //   (move) it. Inside Some(prev), `prev` is a &String — a reference to
        //   the string inside the Option.
        //
        //   The algorithm:
        //   1. None → first line ever, start tracking it
        //   2. Some(prev) where prev == line → same group, increment count
        //   3. Some(prev) where prev != line → new group, output old, start new
        match &current_line {
            None => {
                // First line — start a new group
                current_line = Some(line);
                count = 1;
            }
            Some(prev) => {
                if lines_equal(prev, &line, config.case_insensitive) {
                    // Same as previous line — extend the current group
                    count += 1;
                } else {
                    // Different line — output the completed group, start a new one
                    output_group(prev, count, config);
                    current_line = Some(line);
                    count = 1;
                }
            }
        }
    }

    // CONCEPT: if let — shorthand pattern matching
    //   `if let Some(ref line) = current_line` means:
    //   "If current_line is Some, extract the inner value as `line`."
    //   This is syntactic sugar for a full match where the None arm does nothing.
    //
    //   `ref` BORROWS the value inside the Option instead of moving it out.
    //   Without `ref`, Rust would try to move the String out of the Option,
    //   which would leave current_line in an invalid state.
    //
    //   Don't forget the last group! When we hit EOF, the final group hasn't
    //   been output yet because we only output when we see a DIFFERENT line.
    if let Some(ref line) = current_line {
        output_group(line, count, config);
    }
}

// --- MAIN -------------------------------------------------------------------
fn main() {
    let args: Vec<String> = env::args().collect();
    let config = parse_args(args);

    // CONCEPT: Matching on Option to choose input source
    //   Same pattern as the if/else in wc, but using match on the Option directly.
    //   Some(filename) → open the file
    //   None → use stdin
    match &config.filename {
        Some(filename) => {
            let file = match File::open(filename) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("my_uniq: {}: {}", filename, e);
                    process::exit(1);
                }
            };
            let mut reader = BufReader::new(file);
            process_lines(&mut reader, &config);
        }
        None => {
            let stdin = io::stdin();
            let mut reader = stdin.lock();
            process_lines(&mut reader, &config);
        }
    }
}
