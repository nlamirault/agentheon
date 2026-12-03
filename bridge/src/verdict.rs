// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! The strict verdict parser (ADR-0007, Transport): a result file holds exactly
//! one verdict line from section 2 of `team/handoff-template.md`,
//! `# Verdict: PASS` or `# Verdict: FAIL`. Anything else is no verdict. The
//! terminal screen is never parsed.

use std::fmt;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The two gate verdicts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    #[serde(rename = "PASS")]
    Pass,
    #[serde(rename = "FAIL")]
    Fail,
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
        })
    }
}

/// The largest result file read; a longer one is read up to this size.
const MAX_RESULT_BYTES: u64 = 1024 * 1024;

const PREFIX: &str = "# Verdict: ";

/// One line, ported from the spike: `^# Verdict: (PASS|FAIL)\b`, and a line
/// naming both words is no verdict at all.
fn line_verdict(line: &str) -> Option<Verdict> {
    let rest = line.strip_prefix(PREFIX)?;
    let (verdict, after) = match rest.strip_prefix("PASS") {
        Some(after) => (Verdict::Pass, after),
        None => (Verdict::Fail, rest.strip_prefix("FAIL")?),
    };
    // `\b`: the word must end here.
    if after
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    if line.contains("PASS") && line.contains("FAIL") {
        return None;
    }
    Some(verdict)
}

/// The verdict of a result text: `Some` only when exactly one line is a
/// verdict line.
pub fn parse(text: &str) -> Option<Verdict> {
    let mut hits = text.lines().filter_map(line_verdict);
    match (hits.next(), hits.next()) {
        (Some(verdict), None) => Some(verdict),
        _ => None,
    }
}

/// What a result file holds right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResultFile {
    /// The file does not exist (yet).
    Missing,
    /// The file exists and holds exactly one verdict line.
    Verdict(Verdict),
    /// The file exists without exactly one verdict line.
    NoVerdict,
}

/// Read a result file and parse its verdict.
pub fn read(path: &Path) -> ResultFile {
    let Ok(file) = std::fs::File::open(path) else {
        return ResultFile::Missing;
    };
    let mut bytes = Vec::new();
    if file.take(MAX_RESULT_BYTES).read_to_end(&mut bytes).is_err() {
        return ResultFile::NoVerdict;
    }
    match parse(&String::from_utf8_lossy(&bytes)) {
        Some(verdict) => ResultFile::Verdict(verdict),
        None => ResultFile::NoVerdict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exactly_one_verdict_line() {
        assert_eq!(parse("# Verdict: PASS\n\n| a | b |\n"), Some(Verdict::Pass));
        assert_eq!(parse("intro\n# Verdict: FAIL ❌\n"), Some(Verdict::Fail));
        assert_eq!(parse("# Verdict: PASS ✅\r\nbody\r\n"), Some(Verdict::Pass));
    }

    #[test]
    fn the_template_line_is_no_verdict() {
        assert_eq!(parse("# Verdict: PASS ✅   |   FAIL ❌\n"), None);
    }

    #[test]
    fn two_verdict_lines_are_no_verdict() {
        assert_eq!(parse("# Verdict: PASS\n# Verdict: PASS\n"), None);
        assert_eq!(parse("# Verdict: PASS\n# Verdict: FAIL\n"), None);
    }

    #[test]
    fn free_form_verdicts_are_rejected() {
        for text in [
            "",
            "PASS",
            "Verdict: PASS",
            "## Verdict: PASS",
            " # Verdict: PASS",
            "# verdict: pass",
            "# Verdict: PASSED",
            "# Verdict: PASS_1",
            "# Verdict:PASS",
            "# Verdict: pass",
            "# Verdict: maybe PASS",
            "The verdict is # Verdict: PASS",
        ] {
            assert_eq!(parse(text), None, "{text:?} accepted");
        }
    }

    #[test]
    fn a_line_with_both_words_does_not_count() {
        assert_eq!(
            parse("# Verdict: PASS (was FAIL before)\n# Verdict: FAIL\n"),
            Some(Verdict::Fail)
        );
    }

    #[test]
    fn reads_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("result.md");
        assert_eq!(read(&path), ResultFile::Missing);
        std::fs::write(&path, "work in progress\n").unwrap();
        assert_eq!(read(&path), ResultFile::NoVerdict);
        std::fs::write(&path, "# Verdict: FAIL\n").unwrap();
        assert_eq!(read(&path), ResultFile::Verdict(Verdict::Fail));
    }
}
