-- The second factor, as Better Auth wants it.
alter table "user" add column "twoFactorEnabled" integer default 0;

create table "twoFactor" ("id" text not null primary key, "secret" text not null, "backupCodes" text not null, "userId" text not null references "user" ("id") on delete cascade, "verified" integer, "failedVerificationCount" integer, "lockedUntil" date);

create index "twoFactor_secret_idx" on "twoFactor" ("secret");

create index "twoFactor_userId_idx" on "twoFactor" ("userId");

-- Who logged in to the dashboard, and failed attempts. `time` is milliseconds since 1970.
create table "login" (
	"id" integer primary key autoincrement,
	"userId" text not null references "user" ("id") on delete cascade,
	"time" integer not null,
	"outcome" text not null check ("outcome" in ('success', 'password', 'code')),
	"ipAddress" text,
	"userAgent" text
);

create index "login_userId_idx" on "login" ("userId", "time");

create index "login_time_idx" on "login" ("time");
