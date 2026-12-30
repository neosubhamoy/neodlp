-- Times are milliseconds since 1970, days are YYYY-MM-DD in UTC.
create table "placement" (
	"id" text not null primary key,
	"kind" text not null check ("kind" in ('card', 'banner')),
	-- Where it is shown: a JSON array of slots.
	"slots" text not null,
	"title" text not null,
	"description" text not null,
	"url" text not null,
	"image" text not null,
	"enabled" integer not null,
	"startsAt" integer,
	"endsAt" integer,
	"createdAt" integer not null,
	"updatedAt" integer not null
);

-- Only counts. Nothing about who saw or clicked it.
create table "placementStat" (
	"placementId" text not null references "placement" ("id") on delete cascade,
	"day" text not null,
	"slot" text not null,
	"impressions" integer not null default 0,
	"clicks" integer not null default 0,
	primary key ("placementId", "day", "slot")
) without rowid;
