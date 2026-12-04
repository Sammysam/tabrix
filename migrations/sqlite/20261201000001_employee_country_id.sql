-- D87: an employee's country (ISO 3166-1 alpha-2, e.g. 'LK') and the kind of identification
-- number held in "nationalId" (NIC, SSN, PASSPORT, ...; crates/employees/src/idtypes.rs). Ported
-- from the web edition's change C1 (its migration 012). "nationalId" keeps its name and now means
-- "identification number". Both new columns may be NULL.
ALTER TABLE "employees" ADD COLUMN "country" TEXT;
ALTER TABLE "employees" ADD COLUMN "idType" TEXT;

-- Numbers already stored were entered under the label "National ID (NIC)": they are Sri Lankan
-- NICs. A company set up for another country (a US company's form hid the field, D81) keeps them
-- without a type rather than being told they are Sri Lankan.
UPDATE "employees" SET "country" = 'LK', "idType" = 'NIC'
 WHERE "nationalId" IS NOT NULL AND "nationalId" <> ''
   AND COALESCE((SELECT "value" FROM "settings" WHERE "key" = 'region.country'), '') IN ('', 'LK');
