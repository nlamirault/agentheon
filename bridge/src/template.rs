// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! `team/handoff-template.md`, read at run time: section 1 (work handoff) is
//! what a caller passes in, section 2 (verdict) is what the deity writes out.
//! The bridge takes the opening line of section 1 to check a handoff, and
//! copies section 2 into each job directory, inside the deity's working
//! directory, so the deity can read it wherever it runs.

use std::path::Path;

use crate::error::Error;

/// Path of the template under an agentheon checkout.
pub const TEMPLATE_PATH: &str = "team/handoff-template.md";

/// The parts of the handoff template the bridge uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoffTemplate {
    /// First line of section 1's block: `# Handoff`.
    pub handoff_heading: String,
    /// Section 2's block: the verdict format.
    pub verdict_block: String,
}

/// The first fenced block after the `## <number>.` heading.
fn section_block(text: &str, number: &str) -> Option<String> {
    let heading = format!("## {number}.");
    let mut lines = text
        .lines()
        .skip_while(|line| !line.starts_with(&heading))
        .skip(1);
    // The block must open before the next section heading.
    let opener = lines.find(|line| line.starts_with("```") || line.starts_with("## "))?;
    if !opener.starts_with("```") {
        return None;
    }
    let mut block = String::new();
    for line in lines {
        if line.starts_with("```") {
            return Some(block);
        }
        block.push_str(line);
        block.push('\n');
    }
    None
}

impl HandoffTemplate {
    /// Parse the template text.
    pub fn parse(path: &Path, text: &str) -> Result<Self, Error> {
        let invalid = |reason: &str| Error::Template {
            path: path.to_path_buf(),
            reason: reason.to_owned(),
        };
        let handoff =
            section_block(text, "1").ok_or_else(|| invalid("no fenced block in section 1"))?;
        let handoff_heading = handoff
            .lines()
            .map(str::trim_end)
            .find(|line| !line.is_empty())
            .filter(|line| line.starts_with("# "))
            .ok_or_else(|| invalid("section 1's block does not open with a `# ` heading"))?
            .to_owned();
        let verdict_block =
            section_block(text, "2").ok_or_else(|| invalid("no fenced block in section 2"))?;
        if !verdict_block.contains("# Verdict:") {
            return Err(invalid("section 2's block has no `# Verdict:` line"));
        }
        Ok(Self {
            handoff_heading,
            verdict_block,
        })
    }

    /// Read `<root>/team/handoff-template.md`.
    pub fn load(root: &Path) -> Result<Self, Error> {
        let path = root.join(TEMPLATE_PATH);
        let text =
            std::fs::read_to_string(&path).map_err(|source| Error::io("read", &path, source))?;
        Self::parse(&path, &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = "# Title\n\n## 1. Work handoff\n\nUse it.\n\n```markdown\n# Handoff\n\n| Field | Value |\n```\n\n\
                            ## 2. Review verdict — PASS / FAIL\n\n```markdown\n# Verdict: PASS ✅   |   FAIL ❌\n\n## Evidence\n```\n\n\
                            ## 3. Result envelope\n\n```markdown\n# Result envelope\n```\n";

    #[test]
    fn takes_section_one_heading_and_section_two_block() {
        let template = HandoffTemplate::parse(Path::new("t.md"), TEMPLATE).unwrap();
        assert_eq!(template.handoff_heading, "# Handoff");
        assert_eq!(
            template.verdict_block,
            "# Verdict: PASS ✅   |   FAIL ❌\n\n## Evidence\n"
        );
    }

    #[test]
    fn a_template_without_sections_is_an_error() {
        assert!(HandoffTemplate::parse(Path::new("t.md"), "# Title\n").is_err());
        let no_verdict = TEMPLATE.replace("# Verdict:", "# Outcome:");
        assert!(HandoffTemplate::parse(Path::new("t.md"), &no_verdict).is_err());
    }

    #[test]
    fn the_repository_template_parses() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let template = HandoffTemplate::load(&root).unwrap();
        assert_eq!(template.handoff_heading, "# Handoff");
        assert!(template.verdict_block.starts_with("# Verdict: PASS"));
    }
}
