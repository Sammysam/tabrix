-- D88: saved reports. A saved report remembers which report screen and which dates to open
-- (e.g. "/reports/profit-loss?from=2026-08-01&to=2026-08-31"), never figures: opening it reads
-- the ledger again, so it always shows the books as they are. One list for the company, seen by
-- everyone with the `reports` right.
CREATE TABLE "saved_reports" (
  "id"          TEXT NOT NULL PRIMARY KEY,
  "name"        TEXT NOT NULL CHECK (length("name") BETWEEN 1 AND 100),
  "path"        TEXT NOT NULL CHECK ("path" LIKE '/reports/%' AND length("path") <= 300),
  "createdById" TEXT NOT NULL REFERENCES "users" ("id"),
  "createdAt"   TEXT NOT NULL
) STRICT;
CREATE INDEX "IDX_saved_reports_createdAt" ON "saved_reports" ("createdAt");
