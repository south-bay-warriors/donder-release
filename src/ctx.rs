use std::{
    path,
    fs,
    collections::HashMap,
};
use anyhow::{Context, Result, bail, Ok};
use serde::Deserialize;

use crate::{
    git::Git,
    api::GithubApi,
    package::{Pkg, BumpFiles}
};

/// Initializes the configuration file
pub fn init_config() -> Result<()> {
    let config = r#"# Configuration file for donder-release

# Release message of the release commit - /%s/ will be replaced with the release version
release_message: "chore(release): %s"
# Prefix of the release tag
tag_prefix: v
# If defined changelog will be written to this file
# changelog_file: CHANGELOG.md
# Clean pre releases when a new release is published
# clean_pre_releases: true
# Allowed types that trigger a release and their corresponding semver bump
# feat, fix and revert commit types are reserved types and can only have its section name changed
# types:
#   - { commit_type: feat, section: Features }
#   - { commit_type: fix, section: Bug Fixes }
#   - { commit_type: perf, bump: patch, section: Performance Improvements }
# If defined will bump the version in this files, at least one file must be defined for a release to be published.
# Supported versioning file targets are: cargo, npm, pub, android and ios.
# For android the path must be the root of the android folder.
# For ios the path must be the root of the ios folder and the name of the project.
# Set the package property to true and the bump file parent folder will be treated as the root for commits made under
# that folder and will have their own releases, this is useful for monorepos.
# Set the build_metadata property to true and the version will be appended with a build number. (e.g: 1.0.0+1, 1.0.0-alpha.1+1, etc.)
# For android and ios targets the build_metadata property will be ignored and the build number will be incremented.
# Use <root> as the path to target to let donder-release know that it should look for files where it was executed.
# bump_files:
#   - { target: cargo, path: <root> }
#   - { target: npm, path: <root> }
#   - { target: npm, path: <root>, build_metadata: true }
#   - { target: pub, path: <root> }
#   - { target: pub, path: <root>, build_metadata: true }
#   - { target: android, path: "<root>" }
#   - { target: android, path: android }
    # ios target requires the name of the project
#   - { target: ios, path: my_app_name }
#   - { target: ios, path: ios/my_app_name }
#   - { target: npm, path: packages/a-package/package.json, package: true }
#   - { target: npm, path: packages/b-package/package.json, package: true }
"#;

    let config_path = path::Path::new("./donder-release.yaml");

    if config_path.exists() {
        bail!("file already exists");
    }

    fs::write(config_path, config).context("failed to write file")?;

    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct Ctx {
    /// Versioning scheme: "semver" or "calver"
    #[serde(default = "default_versioning")]
    pub versioning: String,
    /// CalVer format string (e.g. "YYYY.MM.MICRO")
    #[serde(default)]
    pub calver_format: String,
    /// Release message of the release commit
    #[serde(default = "default_release_message")]
    pub release_message: String,
    /// Prefix of the release tag
    #[serde(default = "default_tag_prefix")]
    pub tag_prefix: String,
    /// Allowed types of that trigger a release and their corresponding semver bump
    #[serde(default = "default_types")]
    pub types: ReleaseTypes,
    /// Allowed types of that trigger a release and their corresponding semver bump
    #[serde(default = "default_bump_files")]
    pub bump_files: BumpFiles,
    /// Clean pre releases when a new release is published
    #[serde(default = "default_clean_pre_releases")]
    pub clean_pre_releases: bool,
    // TODO: add option to include commit body in changelog
    /// Include authors in changelog (not yet implemented)
    #[serde(default = "default_include_authors")]
    #[allow(dead_code)]
    pub include_authors: bool,
    /// If not empty changelog will be written to this file
    #[serde(default)]
    pub changelog_file: String,
    /// Release optional pre ID (e.g: alpha, beta, rc)
    #[serde(skip)]
    pub pre_id: String,
    /// When in preview mode, the release will not be published.
    #[serde(skip)]
    pub preview: bool,
    /// git api
    #[serde(skip)]
    pub git: Git,
    /// github api
    #[serde(skip)]
    pub api: GithubApi,
    // packages to bump
    #[serde(skip)]
    pub packages: Vec<Pkg>,
}

/// Validates a CalVer format. Segments must run year, period, MICRO so that
/// releases compare in chronological order when sorted by version.
fn validate_calver_format(format: &str) -> Result<()> {
    if format.is_empty() {
        bail!("calver_format must be set when versioning is 'calver'");
    }

    let segments: Vec<&str> = format.split('.').collect();
    if segments.len() != 3 {
        bail!("calver_format must have exactly 3 dot-separated segments (e.g. YYYY.MM.MICRO)");
    }

    let valid_segments = ["YYYY", "YY", "0Y", "MM", "0M", "WW", "0W", "MICRO"];
    for segment in &segments {
        if !valid_segments.contains(segment) {
            bail!("invalid calver_format segment '{}', valid segments: {}", segment, valid_segments.join(", "));
        }
    }

    if !segments.contains(&"MICRO") {
        bail!("calver_format must contain a MICRO segment");
    }

    if !["YYYY", "YY", "0Y"].contains(&segments[0])
        || !["MM", "0M", "WW", "0W"].contains(&segments[1])
        || segments[2] != "MICRO"
    {
        bail!("calver_format '{}' must be ordered year.period.MICRO (e.g. YYYY.MM.MICRO)", format);
    }

    Ok(())
}

fn default_versioning() -> String {
    "semver".to_string()
}

fn default_release_message() -> String {
    "chore(release): %s".to_string()
}

fn default_tag_prefix() -> String {
    "v".to_string()
}

fn default_types() -> ReleaseTypes {
    vec![]
}

fn default_bump_files() -> BumpFiles {
    vec![]
}

fn default_clean_pre_releases() -> bool {
    false
}

fn default_include_authors() -> bool {
    true
}

impl Ctx {
    pub fn new(config: String, pre_id: String, preview: bool, selected_packages: Vec<String>) -> Result<Self> {
        let config_path = path::PathBuf::from(config);
        let file = fs::File::open(config_path).expect("could not open file");
        let input_config: Ctx = serde_yml::from_reader(file)
            .expect("failed to parse file");

        // Validate versioning scheme
        if input_config.versioning != "semver" && input_config.versioning != "calver" {
            bail!("versioning must be 'semver' or 'calver'");
        }

        // Validate CalVer configuration
        if input_config.versioning == "calver" {
            validate_calver_format(&input_config.calver_format)?;

            if !pre_id.is_empty() {
                bail!("pre-releases are not supported with CalVer versioning");
            }
        }

        let mut default_types = vec![
            ReleaseType {
                commit_type: "feat".to_string(),
                bump: "minor".to_string(),
                section: "Features".to_string(),
            },
            ReleaseType {
                commit_type: "fix".to_string(),
                bump: "patch".to_string(),
                section: "Bug Fixes".to_string(),
            },
            ReleaseType {
                commit_type: "revert".to_string(),
                bump: "patch".to_string(),
                section: "Reverts".to_string(),
            },
        ];

        // Parse types
        for release_type in input_config.types {
            // Protect fix, feat and revert types
            if release_type.commit_type == "feat"
                || release_type.commit_type == "fix"
                || release_type.commit_type == "revert"
            {
                if !release_type.bump.is_empty() {
                    bail!("feat, fix and revert are reserved types and cannot have a bump");
                }
            // Only allow minor and patch bumps
            } else if release_type.bump != "minor" && release_type.bump != "patch" {
                bail!("only minor and patch bumps are allowed");
            }

            // Protect type section from being empty
            if release_type.section.is_empty() {
                bail!("type section cannot be empty");
            }

            // Update default types
            match release_type.commit_type.as_str() {
                "feat" => {
                    default_types[0].section = release_type.section;
                },
                "fix" => {
                    default_types[1].section = release_type.section;
                },
                "revert" => {
                    default_types[2].section = release_type.section;
                },
                _ => {
                    default_types.push(release_type);
                }
            }
        }

        // Enforce at least one bump file
        if input_config.bump_files.is_empty() {
            bail!("at least one bump file must be defined");
        }

        let mut packages = HashMap::new();

        // Resolve versioning: per-package or global fallback
        let global_versioning = &input_config.versioning;
        let global_calver_format = &input_config.calver_format;

        packages.insert(
            "root".to_string(),
            Pkg::new("".to_string(),
                "".to_string(),
                input_config.tag_prefix.clone(),
                vec![],
                global_versioning.clone(),
                global_calver_format.clone(),
            )?,
        );

        // Protect bump files from unsupported targets
        for bump_file in &input_config.bump_files {
            if bump_file.target != "cargo"
                && bump_file.target != "npm"
                && bump_file.target != "pub"
                && bump_file.target != "android"
                && bump_file.target != "ios"
            {
                bail!("unsupported bump file target");
            }

            // Per-package versioning: use bump_file override or global fallback
            let pkg_versioning = if bump_file.versioning.is_empty() {
                global_versioning.clone()
            } else {
                bump_file.versioning.clone()
            };
            let pkg_calver_format = if bump_file.calver_format.is_empty() {
                global_calver_format.clone()
            } else {
                bump_file.calver_format.clone()
            };

            if pkg_versioning == "calver" {
                validate_calver_format(&pkg_calver_format)?;
            }

            // Build packages list
            if bump_file.package {
                // get package name from bump file path string
                let segments = bump_file.path.split("/").collect::<Vec<&str>>();

                if segments.len() < 2 {
                    bail!("invalid bump file path for a package");
                }

                // package name should be the second to last segment
                let package_name = segments[segments.len() - 2].to_string();

                if !packages.contains_key(&package_name) {
                    packages.insert(
                        package_name.clone(),
                        Pkg::new(
                            package_name.clone(),
                            segments[..segments.len() - 1].join("/"),
                            input_config.tag_prefix.clone(),
                            vec![bump_file.clone()],
                            pkg_versioning,
                            pkg_calver_format,
                        )?,
                    );
                } else {
                    packages.get_mut(&package_name).unwrap().bump_files.push(bump_file.clone());
                }
            } else {
                packages.get_mut("root").unwrap().bump_files.push(bump_file.clone());
            }
        }

        // Remove root package if it has no bump files
        if packages.get("root").unwrap().bump_files.is_empty() {
            packages.remove("root");
        }

        let mut collected_packages: Vec<Pkg> = packages.into_iter().map(|(_, v)| v).collect();

        // If selected packages are provided, filter out the rest
        if !selected_packages.is_empty() {
            collected_packages = collected_packages.into_iter().filter(|pkg| {
                selected_packages.contains(&pkg.name)
            }).collect();
        }
        
        // If no packages are left, bail
        if collected_packages.is_empty() {
            bail!("no packages to release make sure you have selected packages defined in your config file");
        }

        let token = std::env::var("GH_TOKEN").unwrap_or("".to_string());

        // if token is empty and we are not in preview mode bail
        if token.is_empty() && !preview {
            bail!("GH_TOKEN environment variable is not defined");
        }

        let git_api = Git::new(&token)
            .context("failed to create git api")?;

        // The release commit needs an identity, so check it before any file changes
        if !preview {
            git_api.check_identity()?;
        }

        let github_api = GithubApi::new(
            &token,
            &git_api.owner,
            &git_api.repo,
        );

        Ok(
            Self {
                preview,
                pre_id,
                git: git_api,
                api: github_api,
                types: default_types,
                packages: collected_packages,
                ..input_config
            }
        )
    }
}


pub type ReleaseTypes = Vec<ReleaseType>;

#[derive(Debug, Deserialize)]
pub struct ReleaseType {
    /// Type of the commit
    pub commit_type: String,
    /// Corresponding semver bump
    #[serde(default)]
    pub bump: String,
    /// Section of the changelog
    pub section: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as IoWrite;

    fn write_config(dir: &std::path::Path, yaml: &str) -> String {
        let path = dir.join("donder-release.yaml");
        let mut f = fs::File::create(&path).unwrap();
        f.write_all(yaml.as_bytes()).unwrap();
        path.to_str().unwrap().to_string()
    }

    #[test]
    fn ctx_rejects_reserved_type_with_custom_bump() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
bump_files:
  - { target: cargo, path: "<root>" }
types:
  - { commit_type: feat, bump: patch, section: Features }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("feat, fix and revert are reserved types"));
    }

    #[test]
    fn ctx_rejects_invalid_bump_type() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
bump_files:
  - { target: cargo, path: "<root>" }
types:
  - { commit_type: perf, bump: major, section: Performance }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("only minor and patch"));
    }

    #[test]
    fn ctx_rejects_empty_section() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
bump_files:
  - { target: cargo, path: "<root>" }
types:
  - { commit_type: perf, bump: patch, section: "" }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("section cannot be empty"));
    }

    #[test]
    fn ctx_rejects_no_bump_files() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), "tag_prefix: v\n");
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("at least one bump file"));
    }

    #[test]
    fn ctx_rejects_unsupported_target() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
bump_files:
  - { target: maven, path: "<root>" }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("unsupported bump file target"));
    }

    #[test]
    fn ctx_valid_config_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
tag_prefix: v
bump_files:
  - { target: cargo, path: "<root>" }
types:
  - { commit_type: perf, bump: patch, section: Performance Improvements }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_ok());
        let ctx = result.unwrap();
        assert_eq!(ctx.tag_prefix, "v");
        assert!(ctx.preview);
        // Should have 4 types: feat, fix, revert (defaults) + perf
        assert_eq!(ctx.types.len(), 4);
    }

    #[test]
    fn ctx_reserved_type_section_override() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
bump_files:
  - { target: npm, path: "<root>" }
types:
  - { commit_type: feat, section: New Features }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_ok());
        let ctx = result.unwrap();
        let feat_type = ctx.types.iter().find(|t| t.commit_type == "feat").unwrap();
        assert_eq!(feat_type.section, "New Features");
    }

    // CalVer validation tests

    #[test]
    fn ctx_calver_valid_config() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
versioning: calver
calver_format: YYYY.MM.MICRO
bump_files:
  - { target: cargo, path: "<root>" }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_ok());
        let ctx = result.unwrap();
        assert_eq!(ctx.versioning, "calver");
        assert_eq!(ctx.calver_format, "YYYY.MM.MICRO");
    }

    #[test]
    fn ctx_calver_missing_format() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
versioning: calver
bump_files:
  - { target: cargo, path: "<root>" }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("calver_format must be set"));
    }

    #[test]
    fn ctx_calver_rejects_two_segments() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
versioning: calver
calver_format: YYYY.MICRO
bump_files:
  - { target: cargo, path: "<root>" }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("exactly 3 dot-separated segments"));
    }

    #[test]
    fn ctx_calver_rejects_no_micro() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
versioning: calver
calver_format: YYYY.MM.WW
bump_files:
  - { target: cargo, path: "<root>" }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("must contain a MICRO segment"));
    }

    #[test]
    fn ctx_calver_rejects_out_of_order_segments() {
        for format in ["MICRO.YYYY.MM", "YYYY.MICRO.MM", "MM.YYYY.MICRO", "YYYY.YY.MICRO", "YYYY.MICRO.MICRO"] {
            let dir = tempfile::tempdir().unwrap();
            let config = write_config(dir.path(), &format!(r#"
versioning: calver
calver_format: {}
bump_files:
  - {{ target: cargo, path: "<root>" }}
"#, format));
            let result = Ctx::new(config, "".to_string(), true, vec![]);
            assert_eq!(
                result.unwrap_err().to_string(),
                format!("calver_format '{}' must be ordered year.period.MICRO (e.g. YYYY.MM.MICRO)", format),
            );
        }
    }

    #[test]
    fn ctx_calver_accepts_every_ordered_format() {
        for format in ["YYYY.MM.MICRO", "YYYY.0M.MICRO", "YY.MM.MICRO", "0Y.0M.MICRO", "YYYY.WW.MICRO", "YYYY.0W.MICRO"] {
            let dir = tempfile::tempdir().unwrap();
            let config = write_config(dir.path(), &format!(r#"
versioning: calver
calver_format: {}
bump_files:
  - {{ target: cargo, path: "<root>" }}
"#, format));
            assert!(Ctx::new(config, "".to_string(), true, vec![]).is_ok(), "{} should be accepted", format);
        }
    }

    #[test]
    fn ctx_calver_validates_per_package_format() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
bump_files:
  - { target: cargo, path: "pkg-a/Cargo.toml", package: true, versioning: calver, calver_format: MICRO.YYYY.MM }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert_eq!(
            result.unwrap_err().to_string(),
            "calver_format 'MICRO.YYYY.MM' must be ordered year.period.MICRO (e.g. YYYY.MM.MICRO)",
        );
    }

    #[test]
    fn ctx_calver_per_package_rejects_no_micro() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
bump_files:
  - { target: cargo, path: "pkg-a/Cargo.toml", package: true, versioning: calver, calver_format: YYYY.MM.WW }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert_eq!(result.unwrap_err().to_string(), "calver_format must contain a MICRO segment");
    }

    #[test]
    fn ctx_calver_per_package_rejects_invalid_segment() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
bump_files:
  - { target: cargo, path: "pkg-a/Cargo.toml", package: true, versioning: calver, calver_format: YYYY.QUARTER.MICRO }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert_eq!(
            result.unwrap_err().to_string(),
            "invalid calver_format segment 'QUARTER', valid segments: YYYY, YY, 0Y, MM, 0M, WW, 0W, MICRO",
        );
    }

    #[test]
    fn ctx_calver_per_package_inherits_global_format() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
calver_format: YYYY.0M.MICRO
bump_files:
  - { target: cargo, path: "pkg-a/Cargo.toml", package: true, versioning: calver }
"#);
        let ctx = Ctx::new(config, "".to_string(), true, vec![]).unwrap();
        assert_eq!(ctx.packages[0].calver_format, "YYYY.0M.MICRO");
    }

    #[test]
    fn ctx_calver_per_package_requires_a_format() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
bump_files:
  - { target: cargo, path: "pkg-a/Cargo.toml", package: true, versioning: calver }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert_eq!(result.unwrap_err().to_string(), "calver_format must be set when versioning is 'calver'");
    }

    #[test]
    fn ctx_semver_package_ignores_calver_format() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
bump_files:
  - { target: cargo, path: "pkg-a/Cargo.toml", package: true, calver_format: MICRO.YYYY.MM }
"#);
        assert!(Ctx::new(config, "".to_string(), true, vec![]).is_ok());
    }

    #[test]
    fn ctx_calver_rejects_invalid_segment() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
versioning: calver
calver_format: YYYY.QUARTER.MICRO
bump_files:
  - { target: cargo, path: "<root>" }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("invalid calver_format segment"));
    }

    #[test]
    fn ctx_calver_rejects_pre_id() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
versioning: calver
calver_format: YYYY.MM.MICRO
bump_files:
  - { target: cargo, path: "<root>" }
"#);
        let result = Ctx::new(config, "beta".to_string(), true, vec![]);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("pre-releases are not supported with CalVer"));
    }

    #[test]
    fn ctx_invalid_versioning() {
        let dir = tempfile::tempdir().unwrap();
        let config = write_config(dir.path(), r#"
versioning: gitver
bump_files:
  - { target: cargo, path: "<root>" }
"#);
        let result = Ctx::new(config, "".to_string(), true, vec![]);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("versioning must be 'semver' or 'calver'"));
    }
}
