//! The committed documents, checked where they state a fact something else
//! owns: a command path the binary parses, a release target the build
//! produces, an installer URL the binary prints. Prose is reviewed, not tested.

mod support;

/// The contract must not name what the CLI cannot do.
///
/// Both documents describe commands, flags and envelope names in prose, and
/// prose drifts. The command tree is the oracle: every `flute2 …` invocation
/// spelled out in either file has to parse as far as its subcommand path.
#[test]
fn every_documented_command_path_exists() {
    let paths = documented_command_paths();
    assert!(
        paths.len() > 15,
        "only {} invocations were found in the documents",
        paths.len()
    );
    for path in &paths {
        let args: Vec<&str> = path.iter().map(String::as_str).collect();
        // `--help` on the path proves the subcommand resolves without running
        // it, so a documented example cannot charge anything from a test.
        support::bin_without_credentials()
            .args(&args)
            .arg("--help")
            .assert()
            .success();
    }
}

/// Every `flute2 …` invocation in the two documents, reduced to its subcommand
/// path.
///
/// Two spans, because the documents write invocations two ways. Inside prose an
/// invocation is backticked, and the closing backtick is the end of it — a
/// sentence continuing "…lists the account's processors" would otherwise read
/// as three more subcommands. Inside a fenced block it runs to the end of the
/// line.
///
/// Within a span, the path is the leading run of bare lowercase words: a flag,
/// a placeholder like `<id>`, or a pipe ends it. So
/// `flute2 --output json transactions list --all` and
/// `flute2 transactions get <id>` both reduce to what a tree walk produces.
fn documented_command_paths() -> std::collections::BTreeSet<Vec<String>> {
    const GLOBAL_FLAGS: [&str; 2] = ["--output", "--profile"];
    const GLOBAL_VALUES: [&str; 6] = ["json", "table", "quiet", "sandbox", "production", "prod"];

    let mut out = std::collections::BTreeSet::new();
    for file in ["agents.md", "readme.md", "docs/migrating-from-v1.md"] {
        let text = std::fs::read_to_string(file).unwrap_or_else(|_| panic!("{file}"));
        for line in text.lines() {
            let mut from = 0;
            while let Some(at) = line[from..].find("flute2 ") {
                let start = from + at;
                let after = start + "flute2 ".len();
                let backticked = start > 0 && line.as_bytes()[start - 1] == b'`';
                let end = if backticked {
                    line[after..].find('`').map_or(line.len(), |n| after + n)
                } else {
                    line.len()
                };
                from = after;

                let mut path: Vec<String> = Vec::new();
                for word in line[after..end].split_whitespace() {
                    if GLOBAL_FLAGS.contains(&word) {
                        continue;
                    }
                    // A global flag's value, before the path has started.
                    if path.is_empty() && GLOBAL_VALUES.contains(&word) {
                        continue;
                    }
                    if !word.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                        || word.starts_with('-')
                    {
                        break;
                    }
                    path.push(word.to_string());
                }
                if !path.is_empty() {
                    out.insert(path);
                }
            }
        }
    }
    out
}

/// **The reinstall hint and the readme advertise the same install paths.**
///
/// `update` prints the hint when there is no install receipt and the readme
/// reaches everyone else. An install path in one and not the other sends a
/// user to something that does not exist, and the failure surfaces on the
/// machine of whoever read the wrong document.
#[test]
fn the_reinstall_hint_and_the_readme_name_one_installer() {
    let hint = flute_cli2::update::reinstall_hint();
    let readme = std::fs::read_to_string("readme.md").expect("readme.md");

    for installer in ["flute2-installer.sh", "flute2-installer.ps1"] {
        let url = hint
            .split_whitespace()
            .find(|word| word.ends_with(installer))
            .unwrap_or_else(|| panic!("the reinstall hint names no {installer} URL"));
        assert!(
            readme.contains(url),
            "readme.md does not install from {url}"
        );
    }

    // The release publishes the formula to the v2 tap, and both documents
    // install from that tap and no other.
    let brew = "brew install getflute/flute-cli-v2/flute2";
    for (document, text) in [
        ("the reinstall hint", hint.as_str()),
        ("readme.md", readme.as_str()),
    ] {
        assert!(text.contains(brew), "{document} does not name `{brew}`");
    }
}

/// **Every target the release builds is named in the readme.**
///
/// One direction only: each triple in `dist-workspace.toml` must appear in
/// `readme.md`. The triples are what a reader checks their machine against
/// before running an installer, so a built platform the readme omits is a
/// download nobody knows to ask for. `dist-workspace.toml` is the oracle
/// because it is what cargo-dist actually builds from.
#[test]
fn the_readme_names_every_release_target() {
    let manifest: toml::Value = std::fs::read_to_string("dist-workspace.toml")
        .expect("dist-workspace.toml")
        .parse()
        .expect("dist-workspace.toml is valid TOML");
    let targets = manifest["dist"]["targets"]
        .as_array()
        .expect("dist.targets is an array");
    assert!(!targets.is_empty(), "dist.targets is empty");

    let readme = std::fs::read_to_string("readme.md").expect("readme.md");
    for target in targets {
        let triple = target.as_str().expect("a target triple");
        assert!(
            readme.contains(triple),
            "readme.md does not name the release target {triple}"
        );
    }
}

/// Each command in agents.md's Common intents table is one an agent copies
/// whole, so it has to carry every argument its command requires. A
/// placeholder (`<id>`, `…`) stands in for a value; an optional `[…]` part is
/// left out.
#[test]
fn every_common_intent_carries_its_required_arguments() {
    use clap::Parser;
    let agents =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/agents.md")).unwrap();
    let table = agents
        .split("| Intent | Command |")
        .nth(1)
        .expect("agents.md has a Common intents table");
    let rows: Vec<&str> = table
        .lines()
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .collect();
    assert!(rows.len() > 5, "the table was not found: {rows:?}");

    let mut checked = 0;
    let mut missing = Vec::new();
    for row in rows {
        let command_cell = row.split('|').nth(2).unwrap_or_default();
        // A one-word span names a field in the row's note, not a command.
        for span in command_cell
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|s| s.contains(' '))
        {
            let span = span.trim_start_matches("flute2 ").trim_start_matches("… ");
            let words = placeholders_filled(span);
            if words
                .first()
                .is_none_or(|w| w.starts_with('-') && w != "--output")
            {
                continue;
            }
            let mut argv = vec!["flute2".to_string()];
            argv.extend(words);
            checked += 1;
            if let Err(e) = flute_cli2::cli::Cli::try_parse_from(&argv) {
                use clap::error::ErrorKind::*;
                if matches!(
                    e.kind(),
                    MissingRequiredArgument | InvalidSubcommand | UnknownArgument
                ) {
                    missing.push(format!("{span}\n{e}"));
                }
            }
        }
    }
    assert!(checked > 5, "no commands were checked");
    assert!(missing.is_empty(), "{}", missing.join("\n\n"));
}

/// The words of a documented command with each placeholder replaced by a
/// value that parses and each optional `[…]` part removed.
fn placeholders_filled(span: &str) -> Vec<String> {
    let mut out = String::new();
    let mut depth = 0;
    for c in span.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let mut words = Vec::new();
    let mut rest = out.as_str();
    while let Some(start) = rest.find(|c: char| !c.is_whitespace()) {
        rest = &rest[start..];
        let (word, tail) = if let Some(quoted) = rest.strip_prefix('"') {
            let end = quoted.find('"').unwrap_or(quoted.len());
            (&quoted[..end], quoted.get(end + 1..).unwrap_or(""))
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            (&rest[..end], &rest[end..])
        };
        let word = if word == "…" || word.contains('<') || word == "MM/YY" {
            match words.last().map(String::as_str) {
                Some("--exp") => "12/30".to_string(),
                _ => "1".to_string(),
            }
        } else {
            word.to_string()
        };
        words.push(word);
        rest = tail;
    }
    words
}
