-- Multiple companies, stage 3: the company each person opened last, opened again at sign-in.
ALTER TABLE "people" ADD COLUMN "lastCompanyId" TEXT;
