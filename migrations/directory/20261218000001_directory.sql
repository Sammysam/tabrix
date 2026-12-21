-- The directory (multiple companies, stage 1): one sign-in for every company on this PC.
--
-- Each company keeps its own books (accounting.db) with its own "users" rows: the person's role
-- and whether they are switched on in that company. The directory holds what belongs to the
-- person whatever the company: username, email, password, two-step sign-in, recovery key and
-- the time before which their sign-ins have ended. It is the source of truth for those; each
-- company's "users" row keeps a copy, so a backup of one company (and an older Tabrix) still
-- signs people in. Ids are the users' ids in the books.

CREATE TABLE "people" (
    "id"                 TEXT    NOT NULL PRIMARY KEY,
    "username"           TEXT    NOT NULL UNIQUE,
    "email"              TEXT,
    "passwordHash"       TEXT    NOT NULL,
    "twoFactorSecret"    TEXT,
    "isTwoFactorEnabled" INTEGER NOT NULL DEFAULT 0 CHECK ("isTwoFactorEnabled" IN (0, 1)),
    "createdAt"          TEXT    NOT NULL,
    "updatedAt"          TEXT    NOT NULL
) STRICT;
CREATE UNIQUE INDEX "UQ_people_email" ON "people" (lower("email")) WHERE "email" IS NOT NULL;

-- Same shape as the tables of the same name in the books, so the same statements serve both.
CREATE TABLE "recovery_keys" (
    "userId"    TEXT NOT NULL PRIMARY KEY REFERENCES "people" ("id") ON DELETE CASCADE,
    "keyHash"   TEXT NOT NULL,
    "createdAt" TEXT NOT NULL
) STRICT;

CREATE TABLE "session_cutoffs" (
    "userId"    TEXT    NOT NULL PRIMARY KEY REFERENCES "people" ("id") ON DELETE CASCADE,
    "validFrom" INTEGER NOT NULL CHECK ("validFrom" >= 0)
) STRICT;

-- The companies on this PC. "folder" is relative to the data folder; '' is the data folder
-- itself, where the books from before multiple companies stay (never moved or copied).
CREATE TABLE "companies" (
    "id"        TEXT NOT NULL PRIMARY KEY,
    "name"      TEXT NOT NULL,
    "folder"    TEXT NOT NULL UNIQUE,
    "createdAt" TEXT NOT NULL
) STRICT;
