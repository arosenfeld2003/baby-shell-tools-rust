// ============================================================================
// Baby find — Implement a simplified find in Rust
//
// Recursively walks a directory tree, filtering entries by name, type, and size.
// All filters use AND logic (all must match).
//
// Supports: -name (glob pattern), -type f/d, -size +Nk/-Nk, -maxdepth N
//
// Usage: my_find DIR [-name PATTERN] [-type f|d] [-size +Nk|-Nk] [-maxdepth N]
// ============================================================================
//
// NEW RUST CONCEPTS INTRODUCED (building on grep + wc + uniq + cut):
//
// 1. PATH AND PATHBUF — Rust's dedicated filesystem path types.
//      Path   ≈ &str   (borrowed, immutable reference to a path)
//      PathBuf ≈ String (owned, growable path)
//    Why not just strings? Paths have OS-specific behavior (forward vs back
//    slashes, components like ..). Path provides safe methods like .file_name(),
//    .is_dir(), .display(), .exists().
//
// 2. fs::read_dir — Reading directory contents. Returns an iterator of
//    Result<DirEntry> — each entry might fail (permissions, broken symlinks).
//
// 3. RECURSION — A function calling itself. walk() calls walk() for each
//    subdirectory, incrementing depth each time.
//
// 4. &mut bool — A MUTABLE REFERENCE to a boolean. Lets the recursive function
//    communicate "I found something" back to main(). *found = true dereferences
//    the reference to modify the original value (like passing a pointer in C).
//
// 5. Vec<_> TYPE INFERENCE — The _ tells Rust to infer the element type from
//    context. Less typing, same safety.
//
// 6. GLOB MATCHING — A backtracking algorithm to match wildcard patterns
//    (* matches any sequence, ? matches one character).
//
// 7. .to_string_lossy() — Converts OsStr to a String, replacing invalid
//    Unicode with the replacement character. Needed because filenames on some
//    OS's can contain non-UTF-8 bytes, but Rust strings must be valid UTF-8.
// ============================================================================

use std::env;
use std::fs;
// CONCEPT: std::path::Path
//   Path is Rust's type for filesystem paths. It's a borrowed type (like &str)
//   that provides methods for inspecting paths: .file_name(), .is_dir(),
//   .exists(), .display(), etc.
//   PathBuf is the owned version (like String) — you'd use it when you need
//   to store or modify a path.
use std::path::Path;
use std::process;

// --- TYPES ------------------------------------------------------------------
// Using enums with data (learned in cut) to represent filter options.
// Each variant makes the constraint self-documenting.
enum FileType {
    FileOnly,  // -type f: only match regular files
    DirOnly,   // -type d: only match directories
    Any,       // no -type flag: match everything
}

enum SizeFilter {
    LargerThan(u64),   // -size +Nk: file must be larger than N kilobytes
    SmallerThan(u64),  // -size -Nk: file must be smaller than N kilobytes
    None,              // no -size flag: no size constraint
}
// Note: u64 is an unsigned 64-bit integer. Used for file sizes because
// files can be very large (up to 2^64 bytes ≈ 18 exabytes).

struct Config {
    dir: String,                    // starting directory
    name_pattern: Option<String>,   // -name "*.sh" (None if not specified)
    file_type: FileType,
    size_filter: SizeFilter,
    max_depth: Option<usize>,       // -maxdepth N (None if unlimited)
}

// --- ARGUMENT PARSING -------------------------------------------------------
// Uses the same index-based while loop pattern from cut for flags that take
// a next-argument value.
fn parse_args(args: Vec<String>) -> Config {
    if args.len() < 2 {
        eprintln!("Usage: my_find DIR [OPTIONS]");
        process::exit(2);
    }

    let dir = args[1].clone();
    let mut name_pattern: Option<String> = None;
    let mut file_type = FileType::Any;
    let mut size_filter = SizeFilter::None;
    let mut max_depth: Option<usize> = None;

    let mut i = 2; // args[0] is program name, args[1] is DIR
    while i < args.len() {
        // CONCEPT: .as_str() — converts &String to &str
        //   match requires the patterns to be &str literals, but args[i] is a String.
        //   .as_str() creates a &str reference to match against.
        match args[i].as_str() {
            "-name" => {
                i += 1;
                name_pattern = Some(args.get(i).unwrap_or_else(|| {
                    eprintln!("my_find: missing argument to '-name'");
                    process::exit(2);
                }).clone());
            }
            "-type" => {
                i += 1;
                let t = args.get(i).unwrap_or_else(|| {
                    eprintln!("my_find: missing argument to '-type'");
                    process::exit(2);
                });
                // Nested match — match the type argument value
                file_type = match t.as_str() {
                    "f" => FileType::FileOnly,
                    "d" => FileType::DirOnly,
                    _ => {
                        eprintln!("my_find: unknown type '{}'", t);
                        process::exit(2);
                    }
                };
            }
            "-size" => {
                i += 1;
                let s = args.get(i).unwrap_or_else(|| {
                    eprintln!("my_find: missing argument to '-size'");
                    process::exit(2);
                });
                size_filter = parse_size_filter(s);
            }
            "-maxdepth" => {
                i += 1;
                let d = args.get(i).unwrap_or_else(|| {
                    eprintln!("my_find: missing argument to '-maxdepth'");
                    process::exit(2);
                });
                max_depth = Some(d.parse().unwrap_or_else(|_| {
                    eprintln!("my_find: invalid maxdepth: {}", d);
                    process::exit(2);
                }));
            }
            other => {
                eprintln!("my_find: unknown option '{}'", other);
                process::exit(2);
            }
        }
        i += 1;
    }

    Config { dir, name_pattern, file_type, size_filter, max_depth }
}

// Parses a size filter string like "+1k" or "-5k" into a SizeFilter enum.
fn parse_size_filter(s: &str) -> SizeFilter {
    // Expected format: "+Nk" or "-Nk"
    if s.len() < 3 {
        eprintln!("my_find: invalid size: {}", s);
        process::exit(2);
    }

    // String slicing: s[0..1] gets the first character (the sign)
    let sign = &s[0..1];   // "+" or "-"
    let rest = &s[1..];     // "1k"

    // Strip trailing 'k' or 'K'
    let num_str = if rest.ends_with('k') || rest.ends_with('K') {
        &rest[..rest.len() - 1]
    } else {
        rest
    };

    let kilobytes: u64 = num_str.parse().unwrap_or_else(|_| {
        eprintln!("my_find: invalid size: {}", s);
        process::exit(2);
    });

    let bytes = kilobytes * 1024; // convert KB to bytes

    match sign {
        "+" => SizeFilter::LargerThan(bytes),
        "-" => SizeFilter::SmallerThan(bytes),
        _ => {
            eprintln!("my_find: invalid size prefix: {}", sign);
            process::exit(2);
        }
    }
}

// --- GLOB MATCHING ----------------------------------------------------------
// CONCEPT: Implementing an algorithm from scratch
//
// Glob matching supports:
//   * → matches any sequence of zero or more characters
//   ? → matches exactly one character
//   anything else → must match exactly
//
// We implement this as a BACKTRACKING recursive algorithm.

// Entry point: converts strings to char vectors for safe indexing
fn glob_match(pattern: &str, text: &str) -> bool {
    let pat: Vec<char> = pattern.chars().collect();
    let txt: Vec<char> = text.chars().collect();
    glob_match_recursive(&pat, 0, &txt, 0)
}

// CONCEPT: Recursion — a function calling itself
//   This function tries to match pattern[pi..] against text[ti..].
//   It calls itself with advanced indices to try different possibilities.
//
// CONCEPT: &[char] — a slice
//   A borrowed view into a contiguous sequence of chars in memory.
//   Slices are Rust's way of referencing part of a Vec or array without copying.
//
// The algorithm:
//   1. Both pattern and text consumed → match! (base case)
//   2. Pattern exhausted but text remains → no match
//   3. Pattern is '*' → try two paths:
//      a. Skip the * (match zero characters) — advance pattern only
//      b. Consume one text character — advance text, keep * in pattern
//   4. Pattern is '?' or exact match → advance both by one
//   5. Mismatch → no match
//
// Example: pattern "*.sh", text "deploy.sh"
//   * tries matching "deploy" (one char at a time via path b)
//   then .sh matches .sh exactly
//   → true!
fn glob_match_recursive(pat: &[char], pi: usize, txt: &[char], ti: usize) -> bool {
    // Base case: both consumed — match!
    if pi == pat.len() && ti == txt.len() {
        return true;
    }
    // Pattern exhausted but text remains — no match
    if pi == pat.len() {
        return false;
    }

    if pat[pi] == '*' {
        // '*' can match ZERO or more characters
        // Path a: match zero characters (advance pattern only, skip the *)
        if glob_match_recursive(pat, pi + 1, txt, ti) {
            return true;
        }
        // Path b: match one character (advance text, keep * in pattern)
        // The * stays so it can match MORE characters in the next call
        if ti < txt.len() && glob_match_recursive(pat, pi, txt, ti + 1) {
            return true;
        }
        return false;
    }

    // Text exhausted but pattern remains (and it's not *) — no match
    if ti == txt.len() {
        return false;
    }

    // '?' matches any single character, or exact character match
    if pat[pi] == '?' || pat[pi] == txt[ti] {
        return glob_match_recursive(pat, pi + 1, txt, ti + 1);
    }

    // Characters don't match
    false
}

// --- FILTER CHECKS ----------------------------------------------------------
// Checks whether a path matches ALL filters in the config (AND logic).
// Returns false if ANY filter doesn't match.
fn matches_filters(path: &Path, config: &Config) -> bool {
    // CONCEPT: fs::metadata
    //   Returns information about a file: size, type, permissions, timestamps.
    //   Returns Result because the file might not be accessible.
    let metadata = match fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return false, // can't read metadata → skip this entry
    };

    // Check -type filter
    match config.file_type {
        FileType::FileOnly => {
            if !metadata.is_file() { return false; }
        }
        FileType::DirOnly => {
            if !metadata.is_dir() { return false; }
        }
        FileType::Any => {} // no filter — match everything
    }

    // Check -name filter (glob pattern on filename only, not full path)
    if let Some(ref pattern) = config.name_pattern {
        // CONCEPT: path.file_name()
        //   Returns Option<&OsStr> — just the filename component, not the path.
        //   "/tmp/project/deploy.sh" → Some("deploy.sh")
        //   OsStr is Rust's type for OS-native strings (may not be valid UTF-8).
        //
        // CONCEPT: .to_string_lossy()
        //   Converts OsStr → Cow<str>. If the OsStr is valid UTF-8, returns it
        //   as-is (zero-cost). If not, replaces invalid bytes with the Unicode
        //   replacement character (U+FFFD). "Lossy" because data might be lost.
        let filename = match path.file_name() {
            Some(name) => name.to_string_lossy().to_string(),
            None => return false,
        };
        if !glob_match(pattern, &filename) {
            return false;
        }
    }

    // Check -size filter
    // metadata.len() returns the file size in bytes (u64)
    match config.size_filter {
        SizeFilter::LargerThan(threshold) => {
            if metadata.len() <= threshold { return false; }
        }
        SizeFilter::SmallerThan(threshold) => {
            if metadata.len() >= threshold { return false; }
        }
        SizeFilter::None => {} // no filter
    }

    true // all filters passed!
}

// --- RECURSIVE DIRECTORY WALK -----------------------------------------------
// CONCEPT: Recursion
//   walk() calls ITSELF for each subdirectory it finds. Each call increments
//   current_depth by 1. When max_depth is reached, recursion stops.
//
// CONCEPT: &mut bool — mutable reference
//   `found` is a mutable reference to a boolean owned by main().
//   This lets the recursive function communicate "I found at least one match"
//   back up the call stack. `*found = true` DEREFERENCES the reference to
//   modify the original value. Think of it as passing a pointer in C.
fn walk(dir: &Path, config: &Config, current_depth: usize, found: &mut bool) {
    // Check maxdepth — stop recursing if we've gone too deep
    if let Some(max) = config.max_depth {
        if current_depth > max {
            return;
        }
    }

    // CONCEPT: fs::read_dir — reading directory contents
    //   Returns an iterator of Result<DirEntry>. Each entry might fail
    //   (broken symlink, permission denied), so each is wrapped in Result.
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("my_find: '{}': {}", dir.display(), e);
            return;
        }
    };

    // CONCEPT: Vec<_> — type inference with _
    //   The _ tells Rust to INFER the element type from context.
    //   Rust figures out it's Vec<PathBuf> from the .map(|e| e.path()) call.
    //   Less typing, same compile-time safety.
    //
    //   Iterator chain:
    //   .filter_map(|e| e.ok()) — skip any DirEntry errors, unwrap the Ok values
    //   .map(|e| e.path())     — extract the PathBuf from each DirEntry
    //   .collect()             — gather into a Vec
    let mut entry_paths: Vec<_> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    // Sort for deterministic output order (filesystem order is undefined)
    entry_paths.sort();

    for path in entry_paths {
        // Check if this entry matches all filters
        if matches_filters(&path, config) {
            // CONCEPT: path.display()
            //   Returns a Display-able wrapper that handles non-UTF-8 paths
            //   gracefully. Used with println! formatting.
            println!("{}", path.display());
            *found = true; // dereference the &mut bool to set the original to true
        }

        // If it's a directory, recurse into it (depth-first traversal)
        if path.is_dir() {
            walk(&path, config, current_depth + 1, found);
        }
    }
}

// --- MAIN -------------------------------------------------------------------
fn main() {
    let args: Vec<String> = env::args().collect();
    let config = parse_args(args);

    // CONCEPT: Path::new() — creates a &Path from a &str
    //   This is a zero-cost conversion — no allocation, just reinterprets the
    //   string as a path. The Path borrows the String's data.
    let dir = Path::new(&config.dir);
    if !dir.exists() {
        eprintln!("my_find: '{}': No such file or directory", config.dir);
        process::exit(2);
    }

    let mut found = false;
    // Pass &mut found so walk() can set it to true when matches are found
    walk(dir, &config, 1, &mut found);

    // Exit code 1 if nothing was found (matches real find behavior)
    if !found {
        process::exit(1);
    }
}
