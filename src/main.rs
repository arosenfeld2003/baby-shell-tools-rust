// ============================================================================
// Baby grep — Implement a simplified grep in Rust
//
// Searches for a literal string pattern in one or more files.
// Supports: -n (line numbers), -i (case-insensitive), -c (count only)
// When multiple files given, prefixes each match with filename:
//
// Usage: my_grep [-n] [-i] [-c] PATTERN FILE [FILE...]
// ============================================================================
//
// KEY RUST CONCEPTS INTRODUCED IN THIS PROJECT:
//
// 1. OWNERSHIP — Every value in Rust has exactly one owner. When the owner
//    goes out of scope, the value is freed (dropped). No garbage collector needed.
//
// 2. BORROWING (&) — Instead of transferring ownership, you can lend a
//    reference. &str means "I'm borrowing a string." The borrower can read it
//    but can't destroy it. Think of lending a book to a friend.
//
// 3. STRUCTS — Group related data into a single type (like a class without
//    methods, or a C struct). Fields have names and types.
//
// 4. RESULT<T, E> — Rust has NO exceptions. Functions that can fail return
//    Result: either Ok(value) on success or Err(error) on failure. You MUST
//    handle both cases — the compiler enforces this.
//
// 5. MATCH — Pattern matching, like a switch statement that's exhaustive.
//    The compiler ensures you handle every possible case.
//
// 6. ITERATORS — Lazy, chainable sequences. .skip(), .enumerate(), .collect()
//    are all iterator adapters that transform data without intermediate allocations.
//
// 7. MACROS (!) — println!, eprintln!, format! are macros, not functions.
//    The ! suffix is the giveaway. Macros generate code at compile time and can
//    accept variable numbers of arguments.
//
// 8. IMPLICIT RETURN — The last expression in a function (without a semicolon)
//    is the return value. No `return` keyword needed.
// ============================================================================

// --- IMPORTS ----------------------------------------------------------------
// Rust's standard library (std) is organized into modules.
// `use` brings items into scope — similar to `import` in Python or `#include` in C.
use std::env;           // Access command-line arguments (env::args())
use std::fs::File;      // Open files on the filesystem
use std::io::{BufRead, BufReader}; // Read files efficiently line by line
use std::process;       // Exit the program with a status code

// CONCEPT: BufRead vs BufReader
//   BufReader is a STRUCT — it wraps a File and buffers reads (reads chunks
//   at a time instead of byte-by-byte, which is much faster).
//   BufRead is a TRAIT (like an interface) — it provides the .lines() method.
//   You need it in scope for .lines() to work on a BufReader.

// --- CONFIG STRUCT ----------------------------------------------------------
// CONCEPT: Structs
// A struct groups related data together. Each field has a name and a type.
// Why a struct? Instead of passing 5 separate variables to every function,
// we bundle them into one Config. Cleaner signatures, easier maintenance.
struct Config {
    pattern: String,          // The search string
    files: Vec<String>,       // List of file paths to search
    // CONCEPT: Vec<T> — a vector (dynamic array). Like ArrayList<String>
    // in Java or just a list in Python. Grows and shrinks at runtime.
    show_line_numbers: bool,  // -n flag
    case_insensitive: bool,   // -i flag
    count_only: bool,         // -c flag
}

// --- ARGUMENT PARSING -------------------------------------------------------
// CONCEPT: Functions
//   fn declares a function.
//   args: Vec<String> — takes OWNERSHIP of the vector (the caller can't use it after).
//   -> Config — return type.
fn parse_args(args: Vec<String>) -> Config {
    // CONCEPT: let mut
    // Variables are IMMUTABLE by default in Rust. You must write `mut` to allow
    // modification. This is a safety feature — the compiler catches accidental mutations.
    let mut show_line_numbers = false;
    let mut case_insensitive = false;
    let mut count_only = false;
    let mut positional: Vec<String> = Vec::new();

    // CONCEPT: Iterators
    //   .into_iter() consumes the vector, yielding owned String values.
    //   .skip(1) skips args[0] (the program name, like argv[0] in C).
    //   This is idiomatic Rust — more expressive than index-based loops.
    for arg in args.into_iter().skip(1) {
        if arg == "-n" {
            show_line_numbers = true;
        } else if arg == "-i" {
            case_insensitive = true;
        } else if arg == "-c" {
            count_only = true;
        } else {
            positional.push(arg);
            // push() takes ownership of `arg` and moves it into the vector
        }
    }

    if positional.len() < 2 {
        // CONCEPT: eprintln! vs println!
        //   println! writes to stdout (normal output).
        //   eprintln! writes to stderr (error messages).
        //   The ! means these are MACROS — they can accept format strings with
        //   variable numbers of arguments, something regular functions can't do.
        eprintln!("Usage: my_grep [-n] [-i] [-c] PATTERN FILE [FILE...]");
        process::exit(1);
    }

    // .remove(0) takes the first element OUT of the vector, shifting everything left.
    // After this, `positional` only contains the file paths.
    let pattern = positional.remove(0);
    let files = positional;

    // CONCEPT: Implicit return + field init shorthand
    // No semicolon → this expression IS the return value.
    // When variable name matches field name, write `pattern` instead of `pattern: pattern`.
    Config {
        pattern,
        files,
        show_line_numbers,
        case_insensitive,
        count_only,
    }
}

// --- FILE SEARCHING ---------------------------------------------------------
// CONCEPT: References (&)
//   &str — a borrowed string slice. We're lending the filename to this function
//   without giving up ownership. The caller still owns it.
//   &Config — a borrowed reference to Config. Same idea — read-only access.
//   Think of it like lending a book: the function can read it but can't destroy it.
fn search_file(filename: &str, config: &Config, multiple_files: bool) {
    // CONCEPT: Result and match
    //   File::open() returns Result<File, Error>.
    //   match forces us to handle BOTH Ok and Err cases.
    //   The compiler won't let you ignore a Result — this prevents bugs like
    //   "forgot to check if the file opened successfully."
    let file = match File::open(filename) {
        Ok(f) => f,       // Success: unwrap the File
        Err(e) => {        // Failure: print error and return early
            eprintln!("my_grep: {}: {}", filename, e);
            return;
        }
    };

    // Wrap the raw file in a buffered reader for efficient line-by-line reading.
    let reader = BufReader::new(file);
    let mut match_count = 0;

    // CONCEPT: if as an expression
    // In Rust, if/else RETURNS A VALUE. You can assign the result directly.
    // Both branches must return the same type (here, String).
    let pattern_to_match = if config.case_insensitive {
        config.pattern.to_lowercase()
    } else {
        // .clone() makes a deep copy of the string. Needed because we want a
        // new owned String, and config.pattern is behind a reference.
        config.pattern.clone()
    };

    // CONCEPT: .lines() + .enumerate() — iterator chaining
    //   .lines() returns an iterator over each line (stripping the trailing \n).
    //   .enumerate() wraps each item with its 0-based index:
    //     (0, first_line), (1, second_line), (2, third_line)...
    //   Tuple destructuring (line_number, line_result) unpacks each pair.
    for (line_number, line_result) in reader.lines().enumerate() {
        // Each line_result is a Result<String, Error> because reading can fail
        let line = match line_result {
            Ok(l) => l,
            Err(e) => {
                eprintln!("my_grep: error reading {}: {}", filename, e);
                return;
            }
        };

        let line_to_check = if config.case_insensitive {
            line.to_lowercase()
        } else {
            line.clone()
        };

        // .contains() does literal substring matching — exactly what the assignment asks for
        if line_to_check.contains(&pattern_to_match) {
            match_count += 1;

            if !config.count_only {
                // Build the output string piece by piece
                let mut output = String::new();

                // When multiple files are given, prefix with "filename:"
                if multiple_files {
                    output.push_str(filename); // append a &str to the String
                    output.push(':');           // append a single char
                }

                // -n flag: prefix with "line_number:"
                if config.show_line_numbers {
                    // line_number is 0-based from enumerate(), so +1 for 1-based display
                    output.push_str(&(line_number + 1).to_string());
                    output.push(':');
                }

                output.push_str(&line);
                println!("{}", output);
            }
        }
    }

    // -c flag: print count instead of matching lines
    if config.count_only {
        if multiple_files {
            println!("{}:{}", filename, match_count);
        } else {
            println!("{}", match_count);
        }
    }
}

// --- MAIN -------------------------------------------------------------------
fn main() {
    // CONCEPT: env::args() + .collect()
    //   env::args() returns an iterator of command-line arguments.
    //   .collect() transforms an iterator into a collection.
    //   The : Vec<String> type annotation tells Rust WHICH collection to create
    //   (.collect() is generic — it can produce many different collection types).
    let args: Vec<String> = env::args().collect();
    let config = parse_args(args);
    let multiple_files = config.files.len() > 1;

    // CONCEPT: &config.files — iterate by reference
    // We use & so we don't consume the vector. Each `filename` is a &String.
    for filename in &config.files {
        search_file(filename, &config, multiple_files);
    }
}
