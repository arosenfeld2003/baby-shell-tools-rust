// ============================================================================
// Baby wc — Implement a simplified wc (word count) in Rust
//
// Counts lines, words, and bytes in files or stdin.
// Supports: -l (lines), -w (words), -c (bytes), combined flags like -lw
// When multiple files given, prints a total line.
//
// Usage: my_wc [-l] [-w] [-c] [FILE...]
// ============================================================================
//
// NEW RUST CONCEPTS INTRODUCED (building on grep):
//
// 1. TRAIT OBJECTS (dyn BufRead) — Write one function that accepts EITHER a
//    file reader OR stdin. `&mut dyn BufRead` means "a mutable reference to
//    any type that implements the BufRead trait." This is polymorphism in Rust.
//
// 2. COMBINED FLAG PARSING — Handling flags like "-lw" by iterating each
//    character with .chars(). Introduces string slicing with [1..].
//
// 3. read_line vs .lines() — read_line preserves the trailing \n so we can
//    count bytes accurately. .lines() strips it (used in grep).
//
// 4. FORMAT WIDTH SPECIFIERS — {:>7} means right-align, pad to width 7.
//    This is how real wc gets its aligned columns.
//
// 5. stdin().lock() — Locking stdin gives us a BufRead-compatible reader.
//    The lock ensures exclusive access (no other thread can read stdin).
// ============================================================================

use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
// `self` in `io::{self, ...}` brings the `io` module itself into scope,
// so we can write `io::stdin()` instead of `std::io::stdin()`.
use std::process;

// --- CONFIG -----------------------------------------------------------------
struct Config {
    files: Vec<String>,       // list of file paths (empty = read from stdin)
    show_lines: bool,
    show_words: bool,
    show_bytes: bool,
}

// A second struct to hold counts for a single input source.
// CONCEPT: usize
//   usize is an unsigned integer sized to the platform's pointer width
//   (64 bits on 64-bit systems). It's the standard type for sizes, counts,
//   and indices in Rust.
struct Counts {
    lines: usize,
    words: usize,
    bytes: usize,
}

// --- ARGUMENT PARSING -------------------------------------------------------
fn parse_args(args: Vec<String>) -> Config {
    let mut show_lines = false;
    let mut show_words = false;
    let mut show_bytes = false;
    let mut files: Vec<String> = Vec::new();

    for arg in args.into_iter().skip(1) {
        if arg.starts_with('-') && arg.len() > 1 {
            // CONCEPT: String slicing with [1..] and .chars()
            //   arg[1..] is a SLICE — a view into the string starting at byte 1
            //   (skipping the '-'). The [start..end] syntax creates a substring
            //   reference without copying.
            //
            //   .chars() returns an iterator over Unicode characters. In Rust,
            //   strings are UTF-8 encoded bytes — you can't just do arg[2] to
            //   get a character. .chars() decodes properly.
            //
            //   This loop handles COMBINED flags like "-lw" by processing each
            //   character separately: 'l' → show_lines, 'w' → show_words.
            for ch in arg[1..].chars() {
                // CONCEPT: match with wildcard _
                //   _ is a WILDCARD pattern that catches anything not matched above.
                //   Rust's match must be EXHAUSTIVE — you must handle every possible
                //   char value. _ is the "everything else" catch-all.
                match ch {
                    'l' => show_lines = true,
                    'w' => show_words = true,
                    'c' => show_bytes = true,
                    _ => {
                        eprintln!("my_wc: invalid option -- '{}'", ch);
                        process::exit(2);
                    }
                }
            }
        } else {
            files.push(arg);
        }
    }

    // If no flags were specified, show all three (default behavior of real wc)
    if !show_lines && !show_words && !show_bytes {
        show_lines = true;
        show_words = true;
        show_bytes = true;
    }

    Config { files, show_lines, show_words, show_bytes }
}

// --- COUNTING LOGIC ---------------------------------------------------------
// CONCEPT: Trait objects — &mut dyn BufRead
//   This is the KEY insight in this project. We want ONE function that works
//   with both files AND stdin.
//
//   BufRead is a TRAIT (interface). Both BufReader<File> and StdinLock implement it.
//   `dyn BufRead` means "I don't know the concrete type at compile time — use
//   DYNAMIC DISPATCH" (like a virtual method call in C++/Java).
//   `&mut` because reading advances a cursor, so it modifies the reader's state.
//
//   This lets us write:
//     count_from_reader(&mut BufReader::new(file))   // for files
//     count_from_reader(&mut stdin.lock())            // for stdin
//   One function, two input sources. This is polymorphism in Rust.
fn count_from_reader(reader: &mut dyn BufRead) -> Counts {
    let mut lines = 0;
    let mut words = 0;
    let mut bytes = 0;

    // CONCEPT: read_line vs .lines()
    //   In grep we used .lines() which STRIPS the trailing \n.
    //   But for wc we need to count BYTES accurately, including the \n.
    //   So we use read_line() which preserves it.
    //
    //   read_line() appends to the buffer (including \n) and returns the
    //   number of bytes read. 0 means EOF.
    let mut line_buf = String::new();
    loop {
        // .clear() resets the buffer to empty WITHOUT freeing its memory.
        // This reuses the same heap allocation each iteration — efficient!
        line_buf.clear();
        let bytes_read = match reader.read_line(&mut line_buf) {
            Ok(n) => n,
            Err(_) => break,
        };
        if bytes_read == 0 {
            break; // EOF
        }

        bytes += bytes_read;
        lines += 1;
        // .split_whitespace() splits on any Unicode whitespace (spaces, tabs, etc.)
        // .count() consumes the iterator and returns the number of elements
        words += line_buf.split_whitespace().count();
    }

    // CONCEPT: Implicit return — no semicolon, no `return` keyword
    Counts { lines, words, bytes }
}

// --- OUTPUT FORMATTING ------------------------------------------------------
fn print_counts(counts: &Counts, config: &Config, label: &str) {
    let mut parts: Vec<String> = Vec::new();

    // CONCEPT: format! width specifiers
    //   {:>7} means: right-align (>), pad to width 7 with spaces.
    //   This is how real wc gets its nice aligned columns.
    //   Other examples:
    //     {:<7}  → left-align
    //     {:^7}  → center
    //     {:0>7} → right-align, pad with zeros
    //   Rust's format! mini-language is similar to Python's f-strings.
    if config.show_lines {
        parts.push(format!("{:>7}", counts.lines));
    }
    if config.show_words {
        parts.push(format!("{:>7}", counts.words));
    }
    if config.show_bytes {
        parts.push(format!("{:>7}", counts.bytes));
    }

    // .join("") concatenates all strings with no separator between them
    let numbers = parts.join("");
    if label.is_empty() {
        println!("{}", numbers);
    } else {
        println!("{} {}", numbers, label);
    }
}

// --- MAIN -------------------------------------------------------------------
fn main() {
    let args: Vec<String> = env::args().collect();
    let config = parse_args(args);

    if config.files.is_empty() {
        // No files given → read from stdin
        // CONCEPT: stdin().lock()
        //   io::stdin() returns a handle to standard input.
        //   .lock() gives us exclusive access and returns a StdinLock which
        //   implements BufRead. This is needed because stdin is shared across
        //   threads — locking ensures safe, buffered reading.
        let stdin = io::stdin();
        let mut reader = stdin.lock();
        let counts = count_from_reader(&mut reader);
        print_counts(&counts, &config, "");
    } else {
        let mut total = Counts { lines: 0, words: 0, bytes: 0 };
        let multiple = config.files.len() > 1;

        for filename in &config.files {
            let file = match File::open(filename) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("my_wc: {}: {}", filename, e);
                    // CONCEPT: continue
                    // Skips to the next iteration of the loop (like in C/Python).
                    // We don't exit — if one file fails, we still process the rest.
                    continue;
                }
            };
            let mut reader = BufReader::new(file);
            let counts = count_from_reader(&mut reader);

            if multiple {
                total.lines += counts.lines;
                total.words += counts.words;
                total.bytes += counts.bytes;
            }

            print_counts(&counts, &config, filename);
        }

        // Print "total" line when multiple files are given (matches real wc behavior)
        if multiple {
            print_counts(&total, &config, "total");
        }
    }
}
