-- Times are milliseconds since 1970.
create table "announcement" (
	"id" text not null primary key,
	"level" text not null check ("level" in ('info', 'success', 'warning')),
	"title" text not null,
	"message" text not null,
	-- Where its button leads, or null for no button.
	"url" text,
	"enabled" integer not null,
	"startsAt" integer,
	"endsAt" integer,
	"createdAt" integer not null,
	"updatedAt" integer not null
);
