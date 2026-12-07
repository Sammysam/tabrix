# Tabrix end-user licence agreement (Store editions)

> **DRAFT — FOR LEGAL REVIEW.** Not in force and not shown in the app. Written by the development
> team as a starting point for a lawyer; every clause, the governing law and the company details
> must be checked and completed before use. Open questions for the lawyer are at the end.

*Version: draft of 30 November 2026.*

This agreement is between **Zen Ventures Group LLC** ("Zen Ventures", "we") and the person or business that
installs or uses the Tabrix app obtained from the Microsoft Store or the Mac App Store ("you").
By installing or using the app you accept this agreement. If you do not accept it, do not install or
use the app.

## 1. What this agreement covers

1.1 It covers the compiled Tabrix app as distributed through the Microsoft Store and the Mac App
Store, its updates, and any documentation we supply with it ("the App").

1.2 **The source code is licensed separately.** Tabrix's source code is published under the MIT
License or the Apache License 2.0, at your choice (see `LICENSE-MIT`, `LICENSE-APACHE` and `NOTICE`).
Nothing in this agreement limits the rights those licences give you over the source code. This
agreement governs the App as we distribute it, the services we provide around it (updates through
the stores, support), and our liability. The Tabrix and Cenango names and logos are not licensed
under either licence.

1.3 The store's own terms (Microsoft Store, Apple Media Services) also apply to obtaining the App. If
the store requires terms that differ from this agreement, the store's minimum terms apply to the
extent they must.

## 2. Licence to use the App

2.1 We grant you a non-exclusive, non-transferable licence to install and use the App on devices you
own or control, for your own business or personal accounting, in line with the store's usage rules.

2.2 [*Number of devices, users or companies per licence; paid plan or free; trial; what happens
when a subscription ends. To be decided by the business; see question 1.*]

## 3. Your books and your data

3.1 The App keeps your books on your own device. We do not receive, store or have access to them
(see `PRIVACY.md`). You are responsible for keeping backups, your backup password and your recovery
key safe. Without them, data may be impossible to recover, and we cannot recover it for you.

## 4. Tax and payroll figures

4.1 The App works out tax and payroll figures, including US federal, state and local payroll taxes
and Sri Lankan EPF, ETF and PAYE, from the tables and rates published by the tax authorities that
are built into the version of the App you use, and from the details you enter.

4.2 **You remain responsible for your tax and payroll compliance.** As the employer or taxpayer, you
are responsible for:
- withholding and paying the correct amounts;
- making deposits on time;
- filing every return and form;
- keeping the details and rates you enter correct and current (for example your state unemployment
  rate, your employees' withholding certificates and your local tax rates);
- installing updates that add new tax years before you run payroll for those years.

4.3 The App does not file returns and does not pay or deposit taxes on your behalf. Figures it shows
for forms (such as Forms 941, 940, W-2 and state returns) are for you to check before you file.

4.4 Tax law and rates change often, and published tables can contain errors or be revised. **We do
not warrant that the App's figures are correct, complete or up to date for your situation.** You
should check the results with a qualified payroll or tax professional.

4.5 The App refuses US payroll for tax years whose federal tables it does not contain, and marks some
built-in figures as needing your confirmation. These safeguards reduce the risk of mistakes. They do
not move the responsibility in 4.2 to us.

## 5. No warranty

5.1 **The App is provided "as is" and "as available", without any warranty**, express or implied,
including warranties of merchantability, fitness for a particular purpose, accuracy, and
non-infringement, to the fullest extent the law allows.

5.2 We do not warrant that the App will be uninterrupted or error-free, or that it will meet your
requirements.

## 6. Limitation of liability

6.1 To the fullest extent the law allows, we are not liable for any indirect, incidental, special,
consequential or punitive damages. This includes tax penalties, interest, lost profits, lost data
and business interruption, arising from your use of the App or your inability to use it.

6.2 To the fullest extent the law allows, **our total liability for all claims relating to the App
is limited to the amount you paid us for the App in the 12 months before the event giving rise to
the claim** [*or, if you paid nothing, USD ___; see question 4*].

6.3 Some jurisdictions do not allow certain exclusions or limits, so parts of 5 and 6 may not apply
to you. Consumers keep any rights the law gives them that cannot be waived.

## 7. Updates and support

7.1 Updates are delivered through the store. We may add, change or remove features.

7.2 New tax years' tables are added in updates. [*Commitment, if any, on when each year's tables are
released; see question 5.*]

7.3 Support: info@tallycheck.io. [*Support hours and scope.*]

## 8. Ending this agreement

8.1 You may stop using the App at any time by uninstalling it. Your books stay in your data folder
until you delete them.

8.2 We may end this licence if you break this agreement. Sections 3–6 and 9 continue after it ends.

## 9. General

9.1 Governing law and courts: [*to be decided; see question 6*].

9.2 If a court finds part of this agreement unenforceable, the rest stays in force.

9.3 This agreement, the source-code licences in 1.2 and the store's terms are the whole agreement
about the App.

---

## Where it would be shown (not wired in yet)

| Place | How |
|---|---|
| First run (`/setup`) | A tick box "I accept the licence agreement" with a link, before the first administrator is created (Store builds only). Record the version accepted. |
| Help → About | A link "Licence agreement" next to the existing MIT / Apache licence text. |
| Microsoft Store listing | Partner Center → Properties → "License terms" (custom EULA field), or a link in the description. |
| Mac App Store | App Store Connect → App Information → License Agreement (custom EULA instead of Apple's standard one). |
| Website | `/terms` (the website's terms already cover the hosted Web edition; keep them consistent). |

## Questions for the lawyer

1. Is a separate EULA for the compiled Store app compatible with also publishing the source under
   MIT / Apache-2.0? Is the split in 1.2 (code licence vs. distribution terms and liability) sound?
2. Which law and courts: which US state, given that Zen Ventures Group LLC publishes the app,
   Cenango Financial LLC holds the store accounts and most payroll users would be in the US?
3. Are the warranty disclaimer and liability cap enforceable against US small businesses and
   consumers, and in which states are they limited (e.g. consumer protection laws)?
4. With a free Store app, the 12-month cap is zero. What minimum amount should apply?
5. Should we commit to a date for each year's tax tables (for example "before 15 December")? Or is
   it safer to promise nothing and rely on the year guard?
6. Do the Microsoft Store and Apple require their standard terms to take precedence over ours?
7. Is the in-app US payroll notice (accepted yearly by an administrator and logged) enough? Should
   it be part of the EULA instead?
8. Should the website's "exact" marketing wording be changed, given the disclaimer in 4.4? (List
   in the D85 report.)
9. Do we need professional liability (E&O) insurance before marketing US payroll?
