use crate::{
    git::Commit,
    ctx::{ReleaseType, ReleaseTypes},
};
use anyhow::{Result, Ok};
use regex::Regex;
use chrono::Utc;

#[derive(Debug, Default)]
pub struct Changelog {
    pub commits: Vec<ChangelogCommit>,
    pub next_release_version: String,
    pub notes: String,
}

#[derive(Debug, Clone)]
pub struct ChangelogCommit {
    pub section_type: String,
    pub scope: String,
    pub desc: String,
    pub breaking: Vec<String>,
    pub hash: String,
}

/// Values of the breaking change footers in a commit body, in order.
/// `BREAKING-CHANGE` is a synonym of `BREAKING CHANGE`, and a value can wrap onto the
/// following lines, up to a blank line or the next footer.
fn breaking_change_footers(body: &str) -> Vec<String> {
    // A footer line starts with a token followed by ": " or " #", e.g. "Refs: abc" or "Closes #16"
    let footer_start = Regex::new(r"^[\w-]+(: | #)").unwrap();
    let breaking_footer = Regex::new(r"^BREAKING[ -]CHANGE: (.*)").unwrap();

    let mut footers: Vec<String> = vec![];
    let mut in_breaking_footer = false;

    for line in body.lines() {
        if let Some(caps) = breaking_footer.captures(line) {
            footers.push(caps[1].to_string());
            in_breaking_footer = true;
        } else if line.trim().is_empty() || footer_start.is_match(line) {
            in_breaking_footer = false;
        } else if in_breaking_footer && let Some(footer) = footers.last_mut() {
            footer.push(' ');
            footer.push_str(line.trim());
        }
    }

    footers
        .into_iter()
        .map(|footer| footer.trim().to_string())
        .filter(|footer| !footer.is_empty())
        .collect()
}

impl Changelog {
    pub fn new() -> Self {
        Self {
            commits: Vec::new(),
            next_release_version: "0.0.0".to_string(),
            notes: "".to_string(),
        }
    }

    pub fn parse_commit(&mut self, release_types: &Vec<String>, git_commit: &Commit) {
        let mut commit = ChangelogCommit{
            section_type: String::new(),
            scope: String::new(),
            desc: String::new(),
            breaking: vec![],
            hash: git_commit.hash.clone(),
        };

        // save a reference to the first line to be used later if needed
        let pattern = r"^(TOKENS){1}(\([\w\-\./]+\))?(!)?: (.+)";
        let pattern = pattern.replace(
            "TOKENS",
            release_types.join("|").as_str(),
        );
        let re = Regex::new(&pattern).unwrap();
        let caps = re.captures(&git_commit.subject);

        match caps {
            Some(caps) => {
                commit.section_type = caps[1].to_string();
                match caps.get(2) {
                    Some(s) => {
                        commit.scope = s.as_str().trim_matches(|c| c == '(' || c == ')').to_string();
                    },
                    None => (),
                }
                // Check for ! breaking change marker
                if caps.get(3).is_some() {
                    commit.breaking = caps.get(4).map(|d| d.as_str().to_string()).into_iter().collect();
                }
                match caps.get(4) {
                    Some(d) => commit.desc = d.as_str().to_string(),
                    None => (),
                }
            },
            None => (),
        }

        // Breaking change footers replace the description of a "!" commit
        let footers = breaking_change_footers(&git_commit.body);
        if !footers.is_empty() {
            commit.breaking = footers;

            // Get commit info if no section type is found, this can happen if the commit
            // is not in the range of release_types but it's still relevant for the changelog
            // because it contains a breaking change, which should trigger a major release.
            if commit.section_type.is_empty() {
                let re = Regex::new(r"^(\w+)(\([\w\-\./]+\))?(!)?: (.+)").unwrap();
                let caps = re.captures(&git_commit.subject);
                match caps {
                    Some(caps) => {
                        commit.section_type = caps[1].to_string();
                        match caps.get(2) {
                            Some(s) => {
                                commit.scope = s.as_str()
                                    .trim_matches(|c| c == '(' || c == ')')
                                    .to_string();
                            },
                            None => (),
                        }
                        match caps.get(4) {
                            Some(d) => commit.desc = d.as_str().to_string(),
                            None => (),
                        }
                    },
                    None => (),
                }
            }
        }

        // Ignore commits without section type
        if !commit.section_type.is_empty() {
            self.commits.push(commit);
        }
    }

    pub fn write_notes(&mut self, last_release_version: &String, release_types: &ReleaseTypes, origin_url: &str) -> Result<()> {
        // Clean notes just in case
        self.notes = String::new();

        // Write header
        if last_release_version.is_empty() {
            self.notes.push_str(&format!("## {}\r\n\r\n", self.next_release_version));
        } else {
            self.notes.push_str(&format!(
                "## [{}]({}/compare/{}...{})\r\n\r\n",
                self.next_release_version,
                &origin_url,
                last_release_version,
                self.next_release_version,
            ));
        }
        self.notes.push_str(&format!("###### _{}_\r\n", Utc::now().format("%b %_d, %Y").to_string()));

        // Group commits by section type in a tuple and push commits to a vector if section type already exists
        let mut sections: Vec<(String, String, Vec<ChangelogCommit>)> = Vec::new();
        for commit in &self.commits {
            let mut found = false;

            // Find section to push new commit
            for (section_type, _, commits) in sections.iter_mut() {
                if section_type == &commit.section_type {
                    commits.push(commit.clone());
                    found = true;
                    break;
                }
            }

            // Section not found so create a new one
            if !found {
                let section_type = commit.section_type.clone();
                // Find section title from release_types section_type
                let section_title = release_types
                    .iter()
                    .find(|r| r.commit_type == section_type)
                    // If section_type is not found in release_types, use section_type as title
                    // This can happen if the commit is not in the range of release_types but it's
                    // still relevant for the changelog because it contains a breaking change, which
                    // should trigger a major release.
                    .unwrap_or(&ReleaseType {
                        commit_type: section_type.clone(),
                        bump: "".to_string(),
                        section: section_type.clone(),
                    })
                    .section
                    .clone();

                // Create new section
                sections.push((section_type, section_title, vec![commit.clone()]));
            }
        }

        // Sort sections in the order of release_types
        sections.sort_by(|a, b| {
            release_types
                .iter()
                .position(|r| r.commit_type == a.0)
                .cmp(&release_types.iter().position(|r| r.commit_type == b.0))
        });

        // Write sections
        for (_, section_title, commits) in sections {
            // Write section title
            self.notes.push_str(&format!("\r\n### {}\r\n", section_title));

            // Group commits by scope
            let mut scopes: Vec<(String, Vec<ChangelogCommit>)> = Vec::new();
            for commit in commits {
                let mut found = false;

                // Find scope to push new commit
                for (scope, commits) in scopes.iter_mut() {
                    if scope == &commit.scope {
                        commits.push(commit.clone());
                        found = true;
                        break;
                    }
                }

                // Scope not found so create a new one
                if !found {
                    // Create new scope
                    scopes.push((commit.scope.clone(), vec![commit.clone()]));
                }
            }

            // Write section commits grouped by scope
            for (scope, commits) in scopes {
                // Write scope
                if !scope.is_empty() {
                    self.notes.push_str(&format!("\r\n- **{}:**\r\n", scope));
                }

                for commit in commits {
                    // Write commit
                    match scope.is_empty() {
                        true => self.notes.push_str(&format!(
                            "- {} ([{}]({}/commit/{}))\r\n",
                            commit.desc,
                            commit.hash,
                            &origin_url,
                            commit.hash,
                        )),
                        false => self.notes.push_str(&format!(
                            "  - {} ([{}]({}/commit/{}))\r\n",
                            commit.desc,
                            commit.hash,
                            &origin_url,
                            commit.hash,
                        )),
                    }
                }
            }
        }

        // filter commits with breaking changes
        let breaking_changes: Vec<&ChangelogCommit> = self
            .commits
            .iter()
            .filter(|c| !c.breaking.is_empty())
            .collect();

        // Write breaking changes section
        if !breaking_changes.is_empty() {
            self.notes.push_str("\r\n### BREAKING CHANGES\r\n");
            for breaking in breaking_changes.iter().flat_map(|c| &c.breaking) {
                self.notes.push_str(&format!("- {}\r\n", breaking));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release_types() -> Vec<String> {
        vec!["feat".to_string(), "fix".to_string(), "revert".to_string(), "perf".to_string()]
    }

    fn default_types() -> ReleaseTypes {
        vec![
            ReleaseType { commit_type: "feat".to_string(), bump: "minor".to_string(), section: "Features".to_string() },
            ReleaseType { commit_type: "fix".to_string(), bump: "patch".to_string(), section: "Bug Fixes".to_string() },
            ReleaseType { commit_type: "revert".to_string(), bump: "patch".to_string(), section: "Reverts".to_string() },
            ReleaseType { commit_type: "perf".to_string(), bump: "patch".to_string(), section: "Performance Improvements".to_string() },
        ]
    }

    // Conventional Commits 1.0.0 spec compliance tests
    // https://www.conventionalcommits.org/en/v1.0.0/

    // Spec: "Commits MUST be prefixed with a type"
    #[test]
    fn spec_feat_type_parsed() {
        let mut cl = Changelog::new();
        let commit = Commit::new("abc123", "feat: add login", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].section_type, "feat");
        assert_eq!(cl.commits[0].desc, "add login");
        assert!(cl.commits[0].scope.is_empty());
        assert!(cl.commits[0].breaking.is_empty());
    }

    #[test]
    fn spec_fix_type_parsed() {
        let mut cl = Changelog::new();
        let commit = Commit::new("e1", "fix: null pointer", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].section_type, "fix");
    }

    // Spec: "types other than feat and fix MAY be used"
    #[test]
    fn spec_custom_type_parsed() {
        let mut cl = Changelog::new();
        let commit = Commit::new("c1", "perf: optimize query", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].section_type, "perf");
    }

    // Commits with types not in the configured release_types are ignored
    #[test]
    fn spec_unrecognized_type_ignored() {
        let mut cl = Changelog::new();
        let commit = Commit::new("aaa111", "docs: update readme", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 0);
    }

    // Commit without any type prefix is not a conventional commit
    #[test]
    fn spec_no_type_prefix_ignored() {
        let mut cl = Changelog::new();
        let commit = Commit::new("aaa", "add new feature", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 0);
    }

    // Spec: "A scope MAY be provided after a type"
    #[test]
    fn spec_scope_is_optional() {
        let mut cl = Changelog::new();
        cl.parse_commit(&release_types(), &Commit::new("a1", "feat: no scope", ""));
        cl.parse_commit(&release_types(), &Commit::new("a2", "fix(auth): handle null token", ""));

        assert_eq!(cl.commits.len(), 2);
        assert!(cl.commits[0].scope.is_empty());
        assert_eq!(cl.commits[1].scope, "auth");
        assert_eq!(cl.commits[1].desc, "handle null token");
    }

    // Scope with special characters
    #[test]
    fn spec_scope_with_dots_and_dashes() {
        let mut cl = Changelog::new();
        let commit = Commit::new("bbb222", "feat(my-lib.core): add parser", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].scope, "my-lib.core");
    }

    #[test]
    fn spec_scope_with_slash() {
        let mut cl = Changelog::new();
        let commit = Commit::new("ddd444", "feat(ui/auth): add login page", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].scope, "ui/auth");
        assert_eq!(cl.commits[0].desc, "add login page");
    }

    // Spec: "A description MUST immediately follow the colon and space"
    #[test]
    fn spec_missing_space_after_colon_is_ignored() {
        let mut cl = Changelog::new();
        let commit = Commit::new("aaa", "feat:missing space", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 0);
    }

    #[test]
    fn spec_empty_description_is_ignored() {
        let mut cl = Changelog::new();
        let commit = Commit::new("aaa", "feat: ", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 0);
    }

    // Description can contain special characters
    #[test]
    fn spec_description_with_special_chars() {
        let mut cl = Changelog::new();
        let commit = Commit::new("ccc333", "feat: load env vars from donder-release.env", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].desc, "load env vars from donder-release.env");
    }

    // Spec: "BREAKING CHANGE: MUST be included in the footer portion of a commit"
    #[test]
    fn spec_breaking_change_footer() {
        let mut cl = Changelog::new();
        let commit = Commit::new("ghi789", "feat: new api", "BREAKING CHANGE: removed old endpoint");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].breaking, vec!["removed old endpoint"]);
    }

    #[test]
    fn spec_breaking_change_footer_after_multiline_body() {
        let mut cl = Changelog::new();
        let body = "This explains the change in detail.\n\nBREAKING CHANGE: config format changed from YAML to TOML";
        let commit = Commit::new("f1", "feat: new config system", body);
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].breaking, vec!["config format changed from YAML to TOML"]);
    }

    // Spec: "A footer's value MAY contain spaces and newlines, and parsing MUST terminate
    // when the next valid footer token/separator pair is observed"
    #[test]
    fn spec_breaking_change_footer_wrapped_over_lines() {
        let mut cl = Changelog::new();
        let body = "Some body text.\n\n\
            BREAKING CHANGE: workflows that relied on the built-in identity must set\n\
            GIT_AUTHOR_NAME and GIT_AUTHOR_EMAIL, or git's user.name and user.email.\n\
            \n\
            Closes #16";
        let commit = Commit::new("f4", "feat!: remove the built-in default commit author", body);
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(
            cl.commits[0].breaking,
            vec!["workflows that relied on the built-in identity must set GIT_AUTHOR_NAME and GIT_AUTHOR_EMAIL, or git's user.name and user.email."],
        );
    }

    #[test]
    fn spec_breaking_change_footer_ends_at_next_footer() {
        let mut cl = Changelog::new();
        let body = "BREAKING CHANGE: the config file moved\nto the project root\nRefs: #12";
        let commit = Commit::new("f5", "feat: move config", body);
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].breaking, vec!["the config file moved to the project root"]);
    }

    #[test]
    fn spec_breaking_change_footer_ends_at_blank_line() {
        let mut cl = Changelog::new();
        let body = "BREAKING CHANGE: removed the --init flag\n\nA trailing paragraph.";
        let commit = Commit::new("f6", "feat: new setup", body);
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].breaking, vec!["removed the --init flag"]);
    }

    /// The BREAKING CHANGES section of the notes written for the parsed commits
    fn breaking_section(cl: &mut Changelog) -> String {
        cl.next_release_version = "v2.0.0".to_string();
        cl.write_notes(&"v1.0.0".to_string(), &default_types(), "https://github.com/o/r").unwrap();
        cl.notes.split("### BREAKING CHANGES\r\n").nth(1).unwrap_or_default().to_string()
    }

    // Spec: footers can repeat, so every breaking change of a commit is listed
    #[test]
    fn spec_every_breaking_change_footer_is_listed() {
        let mut cl = Changelog::new();
        let body = "BREAKING CHANGE: first breaking\n\nBREAKING CHANGE: second breaking";
        let commit = Commit::new("f2", "feat: multiple breaks", body);
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(breaking_section(&mut cl), "- first breaking\r\n- second breaking\r\n");
    }

    // Spec: "BREAKING-CHANGE MUST be synonymous with BREAKING CHANGE, when used as a token in a footer"
    #[test]
    fn spec_breaking_change_hyphen_token() {
        let mut cl = Changelog::new();
        let commit = Commit::new("f7", "feat: new setup", "BREAKING-CHANGE: removed the --init flag");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(breaking_section(&mut cl), "- removed the --init flag\r\n");
    }

    #[test]
    fn spec_breaking_change_footers_mixed_with_wrapping() {
        let mut cl = Changelog::new();
        let body = "BREAKING CHANGE: the config file moved\nto the project root\nBREAKING-CHANGE: removed the --init flag\nRefs: #12";
        let commit = Commit::new("f8", "feat: new setup", body);
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(
            breaking_section(&mut cl),
            "- the config file moved to the project root\r\n- removed the --init flag\r\n",
        );
    }

    #[test]
    fn spec_exclamation_mark_overridden_by_footer() {
        let mut cl = Changelog::new();
        let body = "Some body text.\n\nMore details here.\n\nBREAKING CHANGE: footer takes precedence";
        let commit = Commit::new("f3", "feat!: description as breaking", body);
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].breaking, vec!["footer takes precedence"]);
    }

    // BREAKING CHANGE footer on unrecognized type still triggers parsing via fallback
    #[test]
    fn spec_breaking_change_on_unrecognized_type_triggers_fallback() {
        let mut cl = Changelog::new();
        let commit = Commit::new("xyz000", "chore(deps): upgrade lib", "BREAKING CHANGE: api changed");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].section_type, "chore");
        assert_eq!(cl.commits[0].scope, "deps");
        assert_eq!(cl.commits[0].desc, "upgrade lib");
        assert_eq!(cl.commits[0].breaking, vec!["api changed"]);
    }

    // Spec: "Breaking changes MUST be indicated ... by appending a ! after the type/scope"
    #[test]
    fn spec_exclamation_mark_without_footer() {
        let mut cl = Changelog::new();
        let commit = Commit::new("d1", "feat!: drop legacy support", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].section_type, "feat");
        assert_eq!(cl.commits[0].desc, "drop legacy support");
        assert_eq!(cl.commits[0].breaking, vec!["drop legacy support"]);
    }

    #[test]
    fn spec_exclamation_mark_with_scope() {
        let mut cl = Changelog::new();
        let commit = Commit::new("d2", "fix(api)!: rename endpoint", "");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].section_type, "fix");
        assert_eq!(cl.commits[0].scope, "api");
        assert_eq!(cl.commits[0].desc, "rename endpoint");
        assert_eq!(cl.commits[0].breaking, vec!["rename endpoint"]);
    }

    #[test]
    fn spec_exclamation_mark_with_breaking_change_footer() {
        let mut cl = Changelog::new();
        let commit = Commit::new("d3", "feat!: new auth flow", "BREAKING CHANGE: OAuth 1.0 no longer supported");
        cl.parse_commit(&release_types(), &commit);

        assert_eq!(cl.commits.len(), 1);
        assert_eq!(cl.commits[0].breaking, vec!["OAuth 1.0 no longer supported"]);
    }

    // Multiple commits of the same type should all be captured
    #[test]
    fn spec_multiple_commits_same_type() {
        let mut cl = Changelog::new();
        cl.parse_commit(&release_types(), &Commit::new("g1", "fix: bug one", ""));
        cl.parse_commit(&release_types(), &Commit::new("g2", "fix: bug two", ""));
        cl.parse_commit(&release_types(), &Commit::new("g3", "fix: bug three", ""));

        assert_eq!(cl.commits.len(), 3);
        assert!(cl.commits.iter().all(|c| c.section_type == "fix"));
    }

    // write_notes tests

    #[test]
    fn write_notes_first_release_no_compare_link() {
        let mut cl = Changelog::new();
        cl.next_release_version = "v1.0.0".to_string();
        cl.commits.push(ChangelogCommit {
            section_type: "feat".to_string(),
            scope: "".to_string(),
            desc: "initial feature".to_string(),
            breaking: vec![],
            hash: "abc123".to_string(),
        });

        cl.write_notes(&"".to_string(), &default_types(), "https://github.com/owner/repo").unwrap();

        assert!(cl.notes.starts_with("## v1.0.0\r\n"));
        assert!(!cl.notes.contains("compare"));
        assert!(cl.notes.contains("### Features"));
        assert!(cl.notes.contains("initial feature"));
        assert!(cl.notes.contains("[abc123](https://github.com/owner/repo/commit/abc123)"));
    }

    #[test]
    fn write_notes_subsequent_release_has_compare_link() {
        let mut cl = Changelog::new();
        cl.next_release_version = "v1.1.0".to_string();
        cl.commits.push(ChangelogCommit {
            section_type: "feat".to_string(),
            scope: "".to_string(),
            desc: "new feature".to_string(),
            breaking: vec![],
            hash: "def456".to_string(),
        });

        cl.write_notes(&"v1.0.0".to_string(), &default_types(), "https://github.com/owner/repo").unwrap();

        assert!(cl.notes.contains("[v1.1.0](https://github.com/owner/repo/compare/v1.0.0...v1.1.0)"));
    }

    #[test]
    fn write_notes_sections_ordered_by_release_types() {
        let mut cl = Changelog::new();
        cl.next_release_version = "v1.0.0".to_string();
        // Add fix first, then feat - output should order feat before fix
        cl.commits.push(ChangelogCommit {
            section_type: "fix".to_string(), scope: "".to_string(),
            desc: "a fix".to_string(), breaking: vec![], hash: "aaa".to_string(),
        });
        cl.commits.push(ChangelogCommit {
            section_type: "feat".to_string(), scope: "".to_string(),
            desc: "a feature".to_string(), breaking: vec![], hash: "bbb".to_string(),
        });

        cl.write_notes(&"".to_string(), &default_types(), "https://github.com/o/r").unwrap();

        let feat_pos = cl.notes.find("### Features").unwrap();
        let fix_pos = cl.notes.find("### Bug Fixes").unwrap();
        assert!(feat_pos < fix_pos, "Features section should come before Bug Fixes");
    }

    #[test]
    fn write_notes_scope_grouping() {
        let mut cl = Changelog::new();
        cl.next_release_version = "v1.0.0".to_string();
        cl.commits.push(ChangelogCommit {
            section_type: "fix".to_string(), scope: "parser".to_string(),
            desc: "fix parsing".to_string(), breaking: vec![], hash: "c1".to_string(),
        });
        cl.commits.push(ChangelogCommit {
            section_type: "fix".to_string(), scope: "parser".to_string(),
            desc: "fix edge case".to_string(), breaking: vec![], hash: "c2".to_string(),
        });

        cl.write_notes(&"".to_string(), &default_types(), "https://github.com/o/r").unwrap();

        assert!(cl.notes.contains("- **parser:**"));
        assert!(cl.notes.contains("  - fix parsing"));
        assert!(cl.notes.contains("  - fix edge case"));
    }

    #[test]
    fn write_notes_breaking_changes_section() {
        let mut cl = Changelog::new();
        cl.next_release_version = "v2.0.0".to_string();
        cl.commits.push(ChangelogCommit {
            section_type: "feat".to_string(), scope: "".to_string(),
            desc: "new api".to_string(), breaking: vec!["old api removed".to_string()], hash: "brk1".to_string(),
        });

        cl.write_notes(&"v1.0.0".to_string(), &default_types(), "https://github.com/o/r").unwrap();

        assert!(cl.notes.contains("### BREAKING CHANGES"));
        assert!(cl.notes.contains("- old api removed"));
    }
}