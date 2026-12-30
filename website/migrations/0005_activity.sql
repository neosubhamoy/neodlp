-- How many people use the app. Only sums: it sends no ID, see `src/lib/activity/`.

-- YYYY-MM-DD in UTC.
create table "activeDay" (
	"day" text not null primary key,
	"count" integer not null
) without rowid;

-- YYYY-MM in UTC.
create table "activeMonth" (
	"month" text not null primary key,
	"count" integer not null
) without rowid;
