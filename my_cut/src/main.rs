// ============================================================================
// Baby cut — Implement a simplified cut in Rust
//
// Extracts fields (by delimiter) or character positions from each line.
// Supports: -f (field selection), -d (custom delimiter), -c (character positions)
// Range formats: "3" (single), "2-4" (bounded), "3-" (open-ended), "1,3" (comma-list)
// Reads from a file or stdin.
//
// Usage: my_cut -f FIELDS [-d DELIM] [FILE]
//        my_cut -c CHARS [FILE]
// ============================================================================
//
// NEW RUST CONCEPTS INTRODUCED (building on grep + wc + uniq):
//
// 1. ENUM WITH DATA — Rust's most powerful feature. Each variant of an enum
//    can carry different types and amounts of data. This makes impossible
//    states unrepresentable at compile time.
//
// 2. .parse() — Converts a string to any type that implements FromStr.
//    The target type is inferred from context (type annotation).
//
// 3. CLOSURES — Anonymous functions using |params| body syntax.
//    Used with .unwrap_or_else(), .filter_map(), etc.
//
// 4. filter_map — Combines .filter() and .map() in one step. The closure
//    returns Option<T>: Some(value) to keep, None to skip.
//
// 5. .get() SAFE INDEXING — Returns Option<&T> instead of panicking on
//    out-of-bounds. Much safer than direct indexing with [].
//
// 6. INDEX-BASED while LOOP — When flags take a "next argument" value
//    (like -f 2-3), we need manual index control to skip ahead.
// ============================================================================

use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::process;

// --- TYPES ------------------------------------------------------------------
// CONCEPT: Enum with data — Rust's killer feature
//
// In most languages, enums are just named integers (RED=0, GREEN=1, BLUE=2).
// In Rust, each enum VARIANT can carry different types and amounts of data.
//
// Think of it as a TAGGED UNION — one value that can be one of several shapes:
//   Range::Single(3)         holds one number
//   Range::Bounded(2, 4)     holds two numbers
//   Range::From(3)           holds one number (different meaning than Single)
//
// WHY is this powerful? It makes IMPOSSIBLE STATES UNREPRESENTABLE.
// A Bounded range always has start AND end. A From range always has just start.
// The type system enforces this at compile time — no runtime checks needed.
enum Range {
    Single(usize),           // "3"     → just index 3
    Bounded(usize, usize),   // "2-4"   → indices 2 through 4
    From(usize),             // "3-"    → index 3 to end of line
}

// The operating mode — either extracting fields or characters.
// Fields carries BOTH a Vec<Range> AND a char (the delimiter).
// Characters carries only a Vec<Range>.
// You can't accidentally have a Characters mode with a delimiter — the type
// system prevents it.
enum Mode {
    Fields(Vec<Range>, char),   // -f ranges + delimiter character
    Characters(Vec<Range>),     // -c ranges (no delimiter)
}

struct Config {
    mode: Mode,
    filename: Option<String>,
}

// --- RANGE PARSING ----------------------------------------------------------
// Parses a range specification string like "1,3" or "2-4" or "3-" into
// a vector of Range enum values.
fn parse_range_spec(spec: &str) -> Vec<Range> {
    let mut ranges = Vec::new();

    // Split on commas first: "1,3-5" → ["1", "3-5"]
    for part in spec.split(',') {
        // .find('-') returns Option<usize> — the position of '-' if found
        if let Some(dash_pos) = part.find('-') {
            // String slicing: part[..dash_pos] is everything before the dash
            //                 part[dash_pos+1..] is everything after the dash
            let left = &part[..dash_pos];
            let right = &part[dash_pos + 1..];

            if right.is_empty() {
                // "3-" → open-ended range from index 3 to end
                // CONCEPT: .parse() and .unwrap_or_else()
                //   .parse() converts a &str to any type implementing FromStr.
                //   The target type (usize) is inferred from the : usize annotation.
                //   .unwrap_or_else(|_| { ... }) — if parsing fails, run this closure.
                //
                // CONCEPT: Closures
                //   |_| { ... } is an anonymous function (closure). The |_| is the
                //   parameter list — the _ means we receive the error but ignore it.
                //   Closures can capture variables from surrounding scope.
                let start: usize = left.parse().unwrap_or_else(|_| {
                    eprintln!("my_cut: invalid range: {}", part);
                    process::exit(2);
                });
                ranges.push(Range::From(start));
            } else {
                // "2-4" → bounded range
                let start: usize = left.parse().unwrap_or_else(|_| {
                    eprintln!("my_cut: invalid range: {}", part);
                    process::exit(2);
                });
                let end: usize = right.parse().unwrap_or_else(|_| {
                    eprintln!("my_cut: invalid range: {}", part);
                    process::exit(2);
                });
                ranges.push(Range::Bounded(start, end));
            }
        } else {
            // "3" → single index, no dash found
            let index: usize = part.parse().unwrap_or_else(|_| {
                eprintln!("my_cut: invalid range: {}", part);
                process::exit(2);
            });
            ranges.push(Range::Single(index));
        }
    }

    ranges
}

// Expands Range values into a flat, sorted, deduplicated list of 0-based indices.
// Example: [Range::Bounded(2, 4)] with max_len=5 → [1, 2, 3] (converted from 1-based)
//
// CONCEPT: &[Range] — a slice reference
//   &[Range] is a borrowed slice — a view into a Vec<Range> or array.
//   It's the idiomatic way to accept "a sequence of Ranges" without requiring
//   a specific collection type. More flexible than &Vec<Range>.
fn expand_ranges(ranges: &[Range], max_len: usize) -> Vec<usize> {
    let mut indices: Vec<usize> = Vec::new();

    for range in ranges {
        // CONCEPT: Matching on enum with data — destructuring
        //   When you match on an enum, you DESTRUCTURE the data inside.
        //   `n`, `start`, `end` become local variables bound to the values
        //   stored in that variant. The compiler ensures every variant is handled.
        //
        //   *n — the asterisk DEREFERENCES the reference. When matching on a
        //   reference (&Range), the bound variables are references too (&usize).
        //   *n converts &usize to usize so we can do arithmetic.
        match range {
            Range::Single(n) => {
                if *n >= 1 && *n <= max_len {
                    indices.push(n - 1); // convert 1-based input to 0-based index
                }
            }
            Range::Bounded(start, end) => {
                let s = if *start >= 1 { *start } else { 1 };
                let e = if *end <= max_len { *end } else { max_len };
                // s..=e is an INCLUSIVE range (includes both endpoints)
                // s..e would be exclusive (excludes the end)
                for i in s..=e {
                    indices.push(i - 1);
                }
            }
            Range::From(start) => {
                let s = if *start >= 1 { *start } else { 1 };
                for i in s..=max_len {
                    indices.push(i - 1);
                }
            }
        }
    }

    indices.sort();
    indices.dedup(); // remove adjacent duplicates (like our uniq!)
    indices
}

// --- ARGUMENT PARSING -------------------------------------------------------
// CONCEPT: Index-based while loop
//   Some flags take a NEXT ARGUMENT as their value (like -f 2-3 where "2-3"
//   is the value for -f). A for loop can't skip ahead, so we use a while loop
//   with manual index control: when we see -f, we do i += 1 to grab the next arg.
//
//   We also handle the NO-SPACE variant: -f2-3, -d:, -c1-5
//   by checking starts_with("-f") and slicing off the first 2 chars: arg[2..]
fn parse_args(args: Vec<String>) -> Config {
    let mut field_spec: Option<String> = None;
    let mut char_spec: Option<String> = None;
    let mut delimiter: Option<char> = None;
    let mut filename: Option<String> = None;

    let mut i = 1; // skip program name (args[0])
    while i < args.len() {
        let arg = &args[i];

        if arg == "-f" {
            i += 1; // advance to the next argument (the field spec value)
            // CONCEPT: .get() — safe indexing
            //   args.get(i) returns Option<&String>:
            //     Some(&value) if index exists
            //     None if index is out of bounds
            //   Unlike args[i], this won't PANIC on invalid index.
            field_spec = Some(args.get(i).unwrap_or_else(|| {
                eprintln!("my_cut: option requires an argument -- 'f'");
                process::exit(2);
            }).clone()); // .clone() makes an owned copy of the &String
        } else if arg.starts_with("-f") {
            // Handle "-f2-3" (no space between flag and value)
            field_spec = Some(arg[2..].to_string());
        } else if arg == "-c" {
            i += 1;
            char_spec = Some(args.get(i).unwrap_or_else(|| {
                eprintln!("my_cut: option requires an argument -- 'c'");
                process::exit(2);
            }).clone());
        } else if arg.starts_with("-c") {
            // Handle "-c1-5" (no space)
            char_spec = Some(arg[2..].to_string());
        } else if arg == "-d" {
            i += 1;
            let d = args.get(i).unwrap_or_else(|| {
                eprintln!("my_cut: option requires an argument -- 'd'");
                process::exit(2);
            });
            // .chars().next() gets the first character of the delimiter string
            // .unwrap_or('\t') falls back to tab if the string is empty
            delimiter = Some(d.chars().next().unwrap_or('\t'));
        } else if arg.starts_with("-d") {
            // Handle "-d:" (no space)
            delimiter = Some(arg[2..].chars().next().unwrap_or('\t'));
        } else if !arg.starts_with('-') {
            filename = Some(arg.clone());
        } else {
            eprintln!("my_cut: invalid option -- '{}'", arg);
            process::exit(2);
        }

        i += 1;
    }

    // Build the Mode enum based on which flags were provided
    // CONCEPT: if let — pattern matching in an if condition
    //   `if let Some(spec) = field_spec` means:
    //   "If field_spec is Some, extract the inner value as `spec`"
    //   This MOVES the String out of the Option (field_spec is consumed).
    let mode = if let Some(spec) = field_spec {
        let delim = delimiter.unwrap_or('\t'); // default delimiter is tab
        Mode::Fields(parse_range_spec(&spec), delim)
    } else if let Some(spec) = char_spec {
        Mode::Characters(parse_range_spec(&spec))
    } else {
        eprintln!("Usage: my_cut -f FIELDS [-d DELIM] [FILE] | -c CHARS [FILE]");
        process::exit(2);
    };

    Config { mode, filename }
}

// --- LINE PROCESSING --------------------------------------------------------
fn process_line(line: &str, config: &Config) {
    // Match on the Mode enum to determine what extraction to perform
    match &config.mode {
        Mode::Fields(ranges, delimiter) => {
            // .split(*delimiter) splits the line on the delimiter character
            // *delimiter dereferences the &char to get the char value
            // .collect() gathers the iterator into a Vec<&str>
            let fields: Vec<&str> = line.split(*delimiter).collect();
            let indices = expand_ranges(ranges, fields.len());

            // CONCEPT: filter_map — filter and transform in one step
            //   .iter() iterates by reference over the indices
            //   .filter_map(|&i| ...) — the closure returns Option<T>:
            //     Some(value) → keep it in the result
            //     None → skip it (index was out of bounds)
            //
            //   fields.get(i) returns Option<&&str> (safe indexing)
            //   .copied() converts Option<&&str> to Option<&str>
            //   (copies the reference itself, NOT the string data)
            let selected: Vec<&str> = indices
                .iter()
                .filter_map(|&i| fields.get(i).copied())
                .collect();

            // Rejoin selected fields with the original delimiter
            let delim_str: String = delimiter.to_string();
            println!("{}", selected.join(&delim_str));
        }
        Mode::Characters(ranges) => {
            // .chars() returns an iterator over Unicode characters
            // We collect into Vec<char> so we can index by position
            let chars: Vec<char> = line.chars().collect();
            let indices = expand_ranges(ranges, chars.len());

            // CONCEPT: Collecting chars into a String
            //   An iterator of &char can be .collect()'d directly into a String.
            //   Rust knows how to build a String from chars because String
            //   implements FromIterator<char>.
            let selected: String = indices
                .iter()
                .filter_map(|&i| chars.get(i))
                .collect();

            println!("{}", selected);
        }
    }
}

// Reads lines from any BufRead source and processes each one.
// (Same &mut dyn BufRead pattern from wc and uniq.)
fn process_reader(reader: &mut dyn BufRead, config: &Config) {
    let mut buf = String::new();
    loop {
        buf.clear();
        match reader.read_line(&mut buf) {
            Ok(0) => break, // EOF
            Ok(_) => {
                let line = buf.trim_end_matches('\n').trim_end_matches('\r');
                process_line(line, config);
            }
            Err(_) => break,
        }
    }
}

// --- MAIN -------------------------------------------------------------------
fn main() {
    let args: Vec<String> = env::args().collect();
    let config = parse_args(args);

    // Same file-or-stdin pattern as uniq
    match &config.filename {
        Some(filename) => {
            let file = match File::open(filename) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("my_cut: {}: {}", filename, e);
                    process::exit(1);
                }
            };
            let mut reader = BufReader::new(file);
            process_reader(&mut reader, &config);
        }
        None => {
            let stdin = io::stdin();
            let mut reader = stdin.lock();
            process_reader(&mut reader, &config);
        }
    }
}
