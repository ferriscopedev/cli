# Ferriscope CLI

`ferriscope` is a Rust command-line client for the Ferriscope platform. It supports interactive administration, reporting, and CI quality gates through organization-scoped API keys.

## Install

macOS and Linux:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.ferriscope.dev | sh
```

Windows PowerShell:

```powershell
irm https://sh.ferriscope.dev/install.ps1 | iex
```

The installers default to the latest GitHub release and install into `$HOME/.local/bin`. Set `FERRISCOPE_VERSION` to install a specific tag or `FERRISCOPE_INSTALL_DIR` to choose another directory. Downloads are verified against the release's `SHA256SUMS` file.

## Build from source

```bash
cargo install --path . --locked
ferriscope version
```

The package is intentionally not configured for crates.io publishing yet. Release builds use `cargo build --release --locked`.

Release archives contain the binary at the archive root and use these names:

- `ferriscope-aarch64-apple-darwin.tar.gz`
- `ferriscope-x86_64-apple-darwin.tar.gz`
- `ferriscope-aarch64-unknown-linux-gnu.tar.gz`
- `ferriscope-x86_64-unknown-linux-gnu.tar.gz`
- `ferriscope-aarch64-pc-windows-msvc.zip`
- `ferriscope-x86_64-pc-windows-msvc.zip`

Each release must include a `SHA256SUMS` file containing every archive's SHA-256 hash. Host `scripts/install.sh` at `https://sh.ferriscope.dev/` and `scripts/install.ps1` at `https://sh.ferriscope.dev/install.ps1`.

For local installer testing, `FERRISCOPE_RELEASE_BASE_URL` can point to a release directory served on loopback HTTP. Run `make test-installers` to test real downloads and installations without GitHub.

## Authentication

Create an API key in Ferriscope account settings. Use `read` for inspection commands or `readwrite` for scans and mutations. A key cannot exceed its owner's organization role.

```bash
ferriscope auth login
ferriscope auth status --verify
ferriscope org show
```

The login prompt is hidden and credentials use the operating system credential store. On a headless system, explicitly select a private `0600` credential file:

```bash
ferriscope auth login --store file
```

For CI, prefer environment secrets:

```bash
export FERRISCOPE_API_KEY=...
# Alternatively: export FERRISCOPE_API_KEY_FILE=/run/secrets/ferriscope_key
```

There is deliberately no `--api-key VALUE` argument because command arguments are exposed in shell history and process listings. `auth logout` removes only local credentials; revoke keys with `ferriscope keys revoke KEY_ID` or in the web application.

Profiles default to `https://api.ferriscope.dev`. Override them with `--profile`, `--api-url`, `FERRISCOPE_PROFILE`, or `FERRISCOPE_API_URL`. Plain HTTP is accepted only for loopback development.

## Scans and CI

```bash
ferriscope scans create \
  --repo https://github.com/acme/protocol \
  --branch main \
  --name protocol \
  --wait \
  --fail-on-severity high \
  --fail-on-score-below 80 \
  --output json
```

A severity threshold includes every more severe level: `high` covers both critical and high findings. The final scan JSON is printed even when the scan or policy fails.

Program scans use:

```bash
ferriscope scans create \
  --program-id TOKEN_PROGRAM_ADDRESS \
  --cluster mainnet \
  --name token-program
```

Use `--cluster custom --rpc-url https://...` for a custom RPC endpoint. Repository and program targets are mutually exclusive.

Other scan operations:

```bash
ferriscope scans list --status completed --all --output json
ferriscope scans get SCAN_ID
ferriscope scans wait SCAN_ID
ferriscope scans report SCAN_ID
ferriscope scans findings SCAN_ID
ferriscope scans stats --project https://github.com/acme/protocol
ferriscope scans trends --granularity week
ferriscope scans projects
ferriscope scans share SCAN_ID --expires-in-hours 24
ferriscope scans share-get SCAN_ID
ferriscope scans unshare SCAN_ID --yes
ferriscope scans statuses SCAN_ID
ferriscope scans set-finding-status SCAN_ID FINDING_KEY acknowledged
ferriscope scans clear-finding-status SCAN_ID FINDING_KEY --yes
ferriscope scans export SCAN_ID --format sarif --to report.sarif
ferriscope scans rerun SCAN_ID --wait
ferriscope scans delete SCAN_ID --yes
ferriscope scans bulk-delete SCAN_ID_1 SCAN_ID_2 --yes
```

Waiting does not cancel a remote scan on timeout or Ctrl-C. Resume with `ferriscope scans wait SCAN_ID`.

Exports are written atomically and never overwrite existing files unless `--force` is supplied. Use `--to -` for raw stdout.

## Findings, schedules, and watch

```bash
ferriscope findings list --severity high --status open --all
ferriscope findings summary
ferriscope findings categories
ferriscope findings project-keys
ferriscope findings set-status FINDING_ID false-positive --note "Verified manually"
ferriscope findings review FINDING_ID accepted-risk \
  --expected-version 1 --note "Compensating controls are documented." \
  --reason-code compensating_control --expires-at 2027-01-01T00:00:00Z
ferriscope findings assign FINDING_ID --user-id USER_ID
ferriscope findings preview-github-issue FINDING_ID

ferriscope schedules create \
  --name nightly --repo https://github.com/acme/protocol --daily-at 02:00
ferriscope schedules pause SCHEDULE_ID
ferriscope schedules resume SCHEDULE_ID

ferriscope monitors create --program-id TOKEN_PROGRAM_ADDRESS
ferriscope monitors alert-rules MONITOR_ID
ferriscope monitors pause MONITOR_ID
ferriscope monitors resume MONITOR_ID

ferriscope account-watch preview --address SOLANA_ACCOUNT_ADDRESS
ferriscope account-watch create --address SOLANA_ACCOUNT_ADDRESS --name treasury
ferriscope account-watch list --active true --all
ferriscope account-watch events ACCOUNT_ID --all
ferriscope account-watch alert-rules ACCOUNT_ID
ferriscope account-watch pause ACCOUNT_ID
ferriscope account-watch resume ACCOUNT_ID
```

Program Watch and Account Watch use API server polling intervals returned as `poll_interval_seconds`. Individual monitors do not override them. Account Watch supports generic and vote accounts, including balance thresholds, owner and data changes, closures, vote authority and commission changes, withdrawals, and outflows.

Configure watched-account alert rules with per-account detection settings:

```bash
ferriscope alert-rules create \
  --name treasury-changes \
  --event-types account.balance_changed,account.owner_changed \
  --channels '{"in_app":true}' \
  --filters '{"monitored_account_ids":["ACCOUNT_ID"]}' \
  --detection-configs '{"ACCOUNT_ID":[{"type":"balance_change","direction":"decrease","min_lamports":"1000000"},{"type":"owner_change"}]}'
```

Schedules use UTC. Timing options are `--every-hours 6`, `--daily-at HH:MM`, `--weekly monday@HH:MM`, or raw six-field `--cron` including seconds.

## Account and platform administration

```bash
ferriscope user show
ferriscope user update --job-title "Security Engineer"
ferriscope org list
ferriscope org create --name "Acme Security"
ferriscope org members ORG_ID
ferriscope org invite ORG_ID --email developer@example.com --role developer
ferriscope keys list
ferriscope keys create --name ci --org-id ORG_ID --permissions readwrite

ferriscope repos list
ferriscope notifications list --unread-only
ferriscope webhooks create --url https://example.com/hooks --secret SIGNING_SECRET
ferriscope alert-groups create --name security --emails security@example.com
ferriscope alert-rules list
ferriscope integrations list
ferriscope integrations jira-projects
ferriscope billing show ORG_ID
ferriscope billing credit-packs ORG_ID
ferriscope rpc validate --rpc-url https://rpc.example.com
ferriscope feedback submit --rating 5 --category general --message "Useful CLI"
```

The administration guide in the documentation covers all organization, membership, repository, notification, webhook, alert, integration, billing, profile, and feedback operations. OAuth connections are established in the web application and can then be inspected and managed through the CLI.

## Output and exit codes

`--output table` is the default. `--output json` emits one JSON document, while `--output jsonl` emits one resource per line for lists. Data is written to stdout and diagnostics to stderr. Progress and interactive prompts are disabled in non-TTY automation; destructive commands then require `--yes`.

| Code | Meaning |
| --- | --- |
| 0 | Success and policies passed |
| 1 | Quality gate failed |
| 2 | Arguments, configuration, or validation failed |
| 3 | Authentication, authorization, plan, or quota denied |
| 4 | Resource not found |
| 5 | Scan failed |
| 6 | Wait deadline exceeded |
| 7 | Network, API, response, or local I/O failure |
| 130 | Interrupted |

GET requests retry bounded transient failures. Mutating requests are never automatically retried, preventing duplicate scans or writes after an ambiguous network failure.

## Documentation

Build the Fumadocs user guide with:

```bash
make docs
```

Open `docs/out/index.html` in a browser. The guide covers installation,
authentication, scans, CI gates, findings, schedules, Program Watch, Account Watch,
account and organization administration, repositories, alerts, integrations,
billing, configuration, and troubleshooting. It does not require access to the Ferriscope
API or frontend source code.

Additional targets:

```bash
make docs-dev       # Local development server with live reload
make docs-check     # Production build with broken-link validation
make docs-linkcheck # Alias for the production link validation
make docs-serve     # Build and serve the production site locally
make docs-clean     # Remove generated documentation
```

## Verification

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
cargo build --release --locked
make test-installers
make test-e2e
```

The real API e2e target expects the API source at `../api` by default; set `API_DIR` to override it. It starts the local PostgreSQL and Redis Docker services, runs migrations, builds both binaries, and exercises the compiled CLI against the API with isolated users and deterministic local storage/RPC doubles. Set `FERRISCOPE_E2E_DATABASE_URL` or `FERRISCOPE_E2E_REDIS_URL` to select dedicated test infrastructure.

Tests include parser and policy units plus subprocess tests against a mock HTTP server. They verify request bodies, credentials headers, JSON/JSONL output, pagination cycles, retries, mutation non-retry, response limits, exports, confirmations, secret redaction, administration payloads, and exit codes. The real API e2e suite covers authentication, permissions, organizations, profiles, scans, reports, findings, schedules, Program Watch, Account Watch, webhooks, alerts, notifications, repositories, integrations, billing reads, RPC validation, and feedback. Installer tests use local release servers and cover platform detection, piped execution, upgrades, checksum failures, missing assets, unsafe URLs, and atomic installation behavior. PowerShell installer tests run in Windows CI.
