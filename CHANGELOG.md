# Changelog

All notable changes to Tabrix (formerly TallyCheck). The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/). Numbers such as D49 refer to the decisions in
[docs/design.md](docs/design.md).

## [Unreleased]

## [1.1.7] - 2026-12-31

### Added
- Ask Tabby's model can be downloaded from Hugging Face or from Cloudflare: the setup window and
  Settings → AI ask where to download it from. Ask Tabby Standard is on both; Precise is on
  Hugging Face for now. Every file is checked against the same checksum either way.

### Security
- Two-step sign-in secrets are stored encrypted (AES-256-GCM under the PC's protected
  file-encryption key) instead of as plain text. Secrets saved before are encrypted at the next
  start; nobody has to set up two-step sign-in again. Restoring a backup from another PC
  re-encrypts them for this PC (D101).

### Fixed
- Bill lines with "Show all accounts" no longer offer bank and cash accounts, and a stock
  adjustment offers only expense and equity accounts (not the bank, payroll, revenue or a
  liability).
- The dashboard's Receivables and Payables cards stop at today like its other figures; invoices
  and bills dated later are named under the card instead of counted in it.
- The activity log shows a journal entry's amount and, for a settings save, which settings
  changed (their names, never their values).
- Voiding a bill, an expense or an invoice says the exact date the reversal takes: the
  document's own date, or today when that date is in the locked period.
- A new invoice is due in 30 days (Net 30), like a new bill; the terms can be changed as before.
- The note after posting stock dated before sales already posted says how to recost those sales:
  return the invoices to draft and post them again while their period is open.

## [1.1.6] - 2026-12-21

### Added
- Charts (the app's own, no chart library): the dashboard shows where the money goes (costs by
  account, a ring), who owes you by age (bars, green to red) and the top 5 customers this year;
  hovering the revenue and expenses chart shows each month's figures and profit. Profit & Loss
  shows income and costs as bars (with the comparison period) and costs as a ring above the
  tables; AR and AP Aging show the amounts by age. Clicking a slice, bar or customer opens what is
  behind it. Exports still write the tables only. New report `GET /api/reports/sales-by-customer`.
  Customer and vendor pages show the last 12 months invoiced (or billed) against paid; Cash Flow
  shows how cash moved from the start to the end of the period; Balance Sheet what the company
  owns and owes; Tax Return tax charged against tax paid; pay runs where the payroll cost goes.
- Totals above Estimates (open, accepted not yet invoiced, expired) and Payments (received and paid
  out this month, net for the financial year to date).
- Messages after saving carry buttons: View / Post now for invoices, Post now for bills and
  expenses, View for estimates and payments, Open for customers and vendors.
- Empty lists (invoices, bills, expenses, estimates, payments, credit / debit notes, customers,
  vendors, products) explain what goes there and offer a button to add the first one; lists, the
  money strips and the dashboard show grey placeholders while they load.
- Ask Tabby in two sizes (D94): **Standard** (2.5 GB, faster, suits most PCs) and **Precise**
  (4.1 GB, closer to the trained model, about twice as slow, for strong PCs). Settings → AI and the
  first Ask Tabby window show both with their specs, how this PC suits each one, and which one is
  recommended for this PC.
- A page for each customer and vendor (click the name): contact card, what they owe or you owe,
  what is overdue, open invoices or bills with Receive payment / Pay bill, and the history.
- Money totals above Invoices and Bills: unpaid, overdue (in red) and drafts to post.
- Search box in the toolbar (Ctrl+Shift+F) that finds customers, vendors, invoices and products.
- Quick periods (this month, last quarter, financial year to date, …) on Invoices, Profit & Loss
  and Cash Flow.
- Dashboard: cash and bank today, amounts on the chart's axis, and an Ask Tabby box with example
  questions.
- Open balance and Overdue columns on Customers and Vendors; Account and Paid from columns on
  Expenses.

### Fixed
- Excel and PDF exports of reports print whole amounts as amounts ("9,106.00", "(51.00)"); they
  came out as plain text ("9106", "-51") without the number format.
- Charts: a vendor's page shows payments made against their bills; bars below zero (a loss, a
  negative balance) are drawn below the zero line; the Balance Sheet ring lists negative balances
  such as accumulated depreciation as "Less" with the net total, and its Equity bar includes the
  profit to date; the dashboard's monthly chart runs to today like its cards.
- Voiding, unposting or reversing a document now dates the reversal on the document's own date,
  so it cancels out in the same period (a pay run dated later and voided early no longer stays in
  the books until its date). Only a document in a locked period is reversed on today's date.
- Accounts Receivable, Accounts Payable and the stock account of
  counted products can no longer be posted to directly (journal entries, expenses, paying the
  account, notes, stock adjustment and transfer accounts, tax codes), so they always agree with
  the ageing reports and the stock list; the account lists leave them out. The Admin Centre has a
  Books health check comparing each with its report.
- The activity log names each document and its amount ("INV-0007 · $1,200.00") and says what was
  done: posted, voided or returned to draft, copied, revalued. A second click that changes nothing
  is refused instead of being logged.
- A sale entered late is costed at the average stock cost on its own date, not at the price of
  purchases dated after it. Stock bought on an earlier date than sales already posted says that
  those sales keep their cost.
- Voiding an invoice from its menu now asks first, like bills, expenses and payments, and says
  which date the reversal takes.

### Changed
- Several companies on one PC (D95), with one sign-in. An administrator adds a company from the
  status bar or File → Add a company; it gets its own books, currency, backups (own password and
  settings), online-shop connections and users, and opens in the setup wizard. The company name in
  the status bar (and the window title) shows which company is open; clicking it switches company.
  Someone in several companies chooses one after signing in (the one opened last is marked).
  Users → Add from another company gives someone who already signs in here a role in this
  company too. The people who sign in are kept in a shared list next to the books
  (`directory.db`); existing users are brought over at the first start and sign in as before.
  Restoring a backup works in every company and replaces only that company's books (it warns
  first when people of the backup clash with people of another company); a backup from another
  PC keeps this PC's file-encryption key (its files are re-encrypted). Ask Tabby's model and
  on / off are the PC's; a Claude key opens the company it was made in; office PCs (LAN) choose
  and open companies the same way.
- Bills, Payments and Credit / Debit Notes keep their row actions in the ⋮ menu like the other
  lists; voiding a bill or an expense asks first.
- Invoices and bills say Unpaid, Part paid, Overdue (red) or Paid instead of POSTED / PAID.
- Delete, Void and Statement moved into each row's ⋮ menu on Customers, Vendors and Expenses.
- Reports show account names in plain text (orange on hover) and negative amounts in brackets,
  as the Excel and PDF exports do.
- Every item in the navigation pane has an icon; Turn on 2FA in the status bar is grey.
- The activity log names Ask Tabby actions ("Chose the Ask Tabby model", …) instead of
  "Updated an assistant".
- Bank Transactions explains what to do when no statement has been imported yet.

### Fixed
- Ask Tabby suggested a question about importing a bank statement PDF, which Tabrix cannot do.

## [1.1.5] - 2026-12-10

### Changed
- Copyright holder and publisher: Zen Ventures Group LLC (license, notices, About, installer).
- The AI assistant is now called Ask Tabby (toolbar button, chat pane, Settings → AI).
- Ask Tabby uses a newly trained model (D93): it now answers questions on US sales tax, claiming
  back VAT and bank reconciliation correctly. PCs that already have the earlier model are offered
  the new one under Settings → AI.
- The product is now called **Tabrix** (D89): every screen, message, report footer and document
  says Tabrix.
- Tabrix everywhere (D90): the program installs as Tabrix (the old TallyCheck program is removed
  by the installer, never the books), new installs keep their books in `TabrixData` while existing
  `TallyCheckData` folders are used where they are, the new ribbon "T" icon, `Tabrix-backup-…` backup
  files, the `tabrix-mcp` Claude connector (the old names still work), and updates and links from
  github.com/Sammysam/tabrix.
- Cleaner screens: the new Tabrix ribbon "T" on the sign-in screen and in the navigation pane,
  one orange colour for every link, larger page titles, only the open screen's section unfolded
  in the navigation pane, the invoice list's status shown as a tag (still changeable) and "—" for
  a missing PO number, Net Income and Total liabilities and equity as the statement's bottom line,
  finished Getting started steps folded away, and no Fax box for a US company.

### Added
- Saved reports and Excel / PDF export as a classic statement (D88): Save under an AI answer or on a
  report screen, Reports → Saved Reports opens it on its dates with live figures; Export makes a real
  .xlsx, Save as PDF a matching PDF.
- US payroll safeguards (D85): pay runs dated in a year without built-in federal tables are refused
  ("Update TallyCheck before running 2027 payroll"), and built-in state, leave and local figures
  are never reused for a later year. A banner on the US payroll screens warns from 1 December when
  next year's tables are not in the app yet.
- Before the first US pay run of each year, an administrator accepts a short notice: TallyCheck
  works out the figures, the employer stays responsible for withholding, deposits and filings.
- Built-in figures TallyCheck could not check (some state unemployment defaults and local taxes)
  must be confirmed against the company's own notice before a pay run using them can be posted;
  from 2027 the company confirms its unemployment rates and local tax rates each year.
- The US tax form screens end with "Figures for your filing — check before you file."
- AI assistant (D86): Ask AI (Ctrl+K) answers questions about your books and about using TallyCheck.
  Its model is downloaded once from TallyCheck's Hugging Face repository (Settings → AI); after that it runs on your
  PC, offline, and your questions never leave it. It only reads, with your own permissions.
  A short follow-up such as "what about suppliers?" after "Who owes me money?" asks the same about
  the other side (customers ↔ suppliers, invoices ↔ bills).
- Employees: Country and ID type (D87). The employee form asks for the employee's country, then the
  kind of identification that country uses (NIC, SSN, passport, driver's licence, …), then the number.
  Numbers already entered as "National ID (NIC)" are kept as Sri Lankan NICs.

### Security
- serde_json 1.0.157 (RUSTSEC-2026-0649, RUSTSEC-2026-0650, RUSTSEC-2026-0659).

## [1.1.4] - 2026-11-27

### Added
- Preserve pre-flight on every push and release (Bitbucket and GitHub): blocks a change that would
  alter a released migration, drop data in a migration, change the app identity, update key or data
  folder, break the format of encrypted files or lower the version (`docs/preserve.md`).
- Security audit on every push and weekly (`tools/audit.ps1`): `cargo audit` fails on a known
  vulnerability in a Rust dependency (reviewed exceptions in `.cargo/audit.toml`) and `npm audit` on
  high or critical advisories in the shipped packages.
- US payroll paid before TallyCheck: for a company that starts part-way through the year, enter
  what each employee was already paid (US payroll → Payroll before TallyCheck). It counts towards
  the social security, FUTA and state unemployment limits and is included in Forms 941, 940 and
  W-2, without touching the ledger (D83).
- Sign in with your email: the first-run screen and New user ask for an email, the sign-in box
  takes an email (usernames still work), and administrators can add or change a user's email (D84).

### Changed
- The activity log names US pay run actions (posted, paid, tax payment recorded, voided) (D83).

### Fixed
- "Save as file" on the recovery key screen now really saves the file (in the Downloads folder) and
  says where it went; before, the desktop app could drop it.

## [1.1.3] - 2026-11-27

### Fixed (from an accounting review by an AI test agent acting as a US CPA)
- US sales tax paid to vendors is part of the cost: it is no longer posted to a tax receivable or
  subtracted on the tax return. Each tax code says whether purchase tax can be claimed back (D79).
- The built-in Viewer role is read-only: posting, reversing and reconciling need the new
  "Post to the ledger" right, which every other role that could post keeps (D80).
- Debit and credit notes no longer fill in a tax code the user did not choose (D81).
- Quick start numbers equipment, stock and loans by kind (15xx, 12xx, 27xx), so the cash flow
  never counts them as cash; account kinds are chosen from a list (D81).
- The cash flow treats balances brought in from another system as opening cash (D81).
- Trial balance with net balances and an "as of" date; balance sheet with profit inside total
  equity; empty accounts hidden unless asked (D81).
- New bills are due in 30 days unless changed; US employee forms without Sri Lankan fields;
  "Paid from" lists only bank and cash accounts; smaller wording fixes (D81).
- The expense form no longer calls US sales tax "reclaimable"; every browser pop-up is now the
  app's own window; screens a role can't use are no longer offered; account lists and empty report
  rows tidied; Sri Lankan staff loan accounts hidden for US companies (D82).

## [1.1.2] - 2026-11-27

### Added
- The Microsoft Store version checks the Store for updates when an administrator opens it and
  offers **Update to x.y.z** in the status bar (also Help → Check for updates); offline it says
  nothing (D78).
- The version number in the status bar, and a **What's new** window after each update (also under
  Help → What's new) (D78).

### Changed
- SignPath code signing is no longer used; the GitHub release workflow runs by hand only (D77).

### Security
- Updated minimatch (frontend build tools), cookie 0.18.3 and url 2.5.9.

## [1.1.1] - 2026-11-26

### Added
- Third round of first-time-user fixes: the setup wizard says where the first backup was saved,
  backups are named TallyCheck-backup-…, account lists offer the usual accounts first (with "Show
  all accounts" and "+ New expense account…"), bills start on today's date, and customer and
  vendor forms keep their labels (D76).
- Second round of first-time-user fixes: tax codes never default to a payroll account, the first
  backup is made the moment backups are switched on, new products are not stock-counted unless
  chosen (with a one-click fix when stock is short), opening balances are not overdue on day one,
  and Quick start explains its figures in plain words (D75).
- Easier first setup: a Getting started checklist on the dashboard that ticks itself off, backups
  turned on in the setup wizard, and an opening-balances question that leads an existing business
  to Quick start (D73).
- First-time-user fixes: "Receive payment" / "Pay bill" with the amount filled in, plain-word payment
  forms and lists, editable customers and vendors, labelled bill dates, confirmations when posting,
  a getting-started list and a backups-off notice on the dashboard, Sri Lankan payroll accounts hidden
  for US companies, invoices starting at INV-0001 on a new install (D72).
- Built-in 2026 state income tax for Utah (from 1 June 2026) and Massachusetts (with the 4% surtax) (D71).
- State forms: per state and quarter, the figures for the withholding return and the unemployment
  wage report (with the 12th-of-the-month counts), leave programs and local taxes; the state's annual
  reconciliation; W-2 box 14 (state disability / paid leave) and boxes 18–20 (local) (D70).
- Local taxes: a company's own city, county and school district taxes, plus built-in 2026 rules
  for New York City, Yonkers, Philadelphia, the Portland Metro and Multnomah taxes, Indiana's 92
  counties, Michigan cities, Ohio's largest cities, Louisville, Lexington, Alabama occupational
  taxes, West Virginia city fees and Colorado occupational privilege taxes; withheld per
  employee, posted and paid per locality (D69).
- Every state's 2026 unemployment wage base, new-employer rate and extra employer charges filled
  in when a state is registered (with the source shown), extra charges such as California ETT on
  the unemployment wages, and the employee unemployment contributions of Alaska, New Jersey and
  Pennsylvania (D68).
- State disability and paid leave contributions built in for 2026: California SDI, Colorado,
  Connecticut, DC, Delaware, Hawaii, Maine, Minnesota, New Jersey, New York, Washington Paid
  Leave and WA Cares, with each state's caps and small-employer rules, their own line on the
  pay run, posting and payments per program (D67).
- Built-in 2026 state income tax for Alabama, Arkansas, California, Connecticut, Maine,
  Maryland (with county tax), New Jersey, New York State and Wisconsin, each worked out with
  the state's own formula, and the state form's code (A4 status, CT-W4 code, NJ-W4 rate
  table, Maryland county) on the employee's state certificate (D66).
- Built-in 2026 state income tax rules for Delaware, Hawaii, Kansas, Minnesota, Mississippi,
  Missouri, Montana, Nebraska, New Mexico, North Dakota, Ohio, Oklahoma, Rhode Island, Vermont,
  Virginia and West Virginia, from each state's own 2026 withholding guide, with each state's form
  names on the employee's state certificate (D65).
- Built-in 2026 state income tax rules for Arizona, Colorado, Georgia, Idaho, Illinois, Indiana,
  Iowa, Kentucky, Louisiana, Michigan, North Carolina and Pennsylvania, from each state's own 2026
  withholding guide (shown on screen), including Georgia's and Idaho's mid-year changes. No setup
  needed for employees in these states; a company can still use its own rule. The employee's
  state form now has head of household, a second allowance type, Colorado's DR 0004 amount,
  Iowa's dollar allowances and Arizona's elected percentage (D64).
- US payroll in several states: register the company in each state (account numbers and the
  unemployment rate each state assigned), give employees a home state and other work states with
  their share, and list reciprocity agreements. Each state taxes its share, the home state takes
  over under reciprocity or adds the difference when its rules say so, unemployment goes to the
  main work state, and state taxes are booked, paid and shown on the W-2 per state (D63).
- Automatic backups every few days: choose "Back up every __ days" (1 to 30), pick the folder
  with Windows' own folder window (Choose folder…), and turn automatic backups on or off with
  one switch; TallyCheck warns while they are off (D62).
- Recurring invoices: "Make recurring" on any invoice repeats it every week, month, quarter or
  year. Each date makes a draft invoice to check and post; dates missed while TallyCheck was
  closed are made when it next opens, each with its own date. Pause, resume, change or stop
  them under Transactions → Recurring Invoices (D61).
- Estimates / quotes: make a quote for a customer on the same sheet as an invoice (products,
  discounts, tax, foreign currency), print it or save it as a PDF titled "Estimate", mark it
  sent, accepted or declined, and turn it into a draft invoice with one click. Estimates never
  reach the ledger (D60).
- Move books in from another system: an administrator brings the books over from QuickBooks,
  Xero, Zoho, Sage, TallyPrime or a spreadsheet on a cut-over date. The trial balance becomes the
  opening balances, unpaid invoices and bills come in one by one so they can be paid, and
  everything is checked to add up before anything is saved. A conversion can be reversed (D59).
- Quick start for moving books in: no files needed. Type the bank balances, who owes you, whom
  you owe, other assets and loans, and TallyCheck sets up the opening balances. A list of what
  each customer or supplier owes (such as an ageing summary) works instead of an invoice list.

### Fixed
- Import from File reads CSV reports that start with title lines (the delimiter was guessed
  from the first line only).

### Changed
- The first database migration no longer contains the original company's contact details (D74).
- Only Sri Lanka and the United States can be chosen as the company's country for now (their
  payroll rules are built; more countries will follow). Companies that already use another
  country keep it. Payroll follows the country: Sri Lanka uses EPF / ETF / PAYE, the United
  States US payroll (D57).

## [1.1.0] - 2026-11-18

### Added
- macOS app: one universal build for Apple silicon and Intel, macOS 11 or later (D53).
- Forgotten passwords: recovery keys, and on Windows a reset with Windows Hello or the Windows
  password (D49).
- The Claude connector is also installed as `tallycheck-mcp` and reads `TALLYCHECK_API_KEY` (D51).
- Continuous integration on GitHub Actions (Windows and macOS) and Bitbucket Pipelines; the
  Microsoft Store package and the Mac app can be built on GitHub.
- Forgotten usernames: "Forgot username?" on the sign-in screen shows the username of a recovery
  key, or on the main PC lists the usernames after Windows sign-in; no screen reveals whether a
  username exists (D56).

### Security
- Full security review and fixes: sign-in throttling, "this PC" checks, Content-Security-Policy,
  safer imports, connector and backup hardening (D50).
- Users who are not administrators can only give rights they hold themselves; sign-ins are
  ended after password or 2FA resets; 2FA codes work only once; failed sign-ins take a fixed
  minimum time (D52).
- SQLite 3.54 (sqlx 0.9.1, libsqlite3-sys 0.40): fixes RUSTSEC-2026-0459, where a crafted
  database and `-wal` file pair could make SQLite return leftover memory. Books made by 1.0.0
  open unchanged.
- Dependency updates are proposed only after a version has been public for 7 days.

### Changed
- Microsoft Store version: the company's books are kept in `%USERPROFILE%\TallyCheckData`, so
  they stay when the app is updated or uninstalled, without the restricted capability the Store
  refused (D55). The direct installer is unchanged.
- Import from file: the column boxes no longer cover the file preview, and examples show real
  values; imported sales invoices keep their number from the file as their reference; bank
  lines quoting an invoice number suggest that invoice, and a name + amount match is listed
  first.

### Fixed
- Restoring a backup on a Mac left the file encryption key unreadable; it is now sealed with
  the data folder's Keychain key.

## [1.0.0] - 2026-11-02

First release: offline accounting for Windows with bookkeeping, sales and purchases, reports,
taxes for any country, foreign currencies, Sri Lankan and US payroll, products and stock,
bank reconciliation, imports, Shopify / WooCommerce / PayPal / Stripe connectors, the Claude
(MCP) connector, encrypted backups, LAN mode, in-app updates and the Microsoft Store package.

[Unreleased]: https://github.com/Sammysam/tabrix/compare/v1.1.7...HEAD
[1.1.7]: https://github.com/Sammysam/tabrix/compare/v1.1.6...v1.1.7
[1.1.6]: https://github.com/Sammysam/tabrix/compare/v1.1.5...v1.1.6
[1.1.5]: https://github.com/Sammysam/tabrix/compare/v1.1.4...v1.1.5
[1.1.4]: https://github.com/Sammysam/tabrix/compare/v1.1.3...v1.1.4
[1.1.3]: https://github.com/Sammysam/tabrix/compare/v1.1.2...v1.1.3
[1.1.2]: https://github.com/Sammysam/tabrix/compare/v1.1.1...v1.1.2
[1.1.1]: https://github.com/Sammysam/tabrix/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/Sammysam/tabrix/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/Sammysam/tabrix/releases/tag/v1.0.0
