<p align="center">
  <img src="https://user-images.githubusercontent.com/12548890/204842249-c59bf410-2ab2-41c7-8f1a-bbb7aa1f5275.png" style="border-radius: 8px;">
  <h1 align="center">donder-release</h1>
  <h3 align="center">Quickly create releases on Github from the command line or CI using conventional commits.</h3>
</p>

<br />

> Upgrading from v1? See the [migration guide](docs/MIGRATION_V2.md).

## Installation

#### With Cargo

```bash
cargo install donder-release
```

#### With Npm

```bash
npm install -g donder-release-cli
```

## Quick start

Set up a configuration file in your project:

```bash
# Interactive wizard
donder-release --setup

# Or write a default config without prompts
donder-release --skip-interactive
```

Preview a release without publishing:

```bash
donder-release --dry-run
```

Publish a release:

```bash
donder-release
```

## CLI options

```
-s, --setup              Interactive configuration setup wizard
    --skip-interactive   Write default configuration file without prompts
-c, --config <FILE>      Configuration file path [default: donder-release.yaml]
-p, --packages           Comma-separated list of monorepo packages to release
    --pre-id <ID>        Pre-release identifier (e.g. alpha, beta, rc)
    --dry-run            Preview a pending release without publishing
-v, --version            Output CLI version
```

## Configuration

All configuration is done in `donder-release.yaml`.

### versioning

Versioning scheme for your project. Defaults to `semver`.

```yaml
# Semantic versioning (default)
versioning: semver

# Calendar versioning
versioning: calver
calver_format: YYYY.MM.MICRO
```

See [CalVer](#calendar-versioning-calver) for details.

### release_message

The commit message for the release commit. Use `%s` as a placeholder for the version.

```yaml
release_message: "chore(release): %s"
```

### tag_prefix

Prefix for release tags.

```yaml
tag_prefix: v # creates tags like v1.0.0
```

### types

Commit types that trigger a release. `feat`, `fix` and `revert` are reserved types with fixed bump rules (`feat` = minor, `fix`/`revert` = patch). You can override their section names and add custom types with `minor` or `patch` bumps.

```yaml
types:
  - { commit_type: feat, section: Features }
  - { commit_type: fix, section: Bug Fixes }
  - { commit_type: perf, bump: patch, section: Performance Improvements }
```

### bump_files

Files to update with the new version. At least one must be defined. Supported targets: `cargo`, `npm`, `pub`, `android`, `ios`.

```yaml
bump_files:
  - { target: cargo, path: <root> }
  - { target: npm, path: <root> }
  - { target: pub, path: <root> }
  - { target: android, path: android }
  - { target: ios, path: ios/MyApp }
```

Use `<root>` to target the directory where donder-release is executed.

#### iOS and App Store Connect

App Store Connect only allows version numbers as 3 period-separated integers, no pre-release or build metadata strings. To work around this, donder-release translates pre-release identifiers into numeric values for `CURRENT_PROJECT_VERSION`:

| Pre-release             | CURRENT_PROJECT_VERSION |
| ----------------------- | ----------------------- |
| `alpha.N`               | `1.N`                   |
| `beta.N`                | `2.N`                   |
| `rc.N`                  | `3.N`                   |
| Other                   | `4.N`                   |
| Stable (no pre-release) | `5.0`                   |

`MARKETING_VERSION` is always set to the semver version without pre-release info (e.g. `1.2.0`).

For example, a release of `1.2.0-beta.3` sets:

- `MARKETING_VERSION = 1.2.0`
- `CURRENT_PROJECT_VERSION = 2.3`

In CalVer mode, `CURRENT_PROJECT_VERSION` is always incremented from the current value in the file.

#### Build metadata

Append an auto-incrementing build number to the version:

```yaml
bump_files:
  - { target: npm, path: <root>, build_metadata: true } # e.g. 1.0.0+1, 1.0.0+2
```

Build metadata must be numeric. For `android` and `ios` targets, the build number is always incremented automatically.

### changelog_file

Write release notes to a changelog file:

```yaml
changelog_file: CHANGELOG.md
```

### clean_pre_releases

Delete pre-release tags and GitHub releases when a stable release is published (semver only):

```yaml
clean_pre_releases: true
```

### Monorepo support

Mark bump files as individual packages to release them independently. Each package gets its own tags, changelog, and version based on commits under its directory.

```yaml
bump_files:
  - { target: npm, path: packages/api, package: true }
  - { target: npm, path: packages/web, package: true }
```

Release specific packages:

```bash
donder-release --packages api,web
```

#### Per-package versioning

In monorepos, each package can use its own versioning scheme:

```yaml
versioning: semver
bump_files:
  - { target: npm, path: packages/api, package: true }
  - {
      target: npm,
      path: packages/app,
      package: true,
      versioning: calver,
      calver_format: YYYY.MM.MICRO,
    }
```

Packages without a versioning override inherit the global setting. A per-package `calver_format` follows the same rules as the global one (see [CalVer](#calendar-versioning-calver)), and falls back to the global `calver_format` when omitted.

## Calendar versioning (CalVer)

Date-based versioning for projects where releases are time-driven (mobile apps, services, infrastructure).

```yaml
versioning: calver
calver_format: YYYY.MM.MICRO
```

Supported format segments:

| Segment | Description               | Example    |
| ------- | ------------------------- | ---------- |
| `YYYY`  | Full year                 | 2026       |
| `YY`    | Short year                | 26         |
| `0Y`    | Zero-padded year          | 06         |
| `MM`    | Short month               | 1-12       |
| `0M`    | Zero-padded month         | 01-12      |
| `WW`    | Week number               | 1-52       |
| `0W`    | Zero-padded week          | 01-52      |
| `MICRO` | Auto-incrementing counter | 0, 1, 2... |

The format must have exactly 3 dot-separated segments, ordered year, period (month or week), then `MICRO`, e.g. `YYYY.MM.MICRO` or `YY.0W.MICRO`. Releases are sorted by comparing segments left to right, so this order keeps them chronological. MICRO resets to 0 when the calendar segment changes (e.g. new month).

Pre-releases are not supported with CalVer. Breaking changes are tracked in the changelog but do not affect the version number.

## Pre-releases

Create pre-release versions with the `--pre-id` flag (semver only):

```bash
donder-release --pre-id alpha  # 1.0.1-alpha.0
donder-release --pre-id beta   # 1.0.1-beta.0
donder-release --pre-id rc     # 1.0.1-rc.0
```

Subsequent pre-releases auto-increment: `1.0.1-alpha.0` -> `1.0.1-alpha.1`.

## Environment variables

| Variable              | Description                                                                             | Default                                        |
| --------------------- | --------------------------------------------------------------------------------------- | ---------------------------------------------- |
| `GH_TOKEN`            | GitHub personal access token or GitHub App installation token (required for publishing) |                                                |
| `GIT_AUTHOR_NAME`     | Git author name                                                                         | `GIT_COMMITTER_NAME`, then git's `user.name`   |
| `GIT_AUTHOR_EMAIL`    | Git author email                                                                        | `GIT_COMMITTER_EMAIL`, then git's `user.email` |
| `GIT_COMMITTER_NAME`  | Git committer name                                                                      | `GIT_AUTHOR_NAME`, then git's `user.name`      |
| `GIT_COMMITTER_EMAIL` | Git committer email                                                                     | `GIT_AUTHOR_EMAIL`, then git's `user.email`    |

Environment variables can also be set in a [`donder-release.env`](#donder-releaseenv) file.

#### donder-release.env

When it starts, donder-release loads environment variables from a `donder-release.env` file in the directory it runs in, usually the project root. This is handy for local runs:

```bash
GH_TOKEN=github_pat_xxx
# Optional: git's user.name and user.email are used when these aren't set
GIT_AUTHOR_NAME="Release Bot"
GIT_AUTHOR_EMAIL=release-bot@example.com
```

> **Note:** Variables already set in the environment take precedence over the file, even when they are set to an empty value.

#### Commit identity

The release commit uses the identity from the variables above, or git's `user.name` and `user.email` when they aren't set. There is no built-in default: if git can't resolve an identity, donder-release stops before changing any files. CI runners usually have no git identity configured, so set `GIT_AUTHOR_NAME` and `GIT_AUTHOR_EMAIL` in your workflow (see [CI / GitHub Actions](#ci--github-actions)).

#### GH_TOKEN permissions

`GH_TOKEN` can be a personal access token or a GitHub App installation token. Either way it needs **Contents: Read and write** permission on the target repository, which allows donder-release to push the release commit and tag and create the GitHub release.

- **Fine-grained personal access token**: grant **Contents: Read and write** on the repository.
- **Classic personal access token**: the `repo` scope, or `public_repo` for a public repository.
- **GitHub App installation token**: give the App **Contents: Read and write**, install it on the repository, and mint the token in your workflow (see [Using a GitHub App](#using-a-github-app)). Installation tokens expire one hour after they are created.

If the release branch is protected, the token's identity must be allowed to bypass the protection:

- **Rulesets** (**Settings > Rules > Rulesets**) accept repository roles, teams and GitHub Apps on the bypass list, but not individual users. Add the GitHub App, or a team that contains the token's user.
- **Branch protection rules** (**Settings > Branches**) accept users, teams and GitHub Apps under **Allow specified actors to bypass required pull requests**.

## CI / GitHub Actions

Example workflow for manual releases:

```yaml
name: Release

on:
  workflow_dispatch:
    inputs:
      type:
        description: Release type
        required: true
        type: choice
        options:
          - release
          - beta

jobs:
  release:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v6
        with:
          fetch-depth: 0
          persist-credentials: false

      - uses: dtolnay/rust-toolchain@stable

      - run: cargo install donder-release

      - name: Run donder-release
        run: |
          if [ "${{ inputs.type }}" = "beta" ]; then
            donder-release --pre-id beta
          else
            donder-release
          fi
        env:
          GH_TOKEN: ${{ secrets.GH_TOKEN }}
          GIT_AUTHOR_NAME: Release Bot
          GIT_AUTHOR_EMAIL: release-bot@example.com
```

> **Note:** Use `persist-credentials: false` on checkout so donder-release authenticates with your `GH_TOKEN` instead of the default `GITHUB_TOKEN`.

Replace `GIT_AUTHOR_NAME` and `GIT_AUTHOR_EMAIL` with the identity the release commit should use (see [Commit identity](#commit-identity)).

#### Using a GitHub App

To release with a GitHub App instead of a personal access token, store the App's client ID and private key in the repository or organization (`RELEASE_APP_CLIENT_ID` and `RELEASE_APP_PRIVATE_KEY` below), then mint an installation token with [`actions/create-github-app-token`](https://github.com/actions/create-github-app-token) and pass it as `GH_TOKEN`:

```yaml
- run: cargo install donder-release

# Installation tokens expire after one hour, so mint it right before releasing
- uses: actions/create-github-app-token@v3
  id: app-token
  with:
    client-id: ${{ vars.RELEASE_APP_CLIENT_ID }}
    private-key: ${{ secrets.RELEASE_APP_PRIVATE_KEY }}

- name: Get the App's bot user ID
  id: bot-user
  run: echo "id=$(gh api "/users/${{ steps.app-token.outputs.app-slug }}[bot]" --jq .id)" >> "$GITHUB_OUTPUT"
  env:
    GH_TOKEN: ${{ steps.app-token.outputs.token }}

- name: Run donder-release
  run: donder-release
  env:
    GH_TOKEN: ${{ steps.app-token.outputs.token }}
    GIT_AUTHOR_NAME: ${{ steps.app-token.outputs.app-slug }}[bot]
    GIT_AUTHOR_EMAIL: ${{ steps.bot-user.outputs.id }}+${{ steps.app-token.outputs.app-slug }}[bot]@users.noreply.github.com
```

The release commit is then authored by the App's bot user, and GitHub links it to the App. The bot user's ID never changes, so you can also store the name and email as variables instead of looking them up on every run.

If the release branch is protected, add the App to the bypass list (see [GH_TOKEN permissions](#gh_token-permissions)).

## Conventional Commits

donder-release follows the [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/) specification:

```
<type>(<optional scope>): <description>

[optional body]

[optional footer(s)]
```

Version bumps are determined by commit type (semver only):

| Commit                                    | Version bump           |
| ----------------------------------------- | ---------------------- |
| `fix: ...`                                | Patch (1.0.0 -> 1.0.1) |
| `feat: ...`                               | Minor (1.0.0 -> 1.1.0) |
| `feat!: ...` or `BREAKING CHANGE:` footer | Major (1.0.0 -> 2.0.0) |

In CalVer mode, all releasable commits increment the MICRO counter regardless of type.
