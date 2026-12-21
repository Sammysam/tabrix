<div align="center">

<a href="https://tabrix.io">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.png">
    <img src="docs/images/logo.png" alt="Tabrix" width="360">
  </picture>
</a>

### Invoicing, bills, banking, reports, sales tax and US payroll in one app.

Run it offline on a Windows PC or MacOS.

[![Download](https://img.shields.io/badge/Download-tabrix.io-F97316?style=for-the-badge)](https://tabrix.io/download)
[![Latest release](https://img.shields.io/github/v/release/Sammysam/tabrix?style=for-the-badge&color=0F172A&label=Release)](https://github.com/Sammysam/tabrix/releases/latest)

[![CI](https://github.com/Sammysam/tabrix/actions/workflows/ci.yml/badge.svg)](https://github.com/Sammysam/tabrix/actions/workflows/ci.yml)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)
![macOS](https://img.shields.io/badge/macOS-11%2B-000000?logo=apple&logoColor=white)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue)](#license)

[Website](https://tabrix.io) · [Download](https://tabrix.io/download) · [Install guide](docs/INSTALL.md) · [Privacy](PRIVACY.md) · [Changelog](CHANGELOG.md)

<br>

<img src="docs/images/dashboard.png" alt="Tabrix dashboard: revenue and expenses by month, receivables, payables and overdue items" width="100%">

</div>

<br>

## Why Tabrix

| | |
|---|---|
| 🔒 **Your books stay with you** | Everything is stored on your own computer. No cloud account, no subscription lock-in, no tracking. |
| ✈️ **Works offline** | No internet needed. Online connectors are used only when you sync them. |
| 🎯 **Exact to the cent** | Double-entry accounting with integer money, balanced journal entries and posted entries that are never deleted. |
| 👥 **Built for teams** | Roles and permissions, optional two-factor sign-in, an activity log, and other office PCs through LAN mode. |
| 🤖 **Ask Tabby, a private AI assistant** | Ask questions about your books in plain words. Tabrix's own AI model runs on your PC, so no question or answer leaves it. |

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/images/invoices.png" alt="Invoices list with paid and posted invoices"><p align="center"><b>Invoices</b></p></td>
    <td width="50%"><img src="docs/images/profit-and-loss.png" alt="Profit and loss report"><p align="center"><b>Profit &amp; Loss</b></p></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/balance-sheet.png" alt="Balance sheet report"><p align="center"><b>Balance Sheet</b></p></td>
    <td width="50%"><img src="docs/images/payroll.png" alt="Payroll runs by month"><p align="center"><b>Payroll</b></p></td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/images/ledger.png" alt="General ledger with journal entries"><p align="center"><b>Ledger</b></p></td>
  </tr>
</table>

<sub>Screenshots show a made-up demo company; no real business data.</sub>

## Features

- **Bookkeeping:** chart of accounts, journal entries and reversals, books lock date, bank
  reconciliation, bank statement import and matching.
- **Sales and purchases:** customers, vendors, invoices, bills, expenses, payments, credit and
  debit notes, customer statements, products and stock at average cost.
- **Reports:** profit and loss, balance sheet, cash flow, trial balance, AR/AP ageing, tax
  return, drill-down to every transaction, CSV export.
- **Any country:** company and region settings, user-defined tax codes, tax groups and
  withholding tax, foreign-currency documents and bank accounts.
- **Payroll:** Sri Lankan payroll (EPF, ETF, PAYE) and US payroll (federal and state income tax,
  FICA, FUTA/SUTA, Form 941/940/W-2 figures).
- **Users and security:** roles and permissions, optional two-factor sign-in, recovery keys,
  activity log, encrypted documents, encrypted backups, office LAN mode.
- **Integrations:** import from CSV/Excel; Shopify, WooCommerce, PayPal and Stripe connectors; a
  Claude (MCP) connector with revocable read-only or draft-only keys.
- **Ask Tabby:** a local AI assistant that answers questions about the books and about using
  Tabrix, offline, with Tabrix's own trained model ([below](#ask-tabby-local-ai-assistant)).
- **Updates:** signed in-app updates (Windows installer) or through the Microsoft Store.

## Ask Tabby (local AI assistant)

Ask Tabby answers questions such as *"What is my bank balance?"*, *"Profit this year?"*,
*"Who owes me money?"* or *"How do I record a bill?"*. It looks the figures up in your books
and checks every amount in its answer against them. Some answers have buttons that open the
report or save it to Excel or PDF.

<img src="docs/images/ask-tabby.png" alt="Ask Tabby pane next to the dashboard, answering who owes money with a table of customers and how to record a bill with steps" width="100%">

- **Private and offline:** the model runs on the PC's own processor. Questions and answers
  never leave the PC, and nothing is stored in the cloud.
- **Read-only:** Ask Tabby never posts, pays or changes anything. It sees only what the person
  asking is allowed to see.
- **Tabrix's own model:** Microsoft Phi-4-mini-instruct (3.8B, MIT licence), fine-tuned on
  Tabrix questions. It is published at
  [huggingface.co/Cenango/tabrix-ai-phi4-mini](https://huggingface.co/Cenango/tabrix-ai-phi4-mini)
  in two sizes. Tabrix recommends one for each PC:

| | Ask Tabby Standard (Q4) | Ask Tabby Precise (Q8) |
|---|---|---|
| Download | 2.5 GB | 4.1 GB |
| Memory while answering | about 3.5 GB | about 5.5 GB |
| Minimum PC | 4 cores with AVX2, 8 GB memory | 6 cores with AVX2, 12 GB memory |
| Recommended PC | 6–8 cores, 16 GB memory, SSD | 8+ cores, 16 GB memory, SSD |
| Best for | most PCs: smaller and faster | strong PCs: closer to the trained model, about twice as slow |

**How to use it**

1. An Administrator on the main PC clicks **Ask Tabby** on the toolbar (or presses
   **Ctrl+K**). They can also go to **Settings → AI**.
2. They choose a model (the one recommended for the PC is marked) and click **Download**, once.
   The model is not part of the installer. Tabrix checks each file's size and SHA-256 before it
   uses it.
3. Everyone can then type questions in the Ask Tabby pane, even without an internet
   connection.


## How it works

This repository is **Tabrix Desktop**. Everything runs on the user's own computer: a Tauri 2
window around an embedded Rust server (Axum + SQLite) that serves the React frontend. No cloud
account, no database server and no internet connection are needed.

## Download

**[tabrix.io/download](https://tabrix.io/download)** has the current version for every
platform.

- **Windows:** the installer from [tabrix.io/download](https://tabrix.io/download) or
  [Releases](https://github.com/Sammysam/tabrix/releases), or the Microsoft Store. Install
  guide: [docs/INSTALL.md](docs/INSTALL.md).
- **macOS 11 or later** (Apple silicon and Intel): see [docs/macos.md](docs/macos.md).

## Privacy (GDPR and California)

Tabrix Desktop keeps the books on the user's own computer: no accounts, analytics, telemetry
or advertising, and Cenango never receives the data. It goes online only for the update check, for
connectors the user switches on, and for the one-time Ask Tabby model download from Hugging Face.

- [PRIVACY.md](PRIVACY.md): the privacy policy for the desktop app.
- [docs/privacy-compliance.md](docs/privacy-compliance.md): GDPR and CCPA / CPRA checklist — what
  is in place, what is planned in the app, and what Cenango must do for the website and
  Tabrix Web.
- Privacy questions: info@tabrix.io.

## Repository layout

```
crates/app-core      config, errors, money (integer cents), time, ids, secret storage
crates/database      SQLite pools, pragmas, migrations, settings
crates/auth          passwords, JWT, TOTP, sign-in throttle, users, roles, recovery keys
crates/audit         activity log
crates/ledger        accounts, journal posting and reversal, balances, reconciliation
crates/operations    customers, vendors, invoices, bills, expenses, payments, notes, stock, imports
crates/reports       profit and loss, balance sheet, cash flow, ageing, tax return
crates/documents     AES-256-GCM file encryption and the file store
crates/employees     employees, documents, salaries
crates/payroll       Sri Lankan and US payroll
crates/backup        encrypted backups, verification, staged restore, schedule
crates/importer      one-time import from the PostgreSQL web edition
crates/integrations  Shopify, WooCommerce, PayPal and Stripe connectors
crates/mcp           the Claude (MCP) connector, tabrix-mcp
crates/assistant     Ask Tabby: the local AI model, its download and checks
crates/api-server    HTTP routes, validation, middleware, accounting-server binary
src-tauri            desktop shell, installer, macOS bundle and MSIX settings
frontend             React frontend (Vite)
migrations/sqlite    schema migrations (append-only)
tests/contract       side-by-side API comparison with the web edition
tests/ui             end-to-end smoke test of the real UI
tools                build, release and fixture scripts
docs                 design notes and guides
claude-plugin        Claude Code plugin (MCP server and skills)
```

## Build and run

Prerequisites: Rust 1.99 (pinned in `rust-toolchain.toml`), Node 24, Python 3.9+. On Windows,
WebView2 (built into Windows 11); on macOS, the Xcode command line tools.

```
cd frontend && npm ci && npm run build && cd ..
cargo run -p accounting-desktop                    # desktop app
cargo run -p api-server --bin accounting-server    # headless server, open the printed URL
```

On a fresh install the sign-in page opens a first-run screen to create the administrator.

Release builds:

```
npm ci && npm run installer                        # Windows installer (frontend built first)
python tools/build_msix.py --identity-name … --publisher "CN=…" --publisher-display-name …
bash tools/build_macos.sh                          # macOS universal .dmg, on a Mac
```

## Tests

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
node tests/ui/smoke.mjs http://127.0.0.1:47800     # needs a running server with a fresh database
bash tests/contract/run-all.sh                     # needs Docker and the web edition's backend
```

`powershell -ExecutionPolicy Bypass -File tools\ci.ps1` runs the checks in one go. GitHub
Actions runs them on Windows and macOS for every push ([docs/ci-cd.md](docs/ci-cd.md)).

## Configuration

Data lives in a per-user folder, never in the program folder:

- Windows: `%LOCALAPPDATA%\TabrixData` (`TallyCheckData` on PCs set up before the rename)
- macOS: `~/Library/Application Support/TabrixData` (`TallyCheckData` on Macs set up before the rename)

`ACCOUNTING_DATA_DIR` overrides it. The folder holds `accounting.db` (+ WAL files), `secrets/`
(keys protected by Windows DPAPI or the macOS Keychain), `files/`, `logs/` and an optional
`config.toml`:

```toml
port = 47800
bind_address = "127.0.0.1"   # anything else requires lan_enabled = true
lan_enabled = false
```

Environment overrides: `ACCOUNTING_PORT`, `ACCOUNTING_BIND`, `ACCOUNTING_LAN`,
`ACCOUNTING_FRONTEND_DIR`, `RUST_LOG`. Logs record method, URL, status and latency only, never
bodies, passwords, tokens or keys.

## Documentation

- [Design notes and decisions](docs/design.md): architecture, accounting rules, security and
  every numbered decision (D1, D2, …) referred to in code comments
- [Backup and recovery](docs/backup-and-recovery.md) · [LAN mode](docs/lan-mode.md) ·
  [Importer](docs/importer.md) · [Schema differences](docs/schema-differences.md)
- [Installer and updates](docs/installer-and-updates.md) · [Microsoft Store](docs/microsoft-store.md) ·
  [macOS](docs/macos.md) · [CI/CD](docs/ci-cd.md)
- [User guide (PDF)](docs/user-guide/Tabrix-User-Guide.pdf)

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md) (look for issues labelled `good first issue`) and the
[Code of Conduct](CODE_OF_CONDUCT.md). For help, see [SUPPORT.md](SUPPORT.md). Please report
security problems privately as described in [SECURITY.md](SECURITY.md), not in public issues.
Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## License

Copyright (C) 2026 Zen Ventures Group LLC.

Licensed under either of [MIT](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE)
(`MIT OR Apache-2.0`), at your option. The Tabrix and Cenango names and logos are not
licensed; see [NOTICE](NOTICE). Privacy policy: [PRIVACY.md](PRIVACY.md).

Third-party libraries and their licenses: `THIRD-PARTY-NOTICES.txt`, regenerated by
`python tools/third_party_notices.py` (every release build runs it).
