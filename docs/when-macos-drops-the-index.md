# When macOS drops the index

This program adds one missing index (`index_containerID_recordID`) to the
CloudKit record-cache table in `cloudd`'s local database. macOS can remove that
index because it does not own it.

## What owns the table

`cloudd` stores its record cache in a CKSQLite database. The schema is tracked
in metadata tables (`TOC`, `TOCTableGroup`, and related image info). Each
record-cache table group is identified by a numeric table ID in `TOC`; that ID
can change when the table group is recreated.

## Why the index disappears

When `cloudd` opens the database, CKSQLite validates each table group against
the current schema, database version, property data, and image UUID. If a group
is expired or fails validation, CKSQLite deletes the group and drops its table.

In SQLite, `DROP TABLE` removes all indexes on that table, including this custom
index. When `cloudd` recreates the group, it creates a new table with a new
numeric TOC ID and only Apple's own indexes. The custom index is gone until it
is created again.

Typical triggers are:

- the first `cloudd` start after a reboot (table group expired as "rebooted");
- a schema, property-data, or image-UUID change that fails validation;
- normal table-group expiration.

A plain `cloudd` restart does not always recreate the table group, so the index
is not lost on every restart.

## Why the service checks often

The recreation timing is controlled by macOS. It can happen at boot, around
login, or later when `cloudd` rebuilds the table group.

The background service therefore checks on start and then every 30 seconds (or
every 10 seconds while Full Disk Access is not granted). Each check is two small
read-only queries: look up the current record-cache table ID, then check whether
`index_containerID_recordID` exists. If the index is missing and the database is
writable, the service creates it and logs that event.
